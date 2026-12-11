use std::collections::HashMap;
use std::io::ErrorKind;
use std::os::unix::fs::PermissionsExt;
use std::path::Path;

use serde::Deserialize;

/// Every setting: its environment variable and its key in `config.yaml`.
pub(super) const SETTINGS: [(&str, &str); 23] = [
    ("OLLAMA_DEFAULT", "ollama.default"),
    ("OLLAMA_LOCAL_HOST", "ollama.local_host"),
    ("OLLAMA_CLOUD_HOST", "ollama.cloud_host"),
    ("OLLAMA_API_KEY", "ollama.api_key"),
    ("OLLAMA_MODEL", "ollama.model"),
    ("NOOP_THRESHOLD", "thresholds.noop"),
    ("WARNING_THRESHOLD", "thresholds.warning"),
    ("GROUPING_PROVIDER", "grouping.provider"),
    ("GROUPING_URL", "grouping.url"),
    ("GROUPING_MODEL", "grouping.model"),
    ("GROUPING_API_KEY", "grouping.api_key"),
    ("GROUPING_MAX_FILES", "grouping.max_files"),
    ("GROUPING_MAX_CHARS", "grouping.max_chars"),
    ("GROUPING_TIMEOUT_SECONDS", "grouping.timeout_seconds"),
    ("MAX_UNTRACKED_LISTED", "max_untracked.listed"),
    ("MAX_UNTRACKED_FILES", "max_untracked.files"),
    ("MAX_UNTRACKED_TOTAL_BYTES", "max_untracked.total_bytes"),
    ("CLEF_WORKERS", "clef.workers"),
    ("CLEF_TIMEOUT_SECONDS", "clef.timeout_seconds"),
    ("FUNCTIONAL_TEST_FOLDERS", "test_folders.functional"),
    ("BLACKBOX_TEST_FOLDERS", "test_folders.blackbox"),
    ("UNIT_TEST_FOLDERS", "test_folders.unit"),
    ("UNIT_TEST_SUFFIXES", "test_folders.unit_suffixes"),
];

const API_KEYS: [&str; 2] = ["OLLAMA_API_KEY", "GROUPING_API_KEY"];

/// Names a setting for messages by its file key and its variable, like
/// `ollama.model (OLLAMA_MODEL)`.
pub(super) fn setting_name(key: &str) -> String {
    match SETTINGS.iter().find(|(variable, _)| *variable == key) {
        Some((_, name)) => format!("{name} ({key})"),
        None => key.to_string(),
    }
}

/// The settings of a `config.yaml`, by variable name; a missing file has none. A file holding an
/// API key must be private.
pub(super) fn read_config_file(path: &Path) -> Result<HashMap<&'static str, String>, String> {
    let cannot_read =
        |error: &dyn std::fmt::Display| format!("cannot read {}: {error}", path.display());
    let text = match std::fs::read_to_string(path) {
        Ok(text) => text,
        Err(error) if error.kind() == ErrorKind::NotFound => return Ok(HashMap::new()),
        Err(error) => return Err(cannot_read(&error)),
    };
    // The snippet would show the file's lines, API keys included.
    let file: ConfigFile =
        serde_saphyr::from_str(&text).map_err(|error| cannot_read(error.without_snippet()))?;
    let vars = file.into_vars().map_err(|error| cannot_read(&error))?;
    let holds_api_key = API_KEYS
        .iter()
        .any(|key| vars.get(key).is_some_and(|value| !value.trim().is_empty()));
    if holds_api_key {
        check_private(path)?;
    }
    Ok(vars)
}

/// Fails with the command that fixes it when other users can open the file at `path`.
fn check_private(path: &Path) -> Result<(), String> {
    let metadata = std::fs::metadata(path)
        .map_err(|error| format!("cannot read {}: {error}", path.display()))?;
    let mode = metadata.permissions().mode() & 0o777;
    let group_and_others = mode & 0o077;
    if group_and_others == 0 {
        return Ok(());
    }
    Err(format!(
        "{} holds an API key, but other users can open it (permissions {mode:03o}).\n\
         Make it private with:\n\n    chmod 600 {}",
        path.display(),
        shell_quoted(path)
    ))
}

/// `path` in single quotes for a shell, so spaces and quotes in it are kept.
fn shell_quoted(path: &Path) -> String {
    format!("'{}'", path.display().to_string().replace('\'', r"'\''"))
}

/// The layout of `config.yaml`: every section and setting is optional.
#[derive(Deserialize, Default)]
#[serde(deny_unknown_fields)]
struct ConfigFile {
    ollama: Option<OllamaSection>,
    thresholds: Option<ThresholdsSection>,
    grouping: Option<GroupingSection>,
    max_untracked: Option<MaxUntrackedSection>,
    clef: Option<ClefSection>,
    test_folders: Option<TestFoldersSection>,
}

