//! Real HTTPS providers on the workspace's existing reqwest stack.
//!
//! Two wire dialects behind the one `LlmProvider` trait:
//!
//! - **OpenAI-compatible** (`OpenAiCompatProvider`): any `/chat/completions`
//!   endpoint — OpenAI itself, Groq, OpenRouter, a local router on
//!   `localhost:3001`, Ollama's OpenAI shim. No model name is baked in:
//!   the request's model (or the configured default) is sent as-is, so
//!   router aliases like `auto` work untouched.
//! - **Anthropic Messages** (`AnthropicProvider`): native SSE events,
//!   `tool_use` content blocks (incremental `input_json_delta`), vision
//!   `image` blocks, prompt caching (`cache_control` on the system block),
//!   and native structured output via a forced synthetic tool.
//!
//! Both stream. Request bodies are pure functions (`build_*_body`) so the
//! wire shapes are fixture-tested without network; SSE parsers are pure
//! line-fed accumulators, tolerant by contract: malformed lines are
//! skipped, never panicked on, and a provider `error` event becomes a
//! typed `ProviderError`.
//!
//! Keys come from `Secret` values the caller loads from app settings
//! (`AppState::secret("provider_api_key")` in the desktop bridge) or the
//! environment (`env_api_key`). They are only ever used as headers —
//! never logged, never journaled (see `secrets::redact`).
//!
//! ponytail: reqwest *blocking* client, because the harness core is sync.
//! Construct these providers outside an async runtime (the desktop bridge
//! builds them on the run thread) — reqwest blocking owns its runtime.

use crate::provider::{
    CompletionRequest, CompletionResponse, ContentBlock, LlmProvider, Message, ProviderError,
};
use crate::secrets::Secret;
use crate::tools::ToolCall;
use serde_json::{json, Value};
use std::collections::BTreeMap;
use std::io::{BufRead, BufReader};
use std::time::Duration;

// ─────────────────────────────────────────────────────────────────────────────
// Shared helpers
// ─────────────────────────────────────────────────────────────────────────────

/// Read an API key from the first set environment variable among `names`.
pub fn env_api_key(names: &[&str]) -> Option<Secret> {
    for name in names {
        if let Ok(v) = std::env::var(name) {
            let v = v.trim().to_string();
            if !v.is_empty() {
                return Some(Secret::new(v));
            }
        }
    }
    None
}

fn http_client(timeout: Duration) -> Result<reqwest::blocking::Client, ProviderError> {
    reqwest::blocking::Client::builder()
        .timeout(timeout)
        .connect_timeout(Duration::from_secs(15))
        .build()
        .map_err(|e| ProviderError::Other(format!("cannot build HTTP client: {e}")))
}

fn map_reqwest_error(e: &reqwest::Error) -> ProviderError {
    if e.is_timeout() {
        ProviderError::Timeout(e.to_string())
    } else if e.is_connect() {
        ProviderError::Transport(e.to_string())
    } else if let Some(status) = e.status() {
        let code = status.as_u16();
        if code == 401 || code == 403 {
            ProviderError::Auth(format!("HTTP {code}"))
        } else {
            ProviderError::Http { status: code, body: e.to_string() }
        }
    } else {
        ProviderError::Transport(e.to_string())
    }
}

fn is_cancelled(req: &CompletionRequest) -> bool {
    req.cancel.as_ref().map(|c| c.load(std::sync::atomic::Ordering::Relaxed)).unwrap_or(false)
}

/// Drain an SSE byte stream line by line, invoking `on_event` for each
/// `data:` payload (already stripped). Malformed lines never reach the
/// callback as anything but raw strings — parsers decide.
fn stream_sse_lines<R: std::io::Read>(
    reader: R,
    req: &CompletionRequest,
    on_event: &mut dyn FnMut(&str),
) -> Result<(), ProviderError> {
    let mut lines = BufReader::new(reader).lines();
    loop {
        if is_cancelled(req) {
            return Err(ProviderError::Cancelled);
        }
        match lines.next() {
            None => break,
            Some(Err(e)) => return Err(ProviderError::Transport(format!("stream read: {e}"))),
            Some(Ok(line)) => {
                if let Some(data) = line.strip_prefix("data:") {
                    on_event(data.trim());
                }
            }
        }
    }
    Ok(())
}

