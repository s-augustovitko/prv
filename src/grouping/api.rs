use serde::Deserialize;

use crate::openai::{Asker, OpenAiConfig, ask_for_json, last_json_object};

use super::{GROUPS_SCHEMA, Group};

const NO_GROUPS_FROM_API: &str = "the grouping AI returned no groups";
const GROUPING: Asker = Asker {
    name: "grouping",
    api_key_setting: "GROUPING_API_KEY",
};

/// Asks an OpenAI-compatible chat completions API to group files with `prompt`.
pub(super) fn groups_from_api(config: &OpenAiConfig, prompt: &str) -> Result<Vec<Group>, String> {
    let answer = ask_for_json(config, &GROUPING, prompt, GROUPS_SCHEMA)?;
    groups_in_answer(&answer)
}

/// The first `{"groups": [...]}` object in a model's answer.
fn groups_in_answer(answer: &str) -> Result<Vec<Group>, String> {
    #[derive(Deserialize)]
    struct Answer {
        groups: Vec<Group>,
    }
    last_json_object::<Answer>(answer)
        .map(|answer| answer.groups)
        .ok_or_else(|| NO_GROUPS_FROM_API.to_string())
}

#[cfg(test)]
mod tests;
