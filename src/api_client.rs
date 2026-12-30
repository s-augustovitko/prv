use std::time::Duration;

/// An HTTP client that gives up after `timeout` and returns error statuses as normal responses.
pub fn http_agent(timeout: Duration) -> ureq::Agent {
    ureq::Agent::config_builder()
        .timeout_global(Some(timeout))
        .http_status_as_error(false)
        .build()
        .into()
}

/// Whether an API key is set, for debug output that must not show the key.
pub fn api_key_state(api_key: &str) -> &'static str {
    if api_key.is_empty() { "empty" } else { "set" }
}

#[cfg(test)]
mod tests;
