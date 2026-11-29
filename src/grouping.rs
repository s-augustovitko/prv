use std::collections::HashSet;

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::runner::CommandRunner;

mod api;
#[cfg(test)]
mod test_helpers;

use api::groups_from_api;

const UNGROUPED: &str = "Ungrouped";
const MAX_CHARS_PER_FILE: usize = 4000;
/// Files and characters sent to the AI at most, so the prompt fits a 128k token model; the
/// files left out end up in "Ungrouped".
const MAX_FILES_PER_PROMPT: usize = 300;
const MAX_PROMPT_CHARS: usize = 200_000;
const UNNAMED_GROUP: &str = "Unnamed group";
const GROUPS_SCHEMA: &str = r#"{"type":"object","properties":{"groups":{"type":"array","items":{"type":"object","properties":{"name":{"type":"string"},"files":{"type":"array","items":{"type":"string"}}},"required":["name","files"]}}},"required":["groups"]}"#;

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
            } => f
                .debug_struct("OpenAi")
                .field("url", url)
                .field("api_key", &if api_key.is_empty() { "empty" } else { "set" })
                .field("model", model)
                .finish(),
        }
    }
}

fn grouping_prompt(files: &[(String, String)]) -> String {
    let mut prompt = String::from(
        "Group these changed files by the feature or change they belong to. \
         Put every file in exactly one group, use the exact paths given, and give each group a short name. \
         Reply with only a JSON object like {\"groups\": [{\"name\": \"...\", \"files\": [\"...\"]}]}.\n",
    );
    let mut chars_left = MAX_PROMPT_CHARS;
    for (path, text) in files.iter().take(MAX_FILES_PER_PROMPT) {
        let excerpt: String = text.chars().take(MAX_CHARS_PER_FILE).collect();
        let entry = format!("\n=== {path} ===\n{excerpt}\n");
        let entry_chars = entry.chars().count();
        if entry_chars > chars_left {
            break;
        }
        chars_left -= entry_chars;
        prompt.push_str(&entry);
    }
    // Repeated at the end: a model with a short context may drop the start of a long prompt.
    prompt.push_str(
        "\nNow reply with only the JSON object: every file above in exactly one group, \
         using its exact path.\n",
    );
    prompt
}

/// Asks `provider` to group `files`, given as `(path, real hunk texts)`.
pub fn request_groups(
    provider: &GroupingProvider,
    runner: &dyn CommandRunner,
    files: &[(String, String)],
) -> Result<Vec<Group>, String> {
    match provider {
        GroupingProvider::Claude => groups_from_claude(runner, files),
        GroupingProvider::OpenAi {
            url,
            api_key,
            model,
        } => groups_from_api(url, api_key, model, files),
    }
}

fn groups_from_claude(
    runner: &dyn CommandRunner,
    files: &[(String, String)],
) -> Result<Vec<Group>, String> {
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
    let stdout = runner.run("claude", &args, Some(&grouping_prompt(files)))?;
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
