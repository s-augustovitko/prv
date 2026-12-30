use std::sync::Arc;
use std::sync::mpsc::Sender;

use crate::app::App;
use crate::app::screen::Effect;
use crate::check::{CheckProvider, noop_probabilities_from_api, noop_probabilities_from_claude};
use crate::config::Config;
use crate::decision::DecisionClient;
use crate::github::actions::{approve, open_in_browser};
use crate::github::source::PrArg;
use crate::github::{fetch_pull_request, list_my_prs};
use crate::grouping::request_groups;
use crate::local::actions::run_git_action;
use crate::local::fetch_local_changes;
use crate::local::watch::{Change, watch_files};
use crate::runner::CommandRunner;
use crate::worker::{CheckFn, CheckWorkers, HunkJob, TASK_CRASHED, WorkerMessage, spawn_task};

pub struct EffectContext {
    pub config: Config,
    pub runner: Arc<dyn CommandRunner>,
    pub tx: Sender<WorkerMessage>,
}

/// Returns false when the effect asks to quit.
pub fn execute(effect: Effect, app: &App, context: &EffectContext) -> bool {
    let runner = Arc::clone(&context.runner);
    let tx = &context.tx;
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
            let limits = context.config.untracked_limits;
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
        Effect::CheckHunks { jobs } => check_hunks(app, context, jobs),
        Effect::Group {
            request,
            pr_key,
            tab,
            files,
        } => {
            spawn_task(
                tx.clone(),
                {
                    let pr_key = pr_key.clone();
                    let (grouping, limits) = (
                        context.config.grouping.clone(),
                        context.config.prompt_limits,
                    );
                    move || WorkerMessage::Grouped {
                        request,
                        pr_key,
                        tab,
                        result: request_groups(&grouping, runner.as_ref(), &files, limits),
                    }
                },
                WorkerMessage::Grouped {
                    request,
                    pr_key,
                    tab,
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

fn check_hunks(app: &App, context: &EffectContext, jobs: Vec<HunkJob>) {
    let check = check_fn(context);
    let slots = app.check_slots();
    let batch_size = context
        .config
        .check
        .batch_size(context.config.check_batch_size);
    CheckWorkers::new(&app.generation, slots, &context.tx).spawn(&check, jobs, batch_size);
}

/// Asks the configured check provider how likely each hunk of a batch is a no-op.
fn check_fn(context: &EffectContext) -> CheckFn {
    let config = &context.config;
    match &config.check {
        CheckProvider::Decision => {
            let client = DecisionClient::new(
                &config.host,
                &config.api_key,
                &config.model,
                config.check_timeout,
            );
            Arc::new(move |jobs| {
                jobs.iter()
                    .map(|job| client.noop_probability(&job.path, &job.hunk_text))
                    .collect()
            })
        }
        CheckProvider::OpenAi(api) => {
            let api = api.clone();
            Arc::new(move |jobs| noop_probabilities_from_api(&api, jobs))
        }
        CheckProvider::Claude { timeout } => {
            let (runner, timeout) = (Arc::clone(&context.runner), *timeout);
            Arc::new(move |jobs| noop_probabilities_from_claude(runner.as_ref(), jobs, timeout))
        }
    }
}

#[cfg(test)]
mod tests;