fn snippet(body: &str) -> String {
    // Provider error bodies can echo request fragments; keep them short.
    // (Callers also pass error text through secrets::redact in the journal.)
    body.trim().chars().take(300).collect()
}

// ─────────────────────────────────────────────────────────────────────────────
// OpenAI-compatible
// ─────────────────────────────────────────────────────────────────────────────

pub struct OpenAiCompatProvider {
    name: String,
    base_url: String,
    api_key: Option<Secret>,
    default_model: String,
    client: reqwest::blocking::Client,
}

impl OpenAiCompatProvider {
    pub fn new(base_url: impl Into<String>, default_model: impl Into<String>) -> Result<OpenAiCompatProvider, ProviderError> {
        Self::with_timeout(base_url, None, default_model, Duration::from_secs(180))
    }

    pub fn with_api_key(base_url: impl Into<String>, api_key: Secret, default_model: impl Into<String>) -> Result<OpenAiCompatProvider, ProviderError> {
        Self::with_timeout(base_url, Some(api_key), default_model, Duration::from_secs(180))
    }

    pub fn with_timeout(
        base_url: impl Into<String>,
        api_key: Option<Secret>,
        default_model: impl Into<String>,
        timeout: Duration,
    ) -> Result<OpenAiCompatProvider, ProviderError> {
        Ok(OpenAiCompatProvider {
            name: "openai-compat".into(),
            base_url: base_url.into().trim_end_matches('/').to_string(),
            api_key,
            default_model: default_model.into(),
            client: http_client(timeout)?,
        })
    }

    /// Build from environment: `OPENAI_COMPAT_BASE_URL` (default
    /// `http://localhost:3001/v1`), `OPENAI_COMPAT_API_KEY` or
    /// `OPENAI_API_KEY`, `OPENAI_COMPAT_MODEL`.
    pub fn from_env() -> Result<OpenAiCompatProvider, ProviderError> {
        let base = std::env::var("OPENAI_COMPAT_BASE_URL").unwrap_or_else(|_| "http://localhost:3001/v1".into());
        let model = std::env::var("OPENAI_COMPAT_MODEL").unwrap_or_default();
        let mut p = Self::with_timeout(base, env_api_key(&["OPENAI_COMPAT_API_KEY", "OPENAI_API_KEY"]), model, Duration::from_secs(180))?;
        p.name = "openai-compat-env".into();
        Ok(p)
    }
}

/// Pure request builder (fixture-tested).
pub fn build_openai_body(req: &CompletionRequest, model: &str) -> Value {
    let messages: Vec<Value> = req.messages.iter().map(openai_message).collect();
    let mut body = json!({
        "model": model,
        "messages": messages,
        "stream": true,
        "stream_options": {"include_usage": true},
    });
    if let Some(max) = req.max_tokens {
        body["max_tokens"] = json!(max);
    }
    if !req.tools.is_empty() {
        body["tools"] = json!(req.tools);
        body["tool_choice"] = json!("auto");
    }
    if let Some(schema) = &req.json_schema {
        // Native structured output where the endpoint supports it; the
        // complete_json repair loop remains the safety net.
        body["response_format"] = json!({
            "type": "json_schema",
            "json_schema": {"name": "structured_output", "schema": schema, "strict": false}
        });
    }
    body
}

