use super::*;

fn runner() -> SystemRunner {
    SystemRunner::new(Duration::from_secs(10))
}

#[test]
fn on_the_terminal_a_program_runs_until_it_ends() {
    let patient = SystemRunner::on_the_terminal();
    assert_eq!(
        patient.run("sh", &["-c", "sleep 0.2; echo done"], None),
        Ok("done\n".to_string())
    );
}

#[test]
fn a_program_stopped_by_ctrl_c_was_cancelled() {
    let error = runner().run("sh", &["-c", "echo oops >&2; kill -INT $$"], None);
    assert_eq!(error, Err("`sh` was cancelled".to_string()));
}

#[test]
fn a_background_program_has_its_own_process_group() {
    // `ps -o pgid= -p $$` prints the shell's group; `$$` is its own id when it leads one.
    let output = runner()
        .run("sh", &["-c", "echo $$; ps -o pgid= -p $$"], None)
        .unwrap();
    let ids: Vec<&str> = output.split_whitespace().collect();
    assert_eq!(ids[0], ids[1]);
}

#[test]
fn a_program_on_the_terminal_shares_prvs_process_group() {
    let output = SystemRunner::on_the_terminal()
        .run("sh", &["-c", "echo $$; ps -o pgid= -p $$"], None)
        .unwrap();
    let ids: Vec<&str> = output.split_whitespace().collect();
    assert_ne!(ids[0], ids[1]);
}

#[test]
fn a_program_running_too_long_is_killed() {
    let quick = SystemRunner::new(Duration::from_millis(100));
    let start = Instant::now();
    let error = quick.run("sleep", &["5"], None).unwrap_err();
    assert_eq!(error, "`sleep` did not finish within 100ms");
    assert!(
        start.elapsed() < Duration::from_secs(4),
        "{:?}",
        start.elapsed()
    );
}

#[test]
fn a_run_with_its_own_timeout_uses_it_instead_of_the_runners() {
    let runner = SystemRunner::new(Duration::from_secs(10));
    let short = Duration::from_millis(100);
    let error = runner
        .run_with_timeout("sleep", &["5"], None, short)
        .unwrap_err();
    assert_eq!(error, "`sleep` did not finish within 100ms");
    assert_eq!(
        runner.run_with_timeout("cat", &[], Some("in"), Duration::from_secs(5)),
        Ok("in".to_string()),
        "stdin is passed on"
    );
    assert_eq!(
        runner.run("sh", &["-c", "sleep 0.2; echo done"], None),
        Ok("done\n".to_string()),
        "other runs keep the runner's timeout"
    );
}

#[test]
fn large_output_does_not_block() {
    let output = runner()
        .run("sh", &["-c", "head -c 300000 /dev/zero | tr '\\0' x"], None)
        .unwrap();
    assert_eq!(output.len(), 300_000);
}

#[test]
fn success_returns_stdout() {
    let output = runner().run("printf", &["hello"], None).unwrap();
    assert_eq!(output, "hello");
}

#[test]
fn stdin_is_passed_to_the_program() {
    let output = runner().run("cat", &[], Some("from stdin")).unwrap();
    assert_eq!(output, "from stdin");
}

#[test]
fn no_stdin_means_empty_stdin() {
    let output = runner().run("cat", &[], None).unwrap();
    assert_eq!(output, "");
}

#[test]
fn program_that_ignores_stdin_still_succeeds() {
    let big = "x".repeat(1024 * 1024);
    let output = runner().run("true", &[], Some(&big)).unwrap();
    assert_eq!(output, "");
}

#[test]
fn failure_returns_trimmed_stderr_first() {
    let error = runner()
        .run("sh", &["-c", "echo out; echo ' err ' >&2; exit 1"], None)
        .unwrap_err();
    assert_eq!(error, "err");
}

#[test]
fn failure_without_stderr_returns_stdout() {
    let error = runner()
        .run("sh", &["-c", "echo out; exit 1"], None)
        .unwrap_err();
    assert_eq!(error, "out");
}

#[test]
fn silent_failure_reports_the_exit_status() {
    let error = runner().run("false", &[], None).unwrap_err();
    assert!(error.starts_with("`false` exited with"), "{error}");
}

#[test]
fn missing_program_is_not_runnable() {
    let error = runner().run("prv-no-such-program", &[], None).unwrap_err();
    assert!(
        error.starts_with("`prv-no-such-program` not found or not runnable"),
        "{error}"
    );
}

#[test]
fn output_held_open_by_a_leftover_child_is_not_waited_for() {
    let start = Instant::now();
    let output = runner()
        .run("sh", &["-c", "sleep 5 & echo hi"], None)
        .unwrap();
    assert_eq!(output, "hi\n");
    assert!(
        start.elapsed() < Duration::from_secs(3),
        "{:?}",
        start.elapsed()
    );
}

#[test]
fn stop_all_kills_running_programs() {
    let runner = Arc::new(runner());
    let running = Arc::clone(&runner);
    let start = Instant::now();
    let call = thread::spawn(move || running.run("sleep", &["5"], None));
    while runner.running.lock().unwrap().is_empty() {
        thread::sleep(POLL_INTERVAL);
    }
    runner.stop_all();
    let error = call.join().unwrap().unwrap_err();
    assert!(error.starts_with("`sleep` exited with"), "{error}");
    assert!(
        start.elapsed() < Duration::from_secs(3),
        "{:?}",
        start.elapsed()
    );
    assert!(
        runner.running.lock().unwrap().is_empty(),
        "finished programs are forgotten"
    );
}

#[test]
fn nothing_starts_after_stop_all() {
    let runner = runner();
    runner.stop_all();
    let error = runner.run("true", &[], None).unwrap_err();
    assert_eq!(error, "`true` was not started: prv is quitting");
}

#[test]
fn dropped_output_stops_keeping_what_is_read() {
    let (reader, mut writer) = std::io::pipe().unwrap();
    let output = Output::read(reader);
    writer.write_all(b"before").unwrap();
    while Output::text(Some(&output)).is_empty() {
        thread::sleep(POLL_INTERVAL);
    }
    let bytes = Arc::clone(&output.bytes);
    drop(output);
    writer.write_all(b"after").unwrap();
    drop(writer);
    // The reader thread holds the other reference until it has read everything.
    while Arc::strong_count(&bytes) > 1 {
        thread::sleep(POLL_INTERVAL);
    }
    assert_eq!(*locked(&bytes), None, "\"after\" was read and thrown away");
}
