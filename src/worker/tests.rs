use super::*;
use std::sync::mpsc::{Receiver, channel};
use std::time::Duration;

const CLEF_WORKERS: usize = 4;

fn slots() -> Arc<CheckSlots> {
    Arc::new(CheckSlots::new(CLEF_WORKERS))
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
    let check: CheckFn = Arc::new(|_, hunk| {
        if hunk == "hunk 1" {
            Err("failed".to_string())
        } else {
            Ok(0.5)
        }
    });
    let jobs: Vec<HunkJob> = (0..10).map(|index| job(1, index)).collect();
    spawn_clef_checks(
        &check,
        jobs.clone(),
        &Arc::new(AtomicU64::new(1)),
        &slots(),
        &tx,
    );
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
    let jobs = (0..CLEF_WORKERS * 2).map(|index| job(1, index)).collect();
    spawn_clef_checks(&check, jobs, &Arc::new(AtomicU64::new(1)), &slots(), &tx);
    drop(tx);
    for worker in 0..CLEF_WORKERS {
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
    assert_eq!(checked(&rx).len(), CLEF_WORKERS * 2);
}

#[test]
fn no_jobs_spawn_no_workers() {
    let (tx, rx) = channel();
    let check: CheckFn = Arc::new(|_, _| Ok(0.0));
    spawn_clef_checks(
        &check,
        Vec::new(),
        &Arc::new(AtomicU64::new(1)),
        &slots(),
        &tx,
    );
    drop(tx);
    assert_eq!(checked(&rx), Vec::new());
}

#[test]
fn jobs_of_an_old_generation_are_skipped() {
    let (tx, rx) = channel();
    let check: CheckFn = Arc::new(|_, _| Ok(0.0));
    spawn_clef_checks(
        &check,
        vec![job(1, 0)],
        &Arc::new(AtomicU64::new(2)),
        &slots(),
        &tx,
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
    let check: CheckFn = Arc::new(move |_, _| {
        counter.fetch_add(1, Ordering::SeqCst);
        Ok(0.0)
    });
    let jobs = (0..20).map(|index| job(1, index)).collect();
    let workers = spawn_clef_checks(&check, jobs, &Arc::new(AtomicU64::new(1)), &slots(), &tx);
    for worker in workers {
        worker.join().unwrap();
    }
    assert_eq!(calls.load(Ordering::SeqCst), CLEF_WORKERS as u64);
}

#[test]
fn a_crashing_check_reports_an_error_instead_of_hanging() {
    let (tx, rx) = channel();
    let check: CheckFn = Arc::new(|_, hunk| {
        assert_ne!(hunk, "hunk 0", "simulated crash");
        Ok(0.5)
    });
    let jobs = (0..2).map(|index| job(1, index)).collect();
    spawn_clef_checks(&check, jobs, &Arc::new(AtomicU64::new(1)), &slots(), &tx);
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
    let check: CheckFn = Arc::new(move |_, _| {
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
    let first = (0..CLEF_WORKERS).map(|index| job(1, index)).collect();
    let second = (10..10 + CLEF_WORKERS).map(|index| job(1, index)).collect();
    spawn_clef_checks(&check, first, &generation, &slots, &tx);
    spawn_clef_checks(&check, second, &generation, &slots, &tx);
    drop(tx);
    for worker in 0..CLEF_WORKERS {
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
    assert_eq!(checked(&rx).len(), 2 * CLEF_WORKERS);
}

#[test]
fn a_job_that_goes_stale_before_its_check_is_dropped() {
    let (tx, rx) = channel();
    let (check, started, release) = blocking_check();
    let generation = Arc::new(AtomicU64::new(1));
    let slots = slots();
    let running = (0..CLEF_WORKERS).map(|index| job(1, index)).collect();
    spawn_clef_checks(&check, running, &generation, &slots, &tx);
    for _ in 0..CLEF_WORKERS {
        assert!(started.recv_timeout(WAIT).is_ok());
    }
    let waiting = spawn_clef_checks(&check, vec![job(1, 99)], &generation, &slots, &tx);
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
        (0..CLEF_WORKERS).collect::<Vec<_>>(),
        "job 99 was not checked"
    );
}

#[test]
fn separate_limits_do_not_wait_on_each_other() {
    let (tx, rx) = channel();
    let (check, started, release) = blocking_check();
    let generation = Arc::new(AtomicU64::new(1));
    let local = (0..CLEF_WORKERS).map(|index| job(1, index)).collect();
    let cloud = (10..10 + CLEF_WORKERS).map(|index| job(1, index)).collect();
    spawn_clef_checks(&check, local, &generation, &slots(), &tx);
    spawn_clef_checks(&check, cloud, &generation, &slots(), &tx);
    drop(tx);
    for worker in 0..2 * CLEF_WORKERS {
        assert!(
            started.recv_timeout(WAIT).is_ok(),
            "worker {worker} never started"
        );
    }
    drop(release);
    assert_eq!(checked(&rx).len(), 2 * CLEF_WORKERS);
}

#[test]
fn slots_with_a_limit_of_one_run_one_check_at_a_time() {
    let (tx, rx) = channel();
    let running = Arc::new(AtomicU64::new(0));
    let most = Arc::new(AtomicU64::new(0));
    let check: CheckFn = {
        let (running, most) = (Arc::clone(&running), Arc::clone(&most));
        Arc::new(move |_, _| {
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
    let workers = spawn_clef_checks(&check, jobs, &generation, &one_slot, &tx);
    assert_eq!(workers.len(), 1);
    drop(tx);
    assert_eq!(checked(&rx).len(), 4);
    assert_eq!(most.load(Ordering::SeqCst), 1);
}