fn openai_message(m: &Message) -> Value {
    // Assistant messages carrying ToolUse blocks become tool_calls entries.
    let tool_uses: Vec<&ContentBlock> = m.blocks.iter().filter(|b| matches!(b, ContentBlock::ToolUse { .. })).collect();
    if m.role == "tool" || m.blocks.iter().any(|b| matches!(b, ContentBlock::ToolResult { .. })) {
        let (id, content) = match m.blocks.iter().find_map(|b| match b {
            ContentBlock::ToolResult { tool_use_id, content } => Some((tool_use_id.clone(), content.clone())),
            _ => None,
        }) {
            Some(pair) => pair,
            None => (String::new(), m.content.clone()),
        };
        return json!({"role": "tool", "tool_call_id": id, "content": content});
    }
    let mut v = json!({"role": m.role});
    if !tool_uses.is_empty() {
        v["content"] = json!(m.content);
        v["tool_calls"] = Value::Array(
            tool_uses
                .iter()
                .map(|b| match b {
                    ContentBlock::ToolUse { id, name, input } => json!({
                        "id": id,
                        "type": "function",
                        "function": {"name": name, "arguments": input.to_string()}
                    }),
                    _ => unreachable!("filtered above"),
                })
                .collect(),
        );
        return v;
    }
    if m.blocks.is_empty() {
        v["content"] = json!(m.content);
    } else {
        let parts: Vec<Value> = m
            .blocks
            .iter()
            .filter_map(|b| match b {
                ContentBlock::Text { text } => Some(json!({"type": "text", "text": text})),
                ContentBlock::Image { media_type, data_base64 } => Some(json!({
                    "type": "image_url",
                    "image_url": {"url": format!("data:{media_type};base64,{data_base64}")}
                })),
                _ => None,
            })
            .collect();
        v["content"] = if parts.is_empty() { json!(m.content) } else { json!(parts) };
    }
    v
}

#[derive(Default)]
struct OpenAiStreamState {
    text: String,
    tools: BTreeMap<usize, (String, String, String)>, // idx -> (id, name, args)
    input_tokens: u64,
    output_tokens: u64,
    finish: String,
}

impl OpenAiStreamState {
    fn apply(&mut self, data: &str, on_chunk: &mut dyn FnMut(&str)) {
        if data == "[DONE]" {
            return;
        }
        let Ok(v) = serde_json::from_str::<Value>(data) else { return }; // tolerant
        if let Some(usage) = v.get("usage") {
            self.input_tokens = usage.get("prompt_tokens").and_then(Value::as_u64).unwrap_or(self.input_tokens);
            self.output_tokens = usage.get("completion_tokens").and_then(Value::as_u64).unwrap_or(self.output_tokens);
        }
        let Some(choice) = v.get("choices").and_then(Value::as_array).and_then(|a| a.first()) else { return };
        if let Some(f) = choice.get("finish_reason").and_then(Value::as_str) {
            if f != "null" {
                self.finish = f.to_string();
            }
        }
        let Some(delta) = choice.get("delta") else { return };
        if let Some(content) = delta.get("content").and_then(Value::as_str) {
            self.text.push_str(content);
            on_chunk(content);
        }
        if let Some(calls) = delta.get("tool_calls").and_then(Value::as_array) {
            for tc in calls {
                let idx = tc.get("index").and_then(Value::as_u64).unwrap_or(0) as usize;
                let e = self.tools.entry(idx).or_default();
                if let Some(id) = tc.get("id").and_then(Value::as_str) {
                    e.0.push_str(id);
                }
                if let Some(name) = tc.pointer("/function/name").and_then(Value::as_str) {
                    e.1.push_str(name);
                }
                if let Some(args) = tc.pointer("/function/arguments").and_then(Value::as_str) {
                    e.2.push_str(args);
                }
            }
        }
    }

