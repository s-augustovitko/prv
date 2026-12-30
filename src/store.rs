use std::collections::HashMap;
use std::fs;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};

use crate::diff::Hunk;
use crate::grouping::Group;
use crate::hashing::sha256_hex;
use crate::review::Tab;

#[derive(Serialize, Deserialize, Default, Clone, Debug, PartialEq)]
pub struct FileMarks {
    pub real: Option<String>,
    pub noop: Option<String>,
}

/// Groups as the grouping AI last returned them for a PR.
#[derive(Serialize, Deserialize, Default, Clone, Debug, PartialEq)]
pub struct SavedGroups {
    #[serde(default)]
    pub tabs: HashMap<Tab, Vec<Group>>,
}

pub type Marks = HashMap<String, FileMarks>;
/// A no-op check answer and when it was last used, so unused answers can be pruned.
#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq)]
pub struct CachedCheck {
    pub probability: f64,
    /// Unix seconds.
    pub last_used: u64,
}

pub type CheckCache = HashMap<String, CachedCheck>;

/// Cached answers, marks and groups not used for this long are deleted at startup.
const MAX_AGE: Duration = Duration::from_secs(30 * 24 * 60 * 60);
/// Characters of a key's hash added to its file name when the name alone could be shared.
const KEY_HASH_LENGTH: usize = 8;

/// Seconds since the Unix epoch; 0 if the clock is before it.
pub fn unix_now() -> u64 {
    seconds_since_epoch(SystemTime::now())
}

fn seconds_since_epoch(time: SystemTime) -> u64 {
    time.duration_since(UNIX_EPOCH)
        .map_or(0, |since| since.as_secs())
}

pub fn data_dir(get: impl Fn(&str) -> Option<String>) -> Option<PathBuf> {
    if let Some(xdg) = get("XDG_DATA_HOME").filter(|v| !v.is_empty()) {
        return Some(PathBuf::from(xdg).join("prv"));
    }
    get("HOME")
        .filter(|v| !v.is_empty())
        .map(|home| PathBuf::from(home).join(".local/share/prv"))
}

/// Who answers the no-op checks and what they are asked: each gets its own cached answers.
#[derive(Clone, Debug, PartialEq)]
pub struct Checker {
    pub host: String,
    pub model: String,
    pub question_hash: String,
}

pub fn cache_key(checker: &Checker, path: &str, hunk: &Hunk) -> String {
    sha256_hex(&[
        &checker.host,
        &checker.model,
        &checker.question_hash,
        path,
        &hunk.content_without_line_numbers(),
    ])
}

pub struct Store {
    dir: PathBuf,
}

impl Store {
    pub fn new(dir: PathBuf) -> Store {
        Store { dir }
    }

    /// The marks saved for a PR, none when there are none yet, or why they cannot be read.
    pub fn load_marks(&self, pr_key: &str) -> Result<Marks, String> {
        read_json(&self.pr_path("marks", pr_key))
    }

    /// Writes `changes` over the marks on disk, so marks another prv window saved for other
    /// files of the same PR are kept. Marks that cannot be read are never overwritten.
    pub fn save_marks(&self, pr_key: &str, changes: &Marks) -> Result<(), String> {
        let mut marks = self.load_marks(pr_key)?;
        marks.extend(changes.clone());
        save_json(&self.pr_path("marks", pr_key), &marks)
    }

    pub fn load_groups(&self, pr_key: &str) -> SavedGroups {
        load_json(&self.pr_path("groups", pr_key))
    }

    /// Replaces the groups saved for `tab`; the other tabs keep theirs. Groups that cannot be
    /// read are never overwritten.
    pub fn save_groups(&self, pr_key: &str, tab: Tab, groups: &[Group]) -> Result<(), String> {
        let path = self.pr_path("groups", pr_key);
        let mut saved: SavedGroups = read_json(&path)?;
        saved.tabs.insert(tab, groups.to_vec());
        save_json(&path, &saved)
    }

    pub fn load_cache(&self) -> CheckCache {
        load_json(&self.cache_path())
    }

