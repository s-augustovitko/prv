use std::collections::{HashMap, HashSet};
use std::sync::atomic::Ordering;

use crate::check::{CheckProvider, MAX_HUNK_BYTES, chat_question_hash, decision_question_hash};
use crate::config::{Config, Provider};
use crate::diff::{FileContent, FileDiff};
use crate::github::source::Source;
use crate::review::ReviewState;
use crate::review::diff_layout::{DiffLine, Stage};
use crate::store::{CachedCheck, CheckCache, Checker, cache_key, unix_now};
use crate::verdict::{Verdict, verdict_from_probability};
use crate::worker::HunkJob;

use super::navigation::{keep_selection, selected_row};
use super::screen::{Effect, Screen};
use super::{App, REFRESHING};

const WAIT_FOR_CHECKS: &str = "Wait for the running checks to finish before retrying";

const NOTHING_TO_RETRY: &str = "No unchecked hunks can be checked again";

const EMPTY_API_KEY: &str = "DECISION_API_KEY is empty";

const HUNK_TOO_LARGE: &str = "hunk too large to check";

impl App {
    /// Checks the unchecked hunks again, leaving hunks already checked or checking alone.
    pub(super) fn retry_unchecked(&mut self) -> Vec<Effect> {
        let generation = self.generation.load(Ordering::SeqCst);
        let Screen::Review(state) = &self.screen else {
            return Vec::new();
        };
        // Retried hunks would only queue behind the running checks, and their answers may still
        // change what is worth retrying.
        let (done, total) = state.checking_progress();
        if done < total {
            self.status = WAIT_FOR_CHECKS.into();
            return Vec::new();
        }
        let mut classified = self.classify(&state.pr().files, generation, &HashMap::new());
        let Screen::Review(state) = &mut self.screen else {
            return Vec::new();
        };
        let unchecked = |file: usize, hunk: usize| {
            matches!(state.verdict(file, hunk), Some(Verdict::Unchecked(_)))
        };
        classified
            .jobs
            .retain(|job| unchecked(job.file_index, job.hunk_index));
        // Unchecked hunks take the new verdict: checking, an answer from the cache, or unchecked.
        let mut retried = Vec::new();
        for (file, file_verdicts) in classified.verdicts.into_iter().enumerate() {
            for (hunk, verdict) in file_verdicts.into_iter().enumerate() {
                if unchecked(file, hunk) && state.verdict(file, hunk) != Some(&verdict) {
                    retried.push((file, hunk, verdict));
                }
            }
        }
        note_cache_use(&mut self.cache, &classified.cached_keys);
        if retried.is_empty() {
            self.status = NOTHING_TO_RETRY.into();
            return Vec::new();
        }
        change_verdicts(state, |verdicts| {
            for (file, hunk, verdict) in retried {
                verdicts[file][hunk] = verdict;
            }
        });
        self.check_effects(classified.jobs)
    }

    /// The cache keys of the hunks whose check failed, with their errors, when the review shows
    /// `source`: a reload keeps them unchecked instead of asking again.
    pub(super) fn failed_checks(&self, source: &Source) -> HashMap<String, String> {
        let Screen::Review(state) = &self.screen else {
            return HashMap::new();
        };
        if &state.pr().source != source {
            return HashMap::new();
        }
        let checker = checker(&self.config);
        let mut failed = HashMap::new();
        for (file_index, file) in state.pr().files.iter().enumerate() {
            let FileContent::Hunks(hunks) = &file.content else {
                continue;
            };
            for (hunk_index, hunk) in hunks.iter().enumerate() {
                if let Some(Verdict::Unchecked(error)) = state.verdict(file_index, hunk_index) {
                    let key = cache_key(&checker, &file.path, hunk);
                    failed.insert(key, error.clone());
                }
            }
        }
        failed
    }

    pub(super) fn check_effects(&mut self, jobs: Vec<HunkJob>) -> Vec<Effect> {
        if api_key_missing(&self.config) {
            self.status = EMPTY_API_KEY.into();
        }
        if jobs.is_empty() {
            return Vec::new();
        }
        vec![Effect::CheckHunks { jobs }]
    }

    /// Caches a valid answer even when it is stale, so a refresh while checks run does not
    /// ask the same question again later; only a current answer is shown.
    pub(super) fn apply_check(&mut self, job: &HunkJob, result: Result<f64, String>) {
        if let Ok(p) = result
            && (0.0..=1.0).contains(&p)
        {
            let check = CachedCheck {
                probability: p,
                last_used: unix_now(),
            };
            self.cache.insert(job.cache_key.clone(), check);
        }
        if job.generation != self.generation.load(Ordering::SeqCst) {
            return;
        }
        let Screen::Review(state) = &mut self.screen else {
            return;
        };
        if state.verdict(job.file_index, job.hunk_index).is_none() {
            return;
        }
        let verdict = match result {
            Ok(p) => verdict_from_probability(p, self.config.thresholds),
            Err(e) => Verdict::Unchecked(e),
        };
        if let Verdict::Unchecked(e) = &verdict {
            show_check_error(&mut self.status, e);
        }
        change_verdicts(state, |verdicts| {
            verdicts[job.file_index][job.hunk_index] = verdict;
        });
        let (done, total) = state.checking_progress();
        if done == total {
            self.save_cache();
        }
    }