    fn finish(self, model: &str) -> CompletionResponse {
        CompletionResponse {
            text: self.text,
            tool_calls: self
                .tools
                .into_iter()
                .map(|(_, (id, name, args))| ToolCall {
                    id: if id.is_empty() { format!("call_{name}") } else { id },
                    name,
                    args: serde_json::from_str(&args).unwrap_or(Value::Null),
                })
                .collect(),
            input_tokens: self.input_tokens,
            output_tokens: self.output_tokens,
            model: model.to_string(),
            finish_reason: if self.finish.is_empty() { "stop".into() } else { self.finish },
        }
    }
}

impl LlmProvider for OpenAiCompatProvider {
    fn name(&self) -> &str {
        &self.name
    }

    fn complete(&self, req: &CompletionRequest, on_chunk: &mut dyn FnMut(&str)) -> Result<CompletionResponse, ProviderError> {
        if is_cancelled(req) {
            return Err(ProviderError::Cancelled);
        }
        let model = if req.model.is_empty() { self.default_model.clone() } else { req.model.clone() };
        let body = build_openai_body(req, &model);
        let url = format!("{}/chat/completions", self.base_url);
        let mut request = self.client.post(&url).header("content-type", "application/json");
        if let Some(key) = &self.api_key {
            if !key.is_empty() {
                request = request.bearer_auth(key.expose());
            }
        }
        let resp = request.json(&body).send().map_err(|e| map_reqwest_error(&e))?;
        let status = resp.status();
        if !status.is_success() {
            let text = resp.text().unwrap_or_default();
            let code = status.as_u16();
            return Err(if code == 401 || code == 403 {
                ProviderError::Auth(format!("HTTP {code}: {}", snippet(&text)))
            } else {
                ProviderError::Http { status: code, body: snippet(&text) }
            });
        }
        let mut state = OpenAiStreamState::default();
        stream_sse_lines(resp, req, &mut |data| state.apply(data, on_chunk))?;
        Ok(state.finish(&model))
    }
}

// ─────────────────────────────────────────────────────────────────────────────
// Anthropic Messages (native)
// ─────────────────────────────────────────────────────────────────────────────

pub struct AnthropicProvider {
    base_url: String,
    api_key: Secret,
    default_model: String,
    max_tokens_default: u32,
    /// Mark the system block with `cache_control: ephemeral` (prompt caching).
    cache_system: bool,
    client: reqwest::blocking::Client,
}

impl AnthropicProvider {
    pub fn new(api_key: Secret, default_model: impl Into<String>) -> Result<AnthropicProvider, ProviderError> {
        Self::with_options(api_key, "https://api.anthropic.com", default_model, Duration::from_secs(180), true)
    }

    pub fn with_options(
        api_key: Secret,
        base_url: impl Into<String>,
        default_model: impl Into<String>,
        timeout: Duration,
        cache_system: bool,
    ) -> Result<AnthropicProvider, ProviderError> {
        Ok(AnthropicProvider {
            base_url: base_url.into().trim_end_matches('/').to_string(),
            api_key,
            default_model: default_model.into(),
            max_tokens_default: 4096,
            cache_system,
            client: http_client(timeout)?,
        })
    }

    /// From `ANTHROPIC_API_KEY` (and `ANTHROPIC_MODEL` / `ANTHROPIC_BASE_URL`).
    pub fn from_env() -> Result<AnthropicProvider, ProviderError> {
        let key = env_api_key(&["ANTHROPIC_API_KEY"]).ok_or_else(|| ProviderError::Auth("ANTHROPIC_API_KEY is not set".into()))?;
        let model = std::env::var("ANTHROPIC_MODEL").unwrap_or_default();
        let base = std::env::var("ANTHROPIC_BASE_URL").unwrap_or_else(|_| "https://api.anthropic.com".into());
        Self::with_options(key, base, model, Duration::from_secs(180), true)
    }

    pub fn with_cache_system(mut self, on: bool) -> AnthropicProvider {
        self.cache_system = on;
        self
    }
}

