use super::*;
use std::sync::mpsc::{Receiver, channel};
use std::time::Duration;

const CHECK_WORKERS: usize = 4;

fn slots() -> Arc<CheckSlots> {
    Arc::new(CheckSlots::new(CHECK_WORKERS))
}

const WAIT: Duration = Duration::from_secs(5);

fn job(generation: u64, hunk_index: usize) -> HunkJob {
    HunkJob {
        generation,
        file_index: 0,
        hunk_index,
        path: "a.rs".to_string(),
        hunk_text: format!("hunk {hunk_index}"),
        cache_key: format!("key {hunk_index}"),
    }
}

/// A check that answers every hunk of a batch on its own, from the hunk's text.
fn each_hunk(answer: impl Fn(&str) -> Result<f64, String> + Send + Sync + 'static) -> CheckFn {
    Arc::new(move |jobs: &[HunkJob]| jobs.iter().map(|job| answer(&job.hunk_text)).collect())
}

/// A job of `a.rs` whose hunk text is `hunk_bytes` long.
fn sized_job(hunk_index: usize, hunk_bytes: usize) -> HunkJob {
    HunkJob {
        hunk_text: "x".repeat(hunk_bytes),
        ..job(1, hunk_index)
    }
}

/// Every `HunkChecked` until the workers are done and drop their senders.
fn checked(rx: &Receiver<WorkerMessage>) -> Vec<(HunkJob, Result<f64, String>)> {
    let mut results = Vec::new();
    while let Ok(message) = rx.recv_timeout(WAIT) {
        match message {
            WorkerMessage::HunkChecked { job, result } => results.push((job, result)),
            _ => panic!("unexpected message"),
        }
    }
    results.sort_by_key(|(job, _)| job.hunk_index);
    results
}

#[test]
fn spawn_task_sends_its_result() {
    let (tx, rx) = channel();
    spawn_task(
        tx,
        || {
            WorkerMessage::PrList(Ok(PrListing {
                prs: Vec::new(),
                failed_search: None,
                limit_reached: false,
            }))
        },
        WorkerMessage::BrowserOpened(Ok(())),
    );
    assert!(
        matches!(rx.recv_timeout(WAIT), Ok(WorkerMessage::PrList(Ok(listing))) if listing.prs.is_empty())
    );
}

#[test]
fn spawn_task_ignores_a_closed_channel() {
    let (tx, rx) = channel::<WorkerMessage>();
    drop(rx);
    let ran = Arc::new(AtomicU64::new(0));
    let counter = Arc::clone(&ran);
    let task = spawn_task(
        tx,
        move || {
            counter.fetch_add(1, Ordering::SeqCst);
            WorkerMessage::BrowserOpened(Ok(()))
        },
        WorkerMessage::BrowserOpened(Ok(())),
    );
    assert!(
        task.join().is_ok(),
        "sending to a closed channel does not panic"
    );
    assert_eq!(ran.load(Ordering::SeqCst), 1);
}

#[test]
fn every_job_is_checked_once() {
    let (tx, rx) = channel();
    let check: CheckFn = each_hunk(|hunk| {
        if hunk == "hunk 1" {
            Err("failed".to_string())
        } else {
            Ok(0.5)
        }
    });
    let jobs: Vec<HunkJob> = (0..10).map(|index| job(1, index)).collect();
    CheckWorkers::new(&Arc::new(AtomicU64::new(1)), &slots(), &tx).spawn(&check, jobs.clone(), 1);
    drop(tx);
    let results = checked(&rx);
    assert_eq!(results.len(), 10);
    for (index, (job, result)) in results.into_iter().enumerate() {
        assert_eq!(job, jobs[index]);
        let expected = if index == 1 {
            Err("failed".to_string())
        } else {
            Ok(0.5)
        };
        assert_eq!(result, expected);
    }
}

#[test]
fn every_worker_checks_at_the_same_time() {
    let (tx, rx) = channel();
    let (check, started, release) = blocking_check();
    let jobs = (0..CHECK_WORKERS * 2).map(|index| job(1, index)).collect();
    CheckWorkers::new(&Arc::new(AtomicU64::new(1)), &slots(), &tx).spawn(&check, jobs, 1);
    drop(tx);
    for worker in 0..CHECK_WORKERS {
        assert!(
            started.recv_timeout(WAIT).is_ok(),
            "worker {worker} never started"
        );
    }
    assert!(
        started.try_recv().is_err(),
        "more checks than workers ran at once"
    );
    drop(release);
    assert_eq!(checked(&rx).len(), CHECK_WORKERS * 2);
}

