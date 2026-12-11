use std::time::Duration;

/// Longer timeouts would overflow the HTTP client's clock.
const MAX_TIMEOUT: Duration = Duration::from_secs(24 * 60 * 60);

/// A list of folder or file name parts, like `e2e, integration-test`.
pub(super) fn name_list(key: &str, text: &str) -> Result<Vec<String>, String> {
    let names: Vec<String> = text
        .split(',')
        .map(str::trim)
        .filter(|name| !name.is_empty())
        .map(str::to_string)
        .collect();
    if names.is_empty() || names.iter().any(|name| name.contains('/')) {
        return Err(format!(
            "{key} must be a comma-separated list of names without /, got {text:?}"
        ));
    }
    Ok(names)
}

/// `fraction` as a percentage for messages: `0.9` is `90`, not `90.00000000000001`.
pub(super) fn as_percent(fraction: f64) -> f64 {
    (fraction * 10_000.0).round() / 100.0
}

/// A percentage above 0 and up to 100, like `90` or `90%`, as a fraction like `0.9`.
pub(super) fn percentage(key: &str, text: &str) -> Result<f64, String> {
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
pub(super) fn positive_number(key: &str, text: &str) -> Result<u64, String> {
    match text.parse::<u64>() {
        Ok(number) if number > 0 && text.chars().all(|c| c.is_ascii_digit()) => Ok(number),
        _ => Err(format!(
            "{key} must be a whole number above 0, got {text:?}"
        )),
    }
}

/// A timeout in whole seconds, from 1 up to a day.
pub(super) fn seconds(key: &str, text: &str) -> Result<Duration, String> {
    let timeout = Duration::from_secs(positive_number(key, text)?);
    if timeout > MAX_TIMEOUT {
        return Err(format!(
            "{key} must be at most {} seconds (a day), got {text:?}",
            MAX_TIMEOUT.as_secs()
        ));
    }
    Ok(timeout)
}

#[cfg(test)]
mod tests;