    /// Verdicts from the cache, plus jobs for the hunks still to check. A hunk in
    /// `failed` (by cache key) stays unchecked with its error.
    pub(super) fn classify(
        &self,
        files: &[FileDiff],
        generation: u64,
        failed: &HashMap<String, String>,
    ) -> Classified {
        let cache = &self.cache;
        let config = &self.config;
        let checker = checker(config);
        let mut jobs = Vec::new();
        let mut cached_keys = HashSet::new();
        let mut verdicts = Vec::new();
        for (file_index, file) in files.iter().enumerate() {
            let mut file_verdicts = Vec::new();
            let hunks = match &file.content {
                FileContent::Hunks(hunks) => hunks.as_slice(),
                _ => &[],
            };
            for (hunk_index, hunk) in hunks.iter().enumerate() {
                let key = cache_key(&checker, &file.path, hunk);
                if let Some(check) = cache.get(&key) {
                    file_verdicts.push(verdict_from_probability(
                        check.probability,
                        config.thresholds,
                    ));
                    cached_keys.insert(key);
                    continue;
                }
                if let Some(error) = failed.get(&key) {
                    file_verdicts.push(Verdict::Unchecked(error.clone()));
                    continue;
                }
                if api_key_missing(config) {
                    file_verdicts.push(Verdict::Unchecked(EMPTY_API_KEY.into()));
                    continue;
                }
                let hunk_text = hunk.text();
                if hunk_text.len() > MAX_HUNK_BYTES {
                    file_verdicts.push(Verdict::Unchecked(HUNK_TOO_LARGE.into()));
                    continue;
                }
                jobs.push(HunkJob {
                    generation,
                    file_index,
                    hunk_index,
                    path: file.path.clone(),
                    hunk_text,
                    cache_key: key,
                });
                file_verdicts.push(Verdict::Checking);
            }
            verdicts.push(file_verdicts);
        }
        Classified {
            verdicts,
            jobs,
            cached_keys,
        }
    }
}

/// Records that cached answers were used, so pruning keeps them.
pub(super) fn note_cache_use(cache: &mut CheckCache, keys: &HashSet<String>) {
    let now = unix_now();
    for (key, check) in cache {
        if keys.contains(key) {
            check.last_used = now;
        }
    }
}

/// Whether the decision model is on Ollama Cloud without a key, the one provider that needs one.
fn api_key_missing(config: &Config) -> bool {
    config.check == CheckProvider::Decision
        && config.provider == Provider::Cloud
        && config.api_key.is_empty()
}

/// Who answers the checks with `config`, for the cache keys of their answers.
pub(super) fn checker(config: &Config) -> Checker {
    match &config.check {
        CheckProvider::Decision => Checker {
            host: config.host.clone(),
            model: config.model.clone(),
            question_hash: decision_question_hash(),
        },
        CheckProvider::OpenAi(api) => Checker {
            host: api.url.clone(),
            model: api.model.clone(),
            question_hash: chat_question_hash(),
        },
        // The CLI picks its own model, which prv cannot know.
        CheckProvider::Claude { .. } => Checker {
            host: "claude".to_string(),
            model: String::new(),
            question_hash: chat_question_hash(),
        },
    }
}

/// Verdicts from the cache, plus jobs for the hunks still to check and the cache keys used.
pub(super) struct Classified {
    pub(super) verdicts: Vec<Vec<Verdict>>,
    pub(super) jobs: Vec<HunkJob>,
    pub(super) cached_keys: HashSet<String>,
}

/// Changes the verdicts but keeps the selected row and the first line of each diff box, so the
/// view does not jump while checks finish.
fn change_verdicts(state: &mut ReviewState, change: impl FnOnce(&mut Vec<Vec<Verdict>>)) {
    let selected = selected_row(state);
    let top_lines: Vec<(Option<Stage>, DiffLine)> = state
        .diff_panes()
        .iter()
        .filter_map(|pane| {
            let top = pane.lines.get(state.scroll(pane.stage).line)?;
            Some((pane.stage, *top))
        })
        .collect();
    change(&mut state.verdicts);
    keep_selection(state, selected.as_ref());
    let panes = state.diff_panes();
    for (stage, top) in top_lines {
        if let Some(pane) = panes.iter().find(|pane| pane.stage == stage)
            && let Some(index) = pane.lines.iter().position(|&line| line == top)
        {
            state.scroll_mut(stage).line = index;
        }
    }
}

/// Adds a check error to `status` once, keeping what it says, like how a git command went.
/// "Refreshing…" is replaced, so it still clears when the refresh lands.
fn show_check_error(status: &mut String, error: &str) {
    if status.is_empty() || status == REFRESHING {
        error.clone_into(status);
    } else if !status.contains(error) {
        *status = format!("{status}  {error}");
    }
}

#[cfg(test)]
mod tests;