#[test]
fn no_jobs_spawn_no_workers() {
    let (tx, rx) = channel();
    let check: CheckFn = each_hunk(|_| Ok(0.0));
    CheckWorkers::new(&Arc::new(AtomicU64::new(1)), &slots(), &tx).spawn(&check, Vec::new(), 1);
    drop(tx);
    assert_eq!(checked(&rx), Vec::new());
}

#[test]
fn jobs_of_an_old_generation_are_skipped() {
    let (tx, rx) = channel();
    let check: CheckFn = each_hunk(|_| Ok(0.0));
    CheckWorkers::new(&Arc::new(AtomicU64::new(2)), &slots(), &tx).spawn(
        &check,
        vec![job(1, 0)],
        1,
    );
    drop(tx);
    assert_eq!(checked(&rx), Vec::new());
}

#[test]
fn workers_stop_when_the_receiver_is_gone() {
    let (tx, rx) = channel();
    drop(rx);
    let calls = Arc::new(AtomicU64::new(0));
    let counter = Arc::clone(&calls);
    let check: CheckFn = each_hunk(move |_| {
        counter.fetch_add(1, Ordering::SeqCst);
        Ok(0.0)
    });
    let jobs = (0..20).map(|index| job(1, index)).collect();
    let workers =
        CheckWorkers::new(&Arc::new(AtomicU64::new(1)), &slots(), &tx).spawn(&check, jobs, 1);
    for worker in workers {
        worker.join().unwrap();
    }
    assert_eq!(calls.load(Ordering::SeqCst), CHECK_WORKERS as u64);
}

#[test]
fn a_crashing_check_reports_an_error_instead_of_hanging() {
    let (tx, rx) = channel();
    let check: CheckFn = each_hunk(|hunk| {
        assert_ne!(hunk, "hunk 0", "simulated crash");
        Ok(0.5)
    });
    let jobs = (0..2).map(|index| job(1, index)).collect();
    CheckWorkers::new(&Arc::new(AtomicU64::new(1)), &slots(), &tx).spawn(&check, jobs, 1);
    drop(tx);
    let results: Vec<_> = checked(&rx).into_iter().map(|(_, result)| result).collect();
    assert_eq!(results, [Err(TASK_CRASHED.to_string()), Ok(0.5)]);
}

#[test]
fn a_crashing_task_sends_its_crash_message() {
    let (tx, rx) = channel();
    spawn_task(
        tx,
        || panic!("simulated crash"),
        WorkerMessage::BrowserOpened(Err(TASK_CRASHED.to_string())),
    );
    assert!(matches!(
        rx.recv_timeout(WAIT),
        Ok(WorkerMessage::BrowserOpened(Err(e))) if e == TASK_CRASHED
    ));
}

/// A check that says it started, then blocks until `release` is dropped.
fn blocking_check() -> (CheckFn, Receiver<()>, Sender<()>) {
    let (started_tx, started) = channel();
    let (release, released) = channel::<()>();
    let released = Mutex::new(released);
    let check: CheckFn = each_hunk(move |_| {
        started_tx.send(()).unwrap();
        let _ = released.lock().unwrap().recv();
        Ok(0.0)
    });
    (check, started, release)
}

#[test]
fn batches_share_the_limit_on_checks_at_once() {
    let (tx, rx) = channel();
    let (check, started, release) = blocking_check();
    let generation = Arc::new(AtomicU64::new(1));
    let slots = slots();
    let workers = CheckWorkers::new(&generation, &slots, &tx);
    let first = (0..CHECK_WORKERS).map(|index| job(1, index)).collect();
    let second = (10..10 + CHECK_WORKERS)
        .map(|index| job(1, index))
        .collect();
    workers.spawn(&check, first, 1);
    workers.spawn(&check, second, 1);
    drop(tx);
    for worker in 0..CHECK_WORKERS {
        assert!(
            started.recv_timeout(WAIT).is_ok(),
            "worker {worker} never started"
        );
    }
    assert!(
        started.try_recv().is_err(),
        "the second batch waits for a slot"
    );
    drop(release);
    assert_eq!(checked(&rx).len(), 2 * CHECK_WORKERS);
}

