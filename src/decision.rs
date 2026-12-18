use crate::check::{NOOP_CRITERION, QUESTION_INSTRUCTIONS, REAL_CRITERION};
use serde_json::{Value, json};
use std::time::Duration;

const UNEXPECTED_RESPONSE: &str = "Ollama: unexpected response";
const MAX_DETAIL_CHARS: usize = 120;

fn request_body(model: &str, path: &str, hunk_text: &str) -> Value {
    json!({
        "model": model,
        "state": {"file": path, "diff": hunk_text},
        "questions": {"is_noop": {
            "type": "noul",
            "instructions": QUESTION_INSTRUCTIONS,
            "criteria": {"true": NOOP_CRITERION, "false": REAL_CRITERION},
        }},
    })
}

/// Extracts P(no-op) from a System One response, or the user-facing error for it.
fn parse_probability(status: u16, body: &str) -> Result<f64, String> {
    let json: Option<Value> = serde_json::from_str(body).ok();
    match status {
        200 => json
            .and_then(|j| j["answers"]["is_noop"]["noul"].as_f64())
            .ok_or_else(|| UNEXPECTED_RESPONSE.to_string()),
        401 => Err("Ollama: invalid or missing API key".to_string()),
        402 => Err("Ollama Cloud: a paid plan or credits are required".to_string()),
        404 => Err("Ollama: model not found (run `ollama pull clef`)".to_string()),
        _ => {
            let detail = json
                .and_then(|j| j["error"].as_str().map(str::to_string))
                .unwrap_or_else(|| body.to_string());
            Err(format!("Ollama error {status}: {}", first_line(&detail)))
        }
    }
}

/// The first line of `text`, cut to `MAX_DETAIL_CHARS`, so a long body (like an HTML error page)
/// fits in the status line.
pub fn first_line(text: &str) -> String {
    let line = text.trim().lines().next().unwrap_or("");
    if line.chars().count() <= MAX_DETAIL_CHARS {
        return line.to_string();
    }
    let cut: String = line.chars().take(MAX_DETAIL_CHARS).collect();
    format!("{cut}…")
}

#[derive(Clone)]
pub struct DecisionClient {
    agent: ureq::Agent,
    host: String,
    api_key: String,
    model: String,
}

impl DecisionClient {
    pub fn new(host: &str, api_key: &str, model: &str, timeout: Duration) -> DecisionClient {
        let agent = ureq::Agent::config_builder()
            .timeout_global(Some(timeout))
            .http_status_as_error(false)
            .build()
            .into();
        DecisionClient {
            agent,
            host: host.trim_end_matches('/').to_string(),
            api_key: api_key.to_string(),
            model: model.to_string(),
        }
    }

    pub fn noop_probability(&self, path: &str, hunk_text: &str) -> Result<f64, String> {
        let unreachable = |e: ureq::Error| format!("Ollama unreachable at {}: {e}", self.host);
        let mut request = self.agent.post(format!("{}/v1/systemone", self.host));
        if !self.api_key.is_empty() {
            request = request.header("Authorization", format!("Bearer {}", self.api_key));
        }
        let mut response = request
            .send_json(request_body(&self.model, path, hunk_text))
            .map_err(unreachable)?;
        let status = response.status().as_u16();
        let body = response
            .body_mut()
            .read_to_string()
            .map_err(|e| format!("Ollama sent an incomplete response: {e}"))?;
        parse_probability(status, &body)
    }
}

#[cfg(test)]
mod tests;
