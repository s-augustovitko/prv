use std::time::Duration;

use serde::Deserialize;
use serde_json::{Value, json};

use crate::clef::first_line;

use super::{GROUPS_SCHEMA, Group, grouping_prompt};

const NO_GROUPS_FROM_API: &str = "the grouping AI returned no groups";
/// How long the grouping API may take to answer.
const API_TIMEOUT: Duration = Duration::from_secs(180);

/// Asks an OpenAI-compatible chat completions API to group `files`.
pub(super) fn groups_from_api(
    url: &str,
    api_key: &str,
    model: &str,
    files: &[(String, String)],
) -> Result<Vec<Group>, String> {
    let prompt = grouping_prompt(files);
    let (mut status, mut body) = post(url, api_key, &chat_request(model, &prompt, true))?;
    // Some servers reject the JSON schema instead of ignoring it; the prompt asks for JSON too.
    if status == 400 {
        (status, body) = post(url, api_key, &chat_request(model, &prompt, false))?;
    }
    groups_from_chat_reply(status, &body)
}

/// Sends `request` and returns the status and body of the answer.
fn post(url: &str, api_key: &str, request: &Value) -> Result<(u16, String), String> {
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .timeout_global(Some(API_TIMEOUT))
        .http_status_as_error(false)
        .build()
        .into();
    let mut post = agent.post(format!("{url}/chat/completions"));
    if !api_key.is_empty() {
        post = post.header("Authorization", format!("Bearer {api_key}"));
    }
    let mut response = post
        .send_json(request)
        .map_err(|e| format!("grouping API unreachable at {url}: {e}"))?;
    let status = response.status().as_u16();
    let body = response
        .body_mut()
        .read_to_string()
        .map_err(|e| format!("grouping API sent an incomplete response: {e}"))?;
    Ok((status, body))
}

/// A chat completions request for `prompt`, asking for the groups' JSON schema if `with_schema`.
fn chat_request(model: &str, prompt: &str, with_schema: bool) -> Value {
    let mut request = json!({
        "model": model,
        "messages": [{"role": "user", "content": prompt}],
    });
    if with_schema {
        let schema: Value = serde_json::from_str(GROUPS_SCHEMA).unwrap_or_default();
        request["response_format"] = json!({
            "type": "json_schema",
            "json_schema": {"name": "groups", "schema": schema},
        });
    }
    request
}

/// The groups in a chat completions reply, or the user-facing error for it.
fn groups_from_chat_reply(status: u16, body: &str) -> Result<Vec<Group>, String> {
    let reply: Option<Value> = serde_json::from_str(body).ok();
    match status {
        200 => groups_in_answer(&answer_text(reply.as_ref())?),
        401 => Err("grouping API: invalid or missing GROUPING_API_KEY".to_string()),
        _ => {
            // OpenAI sends `{"error": {"message": ...}}`, Ollama `{"error": ...}`.
            let detail = reply
                .and_then(|reply| {
                    let error = &reply["error"];
                    error["message"]
                        .as_str()
                        .or(error.as_str())
                        .map(str::to_string)
                })
                .unwrap_or_else(|| body.to_string());
            let detail = first_line(&detail);
            if status == 403 && detail.is_empty() {
                Err("grouping API refused access (403)".to_string())
            } else if status == 403 {
                Err(format!("grouping API refused access: {detail}"))
            } else {
                Err(format!("grouping API error {status}: {detail}"))
            }
        }
    }
}

/// The text of the reply's first answer: a string, or the text parts of a list of parts.
fn answer_text(reply: Option<&Value>) -> Result<String, String> {
    let message = reply.map(|reply| &reply["choices"][0]["message"]);
    if let Some(refusal) = message.and_then(|message| message["refusal"].as_str()) {
        return Err(format!("the grouping AI refused: {}", first_line(refusal)));
    }
    let content = message.map(|message| &message["content"]);
    if let Some(text) = content.and_then(Value::as_str) {
        return Ok(text.to_string());
    }
    let parts = content
        .and_then(Value::as_array)
        .ok_or_else(|| NO_GROUPS_FROM_API.to_string())?;
    Ok(parts
        .iter()
        .filter_map(|part| part["text"].as_str())
        .collect())
}

/// The first `{"groups": [...]}` object in a model's answer, after any `<think>` section; text
/// and drafts around it are ignored.
fn groups_in_answer(content: &str) -> Result<Vec<Group>, String> {
    #[derive(Deserialize)]
    struct Answer {
        groups: Vec<Group>,
    }
    let answer = content
        .rsplit_once("</think>")
        .map_or(content, |(_, after)| after);
    answer
        .match_indices('{')
        .find_map(|(start, _)| {
            serde_json::Deserializer::from_str(&answer[start..])
                .into_iter::<Answer>()
                .next()
                .and_then(Result::ok)
        })
        .map(|answer| answer.groups)
        .ok_or_else(|| NO_GROUPS_FROM_API.to_string())
}

#[cfg(test)]
mod tests;
