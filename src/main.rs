mod app;
mod category;
mod clef;
mod config;
mod diff;
mod effects;
mod github;
mod grouping;
mod hashing;
mod layout;
mod local;
mod review;
mod runner;
mod store;
mod terminal;
mod ui;
mod verdict;
mod worker;

#[cfg(test)]
mod test_support;

use std::io::IsTerminal;
use std::process::ExitCode;
use std::sync::Arc;
use std::sync::mpsc::{self, Sender};
use std::time::{Duration, Instant};

use crate::app::{App, Effect};
use crate::config::{Config, user_config_dir};
use crate::effects::execute;
use crate::github::actions::gh_installed;
use crate::github::parse_pr_arg;
use crate::github::source::PrArg;
use crate::local::actions::{GitAction, run_git_action};
use crate::runner::{COMMAND_TIMEOUT, CommandRunner, SystemRunner};
use crate::store::{Store, data_dir, unix_now};
use crate::terminal::{
    error_message, quit_on_hangup, quit_requested, quit_when_the_terminal_closes,
    restore_terminal_on_main_panic, stop_ctrl_c_while_git_runs, with_screen_released,
};
use crate::worker::WorkerMessage;
use ratatui::crossterm::event::{
    self, DisableMouseCapture, EnableMouseCapture, Event, KeyEventKind, MouseButton, MouseEventKind,
};
use ratatui::crossterm::execute;

const USAGE: &str = "usage: prv [<pr-url> | <pr-number> | .]";
const POLL_INTERVAL: Duration = Duration::from_millis(16);

fn parse_args(args: &[String]) -> Result<Option<PrArg>, String> {
    match args {
        [] => Ok(None),
        [arg] => parse_pr_arg(arg).map(Some),
        _ => Err(USAGE.to_string()),
    }
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let pr_arg = match parse_args(&args) {
        Ok(arg) => arg,
        Err(message) => return fail(&message),
    };
    let env = |k: &str| std::env::var(k).ok();
    let user_dir = user_config_dir(env);
    let config = match Config::load(env, user_dir.as_deref()) {
        Ok(config) => config,
        Err(message) => return fail(&message),
    };
    let Some(dir) = data_dir(env) else {
        return fail("HOME is not set");
    };

    let store = Store::new(dir);
    store.prune(unix_now());
    let system_runner = Arc::new(
        SystemRunner::new(COMMAND_TIMEOUT).with_program_timeout("claude", config.grouping_timeout),
    );
    let runner: Arc<dyn CommandRunner> = Arc::<SystemRunner>::clone(&system_runner);
    let mut app = App::new(config.clone(), store, gh_installed(runner.as_ref()));
    if let Err(error) = stop_ctrl_c_while_git_runs() {
        app.status = error;
    }
    if let Err(error) = quit_on_hangup() {
        app.status = error;
    }
    let (tx, rx) = mpsc::channel();
    let mut terminal = ratatui::init();
    // Without mouse capture the app still works with keys only.
    let _ = execute!(std::io::stdout(), EnableMouseCapture);
    restore_terminal_on_main_panic(Arc::clone(&system_runner));
    quit_when_the_terminal_closes(Arc::clone(&system_runner));
    let result = run(&mut terminal, &mut app, &config, &runner, pr_arg, &tx, &rx);
    system_runner.stop_all();
    app.shutdown();
    let _ = execute!(std::io::stdout(), DisableMouseCapture);
    ratatui::restore();
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => fail(&error.to_string()),
    }
}

fn fail(message: &str) -> ExitCode {
    let colors = std::io::stderr().is_terminal();
    eprintln!("{}", error_message(message, colors));
    ExitCode::from(2)
}

fn run(
    terminal: &mut ratatui::DefaultTerminal,
    app: &mut App,
    config: &Config,
    runner: &Arc<dyn CommandRunner>,
    pr_arg: Option<PrArg>,
    tx: &Sender<WorkerMessage>,
    rx: &mpsc::Receiver<WorkerMessage>,
) -> std::io::Result<()> {
    let mut effects = app.start(pr_arg);
    let mut dirty = true;
    loop {
        if quit_requested() {
            return Ok(());
        }
        for effect in effects {
            if let Some((root, action)) = git_for_the_terminal(&effect) {
                run_git_on_the_terminal(terminal, root, action, tx)?;
            } else if !execute(effect, app, config, runner, tx) {
                return Ok(());
            }
        }
        if dirty {
            // The app needs the size the frame is drawn at, to keep the selection on screen.
            let size = terminal.size()?;
            app.resize(size.width, size.height);
            terminal.draw(|frame| ui::draw(frame, app))?;
            dirty = false;
        }
        effects = Vec::new();
        if event::poll(POLL_INTERVAL)? {
            match event::read()? {
                Event::Key(key) if key.kind == KeyEventKind::Press => {
                    effects.extend(app.handle_key(key));
                    dirty = true;
                }
                Event::Mouse(mouse) if mouse.kind == MouseEventKind::Down(MouseButton::Left) => {
                    effects.extend(app.handle_click(mouse.column, mouse.row, Instant::now()));
                    dirty = true;
                }
                Event::Mouse(mouse) if mouse.kind == MouseEventKind::ScrollDown => {
                    app.handle_wheel(mouse.column, mouse.row, 1);
                    dirty = true;
                }
                Event::Mouse(mouse) if mouse.kind == MouseEventKind::ScrollUp => {
                    app.handle_wheel(mouse.column, mouse.row, -1);
                    dirty = true;
                }
                Event::Resize(..) => dirty = true,
                _ => {}
            }
        }
        while let Ok(message) = rx.try_recv() {
            effects.extend(app.handle_message(message));
            dirty = true;
        }
    }
}

/// The git command of `effect` when it may ask on the terminal, so it runs in the foreground.
fn git_for_the_terminal(effect: &Effect) -> Option<(&str, &GitAction)> {
    match effect {
        Effect::Git { root, action } if action.may_prompt() => Some((root, action)),
        _ => None,
    }
}

/// Runs git in the foreground, so it can ask on the terminal, and reports how it went.
fn run_git_on_the_terminal(
    terminal: &mut ratatui::DefaultTerminal,
    root: &str,
    action: &GitAction,
    tx: &Sender<WorkerMessage>,
) -> std::io::Result<()> {
    // The user may take any time to answer, so git has no timeout here.
    let result = with_screen_released(terminal, || {
        run_git_action(&SystemRunner::on_the_terminal(), root, action)
    })
    .map_err(std::io::Error::other)?;
    let _ = tx.send(WorkerMessage::ActionDone(result));
    Ok(())
}

#[cfg(test)]
mod tests;
