use std::time::Duration;

use crate::grouping::PromptLimits;
use crate::local::UntrackedLimits;

use super::file::setting_name;
use super::parse::{positive_number, seconds};

/// A local model's first load is slow, and so is grouping a big PR.
pub(super) const DEFAULT_TIMEOUT: Duration = Duration::from_secs(180);

/// The `MAX_UNTRACKED_*` settings, with their defaults.
pub(super) fn untracked_limits(
    value: &dyn Fn(&str) -> Option<String>,
) -> Result<UntrackedLimits, String> {
    let defaults = UntrackedLimits::default();
    Ok(UntrackedLimits {
        listed: count(value, "MAX_UNTRACKED_LISTED", defaults.listed)?,
        read_files: count(value, "MAX_UNTRACKED_FILES", defaults.read_files)?,
        read_bytes: number(value, "MAX_UNTRACKED_TOTAL_BYTES")?.unwrap_or(defaults.read_bytes),
    })
}

/// The `GROUPING_MAX_*` settings, with their defaults.
pub(super) fn prompt_limits(
    value: &dyn Fn(&str) -> Option<String>,
) -> Result<PromptLimits, String> {
    let defaults = PromptLimits::default();
    Ok(PromptLimits {
        files: count(value, "GROUPING_MAX_FILES", defaults.files)?,
        chars: count(value, "GROUPING_MAX_CHARS", defaults.chars)?,
    })
}

/// The timeout set by `key`, or the default one.
pub(super) fn timeout(
    value: &dyn Fn(&str) -> Option<String>,
    key: &str,
) -> Result<Duration, String> {
    value(key).map_or(Ok(DEFAULT_TIMEOUT), |v| seconds(&setting_name(key), &v))
}

/// The whole number above 0 set by `key`, or `default`.
pub(super) fn count(
    value: &dyn Fn(&str) -> Option<String>,
    key: &str,
    default: usize,
) -> Result<usize, String> {
    match number(value, key)? {
        Some(number) => usize::try_from(number)
            .map_err(|_| format!("{} is too big, got {number}", setting_name(key))),
        None => Ok(default),
    }
}

fn number(value: &dyn Fn(&str) -> Option<String>, key: &str) -> Result<Option<u64>, String> {
    value(key)
        .map(|v| positive_number(&setting_name(key), &v))
        .transpose()
}

#[cfg(test)]
mod tests;
