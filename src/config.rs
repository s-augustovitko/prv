use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::time::Duration;

use crate::api_client::api_key_state;
use crate::category::TestFolders;
use crate::check::CheckProvider;
use crate::grouping::{GroupingProvider, PromptLimits};
use crate::local::UntrackedLimits;
use crate::verdict::Thresholds;
use file::{read_config_file, setting_name};
use limits::{count, prompt_limits, timeout, untracked_limits};
use parse::{as_percent, name_list, percentage};
use providers::{check_provider, grouping_provider};

mod file;
mod limits;
mod parse;
mod providers;

const DEFAULT_LOCAL_HOST: &str = "http://localhost:11434";
const DEFAULT_CLOUD_HOST: &str = "https://ollama.com";
const DEFAULT_MODEL: &str = "clef";
const DEFAULT_CHECK_WORKERS: usize = 4;
const DEFAULT_CHECK_BATCH_SIZE: usize = 10;

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum Provider {
    Local,
    Cloud,
}

impl Provider {
    pub fn label(self) -> &'static str {
        match self {
            Provider::Local => "local",
            Provider::Cloud => "cloud",
        }
    }
}

#[derive(Clone)]
pub struct Config {
    /// Which Ollama the decision model runs on: `DECISION_DEFAULT`.
    pub provider: Provider,
    /// The host of that Ollama.
    pub host: String,
    /// The API key sent to Ollama: only the cloud gets one.
    pub api_key: String,
    pub model: String,
    pub thresholds: Thresholds,
    pub check: CheckProvider,
    pub grouping: GroupingProvider,
    pub untracked_limits: UntrackedLimits,
    pub prompt_limits: PromptLimits,
    pub test_folders: TestFolders,
    /// How many hunks are checked at once.
    pub check_workers: usize,
    /// How many hunks a chat model is asked about in one request.
    pub check_batch_size: usize,
    /// How long one check request may take.
    pub check_timeout: Duration,
}

impl Config {
    pub fn from_vars(get: impl Fn(&str) -> Option<String>) -> Result<Config, String> {
        let value = |key: &str| {
            get(key)
                .map(|v| v.trim().to_string())
                .filter(|v| !v.is_empty())
        };
        let decision = decision_server(&value)?;
        let thresholds = thresholds(&value)?;
        let check_timeout = timeout(&value, "CHECK_TIMEOUT_SECONDS")?;
        let grouping_timeout = timeout(&value, "GROUPING_TIMEOUT_SECONDS")?;
        Ok(Config {
            provider: decision.provider,
            host: decision.host,
            api_key: decision.api_key,
            model: value("DECISION_MODEL").unwrap_or_else(|| DEFAULT_MODEL.to_string()),
            thresholds,
            check: check_provider(&value, check_timeout)?,
            grouping: grouping_provider(&value, grouping_timeout)?,
            untracked_limits: untracked_limits(&value)?,
            prompt_limits: prompt_limits(&value)?,
            test_folders: test_folders(&value)?,
            check_workers: count(&value, "CHECK_WORKERS", DEFAULT_CHECK_WORKERS)?,
            check_batch_size: count(&value, "CHECK_BATCH_SIZE", DEFAULT_CHECK_BATCH_SIZE)?,
            check_timeout,
        })
    }

    /// Builds the config from the environment, then `config.yaml` in `user_dir`; never from the
    /// current directory, so a repo cannot send the API key or diffs to its own host.
    pub fn load(
        env: impl Fn(&str) -> Option<String>,
        user_dir: Option<&Path>,
    ) -> Result<Config, String> {
        if let Some(error) = renamed_variable_error(&env) {
            return Err(error);
        }
        let user_vars = match user_dir {
            Some(dir) => read_user_dir(dir)?,
            None => HashMap::new(),
        };
        // A blank variable counts as unset, so `export DECISION_API_KEY=` does not hide the file.
        Config::from_vars(|key| {
            env(key)
                .filter(|value| !value.trim().is_empty())
                .or_else(|| user_vars.get(key).cloned())
        })
    }
}

/// The Ollama the decision model runs on.
struct DecisionServer {
    provider: Provider,
    host: String,
    api_key: String,
}

/// The Ollama `DECISION_DEFAULT` picks, the local one by default.
fn decision_server(value: &dyn Fn(&str) -> Option<String>) -> Result<DecisionServer, String> {
    let host = |key: &str, default: &str| {
        let host = value(key).unwrap_or_else(|| default.to_string());
        host.trim_end_matches('/').to_string()
    };
    match value("DECISION_DEFAULT")
        .map(|v| v.to_lowercase())
        .as_deref()
    {
        None | Some("local") => Ok(DecisionServer {
            provider: Provider::Local,
            host: host("DECISION_LOCAL_HOST", DEFAULT_LOCAL_HOST),
            api_key: String::new(),
        }),
        Some("cloud") => Ok(DecisionServer {
            provider: Provider::Cloud,
            host: host("DECISION_CLOUD_HOST", DEFAULT_CLOUD_HOST),
            api_key: value("DECISION_API_KEY").unwrap_or_default(),
        }),
        Some(other) => Err(format!(
            "{} must be local or cloud, got {other:?}",
            setting_name("DECISION_DEFAULT")
        )),
    }
}

