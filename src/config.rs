use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::time::Duration;

use crate::category::TestFolders;
use crate::grouping::{GroupingProvider, PromptLimits};
use crate::local::UntrackedLimits;
use crate::verdict::Thresholds;
use file::{read_config_file, setting_name};
use parse::{as_percent, name_list, percentage, positive_number, seconds};

mod file;
mod parse;

const DEFAULT_LOCAL_HOST: &str = "http://localhost:11434";
const DEFAULT_CLOUD_HOST: &str = "https://ollama.com";
const DEFAULT_MODEL: &str = "clef";
const DEFAULT_CLEF_WORKERS: usize = 4;
/// Local Clef's first model load is slow, and so is grouping a big PR.
const DEFAULT_TIMEOUT: Duration = Duration::from_secs(180);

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
    /// Which Ollama prv uses: `OLLAMA_DEFAULT`.
    pub provider: Provider,
    /// The host of that Ollama.
    pub host: String,
    /// The API key sent to Ollama: only the cloud gets one.
    pub api_key: String,
    pub model: String,
    pub thresholds: Thresholds,
    pub grouping: GroupingProvider,
    pub untracked_limits: UntrackedLimits,
    pub prompt_limits: PromptLimits,
    pub test_folders: TestFolders,
    /// How many hunks are checked by Ollama at once.
    pub clef_workers: usize,
    /// How long Ollama may take to check one hunk.
    pub clef_timeout: Duration,
    /// How long the grouping AI may take to answer.
    pub grouping_timeout: Duration,
}

impl Config {
    pub fn from_vars(get: impl Fn(&str) -> Option<String>) -> Result<Config, String> {
        let value = |key: &str| {
            get(key)
                .map(|v| v.trim().to_string())
                .filter(|v| !v.is_empty())
        };
        let host = |key: &str, default: &str| {
            value(key)
                .unwrap_or_else(|| default.to_string())
                .trim_end_matches('/')
                .to_string()
        };

        let provider = match value("OLLAMA_DEFAULT").map(|v| v.to_lowercase()) {
            None => Provider::Local,
            Some(v) if v == "local" => Provider::Local,
            Some(v) if v == "cloud" => Provider::Cloud,
            Some(v) => {
                let name = setting_name("OLLAMA_DEFAULT");
                return Err(format!("{name} must be local or cloud, got {v:?}"));
            }
        };
        let (host, api_key) = match provider {
            Provider::Local => (host("OLLAMA_LOCAL_HOST", DEFAULT_LOCAL_HOST), String::new()),
            Provider::Cloud => (
                host("OLLAMA_CLOUD_HOST", DEFAULT_CLOUD_HOST),
                value("OLLAMA_API_KEY").unwrap_or_default(),
            ),
        };
        let thresholds = thresholds(&value)?;
        let limit = |key: &str| {
            value(key)
                .map(|v| positive_number(&setting_name(key), &v))
                .transpose()
        };
        let timeout =
            |key: &str| value(key).map_or(Ok(DEFAULT_TIMEOUT), |v| seconds(&setting_name(key), &v));
        let grouping_timeout = timeout("GROUPING_TIMEOUT_SECONDS")?;
        let required = |key: &str| {
            value(key).ok_or_else(|| {
                format!(
                    "{} is required when {} is openai",
                    setting_name(key),
                    setting_name("GROUPING_PROVIDER")
                )
            })
        };
        let grouping = match value("GROUPING_PROVIDER")
            .map(|v| v.to_lowercase())
            .as_deref()
        {
            None | Some("claude") => GroupingProvider::Claude,
            Some("openai") => GroupingProvider::OpenAi {
                url: required("GROUPING_URL")?.trim_end_matches('/').to_string(),
                api_key: value("GROUPING_API_KEY").unwrap_or_default(),
                model: required("GROUPING_MODEL")?,
                timeout: grouping_timeout,
            },
            Some(other) => {
                let name = setting_name("GROUPING_PROVIDER");
                return Err(format!("{name} must be claude or openai, got {other:?}"));
            }
        };
        let count = |key: &str, default: usize| match limit(key)? {
            Some(number) => usize::try_from(number)
                .map_err(|_| format!("{} is too big, got {number}", setting_name(key))),
            None => Ok(default),
        };
        let untracked_defaults = UntrackedLimits::default();
        let untracked_limits = UntrackedLimits {
            listed: count("MAX_UNTRACKED_LISTED", untracked_defaults.listed)?,
            read_files: count("MAX_UNTRACKED_FILES", untracked_defaults.read_files)?,
            read_bytes: limit("MAX_UNTRACKED_TOTAL_BYTES")?
                .unwrap_or(untracked_defaults.read_bytes),
        };
        let prompt_defaults = PromptLimits::default();
        let prompt_limits = PromptLimits {
            files: count("GROUPING_MAX_FILES", prompt_defaults.files)?,
            chars: count("GROUPING_MAX_CHARS", prompt_defaults.chars)?,
        };
        let test_folders = test_folders(&value)?;

        Ok(Config {
            provider,
            host,
            api_key,
            model: value("OLLAMA_MODEL").unwrap_or_else(|| DEFAULT_MODEL.to_string()),
            thresholds,
            grouping,
            untracked_limits,
            prompt_limits,
            test_folders,
            clef_workers: count("CLEF_WORKERS", DEFAULT_CLEF_WORKERS)?,
            clef_timeout: timeout("CLEF_TIMEOUT_SECONDS")?,
            grouping_timeout,
        })
    }

    /// Builds the config from the environment, then `config.yaml` in `user_dir`; never from the
    /// current directory, so a repo cannot send the API key or diffs to its own host.
    pub fn load(
        env: impl Fn(&str) -> Option<String>,
        user_dir: Option<&Path>,
    ) -> Result<Config, String> {
        let user_vars = match user_dir {
            Some(dir) => read_user_dir(dir)?,
            None => HashMap::new(),
        };
        // A blank variable counts as unset, so `export OLLAMA_API_KEY=` does not hide the file.
        Config::from_vars(|key| {
            env(key)
                .filter(|value| !value.trim().is_empty())
                .or_else(|| user_vars.get(key).cloned())
        })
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
        let api_key = if self.api_key.is_empty() {
            "empty"
        } else {
            "set"
        };
        f.debug_struct("Config")
            .field("provider", &self.provider)
            .field("host", &self.host)
            .field("api_key", &api_key)
            .field("model", &self.model)
            .field("thresholds", &self.thresholds)
            .field("grouping", &self.grouping)
            .field("untracked_limits", &self.untracked_limits)
            .field("prompt_limits", &self.prompt_limits)
            .field("test_folders", &self.test_folders)
            .field("clef_workers", &self.clef_workers)
            .field("clef_timeout", &self.clef_timeout)
            .field("grouping_timeout", &self.grouping_timeout)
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