/// Pure request builder (fixture-tested). System messages fold into the
/// top-level `system` field; everything else converts block by block.
pub fn build_anthropic_body(req: &CompletionRequest, model: &str, max_tokens_default: u32, cache_system: bool) -> Value {
    let mut system_parts: Vec<Value> = Vec::new();
    let mut messages: Vec<Value> = Vec::new();
    for m in &req.messages {
        if m.role == "system" {
            if m.blocks.is_empty() {
                system_parts.push(json!({"type": "text", "text": m.content}));
            } else {
                for b in &m.blocks {
                    if let ContentBlock::Text { text } = b {
                        system_parts.push(json!({"type": "text", "text": text}));
                    }
                }
            }
            continue;
        }
        messages.push(anthropic_message(m));
    }
    let mut body = json!({
        "model": model,
        "max_tokens": req.max_tokens.unwrap_or(max_tokens_default),
        "stream": true,
        "messages": messages,
    });
    if !system_parts.is_empty() {
        if cache_system {
            if let Some(last) = system_parts.last_mut() {
                last["cache_control"] = json!({"type": "ephemeral"});
            }
        }
        body["system"] = json!(system_parts);
    }
    let mut tools: Vec<Value> = req.tools.iter().map(anthropic_tool).collect();
    if let Some(schema) = &req.json_schema {
        // Native structured output: force a synthetic tool and read its
        // input back as the JSON value (see complete()).
        tools.push(json!({
            "name": "structured_output",
            "description": "Emit the structured result object.",
            "input_schema": schema
        }));
        body["tool_choice"] = json!({"type": "tool", "name": "structured_output"});
    } else if !tools.is_empty() {
        body["tool_choice"] = json!({"type": "auto"});
    }
    if !tools.is_empty() {
        body["tools"] = json!(tools);
    }
    body
}

fn anthropic_tool(t: &Value) -> Value {
    if t.get("input_schema").is_some() {
        return t.clone(); // already Anthropic-shaped
    }
    let f = t.get("function").unwrap_or(t);
    json!({
        "name": f.get("name").and_then(Value::as_str).unwrap_or("tool"),
        "description": f.get("description").and_then(Value::as_str).unwrap_or(""),
        "input_schema": f.get("parameters").cloned().unwrap_or_else(|| json!({"type": "object"}))
    })
}

fn anthropic_message(m: &Message) -> Value {
    let role = if m.role == "tool" { "user" } else { m.role.as_str() };
    if m.blocks.is_empty() {
        return json!({"role": role, "content": m.content});
    }
    let blocks: Vec<Value> = m
        .blocks
        .iter()
        .map(|b| match b {
            ContentBlock::Text { text } => json!({"type": "text", "text": text}),
            ContentBlock::Image { media_type, data_base64 } => json!({
                "type": "image",
                "source": {"type": "base64", "media_type": media_type, "data": data_base64}
            }),
            ContentBlock::ToolUse { id, name, input } => json!({
                "type": "tool_use", "id": id, "name": name, "input": input
            }),
            ContentBlock::ToolResult { tool_use_id, content } => json!({
                "type": "tool_result", "tool_use_id": tool_use_id, "content": content
            }),
        })
        .collect();
    json!({"role": role, "content": blocks})
}

#[derive(Default)]
struct AnthropicStreamState {
    text: String,
    tools: BTreeMap<usize, ToolCall>,
    tool_json: BTreeMap<usize, String>,
    input_tokens: u64,
    output_tokens: u64,
    finish: String,
    error: Option<ProviderError>,
}