#[test]
fn a_job_that_goes_stale_before_its_check_is_dropped() {
    let (tx, rx) = channel();
    let (check, started, release) = blocking_check();
    let generation = Arc::new(AtomicU64::new(1));
    let slots = slots();
    let workers = CheckWorkers::new(&generation, &slots, &tx);
    let running = (0..CHECK_WORKERS).map(|index| job(1, index)).collect();
    workers.spawn(&check, running, 1);
    for _ in 0..CHECK_WORKERS {
        assert!(started.recv_timeout(WAIT).is_ok());
    }
    let waiting = workers.spawn(&check, vec![job(1, 99)], 1);
    drop(tx);
    generation.store(2, Ordering::SeqCst);
    drop(release);
    for worker in waiting {
        worker.join().unwrap();
    }
    let indexes: Vec<usize> = checked(&rx)
        .into_iter()
        .map(|(job, _)| job.hunk_index)
        .collect();
    assert_eq!(
        indexes,
        (0..CHECK_WORKERS).collect::<Vec<_>>(),
        "job 99 was not checked"
    );
}

#[test]
fn separate_limits_do_not_wait_on_each_other() {
    let (tx, rx) = channel();
    let (check, started, release) = blocking_check();
    let generation = Arc::new(AtomicU64::new(1));
    let local = (0..CHECK_WORKERS).map(|index| job(1, index)).collect();
    let cloud = (10..10 + CHECK_WORKERS)
        .map(|index| job(1, index))
        .collect();
    CheckWorkers::new(&generation, &slots(), &tx).spawn(&check, local, 1);
    CheckWorkers::new(&generation, &slots(), &tx).spawn(&check, cloud, 1);
    drop(tx);
    for worker in 0..2 * CHECK_WORKERS {
        assert!(
            started.recv_timeout(WAIT).is_ok(),
            "worker {worker} never started"
        );
    }
    drop(release);
    assert_eq!(checked(&rx).len(), 2 * CHECK_WORKERS);
}

#[test]
fn slots_with_a_limit_of_one_run_one_check_at_a_time() {
    let (tx, rx) = channel();
    let running = Arc::new(AtomicU64::new(0));
    let most = Arc::new(AtomicU64::new(0));
    let check: CheckFn = {
        let (running, most) = (Arc::clone(&running), Arc::clone(&most));
        each_hunk(move |_| {
            let now = running.fetch_add(1, Ordering::SeqCst) + 1;
            most.fetch_max(now, Ordering::SeqCst);
            thread::sleep(Duration::from_millis(20));
            running.fetch_sub(1, Ordering::SeqCst);
            Ok(0.5)
        })
    };
    let jobs = (0..4).map(|index| job(1, index)).collect();
    let generation = Arc::new(AtomicU64::new(1));
    let one_slot = Arc::new(CheckSlots::new(1));
    let workers = CheckWorkers::new(&generation, &one_slot, &tx).spawn(&check, jobs, 1);
    assert_eq!(workers.len(), 1);
    drop(tx);
    assert_eq!(checked(&rx).len(), 4);
    assert_eq!(most.load(Ordering::SeqCst), 1);
}

#[test]
fn jobs_are_split_into_batches_by_count_and_by_bytes() {
    let path_bytes = "a.rs".len();
    let half = MAX_HUNK_BYTES / 2 - path_bytes;
    let cases: [(&str, Vec<usize>, usize, Vec<usize>); 9] = [
        ("no jobs", vec![], 3, vec![]),
        ("one job", vec![1], 3, vec![1]),
        ("exactly the batch size", vec![1, 1, 1], 3, vec![3]),
        ("one past the batch size", vec![1, 1, 1, 1], 3, vec![3, 1]),
        ("a batch size of one", vec![1, 1], 1, vec![1, 1]),
        ("exactly the byte limit", vec![half, half], 10, vec![2]),
        (
            "one byte past the limit",
            vec![half, half + 1],
            10,
            vec![1, 1],
        ),
        (
            "a hunk over the limit goes alone",
            vec![MAX_HUNK_BYTES + 1, 1],
            10,
            vec![1, 1],
        ),
        (
            "the bytes start again per batch",
            vec![half, half + 1, half - 1],
            10,
            vec![1, 2],
        ),
    ];
    for (name, hunk_sizes, batch_size, want) in cases {
        let jobs: Vec<HunkJob> = hunk_sizes
            .iter()
            .enumerate()
            .map(|(index, size)| sized_job(index, *size))
            .collect();
        let split = batches(jobs.clone(), batch_size);
        let sizes: Vec<usize> = split.iter().map(Vec::len).collect();
        assert_eq!(sizes, want, "{name}");
        assert_eq!(split.concat(), jobs, "{name}: every job once, in order");
    }
}

