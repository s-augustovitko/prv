use std::io::IsTerminal;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread;
use std::time::Duration;

use ratatui::crossterm::cursor::{MoveTo, Show};
use ratatui::crossterm::event::{self, DisableMouseCapture, EnableMouseCapture};
use ratatui::crossterm::execute;
use ratatui::crossterm::style::Stylize;
use ratatui::crossterm::terminal::{
    Clear, ClearType, EnterAlternateScreen, LeaveAlternateScreen, disable_raw_mode, enable_raw_mode,
};
use signal_hook::consts::{SIGHUP, SIGINT, SIGTERM};

use crate::runner::SystemRunner;

const TERMINAL_CHECK_INTERVAL: Duration = Duration::from_millis(200);
/// What a shell reports for a program ended by its terminal closing (128 + SIGHUP).
const TERMINAL_CLOSED_EXIT_CODE: i32 = 129;
const TYPED_AHEAD_GRACE: Duration = Duration::from_millis(50);
const WAITING_FOR_GIT: &str = "prv: waiting for git… (Ctrl-C cancels it)";

/// Whether Ctrl-C closes prv. It does not while git has the terminal, so it only stops git.
static CTRL_C_QUITS: AtomicBool = AtomicBool::new(true);

/// Set when the terminal closes or prv is told to stop, so it quits the normal way.
static QUIT_REQUESTED: AtomicBool = AtomicBool::new(false);

/// Makes Ctrl-C (which only reaches prv while git has the terminal) stop git without closing prv.
pub fn stop_ctrl_c_while_git_runs() -> Result<(), String> {
    signal_hook::flag::register_conditional_default(SIGINT, &CTRL_C_QUITS)
        .map(|_| ())
        .map_err(|error| format!("Ctrl-C at a git prompt also closes prv: {error}"))
}

/// Makes SIGHUP (a closed terminal) and SIGTERM ask prv to quit, so it stops the programs it
/// started in their own process group; with git in the foreground, once git returns.
pub fn quit_on_hangup() -> Result<(), String> {
    for signal in [SIGHUP, SIGTERM] {
        signal_hook::flag::register(signal, &QUIT_REQUESTED).map_err(|error| {
            format!("Closing the terminal leaves the programs prv started running: {error}")
        })?;
    }
    Ok(())
}

/// Whether SIGHUP or SIGTERM asked prv to quit.
pub fn quit_requested() -> bool {
    QUIT_REQUESTED.load(Ordering::SeqCst)
}

/// Stops the programs prv started and ends prv once its terminal is gone, like a closed window:
/// the main loop waits for keys forever on a closed terminal.
pub fn quit_when_the_terminal_closes(runner: Arc<SystemRunner>) {
    thread::spawn(move || {
        while std::io::stdout().is_terminal() {
            thread::sleep(TERMINAL_CHECK_INTERVAL);
        }
        runner.stop_all();
        std::process::exit(TERMINAL_CLOSED_EXIT_CODE);
    });
}

/// On a main thread crash, stops the programs prv started, releases the mouse (ratatui does not)
/// and restores the terminal. Background threads report their own crashes as errors.
pub fn restore_terminal_on_main_panic(runner: Arc<SystemRunner>) {
    let restore_terminal = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        if thread::current().name() == Some("main") {
            runner.stop_all();
            let _ = execute!(std::io::stdout(), DisableMouseCapture);
            restore_terminal(info);
        }
    }));
}

/// A startup error to print, with its indented command lines in bold green in a terminal.
pub fn error_message(message: &str, colors: bool) -> String {
    if !colors {
        return message.to_string();
    }
    message
        .split('\n')
        .map(|line| {
            if line.starts_with("    ") {
                line.green().bold().to_string()
            } else {
                line.to_string()
            }
        })
        .collect::<Vec<_>>()
        .join("\n")
}

/// Runs the git `task` with prv's screen put away, so git, ssh and gpg can ask on the terminal.
pub fn with_screen_released(
    terminal: &mut ratatui::DefaultTerminal,
    task: impl FnOnce() -> Result<String, String>,
) -> Result<Result<String, String>, String> {
    hand_over(terminal, task)
        .map_err(|error| format!("cannot hand the terminal to git and back: {error}"))
}

fn hand_over(
    terminal: &mut ratatui::DefaultTerminal,
    task: impl FnOnce() -> Result<String, String>,
) -> std::io::Result<Result<String, String>> {
    let _ = execute!(std::io::stdout(), DisableMouseCapture);
    execute!(std::io::stdout(), LeaveAlternateScreen)?;
    // The next draw hides it again.
    let _ = execute!(std::io::stdout(), Show);
    // Ctrl-C stops only git from before raw mode ends until it is back, so it never closes prv.
    let result = with_ctrl_c_for_git(|| -> std::io::Result<Result<String, String>> {
        disable_raw_mode()?;
        // A clean screen for git's prompts, cleaned again after, so the message, the prompts
        // and keys typed meanwhile do not pile up on the terminal.
        let _ = execute!(std::io::stdout(), Clear(ClearType::All), MoveTo(0, 0));
        eprintln!("{WAITING_FOR_GIT}");
        let result = task();
        let _ = execute!(std::io::stdout(), Clear(ClearType::All), MoveTo(0, 0));
        enable_raw_mode()?;
        Ok(result)
    })?;
    execute!(std::io::stdout(), EnterAlternateScreen)?;
    let _ = execute!(std::io::stdout(), EnableMouseCapture);
    // Keys typed while git ran were for git, not for prv. They reach prv only once it reads
    // the terminal again, so it waits a moment for them.
    while event::poll(TYPED_AHEAD_GRACE)? {
        event::read()?;
    }
    terminal.clear()?;
    Ok(result)
}

/// Runs `task` with Ctrl-C stopping only the programs it starts, not prv.
fn with_ctrl_c_for_git<T>(task: impl FnOnce() -> T) -> T {
    CTRL_C_QUITS.store(false, Ordering::SeqCst);
    let result = task();
    CTRL_C_QUITS.store(true, Ordering::SeqCst);
    result
}

#[cfg(test)]
mod tests;
