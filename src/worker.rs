use std::collections::VecDeque;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::Sender;
use std::sync::{Arc, Condvar, Mutex, PoisonError};
use std::thread::{self, JoinHandle};

use crate::check::MAX_HUNK_BYTES;
use crate::github::{PrListing, PullRequest};
use crate::grouping::Group;
use crate::local::watch::Change;

/// Reported when a task panics, so nothing waits forever for its result.
pub const TASK_CRASHED: &str = "the task crashed";

#[derive(Clone, Debug, PartialEq)]
pub struct HunkJob {
    pub generation: u64,
    pub file_index: usize,
    pub hunk_index: usize,
    pub path: String,
    pub hunk_text: String,
    /// Where the answer is cached, for the provider and model the job was made for.
    pub cache_key: String,
}

pub enum WorkerMessage {
    PrLoaded {
        request: u64,
        result: Result<Box<PullRequest>, String>,
    },
    PrList(Result<PrListing, String>),
    HunkChecked {
        job: HunkJob,
        result: Result<f64, String>,
    },
    Grouped {
        request: u64,
        pr_key: String,
        result: Result<Vec<Group>, String>,
    },
    BrowserOpened(Result<(), String>),
    /// A git command or an approval finished; `Ok` is the text for the status bar.
    ActionDone(Result<String, String>),
    /// Files of the local changes changed, or watching them failed.
    FilesChanged(Result<Change, String>),
}

/// No-op checks allowed to run at once against one host across every batch, so a refresh while
/// checks run never sends it more than `limit` requests.
pub struct CheckSlots {
    limit: usize,
    taken: Mutex<usize>,
    freed: Condvar,
}

impl CheckSlots {
    pub fn new(limit: usize) -> CheckSlots {
        CheckSlots {
            limit,
            taken: Mutex::new(0),
            freed: Condvar::new(),
        }
    }

    /// Waits for a free slot; it is freed again when the returned guard is dropped.
    fn take(&self) -> TakenSlot<'_> {
        let taken = self.taken.lock().unwrap_or_else(PoisonError::into_inner);
        let mut taken = self
            .freed
            .wait_while(taken, |taken| *taken >= self.limit)
            .unwrap_or_else(PoisonError::into_inner);
        *taken += 1;
        TakenSlot(self)
    }
}

struct TakenSlot<'a>(&'a CheckSlots);

impl Drop for TakenSlot<'_> {
    fn drop(&mut self) {
        *self.0.taken.lock().unwrap_or_else(PoisonError::into_inner) -= 1;
        self.0.freed.notify_one();
    }
}

/// Checks a batch of hunks at once and answers each of them, in the same order.
pub type CheckFn = Arc<dyn Fn(&[HunkJob]) -> Vec<Result<f64, String>> + Send + Sync>;

/// Runs `task` on a thread and sends its message, or `if_crashed` when it panics.
pub fn spawn_task(
    tx: Sender<WorkerMessage>,
    task: impl FnOnce() -> WorkerMessage + Send + 'static,
    if_crashed: WorkerMessage,
) -> JoinHandle<()> {
    thread::spawn(move || {
        let message = catch_unwind(AssertUnwindSafe(task)).unwrap_or(if_crashed);
        let _ = tx.send(message);
    })
}

pub struct CheckWorkers {
    current_generation: Arc<AtomicU64>,
    slots: Arc<CheckSlots>,
    tx: Sender<WorkerMessage>,
}

impl CheckWorkers {
    pub fn new(
        current_generation: &Arc<AtomicU64>,
        slots: &Arc<CheckSlots>,
        tx: &Sender<WorkerMessage>,
    ) -> CheckWorkers {
        CheckWorkers {
            current_generation: Arc::clone(current_generation),
            slots: Arc::clone(slots),
            tx: tx.clone(),
        }
    }

    /// Checks `jobs` in batches of up to `batch_size`, one batch per check.
    pub fn spawn(
        &self,
        check: &CheckFn,
        jobs: Vec<HunkJob>,
        batch_size: usize,
    ) -> Vec<JoinHandle<()>> {
        let batches = batches(jobs, batch_size);
        let worker_count = self.slots.limit.min(batches.len());
        let queue = Arc::new(Mutex::new(VecDeque::from(batches)));
        std::iter::repeat_with(|| {
            let queue = Arc::clone(&queue);
            let check = Arc::clone(check);
            let current_generation = Arc::clone(&self.current_generation);
            let slots = Arc::clone(&self.slots);
            let tx = self.tx.clone();
            thread::spawn(move || {
                let is_stale = |batch: &[HunkJob]| {
                    let generation = current_generation.load(Ordering::SeqCst);
                    batch.iter().any(|job| job.generation != generation)
                };
                loop {
                    let Some(batch) = queue.lock().ok().and_then(|mut q| q.pop_front()) else {
                        return;
                    };
                    if is_stale(&batch) {
                        return;
                    }
                    let _slot = slots.take();
                    // The wait for a slot can be long enough for the batch to go stale.
                    if is_stale(&batch) {
                        return;
                    }
                    let results = catch_unwind(AssertUnwindSafe(|| check(&batch)))
                        .unwrap_or_else(|_| vec![Err(TASK_CRASHED.to_string()); batch.len()]);
                    for (job, result) in batch.into_iter().zip(results) {
                        if tx.send(WorkerMessage::HunkChecked { job, result }).is_err() {
                            return;
                        }
                    }
                }
            })
        })
        .take(worker_count)
        .collect()
    }
}

/// Splits `jobs`, in order, into batches of one file (so it cannot sway another file's checks),
/// at most `batch_size` jobs and `MAX_HUNK_BYTES` of paths and hunks; a bigger job goes alone.
fn batches(jobs: Vec<HunkJob>, batch_size: usize) -> Vec<Vec<HunkJob>> {
    let mut batches = Vec::new();
    let mut batch: Vec<HunkJob> = Vec::new();
    let mut batch_bytes = 0;
    for job in jobs {
        let job_bytes = job.path.len() + job.hunk_text.len();
        let is_other_file = batch.last().is_some_and(|last| last.path != job.path);
        let is_full = batch.len() >= batch_size || batch_bytes + job_bytes > MAX_HUNK_BYTES;
        if !batch.is_empty() && (is_full || is_other_file) {
            batches.push(std::mem::take(&mut batch));
            batch_bytes = 0;
        }
        batch_bytes += job_bytes;
        batch.push(job);
    }
    if !batch.is_empty() {
        batches.push(batch);
    }
    batches
}

#[cfg(test)]
mod tests;
