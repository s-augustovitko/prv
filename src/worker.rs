use std::collections::VecDeque;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::Sender;
use std::sync::{Arc, Condvar, Mutex, PoisonError};
use std::thread::{self, JoinHandle};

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

/// Clef checks allowed to run at once against one host across every batch, so a refresh while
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

pub type CheckFn = Arc<dyn Fn(&str, &str) -> Result<f64, String> + Send + Sync>;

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

pub fn spawn_clef_checks(
    check: &CheckFn,
    jobs: Vec<HunkJob>,
    current_generation: &Arc<AtomicU64>,
    slots: &Arc<CheckSlots>,
    tx: &Sender<WorkerMessage>,
) -> Vec<JoinHandle<()>> {
    let worker_count = slots.limit.min(jobs.len());
    let queue = Arc::new(Mutex::new(VecDeque::from(jobs)));
    std::iter::repeat_with(|| {
        let queue = Arc::clone(&queue);
        let check = Arc::clone(check);
        let current_generation = Arc::clone(current_generation);
        let slots = Arc::clone(slots);
        let tx = tx.clone();
        thread::spawn(move || {
            loop {
                let Some(job) = queue.lock().ok().and_then(|mut q| q.pop_front()) else {
                    return;
                };
                if job.generation != current_generation.load(Ordering::SeqCst) {
                    return;
                }
                let _slot = slots.take();
                // The wait for a slot can be long enough for the job to go stale.
                if job.generation != current_generation.load(Ordering::SeqCst) {
                    return;
                }
                let result = catch_unwind(AssertUnwindSafe(|| check(&job.path, &job.hunk_text)))
                    .unwrap_or_else(|_| Err(TASK_CRASHED.to_string()));
                if tx.send(WorkerMessage::HunkChecked { job, result }).is_err() {
                    return;
                }
            }
        })
    })
    .take(worker_count)
    .collect()
}

#[cfg(test)]
mod tests;
