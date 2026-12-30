use std::time::Duration;

use crate::check::CheckProvider;
use crate::grouping::GroupingProvider;
use crate::openai::OpenAiConfig;

use super::file::setting_name;

/// What checks the hunks: `CHECK_PROVIDER`, the decision model by default.
pub(super) fn check_provider(
    value: &dyn Fn(&str) -> Option<String>,
    timeout: Duration,
) -> Result<CheckProvider, String> {
    match value("CHECK_PROVIDER").map(|v| v.to_lowercase()).as_deref() {
        None | Some("decision") => Ok(CheckProvider::Decision),
        Some("openai") => Ok(CheckProvider::OpenAi(openai(value, "CHECK", timeout)?)),
        Some("claude") => Ok(CheckProvider::Claude { timeout }),
        Some(other) => Err(format!(
            "{} must be decision, openai or claude, got {other:?}",
            setting_name("CHECK_PROVIDER")
        )),
    }
}

/// What groups the files: `GROUPING_PROVIDER`, the `claude` CLI by default.
pub(super) fn grouping_provider(
    value: &dyn Fn(&str) -> Option<String>,
    timeout: Duration,
) -> Result<GroupingProvider, String> {
    match value("GROUPING_PROVIDER")
        .map(|v| v.to_lowercase())
        .as_deref()
    {
        None | Some("claude") => Ok(GroupingProvider::Claude { timeout }),
        Some("openai") => Ok(GroupingProvider::OpenAi(openai(
            value, "GROUPING", timeout,
        )?)),
        Some(other) => Err(format!(
            "{} must be claude or openai, got {other:?}",
            setting_name("GROUPING_PROVIDER")
        )),
    }
}

/// The `<prefix>_URL`, `_MODEL` and `_API_KEY` settings of an `openai` provider; the URL and
/// the model are required.
fn openai(
    value: &dyn Fn(&str) -> Option<String>,
    prefix: &str,
    timeout: Duration,
) -> Result<OpenAiConfig, String> {
    let required = |key: String| {
        value(&key).ok_or_else(|| {
            format!(
                "{} is required when {} is openai",
                setting_name(&key),
                setting_name(&format!("{prefix}_PROVIDER"))
            )
        })
    };
    Ok(OpenAiConfig {
        url: required(format!("{prefix}_URL"))?
            .trim_end_matches('/')
            .to_string(),
        api_key: value(&format!("{prefix}_API_KEY")).unwrap_or_default(),
        model: required(format!("{prefix}_MODEL"))?,
        timeout,
    })
}

#[cfg(test)]
mod tests;
