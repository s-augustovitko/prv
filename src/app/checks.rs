use std::collections::{HashMap, HashSet};
use std::sync::atomic::Ordering;

use crate::clef::MAX_HUNK_BYTES;
use crate::config::{Config, Provider};
use crate::diff::{FileContent, FileDiff};
use crate::github::source::Source;
use crate::review::ReviewState;
use crate::store::{CachedCheck, ClefCache, cache_key, unix_now};
use crate::verdict::{Verdict, verdict_from_probability};
use crate::worker::HunkJob;

use super::navigation::{keep_selection, selected_row};
use super::screen::{Effect, Screen};
use super::{App, REFRESHING};

const WAIT_FOR_CHECKS: &str = "Wait for the running checks to finish before retrying";

const NOTHING_TO_RETRY: &str = "No unchecked hunks can be checked again";

const EMPTY_API_KEY: &str = "OLLAMA_API_KEY is empty";

const HUNK_TOO_LARGE: &str = "hunk too large to check";

impl App {
    /// Checks the unchecked hunks again, leaving hunks already checked or checking alone.
    pub(super) fn retry_unchecked(&mut self) -> Vec<Effect> {
        let generation = self.generation.load(Ordering::SeqCst);
        let Screen::Review(state) = &mut self.screen else {
            return Vec::new();
        };
        // Retried hunks would only queue behind the running checks, and their answers may still
        // change what is worth retrying.
        let (done, total) = state.checking_progress();
        if done < total {
            self.status = WAIT_FOR_CHECKS.into();
            return Vec::new();
        }
        let files = &state.pr().files;
        let mut classified = classify(
            &self.cache,
            &self.config,
            files,
            generation,
            &HashMap::new(),
        );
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
    /// `source`: a reload keeps them unchecked instead of asking Ollama again.
    pub(super) fn failed_checks(&self, source: &Source) -> HashMap<String, String> {
        let Screen::Review(state) = &self.screen else {
            return HashMap::new();
        };
        if &state.pr().source != source {
            return HashMap::new();
        }
        let host = &self.config.host;
        let mut failed = HashMap::new();
        for (file_index, file) in state.pr().files.iter().enumerate() {
            let FileContent::Hunks(hunks) = &file.content else {
                continue;
            };
            for (hunk_index, hunk) in hunks.iter().enumerate() {
                if let Some(Verdict::Unchecked(error)) = state.verdict(file_index, hunk_index) {
                    let key = cache_key(host, &self.config.model, &file.path, hunk);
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
    /// ask Ollama the same question again later; only a current answer is shown.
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
}

/// Verdicts from the cache, plus jobs for the hunks still to check. A hunk in
/// `failed` (by cache key) stays unchecked with its error.
pub(super) fn classify(
    cache: &ClefCache,
    config: &Config,
    files: &[FileDiff],
    generation: u64,
    failed: &HashMap<String, String>,
) -> Classified {
    let mut jobs = Vec::new();
    let mut cached_keys = HashSet::new();
    let verdicts = files
        .iter()
        .enumerate()
        .map(|(file_index, file)| {
            let FileContent::Hunks(hunks) = &file.content else {
                return Vec::new();
            };
            hunks
                .iter()
                .enumerate()
                .map(|(hunk_index, hunk)| {
                    let key = cache_key(&config.host, &config.model, &file.path, hunk);
                    if let Some(check) = cache.get(&key) {
                        let verdict =
                            verdict_from_probability(check.probability, config.thresholds);
                        cached_keys.insert(key);
                        return verdict;
                    }
                    if let Some(error) = failed.get(&key) {
                        return Verdict::Unchecked(error.clone());
                    }
                    if api_key_missing(config) {
                        return Verdict::Unchecked(EMPTY_API_KEY.into());
                    }
                    let hunk_text = hunk.text();
                    if hunk_text.len() > MAX_HUNK_BYTES {
                        return Verdict::Unchecked(HUNK_TOO_LARGE.into());
                    }
                    jobs.push(HunkJob {
                        generation,
                        file_index,
                        hunk_index,
                        path: file.path.clone(),
                        hunk_text,
                        cache_key: key,
                    });
                    Verdict::Checking
                })
                .collect()
        })
        .collect();
    Classified {
        verdicts,
        jobs,
        cached_keys,
    }
}

/// Records that cached answers were used, so pruning keeps them.
pub(super) fn note_cache_use(cache: &mut ClefCache, keys: &HashSet<String>) {
    let now = unix_now();
    for (key, check) in cache {
        if keys.contains(key) {
            check.last_used = now;
        }
    }
}

fn api_key_missing(config: &Config) -> bool {
    config.provider == Provider::Cloud && config.api_key.is_empty()
}

/// Verdicts from the cache, plus jobs for the hunks still to check and the cache keys used.
pub(super) struct Classified {
    pub(super) verdicts: Vec<Vec<Verdict>>,
    pub(super) jobs: Vec<HunkJob>,
    pub(super) cached_keys: HashSet<String>,
}

/// Changes the verdicts but keeps the selected row and the first diff line on screen, so the
/// view does not jump while checks finish.
fn change_verdicts(state: &mut ReviewState, change: impl FnOnce(&mut Vec<Vec<Verdict>>)) {
    let selected = selected_row(state);
    let top = state.diff_layout().get(state.diff_scroll).copied();
    change(&mut state.verdicts);
    keep_selection(state, selected.as_ref());
    if let Some(top) = top
        && let Some(index) = state.diff_layout().iter().position(|&line| line == top)
    {
        state.diff_scroll = index;
    }
}

/// Adds a Clef error to `status` once, keeping what it says, like how a git command went.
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
