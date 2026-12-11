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

#[test]
fn error_commands_are_green_and_bold_in_a_terminal() {
    let message = "file is open to others.\nMake it private with:\n\n    chmod 600 'a b'";
    assert_eq!(
        error_message(message, true),
        format!(
            "file is open to others.\nMake it private with:\n\n{}",
            "    chmod 600 'a b'".green().bold()
        )
    );
}

#[test]
fn errors_stay_plain_outside_a_terminal_or_without_commands() {
    let message = "file is open to others.\n\n    chmod 600 x";
    assert_eq!(error_message(message, false), message);
    assert_eq!(error_message("usage: prv", true), "usage: prv");
    assert_eq!(error_message("", true), "");
}
