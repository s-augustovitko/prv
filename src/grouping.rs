use std::collections::HashSet;
use std::time::Duration;

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::runner::CommandRunner;

mod api;
#[cfg(test)]
mod test_helpers;

use api::groups_from_api;

const UNGROUPED: &str = "Ungrouped";
const MAX_CHARS_PER_FILE: usize = 4000;
const UNNAMED_GROUP: &str = "Unnamed group";
const NO_PATH_FITS: &str = "GROUPING_MAX_CHARS is too small for any file's path";
const GROUPS_SCHEMA: &str = r#"{"type":"object","properties":{"groups":{"type":"array","items":{"type":"object","properties":{"name":{"type":"string"},"files":{"type":"array","items":{"type":"string"}}},"required":["name","files"]}}},"required":["groups"]}"#;

/// Files and characters sent to the AI at most, so the prompt fits the model; the files left
/// out end up in "Ungrouped".
#[derive(Copy, Clone, Debug, PartialEq)]
pub struct PromptLimits {
    pub files: usize,
    pub chars: usize,
}

/// Fits a 128k token model.
impl Default for PromptLimits {
    fn default() -> PromptLimits {
        PromptLimits {
            files: 300,
            chars: 200_000,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Group {
    pub name: String,
    pub files: Vec<String>,
}

/// Which AI groups the files.
#[derive(Clone, PartialEq)]
pub enum GroupingProvider {
    /// The `claude` command line tool, logged in.
    Claude,
    /// Any server with the `OpenAI` chat completions API, like `OpenAI`, `OpenRouter`, Gemini or
    /// a local Ollama.
    OpenAi {
        /// Up to and including the API version, like `https://api.openai.com/v1`.
        url: String,
        api_key: String,
        model: String,
        /// How long the API may take to answer.
        timeout: Duration,
    },
}

/// Shows whether an API key is set without showing the key.
impl std::fmt::Debug for GroupingProvider {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            GroupingProvider::Claude => f.write_str("Claude"),
            GroupingProvider::OpenAi {
                url,
                api_key,
                model,
                timeout,
            } => f
                .debug_struct("OpenAi")
                .field("url", url)
                .field("api_key", &if api_key.is_empty() { "empty" } else { "set" })
                .field("model", model)
                .field("timeout", timeout)
                .finish(),
        }
    }
}

/// The prompt for `files`, or an error when files are given but not even one path fits.
fn grouping_prompt(files: &[(String, String)], limits: PromptLimits) -> Result<String, String> {
    let mut prompt = String::from(
        "Group these changed files by the feature or change they belong to. \
         Put every file in exactly one group, use the exact paths given, and give each group a short name. \
         Reply with only a JSON object like {\"groups\": [{\"name\": \"...\", \"files\": [\"...\"]}]}.\n",
    );
    let files = &files[..files.len().min(limits.files)];
    let mut chars_left = limits.chars;
    let mut files_sent = 0;
    for (index, (path, text)) in files.iter().enumerate() {
        // An equal share of what is left, so every file fits; a short file leaves the rest of
        // its share to the files after it. Files whose path no longer fits are left out.
        let share = chars_left / (files.len() - index);
        let header = format!("\n=== {path} ===\n");
        let header_chars = header.chars().count() + 1;
        if header_chars > chars_left {
            continue;
        }
        let excerpt_chars = share.saturating_sub(header_chars).min(MAX_CHARS_PER_FILE);
        let excerpt: String = text.chars().take(excerpt_chars).collect();
        let entry = format!("{header}{excerpt}\n");
        chars_left = chars_left.saturating_sub(entry.chars().count());
        prompt.push_str(&entry);
        files_sent += 1;
    }
    if files_sent == 0 && !files.is_empty() {
        return Err(NO_PATH_FITS.to_string());
    }
    // Repeated at the end: a model with a short context may drop the start of a long prompt.
    prompt.push_str(
        "\nNow reply with only the JSON object: every file above in exactly one group, \
         using its exact path.\n",
    );
    Ok(prompt)
}

/// Asks `provider` to group `files`, given as `(path, real hunk texts)`, within `limits`.
pub fn request_groups(
    provider: &GroupingProvider,
    runner: &dyn CommandRunner,
    files: &[(String, String)],
    limits: PromptLimits,
) -> Result<Vec<Group>, String> {
    let prompt = grouping_prompt(files, limits)?;
    match provider {
        GroupingProvider::Claude => groups_from_claude(runner, &prompt),
        GroupingProvider::OpenAi {
            url,
            api_key,
            model,
            timeout,
        } => groups_from_api(url, api_key, model, *timeout, &prompt),
    }
}

fn groups_from_claude(runner: &dyn CommandRunner, prompt: &str) -> Result<Vec<Group>, String> {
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
        GROUPS_SCHEMA,
    ];
    let stdout = runner.run("claude", &args, Some(prompt))?;
    let no_groups = || "claude returned no groups".to_string();
    let reply: Value = serde_json::from_str(&stdout).map_err(|_| no_groups())?;
    if reply["is_error"].as_bool() == Some(true) {
        let message = reply["result"].as_str().filter(|m| !m.is_empty());
        return Err(message.unwrap_or("claude failed").to_string());
    }
    serde_json::from_value(reply["structured_output"]["groups"].clone()).map_err(|_| no_groups())
}

/// Whether normalized groups put any file in a group of its own, not only in "Ungrouped".
pub fn groups_match_files(groups: &[Group]) -> bool {
    groups.iter().any(|group| group.name != UNGROUPED)
}

pub fn normalize_groups(raw: Vec<Group>, all_paths: &[String]) -> Vec<Group> {
    let known: HashSet<&String> = all_paths.iter().collect();
    let mut seen: HashSet<String> = HashSet::new();
    let mut groups: Vec<Group> = raw
        .into_iter()
        .filter_map(|group| {
            let files: Vec<String> = group
                .files
                .into_iter()
                .filter(|path| known.contains(path) && seen.insert(path.clone()))
                .collect();
            if files.is_empty() {
                return None;
            }
            let name = if group.name.trim().is_empty() {
                UNNAMED_GROUP.to_string()
            } else {
                group.name
            };
            Some(Group { name, files })
        })
        .collect();
    let missing: Vec<String> = all_paths
        .iter()
        .filter(|path| seen.insert((*path).clone()))
        .cloned()
        .collect();
    if !missing.is_empty() {
        groups.push(Group {
            name: UNGROUPED.into(),
            files: missing,
        });
    }
    groups
}

#[cfg(test)]
mod tests;