    /// Writes `cache` over the answers on disk, so answers another prv window saved are kept.
    pub fn save_cache(&self, cache: &CheckCache) -> Result<(), String> {
        let mut merged = self.load_cache();
        merged.extend(cache.iter().map(|(key, check)| (key.clone(), *check)));
        save_json(&self.cache_path(), &merged)
    }

    /// Records that a PR was opened, so pruning keeps its marks and groups.
    pub fn touch_pr(&self, pr_key: &str) {
        for kind in ["marks", "groups"] {
            if let Ok(file) = fs::File::options()
                .write(true)
                .open(self.pr_path(kind, pr_key))
            {
                let _ = file.set_modified(SystemTime::now());
            }
        }
    }

    /// Deletes cached answers not used for `MAX_AGE` before `now`, and marks and groups files of
    /// PRs not opened for that long. Errors are ignored: pruning is only housekeeping.
    pub fn prune(&self, now: u64) {
        let max_age = MAX_AGE.as_secs();
        let mut cache = self.load_cache();
        let before = cache.len();
        cache.retain(|_, check| now.saturating_sub(check.last_used) < max_age);
        if cache.len() != before {
            let _ = save_json(&self.cache_path(), &cache);
        }
        for kind in ["marks", "groups"] {
            let Ok(entries) = fs::read_dir(self.dir.join(kind)) else {
                continue;
            };
            for entry in entries.flatten() {
                let written = entry.metadata().and_then(|meta| meta.modified());
                let old = written
                    .is_ok_and(|time| now.saturating_sub(seconds_since_epoch(time)) >= max_age);
                if old {
                    let _ = fs::remove_file(entry.path());
                }
            }
        }
    }

    /// `<dir>/<kind>/<pr_key>.json`, with the key made safe for a file name.
    fn pr_path(&self, kind: &str, pr_key: &str) -> PathBuf {
        let safe = |c: char| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-');
        let mut name: String = pr_key
            .chars()
            .map(|c| if safe(c) { c } else { '_' })
            .collect();
        // A PR key only loses its `/` and `#`, which cannot make two keys meet; any other
        // replaced character (in a local path, say) adds a short hash of the whole key.
        if pr_key.chars().any(|c| !safe(c) && c != '/' && c != '#') {
            name.push('-');
            name.extend(sha256_hex(&[pr_key]).chars().take(KEY_HASH_LENGTH));
        }
        self.dir.join(kind).join(format!("{name}.json"))
    }

    fn cache_path(&self) -> PathBuf {
        self.dir.join("clef_cache.json")
    }
}

/// Like `read_json`, but a file that cannot be read has nothing saved: only for answers that can
/// be asked again.
fn load_json<T: DeserializeOwned + Default>(path: &Path) -> T {
    read_json(path).unwrap_or_default()
}

/// The value saved at `path`, or the default when there is no file yet.
fn read_json<T: DeserializeOwned + Default>(path: &Path) -> Result<T, String> {
    let cannot_read = |error: &dyn std::fmt::Display| {
        format!("cannot read {} (fix or delete it): {error}", path.display())
    };
    match fs::read_to_string(path) {
        Ok(text) => serde_json::from_str(&text).map_err(|error| cannot_read(&error)),
        Err(error) if error.kind() == ErrorKind::NotFound => Ok(T::default()),
        Err(error) => Err(cannot_read(&error)),
    }
}

fn save_json<T: Serialize>(path: &Path, value: &T) -> Result<(), String> {
    let write = || -> std::io::Result<()> {
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)?;
        }
        let json = serde_json::to_string_pretty(value).map_err(std::io::Error::other)?;
        // One temp file per process, so two prv windows never write the same one.
        let mut tmp = path.as_os_str().to_owned();
        tmp.push(format!(".{}.tmp", std::process::id()));
        let tmp = PathBuf::from(tmp);
        fs::write(&tmp, json)?;
        fs::rename(&tmp, path)
    };
    write().map_err(|e| format!("cannot write {}: {e}", path.display()))
}

#[cfg(test)]
mod tests;
