use std::sync::Arc;
use std::sync::mpsc::Sender;

use crate::app::{App, Effect};
use crate::clef::ClefClient;
use crate::config::Config;
use crate::github::actions::{approve, open_in_browser};
use crate::github::source::PrArg;
use crate::github::{fetch_pull_request, list_my_prs};
use crate::grouping::request_groups;
use crate::local::actions::run_git_action;
use crate::local::fetch_local_changes;
use crate::local::watch::{Change, watch_files};
use crate::runner::CommandRunner;
use crate::worker::{CheckFn, TASK_CRASHED, WorkerMessage, spawn_clef_checks, spawn_task};

/// Returns false when the effect asks to quit.
pub fn execute(
    effect: Effect,
    app: &App,
    config: &Config,
    runner: &Arc<dyn CommandRunner>,
    tx: &Sender<WorkerMessage>,
) -> bool {
    let runner = Arc::clone(runner);
    match effect {
        Effect::Quit => return false,
        Effect::ListPrs => {
            spawn_task(
                tx.clone(),
                move || WorkerMessage::PrList(list_my_prs(runner.as_ref())),
                WorkerMessage::PrList(Err(TASK_CRASHED.into())),
            );
        }
        Effect::OpenPr { arg, request } => {
            let limits = config.untracked_limits;
            spawn_task(
                tx.clone(),
                move || WorkerMessage::PrLoaded {
                    request,
                    result: match arg {
                        PrArg::Local => fetch_local_changes(runner.as_ref(), limits),
                        _ => fetch_pull_request(runner.as_ref(), &arg),
                    }
                    .map(Box::new),
                },
                WorkerMessage::PrLoaded {
                    request,
                    result: Err(TASK_CRASHED.into()),
                },
            );
        }
        Effect::CheckHunks { jobs } => {
            let client = ClefClient::new(
                &config.host,
                &config.api_key,
                &config.model,
                config.clef_timeout,
            );
            let check: CheckFn = Arc::new(move |path, hunk| client.noop_probability(path, hunk));
            let slots = app.check_slots();
            spawn_clef_checks(&check, jobs, &app.generation, slots, tx);
        }
        Effect::Group {
            request,
            pr_key,
            files,
        } => {
            spawn_task(
                tx.clone(),
                {
                    let pr_key = pr_key.clone();
                    let (grouping, limits) = (config.grouping.clone(), config.prompt_limits);
                    move || WorkerMessage::Grouped {
                        request,
                        pr_key,
                        result: request_groups(&grouping, runner.as_ref(), &files, limits),
                    }
                },
                WorkerMessage::Grouped {
                    request,
                    pr_key,
                    result: Err(TASK_CRASHED.into()),
                },
            );
        }
        Effect::OpenInBrowser(pr) => {
            spawn_task(
                tx.clone(),
                move || WorkerMessage::BrowserOpened(open_in_browser(runner.as_ref(), &pr)),
                WorkerMessage::BrowserOpened(Err(TASK_CRASHED.into())),
            );
        }
        Effect::Git { root, action } => {
            spawn_task(
                tx.clone(),
                move || WorkerMessage::ActionDone(run_git_action(runner.as_ref(), &root, &action)),
                WorkerMessage::ActionDone(Err(TASK_CRASHED.into())),
            );
        }
        Effect::WatchFiles { root } => {
            let changes_tx = tx.clone();
            spawn_task(
                tx.clone(),
                move || {
                    WorkerMessage::FilesChanged(
                        watch_files(&root, runner.as_ref(), &changes_tx).map(|()| Change::Files),
                    )
                },
                WorkerMessage::FilesChanged(Err(TASK_CRASHED.into())),
            );
        }
        Effect::Approve(pr) => {
            spawn_task(
                tx.clone(),
                move || WorkerMessage::ActionDone(approve(runner.as_ref(), &pr)),
                WorkerMessage::ActionDone(Err(TASK_CRASHED.into())),
            );
        }
    }
    true
}

#[cfg(test)]
mod tests;
