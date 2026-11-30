use std::collections::HashMap;
use std::path::{Path, PathBuf};

use crate::grouping::{GroupingProvider, PromptLimits};
use crate::local::UntrackedLimits;
use crate::verdict::Thresholds;

const DEFAULT_LOCAL_HOST: &str = "http://localhost:11434";
const DEFAULT_CLOUD_HOST: &str = "https://ollama.com";
const DEFAULT_MODEL: &str = "clef";

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum Provider {
    Local,
    Cloud,
}

impl Provider {
    pub fn toggled(self) -> Provider {
        match self {
            Provider::Local => Provider::Cloud,
            Provider::Cloud => Provider::Local,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Provider::Local => "local",
            Provider::Cloud => "cloud",
        }
    }
}

#[derive(Clone)]
pub struct Config {
    pub default_provider: Provider,
    local_host: String,
    cloud_host: String,
    pub api_key: String,
    pub model: String,
    pub thresholds: Thresholds,
    pub grouping: GroupingProvider,
    pub untracked_limits: UntrackedLimits,
    pub prompt_limits: PromptLimits,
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

        let default_provider = match value("OLLAMA_DEFAULT").map(|v| v.to_lowercase()) {
            None => Provider::Local,
            Some(v) if v == "local" => Provider::Local,
            Some(v) if v == "cloud" => Provider::Cloud,
            Some(v) => return Err(format!("OLLAMA_DEFAULT must be local or cloud, got {v:?}")),
        };
        let defaults = Thresholds::default();
        let noop = match value("NOOP_THRESHOLD") {
            Some(v) => percentage("NOOP_THRESHOLD", &v)?,
            None => defaults.noop,
        };
        // Without its own value, the warning band starts at the no-op threshold if that is lower.
        let warning = match value("WARNING_THRESHOLD") {
            Some(v) => percentage("WARNING_THRESHOLD", &v)?,
            None => defaults.warning.min(noop),
        };
        if warning > noop {
            return Err(format!(
                "WARNING_THRESHOLD ({}%) must not be above NOOP_THRESHOLD ({}%)",
                as_percent(warning),
                as_percent(noop)
            ));
        }
        let thresholds = Thresholds { noop, warning };
        let required = |key: &str| {
            value(key).ok_or_else(|| format!("{key} is required when GROUPING_PROVIDER is openai"))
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
            },
            Some(other) => {
                return Err(format!(
                    "GROUPING_PROVIDER must be claude or openai, got {other:?}"
                ));
            }
        };
        let limit = |key: &str| value(key).map(|v| positive_number(key, &v)).transpose();
        let count = |key: &str, default: usize| match limit(key)? {
            Some(number) => {
                usize::try_from(number).map_err(|_| format!("{key} is too big, got {number}"))
            }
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

        Ok(Config {
            default_provider,
            local_host: host("OLLAMA_LOCAL_HOST", DEFAULT_LOCAL_HOST),
            cloud_host: host("OLLAMA_CLOUD_HOST", DEFAULT_CLOUD_HOST),
            api_key: value("OLLAMA_API_KEY").unwrap_or_default(),
            model: value("OLLAMA_MODEL").unwrap_or_else(|| DEFAULT_MODEL.to_string()),
            thresholds,
            grouping,
            untracked_limits,
            prompt_limits,
        })
    }

    /// Builds the config from the real environment first, then the user `.env`. A `.env` in the
    /// current directory is never read: a repo could use it to send the API key or the diffs to
    /// another host. The process environment is never changed.
    pub fn load(
        env: impl Fn(&str) -> Option<String>,
        user_file: Option<&Path>,
    ) -> Result<Config, String> {
        let user_vars = match user_file {
            Some(path) => read_env_file(path)?,
            None => HashMap::new(),
        };
        // A blank variable counts as unset, so `export OLLAMA_API_KEY=` does not hide the file.
        Config::from_vars(|key| {
            env(key)
                .filter(|value| !value.trim().is_empty())
                .or_else(|| user_vars.get(key).cloned())
        })
    }

    /// The API key to send to `provider`: only the cloud gets it.
    pub fn api_key_for(&self, provider: Provider) -> &str {
        match provider {
            Provider::Local => "",
            Provider::Cloud => &self.api_key,
        }
    }

    pub fn host(&self, provider: Provider) -> &str {
        match provider {
            Provider::Local => &self.local_host,
            Provider::Cloud => &self.cloud_host,
        }
    }
}

/// `fraction` as a percentage for messages: `0.9` is `90`, not `90.00000000000001`.
fn as_percent(fraction: f64) -> f64 {
    (fraction * 10_000.0).round() / 100.0
}

/// A percentage above 0 and up to 100, like `90` or `90%`, as a fraction like `0.9`.
fn percentage(key: &str, text: &str) -> Result<f64, String> {
    let number = text.strip_suffix('%').unwrap_or(text).trim();
    let plain = !number.is_empty() && number.chars().all(|c| c.is_ascii_digit() || c == '.');
    match number.parse::<f64>() {
        Ok(p) if plain && p > 0.0 && p <= 100.0 => Ok(p / 100.0),
        _ => Err(format!(
            "{key} must be a percentage above 0 and up to 100, got {text:?}"
        )),
    }
}

/// A whole number above 0, like `300`.
fn positive_number(key: &str, text: &str) -> Result<u64, String> {
    match text.parse::<u64>() {
        Ok(number) if number > 0 && text.chars().all(|c| c.is_ascii_digit()) => Ok(number),
        _ => Err(format!(
            "{key} must be a whole number above 0, got {text:?}"
        )),
    }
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
            .field("default_provider", &self.default_provider)
            .field("local_host", &self.local_host)
            .field("cloud_host", &self.cloud_host)
            .field("api_key", &api_key)
            .field("model", &self.model)
            .field("thresholds", &self.thresholds)
            .field("grouping", &self.grouping)
            .field("untracked_limits", &self.untracked_limits)
            .field("prompt_limits", &self.prompt_limits)
            .finish()
    }
}

/// `$XDG_CONFIG_HOME/prv/.env`, else `~/.config/prv/.env`, or `None` when HOME is unset too.
pub fn user_env_path(get: impl Fn(&str) -> Option<String>) -> Option<PathBuf> {
    if let Some(xdg) = get("XDG_CONFIG_HOME").filter(|v| !v.is_empty()) {
        return Some(PathBuf::from(xdg).join("prv/.env"));
    }
    get("HOME")
        .filter(|home| !home.is_empty())
        .map(|home| PathBuf::from(home).join(".config/prv/.env"))
}

/// Variables of a `.env` file; a missing file has none.
fn read_env_file(path: &Path) -> Result<HashMap<String, String>, String> {
    let invalid = |e: dotenvy::Error| format!("cannot read {}: {e}", path.display());
    match dotenvy::from_path_iter(path) {
        Ok(entries) => entries.map(|entry| entry.map_err(invalid)).collect(),
        Err(e) if e.not_found() => Ok(HashMap::new()),
        Err(e) => Err(invalid(e)),
    }
}

#[cfg(test)]
mod tests;