/// The no-op and warning thresholds, with their defaults.
fn thresholds(value: &dyn Fn(&str) -> Option<String>) -> Result<Thresholds, String> {
    let defaults = Thresholds::default();
    let noop = match value("NOOP_THRESHOLD") {
        Some(v) => percentage(&setting_name("NOOP_THRESHOLD"), &v)?,
        None => defaults.noop,
    };
    // Without its own value, the warning band starts at the no-op threshold if that is lower.
    let warning = match value("WARNING_THRESHOLD") {
        Some(v) => percentage(&setting_name("WARNING_THRESHOLD"), &v)?,
        None => defaults.warning.min(noop),
    };
    if warning > noop {
        return Err(format!(
            "{} at {}% must not be above {} at {}%",
            setting_name("WARNING_THRESHOLD"),
            as_percent(warning),
            setting_name("NOOP_THRESHOLD"),
            as_percent(noop)
        ));
    }
    Ok(Thresholds { noop, warning })
}

/// The default test folders, with the ones the `*_TEST_*` variables list instead.
fn test_folders(value: &dyn Fn(&str) -> Option<String>) -> Result<TestFolders, String> {
    let names = |key: &str| {
        value(key)
            .map(|v| name_list(&setting_name(key), &v))
            .transpose()
    };
    let mut test_folders = TestFolders::default();
    if let Some(functional) = names("FUNCTIONAL_TEST_FOLDERS")? {
        test_folders.functional = functional;
        test_folders.functional_top_level_guess = false;
    }
    if let Some(blackbox) = names("BLACKBOX_TEST_FOLDERS")? {
        test_folders.blackbox = blackbox;
    }
    if let Some(unit) = names("UNIT_TEST_FOLDERS")? {
        test_folders.unit = unit;
    }
    if let Some(unit_suffixes) = names("UNIT_TEST_SUFFIXES")? {
        test_folders.unit_suffixes = unit_suffixes;
    }
    Ok(test_folders)
}

/// Shows whether an API key is set without showing the key.
impl std::fmt::Debug for Config {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Config")
            .field("provider", &self.provider)
            .field("host", &self.host)
            .field("api_key", &api_key_state(&self.api_key))
            .field("model", &self.model)
            .field("thresholds", &self.thresholds)
            .field("check", &self.check)
            .field("grouping", &self.grouping)
            .field("untracked_limits", &self.untracked_limits)
            .field("prompt_limits", &self.prompt_limits)
            .field("test_folders", &self.test_folders)
            .field("check_workers", &self.check_workers)
            .field("check_batch_size", &self.check_batch_size)
            .field("check_timeout", &self.check_timeout)
            .finish()
    }
}

/// `$XDG_CONFIG_HOME/prv`, else `~/.config/prv`, or `None` when HOME is unset too.
pub fn user_config_dir(get: impl Fn(&str) -> Option<String>) -> Option<PathBuf> {
    if let Some(xdg) = get("XDG_CONFIG_HOME").filter(|v| !v.is_empty()) {
        return Some(PathBuf::from(xdg).join("prv"));
    }
    get("HOME")
        .filter(|home| !home.is_empty())
        .map(|home| PathBuf::from(home).join(".config/prv"))
}

/// Old names of renamed environment variables, with their new names: a set one stops the app, so
/// its value is not lost. Not `OLLAMA_API_KEY`, which Ollama's own tools read too.
const RENAMED_VARIABLES: [(&str, &str); 6] = [
    ("OLLAMA_DEFAULT", "DECISION_DEFAULT"),
    ("OLLAMA_LOCAL_HOST", "DECISION_LOCAL_HOST"),
    ("OLLAMA_CLOUD_HOST", "DECISION_CLOUD_HOST"),
    ("OLLAMA_MODEL", "DECISION_MODEL"),
    ("CLEF_WORKERS", "CHECK_WORKERS"),
    ("CLEF_TIMEOUT_SECONDS", "CHECK_TIMEOUT_SECONDS"),
];

fn renamed_variable_error(env: impl Fn(&str) -> Option<String>) -> Option<String> {
    RENAMED_VARIABLES
        .iter()
        .find(|(old_name, _)| env(old_name).is_some_and(|value| !value.trim().is_empty()))
        .map(|(old_name, new_name)| {
            format!("{old_name} is no longer read: rename it to {new_name}")
        })
}

/// The settings of `config.yaml` in the user config folder; an old `.env` there stops the app,
/// so its settings are not silently lost.
fn read_user_dir(dir: &Path) -> Result<HashMap<&'static str, String>, String> {
    let old_file = dir.join(".env");
    let config_file = dir.join("config.yaml");
    if old_file.exists() {
        return Err(format!(
            "{} is no longer read: move its settings to {} (see .example.yaml), then delete it",
            old_file.display(),
            config_file.display()
        ));
    }
    read_config_file(&config_file)
}

#[cfg(test)]
mod tests;