impl AnthropicStreamState {
    fn apply(&mut self, data: &str, on_chunk: &mut dyn FnMut(&str)) {
        let Ok(v) = serde_json::from_str::<Value>(data) else { return }; // tolerant
        let Some(kind) = v.get("type").and_then(Value::as_str) else { return };
        match kind {
            "message_start" => {
                if let Some(u) = v.pointer("/message/usage") {
                    self.input_tokens = u.get("input_tokens").and_then(Value::as_u64).unwrap_or(self.input_tokens);
                    self.output_tokens = u.get("output_tokens").and_then(Value::as_u64).unwrap_or(self.output_tokens);
                }
            }
            "content_block_start" => {
                let idx = v.get("index").and_then(Value::as_u64).unwrap_or(0) as usize;
                if let Some(cb) = v.get("content_block") {
                    if cb.get("type").and_then(Value::as_str) == Some("tool_use") {
                        self.tools.insert(
                            idx,
                            ToolCall {
                                id: cb.get("id").and_then(Value::as_str).unwrap_or("").to_string(),
                                name: cb.get("name").and_then(Value::as_str).unwrap_or("").to_string(),
                                args: Value::Null,
                            },
                        );
                        self.tool_json.insert(idx, String::new());
                    }
                }
            }
            "content_block_delta" => {
                let idx = v.get("index").and_then(Value::as_u64).unwrap_or(0) as usize;
                if let Some(delta) = v.get("delta") {
                    match delta.get("type").and_then(Value::as_str) {
                        Some("text_delta") => {
                            if let Some(t) = delta.get("text").and_then(Value::as_str) {
                                self.text.push_str(t);
                                on_chunk(t);
                            }
                        }
                        Some("input_json_delta") => {
                            if let Some(partial) = delta.get("partial_json").and_then(Value::as_str) {
                                self.tool_json.entry(idx).or_default().push_str(partial);
                            }
                        }
                        _ => {}
                    }
                }
            }
            "message_delta" => {
                if let Some(u) = v.get("usage") {
                    self.output_tokens = u.get("output_tokens").and_then(Value::as_u64).unwrap_or(self.output_tokens);
                }
                if let Some(stop) = v.pointer("/delta/stop_reason").and_then(Value::as_str) {
                    self.finish = match stop {
                        "tool_use" => "tool_calls".into(),
                        "end_turn" => "stop".into(),
                        other => other.to_string(),
                    };
                }
            }
            "error" => {
                let msg = v.pointer("/error/message").and_then(Value::as_str).unwrap_or("provider error").to_string();
                self.error = Some(ProviderError::Other(format!("anthropic error: {}", snippet(&msg))));
            }
            _ => {} // ping and friends: ignore
        }
    }

    fn finish(self, model: &str) -> Result<CompletionResponse, ProviderError> {
        if let Some(e) = self.error {
            return Err(e);
        }
        let mut text = self.text.clone();
        let mut tool_calls: Vec<ToolCall> = Vec::new();
        for (idx, mut call) in self.tools {
            let raw = self.tool_json.get(&idx).cloned().unwrap_or_default();
            call.args = if raw.trim().is_empty() {
                json!({})
            } else {
                serde_json::from_str(&raw).unwrap_or(Value::Null)
            };
            // Native structured output arrives as this tool's input.
            if call.name == "structured_output" {
                text = call.args.to_string();
            } else {
                tool_calls.push(call);
            }
        }
        Ok(CompletionResponse {
            text,
            tool_calls,
            input_tokens: self.input_tokens,
            output_tokens: self.output_tokens,
            model: model.to_string(),
            finish_reason: if self.finish.is_empty() { "stop".into() } else { self.finish },
        })
    }
}

impl LlmProvider for AnthropicProvider {
    fn name(&self) -> &str {
        "anthropic"
    }

