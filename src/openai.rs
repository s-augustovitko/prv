use std::time::Duration;

use serde::de::DeserializeOwned;
use serde_json::{Value, json};

use crate::decision::first_line;

/// A server with the `OpenAI` chat completions API, like `OpenAI`, `OpenRouter`, Gemini or a
/// local Ollama, and the model to ask there.
#[derive(Clone, PartialEq)]
pub struct OpenAiConfig {
    /// Up to and including the API version, like `https://api.openai.com/v1`.
    pub url: String,
    pub api_key: String,
    pub model: String,
    /// How long the API may take to answer.
    pub timeout: Duration,
}

/// Shows whether an API key is set without showing the key.
impl std::fmt::Debug for OpenAiConfig {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let api_key = if self.api_key.is_empty() {
            "empty"
        } else {
            "set"
        };
        f.debug_struct("OpenAiConfig")
            .field("url", &self.url)
            .field("api_key", &api_key)
            .field("model", &self.model)
            .field("timeout", &self.timeout)
            .finish()
    }
}

/// What prv asks the API for, named in its errors: like `grouping` and `GROUPING_API_KEY`.
pub struct Asker {
    pub name: &'static str,
    pub api_key_setting: &'static str,
}

/// Asks the model `prompt`, wanting JSON that fits `schema`, and returns the text of its answer,
/// empty when it sent none.
pub fn ask_for_json(
    config: &OpenAiConfig,
    asker: &Asker,
    prompt: &str,
    schema: &str,
) -> Result<String, String> {
    let schema: Value = serde_json::from_str(schema)
        .map_err(|e| format!("invalid built-in {} schema: {e}", asker.name))?;
    let request = chat_request(&config.model, asker.name, prompt, Some(&schema));
    let (mut status, mut body) = post(config, asker, &request)?;
    // Some servers reject the JSON schema instead of ignoring it; the prompt asks for JSON too.
    if status == 400 {
        let request = chat_request(&config.model, asker.name, prompt, None);
        (status, body) = post(config, asker, &request)?;
    }
    answer_from_reply(asker, status, &body)
}

/// Sends `request` and returns the status and body of the answer.
fn post(config: &OpenAiConfig, asker: &Asker, request: &Value) -> Result<(u16, String), String> {
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .timeout_global(Some(config.timeout))
        .http_status_as_error(false)
        .build()
        .into();
    let mut post = agent.post(format!("{}/chat/completions", config.url));
    if !config.api_key.is_empty() {
        post = post.header("Authorization", format!("Bearer {}", config.api_key));
    }
    let mut response = post
        .send_json(request)
        .map_err(|e| format!("{} API unreachable at {}: {e}", asker.name, config.url))?;
    let status = response.status().as_u16();
    let body = response
        .body_mut()
        .read_to_string()
        .map_err(|e| format!("{} API sent an incomplete response: {e}", asker.name))?;
    Ok((status, body))
}

/// A chat completions request for `prompt`, asking for JSON that fits `schema` when given.
fn chat_request(model: &str, name: &str, prompt: &str, schema: Option<&Value>) -> Value {
    let mut request = json!({
        "model": model,
        "messages": [{"role": "user", "content": prompt}],
    });
    if let Some(schema) = schema {
        request["response_format"] = json!({
            "type": "json_schema",
            "json_schema": {"name": name, "schema": schema},
        });
    }
    request
}

/// The text of a chat completions reply, or the user-facing error for it.
fn answer_from_reply(asker: &Asker, status: u16, body: &str) -> Result<String, String> {
    let reply: Option<Value> = serde_json::from_str(body).ok();
    let name = asker.name;
    match status {
        200 => answer_text(asker, reply.as_ref()),
        401 => Err(format!(
            "{name} API: invalid or missing {}",
            asker.api_key_setting
        )),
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
                Err(format!("{name} API refused access (403)"))
            } else if status == 403 {
                Err(format!("{name} API refused access: {detail}"))
            } else {
                Err(format!("{name} API error {status}: {detail}"))
            }
        }
    }
}

/// The text of the reply's first answer: a string, or the text parts of a list of parts; empty
/// when there is none.
fn answer_text(asker: &Asker, reply: Option<&Value>) -> Result<String, String> {
    let message = reply.map(|reply| &reply["choices"][0]["message"]);
    if let Some(refusal) = message.and_then(|message| message["refusal"].as_str()) {
        return Err(format!(
            "the {} AI refused: {}",
            asker.name,
            first_line(refusal)
        ));
    }
    let content = message.map(|message| &message["content"]);
    if let Some(text) = content.and_then(Value::as_str) {
        return Ok(text.to_string());
    }
    let parts = content
        .and_then(Value::as_array)
        .map_or(&[][..], Vec::as_slice);
    Ok(parts
        .iter()
        .filter_map(|part| part["text"].as_str())
        .collect())
}

/// The last JSON object of type `T` in a model's answer, after any `<think>` section, so drafts
/// and echoed examples before the final answer are ignored; objects nested in it are skipped.
pub fn last_json_object<T: DeserializeOwned>(answer: &str) -> Option<T> {
    let answer = answer
        .rsplit_once("</think>")
        .map_or(answer, |(_, after)| after);
    let mut found = None;
    let mut searched_up_to = 0;
    for (start, _) in answer.match_indices('{') {
        if start < searched_up_to {
            continue;
        }
        let mut objects = serde_json::Deserializer::from_str(&answer[start..]).into_iter::<T>();
        if let Some(Ok(object)) = objects.next() {
            found = Some(object);
            searched_up_to = start + objects.byte_offset();
        }
    }
    found
}

#[cfg(test)]
mod tests;
