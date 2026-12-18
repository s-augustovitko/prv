use std::time::Duration;

use serde_json::Value;

use crate::runner::CommandRunner;

/// Asks the logged-in `claude` CLI `prompt`, wanting JSON that fits `schema`, and stops it after
/// `timeout`. Returns its structured output, `Value::Null` when it sent none.
pub fn ask_claude(
    runner: &dyn CommandRunner,
    prompt: &str,
    schema: &str,
    timeout: Duration,
) -> Result<Value, String> {
    // Only the user's own settings and no MCP servers: prv usually runs inside the PR's repo,
    // whose `.claude/settings.json` hooks or `.mcp.json` servers would run the PR author's code.
    let args = [
        "-p",
        "--setting-sources",
        "user",
        "--strict-mcp-config",
        "--output-format",
        "json",
        "--tools",
        "",
        "--no-session-persistence",
        "--json-schema",
        schema,
    ];
    let stdout = runner.run_with_timeout("claude", &args, Some(prompt), timeout)?;
    let Ok(reply) = serde_json::from_str::<Value>(&stdout) else {
        return Ok(Value::Null);
    };
    if reply["is_error"].as_bool() == Some(true) {
        let message = reply["result"].as_str().filter(|m| !m.is_empty());
        return Err(message.unwrap_or("claude failed").to_string());
    }
    Ok(reply["structured_output"].clone())
}

#[cfg(test)]
mod tests;