    fn complete(&self, req: &CompletionRequest, on_chunk: &mut dyn FnMut(&str)) -> Result<CompletionResponse, ProviderError> {
        if is_cancelled(req) {
            return Err(ProviderError::Cancelled);
        }
        let model = if req.model.is_empty() { self.default_model.clone() } else { req.model.clone() };
        if model.is_empty() {
            return Err(ProviderError::Other("anthropic: no model configured (request and provider default are empty)".into()));
        }
        let body = build_anthropic_body(req, &model, self.max_tokens_default, self.cache_system);
        let url = format!("{}/v1/messages", self.base_url);
        let resp = self
            .client
            .post(&url)
            .header("x-api-key", self.api_key.expose())
            .header("anthropic-version", "2023-06-01")
            .header("content-type", "application/json")
            .json(&body)
            .send()
            .map_err(|e| map_reqwest_error(&e))?;
        let status = resp.status();
        if !status.is_success() {
            let text = resp.text().unwrap_or_default();
            let code = status.as_u16();
            return Err(if code == 401 || code == 403 {
                ProviderError::Auth(format!("HTTP {code}: {}", snippet(&text)))
            } else {
                ProviderError::Http { status: code, body: snippet(&text) }
            });
        }
        // Anthropic SSE interleaves `event:` lines with `data:` lines; the
        // data payloads carry their own `type`, which is what we parse.
        let mut state = AnthropicStreamState::default();
        stream_sse_lines(resp, req, &mut |data| state.apply(data, on_chunk))?;
        state.finish(&model)
    }
}

// ─────────────────────────────────────────────────────────────────────────────
// Tests — fixture-driven, no network, no secrets
// ─────────────────────────────────────────────────────────────────────────────

#[cfg(test)]
mod tests {
    use super::*;
    use crate::provider::Message;

    fn req_with(messages: Vec<Message>, tools: Vec<Value>, schema: Option<Value>) -> CompletionRequest {
        CompletionRequest {
            model: "m".into(),
            messages,
            tools,
            json_schema: schema,
            max_tokens: None,
            cancel: None,
        }
    }

    const OPENAI_SSE: &str = include_str!("../tests/fixtures/openai_stream.sse");
    const ANTHROPIC_SSE: &str = include_str!("../tests/fixtures/anthropic_stream.sse");

    #[test]
    fn openai_body_uses_request_model_verbatim_and_native_schema_mode() {
        // Router alias "auto" must pass through untouched: no hardcoded model.
        let req = req_with(vec![Message::user("hi")], vec![], Some(json!({"type": "object"})));
        let body = build_openai_body(&req, "auto");
        assert_eq!(body["model"], "auto");
        assert_eq!(body["stream"], true);
        assert_eq!(body["response_format"]["type"], "json_schema");
    }

    #[test]
    fn openai_sse_fixture_parses_text_tools_usage_and_tolerates_junk() {
        let mut state = OpenAiStreamState::default();
        let mut seen = String::new();
        for line in OPENAI_SSE.lines() {
            if let Some(d) = line.strip_prefix("data:") {
                state.apply(d.trim(), &mut |c| seen.push_str(c));
            }
        }
        let r = state.finish("m");
        assert_eq!(r.text, "Hello world");
        assert_eq!(seen, "Hello world");
        assert_eq!(r.tool_calls.len(), 1);
        assert_eq!(r.tool_calls[0].name, "fs_read");
        assert_eq!(r.tool_calls[0].args["path"], "a.txt", "fixture args accumulated: {:?}", r.tool_calls[0].args);
        assert_eq!(r.input_tokens, 42);
        assert_eq!(r.output_tokens, 7);
    }

    #[test]
    fn anthropic_body_splits_system_caches_and_converts_tools() {
        let tools = vec![json!({"type": "function", "function": {"name": "fs_read", "description": "read", "parameters": {"type": "object"}}})];
        let req = req_with(
            vec![Message::system("Be brief."), Message::user_with_image("what is this?", "image/png", "QUJD")],
            tools,
            None,
        );
        let body = build_anthropic_body(&req, "claude-test", 4096, true);
        assert_eq!(body["max_tokens"], 4096);
        assert_eq!(body["system"][0]["text"], "Be brief.");
        assert_eq!(body["system"][0]["cache_control"]["type"], "ephemeral");
        assert_eq!(body["messages"][0]["content"][1]["type"], "image");
        assert_eq!(body["messages"][0]["content"][1]["source"]["media_type"], "image/png");
        assert_eq!(body["tools"][0]["name"], "fs_read");
        assert_eq!(body["tools"][0]["input_schema"]["type"], "object");
    }

