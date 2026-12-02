use super::*;

#[test]
fn ctrl_c_stops_only_git_while_git_runs_and_prv_again_after() {
    let inside = with_ctrl_c_for_git(|| CTRL_C_QUITS.load(Ordering::SeqCst));
    assert!(!inside);
    assert!(CTRL_C_QUITS.load(Ordering::SeqCst));
}

#[test]
fn the_task_result_is_passed_back() {
    assert_eq!(with_ctrl_c_for_git(|| 7), 7);
}

#[test]
fn a_hangup_or_sigterm_asks_prv_to_quit() {
    quit_on_hangup().unwrap();
    assert!(!quit_requested());
    for signal in [SIGHUP, SIGTERM] {
        signal_hook::low_level::raise(signal).unwrap();
        assert!(quit_requested(), "{signal}");
        QUIT_REQUESTED.store(false, Ordering::SeqCst);
    }
}