#[test]
fn a_batch_only_holds_hunks_of_one_file() {
    let job_of = |path: &str, hunk_index| HunkJob {
        path: path.to_string(),
        ..job(1, hunk_index)
    };
    let cases = [
        ("one file", vec!["a.rs", "a.rs", "a.rs"], vec![3]),
        (
            "a new file starts a batch",
            vec!["a.rs", "a.rs", "b.rs"],
            vec![2, 1],
        ),
        (
            "every file alone",
            vec!["a.rs", "b.rs", "c.rs"],
            vec![1, 1, 1],
        ),
        (
            "a file seen again starts a batch",
            vec!["a.rs", "b.rs", "a.rs"],
            vec![1, 1, 1],
        ),
        ("unicode paths", vec!["ü.rs", "ü.rs", "u.rs"], vec![2, 1]),
    ];
    for (name, paths, want) in cases {
        let jobs: Vec<HunkJob> = paths
            .iter()
            .enumerate()
            .map(|(index, path)| job_of(path, index))
            .collect();
        let split = batches(jobs.clone(), 10);
        let sizes: Vec<usize> = split.iter().map(Vec::len).collect();
        assert_eq!(sizes, want, "{name}");
        assert_eq!(split.concat(), jobs, "{name}: every job once, in order");
    }
}

#[test]
fn unicode_hunks_are_measured_in_bytes() {
    let path_bytes = "a.rs".len();
    let half_in_two_byte_chars = (MAX_HUNK_BYTES / 2 - path_bytes) / 2;
    let unicode_job = |index| HunkJob {
        hunk_text: "é".repeat(half_in_two_byte_chars + 1),
        ..job(1, index)
    };
    let split = batches(vec![unicode_job(0), unicode_job(1)], 10);
    assert_eq!(split.len(), 2, "two hunks just over half the limit each");
}

#[test]
fn each_batch_is_checked_in_one_call_and_every_job_gets_its_result() {
    let (tx, rx) = channel();
    let batch_sizes = Arc::new(Mutex::new(Vec::new()));
    let seen = Arc::clone(&batch_sizes);
    let check: CheckFn = Arc::new(move |jobs: &[HunkJob]| {
        seen.lock().unwrap().push(jobs.len());
        jobs.iter()
            .map(|job| Ok(f64::from(u32::try_from(job.hunk_index).unwrap()) / 10.0))
            .collect()
    });
    let jobs: Vec<HunkJob> = (0..7).map(|index| job(1, index)).collect();
    CheckWorkers::new(&Arc::new(AtomicU64::new(1)), &slots(), &tx).spawn(&check, jobs.clone(), 3);
    drop(tx);
    let results = checked(&rx);
    let mut sizes = batch_sizes.lock().unwrap().clone();
    sizes.sort_unstable();
    assert_eq!(sizes, [1, 3, 3]);
    let want: Vec<(HunkJob, Result<f64, String>)> = jobs
        .into_iter()
        .map(|job| {
            let result = Ok(f64::from(u32::try_from(job.hunk_index).unwrap()) / 10.0);
            (job, result)
        })
        .collect();
    assert_eq!(results, want);
}

#[test]
fn a_crashing_batch_reports_an_error_for_each_of_its_jobs() {
    let (tx, rx) = channel();
    let check = each_hunk(|hunk| {
        assert_ne!(hunk, "hunk 0", "simulated crash");
        Ok(0.5)
    });
    let jobs = (0..3).map(|index| job(1, index)).collect();
    CheckWorkers::new(&Arc::new(AtomicU64::new(1)), &slots(), &tx).spawn(&check, jobs, 2);
    drop(tx);
    let results: Vec<_> = checked(&rx).into_iter().map(|(_, result)| result).collect();
    let crashed = Err(TASK_CRASHED.to_string());
    assert_eq!(results, [crashed.clone(), crashed, Ok(0.5)]);
}