    #[test]
    fn anthropic_sse_fixture_parses_text_tool_use_and_usage() {
        let mut state = AnthropicStreamState::default();
        let mut seen = String::new();
        for line in ANTHROPIC_SSE.lines() {
            if let Some(d) = line.strip_prefix("data:") {
                state.apply(d.trim(), &mut |c| seen.push_str(c));
            }
        }
        let r = state.finish("m").unwrap();
        assert_eq!(r.text, "Checking.");
        assert_eq!(seen, "Checking.");
        assert_eq!(r.tool_calls.len(), 1);
        assert_eq!(r.tool_calls[0].id, "toolu_1");
        assert_eq!(r.tool_calls[0].args["path"], "b.txt");
        assert_eq!(r.input_tokens, 99);
        assert_eq!(r.output_tokens, 12);
        assert_eq!(r.finish_reason, "tool_calls");
    }

    #[test]
    fn anthropic_structured_output_arrives_as_tool_input() {
        let req = req_with(vec![Message::user("give json")], vec![], Some(json!({"type": "object", "properties": {"n": {"type": "integer"}}})));
        let body = build_anthropic_body(&req, "m", 1024, false);
        assert_eq!(body["tool_choice"]["name"], "structured_output");
        let mut state = AnthropicStreamState::default();
        state.apply(r#"{"type":"content_block_start","index":0,"content_block":{"type":"tool_use","id":"t1","name":"structured_output"}}"#, &mut |_| {});
        state.apply(r#"{"type":"content_block_delta","index":0,"delta":{"type":"input_json_delta","partial_json":"{\"n\": 3}"}}"#, &mut |_| {});
        let r = state.finish("m").unwrap();
        assert_eq!(r.text, "{\"n\":3}");
        assert!(r.tool_calls.is_empty());
    }

    #[test]
    fn malformed_sse_lines_never_panic() {
        let mut s1 = OpenAiStreamState::default();
        s1.apply("not json {{", &mut |_| {});
        s1.apply("{\"choices\":[{\"delta\":null}]}", &mut |_| {});
        let mut s2 = AnthropicStreamState::default();
        s2.apply("{broken", &mut |_| {});
        s2.apply(r#"{"type":"error","error":{"message":"overloaded"}}"#, &mut |_| {});
        assert!(s2.finish("m").is_err());
    }

    #[test]
    fn retryable_classification_by_kind() {
        assert!(is_retryable_kind(&ProviderError::Http { status: 429, body: String::new() }));
        assert!(is_retryable_kind(&ProviderError::Http { status: 503, body: String::new() }));
        assert!(!is_retryable_kind(&ProviderError::Http { status: 400, body: String::new() }));
        assert!(!is_retryable_kind(&ProviderError::Auth("no".into())));
        assert!(is_retryable_kind(&ProviderError::Timeout("slow".into())));
    }

    fn is_retryable_kind(e: &ProviderError) -> bool {
        crate::provider::is_retryable(e)
    }

    #[test]
    fn price_table_loads_and_unknown_models_fall_back_flagged() {
        let ledger = crate::provider::CostLedger::new()
            .prices_from_json(r#"{"claude-test": {"input": 30000, "output": 150000}}"#)
            .unwrap();
        let (cost, estimated) = ledger.estimate_cost("claude-test", 1_000_000, 100_000);
        assert_eq!(cost, 30_000 + 15_000);
        assert!(!estimated);
        let (_, estimated2) = ledger.estimate_cost("nope", 10, 10);
        assert!(estimated2);
        assert!(crate::provider::CostLedger::new().prices_from_json(r#"{"x": {"input": 1}}"#).is_err());
    }
}