#[derive(Deserialize, Default)]
#[serde(deny_unknown_fields)]
struct OllamaSection {
    default: Option<String>,
    local_host: Option<String>,
    cloud_host: Option<String>,
    api_key: Option<String>,
    model: Option<String>,
}

#[derive(Deserialize, Default)]
#[serde(deny_unknown_fields)]
struct ThresholdsSection {
    noop: Option<String>,
    warning: Option<String>,
}

#[derive(Deserialize, Default)]
#[serde(deny_unknown_fields)]
struct GroupingSection {
    provider: Option<String>,
    url: Option<String>,
    model: Option<String>,
    api_key: Option<String>,
    max_files: Option<String>,
    max_chars: Option<String>,
    timeout_seconds: Option<String>,
}

#[derive(Deserialize, Default)]
#[serde(deny_unknown_fields)]
struct MaxUntrackedSection {
    listed: Option<String>,
    files: Option<String>,
    total_bytes: Option<String>,
}

#[derive(Deserialize, Default)]
#[serde(deny_unknown_fields)]
struct ClefSection {
    workers: Option<String>,
    timeout_seconds: Option<String>,
}

#[derive(Deserialize, Default)]
#[serde(deny_unknown_fields)]
struct TestFoldersSection {
    functional: Option<Vec<String>>,
    blackbox: Option<Vec<String>>,
    unit: Option<Vec<String>>,
    unit_suffixes: Option<Vec<String>>,
}

impl ConfigFile {
    /// The settings that are set, by variable name; lists become comma-separated like a variable.
    fn into_vars(self) -> Result<HashMap<&'static str, String>, String> {
        let ollama = self.ollama.unwrap_or_default();
        let thresholds = self.thresholds.unwrap_or_default();
        let grouping = self.grouping.unwrap_or_default();
        let max_untracked = self.max_untracked.unwrap_or_default();
        let clef = self.clef.unwrap_or_default();
        let test_folders = self.test_folders.unwrap_or_default();
        let settings = [
            ("OLLAMA_DEFAULT", ollama.default),
            ("OLLAMA_LOCAL_HOST", ollama.local_host),
            ("OLLAMA_CLOUD_HOST", ollama.cloud_host),
            ("OLLAMA_API_KEY", ollama.api_key),
            ("OLLAMA_MODEL", ollama.model),
            ("NOOP_THRESHOLD", thresholds.noop),
            ("WARNING_THRESHOLD", thresholds.warning),
            ("GROUPING_PROVIDER", grouping.provider),
            ("GROUPING_URL", grouping.url),
            ("GROUPING_MODEL", grouping.model),
            ("GROUPING_API_KEY", grouping.api_key),
            ("GROUPING_MAX_FILES", grouping.max_files),
            ("GROUPING_MAX_CHARS", grouping.max_chars),
            ("GROUPING_TIMEOUT_SECONDS", grouping.timeout_seconds),
            ("MAX_UNTRACKED_LISTED", max_untracked.listed),
            ("MAX_UNTRACKED_FILES", max_untracked.files),
            ("MAX_UNTRACKED_TOTAL_BYTES", max_untracked.total_bytes),
            ("CLEF_WORKERS", clef.workers),
            ("CLEF_TIMEOUT_SECONDS", clef.timeout_seconds),
            (
                "FUNCTIONAL_TEST_FOLDERS",
                list("FUNCTIONAL_TEST_FOLDERS", test_folders.functional)?,
            ),
            (
                "BLACKBOX_TEST_FOLDERS",
                list("BLACKBOX_TEST_FOLDERS", test_folders.blackbox)?,
            ),
            (
                "UNIT_TEST_FOLDERS",
                list("UNIT_TEST_FOLDERS", test_folders.unit)?,
            ),
            (
                "UNIT_TEST_SUFFIXES",
                list("UNIT_TEST_SUFFIXES", test_folders.unit_suffixes)?,
            ),
        ];
        Ok(settings
            .into_iter()
            .filter_map(|(key, value)| Some((key, value?)))
            .collect())
    }
}

/// A list of names as a variable would hold it, comma-separated; a blank name or one holding a
/// comma would be lost on the way.
fn list(key: &str, names: Option<Vec<String>>) -> Result<Option<String>, String> {
    let Some(names) = names else {
        return Ok(None);
    };
    if names
        .iter()
        .any(|name| name.trim().is_empty() || name.contains(','))
    {
        return Err(format!(
            "{} must list names that are not blank and hold no comma, got {names:?}",
            setting_name(key)
        ));
    }
    Ok(Some(names.join(",")))
}

#[cfg(test)]
mod tests;
