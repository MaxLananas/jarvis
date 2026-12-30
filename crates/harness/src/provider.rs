//! Multi-LLM provider layer.
//!
//! One synchronous trait (`LlmProvider`) is the seam: the desktop app's
//! reqwest streaming client (`crates/jarvis/src/providers.rs`) and this
//! crate's `HttpProvider` both speak OpenAI-compatible chat completions
//! behind it, and evals use `FakeProvider`. Around the trait sit the four
//! policies an autonomous loop cannot do without:
//!
//! - **retry/backoff** (`RetryProvider`) — only transient-looking failures
//!   are retried ("429", "timeout", "connection", 5xx), with recorded,
//!   injectable sleeps so tests never wait;
//! - **structured output** (`complete_json`) — parse + schema-validate +
//!   bounded repair turns against the SAME provider;
//! - **cost accounting** (`CostLedger`) — tokens and millicents per run,
//!   persisted to disk, unknown models estimated and flagged as such;
//! - **routing** (`ModelRouter`) — a cheap model for subtasks/titles/
//!   summaries, the main model for plans and answers, an optional distinct
//!   verifier model.
//!
//! ponytail: `HttpProvider` speaks plain `http://` (localhost runtimes:
//! Ollama, LM Studio) over `std::net`. HTTPS lives in the desktop stack
//! (reqwest/rustls) — reimplementing TLS here would be the opposite of the
//! ladder. Ceiling: lift by adding a reqwest-backed provider behind this
//! same trait when the harness runs outside localhost.

use crate::clock::Clock;
use crate::schema;
use crate::tools::ToolCall;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::{BTreeMap, VecDeque};
use std::io::{BufRead, BufReader, Read, Write};
use std::path::PathBuf;
use std::sync::atomic::AtomicBool;
use std::sync::{Arc, Mutex};
use std::time::Duration;

// ─────────────────────────────────────────────────────────────────────────────
// Wire types
// ─────────────────────────────────────────────────────────────────────────────

/// Typed provider failures. The string form keeps the markers the retry
/// policy and the UI rely on (`HTTP 429`, `timeout`, …); the enum keeps the
/// *kind* available to callers that need to branch on it.
#[derive(Clone, Debug, PartialEq)]
pub enum ProviderError {
    /// Network-level failure (DNS, connect, reset).
    Transport(String),
    /// The call exceeded its deadline.
    Timeout(String),
    /// The provider answered with an HTTP error status.
    Http { status: u16, body: String },
    /// Authentication/authorization refusal (401/403).
    Auth(String),
    /// The reply could not be parsed into the expected shape.
    Parse(String),
    /// Cancelled by the caller.
    Cancelled,
    /// Anything else, already formatted.
    Other(String),
}

impl std::fmt::Display for ProviderError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            ProviderError::Transport(m) => write!(f, "connection error: {m}"),
            ProviderError::Timeout(m) => write!(f, "timeout: {m}"),
            ProviderError::Http { status, body } => write!(f, "HTTP {status}: {body}"),
            ProviderError::Auth(m) => write!(f, "HTTP 401 authentication failed: {m}"),
            ProviderError::Parse(m) => write!(f, "parse error: {m}"),
            ProviderError::Cancelled => write!(f, "cancelled"),
            ProviderError::Other(m) => write!(f, "{m}"),
        }
    }
}

impl std::error::Error for ProviderError {}

impl From<String> for ProviderError {
    fn from(m: String) -> ProviderError {
        ProviderError::Other(m)
    }
}

impl From<&str> for ProviderError {
    fn from(m: &str) -> ProviderError {
        ProviderError::Other(m.to_string())
    }
}

/// One content block of a message. Text is the common case; Image exists
/// for the Anthropic vision endpoint (`image` blocks) and converts to an
/// OpenAI `image_url` data URI on OpenAI-compatible routes.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum ContentBlock {
    Text { text: String },
    Image { media_type: String, data_base64: String },
    /// Assistant tool invocation (Anthropic `tool_use` block; converts to an
    /// OpenAI assistant `tool_calls` entry).
    ToolUse { id: String, name: String, input: Value },
    /// Tool result fed back to the model (Anthropic `tool_result` block in a
    /// user message; OpenAI `role: "tool"` message, id in `tool_use_id`).
    ToolResult { tool_use_id: String, content: String },
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Message {
    pub role: String,
    pub content: String,
    /// Structured blocks (vision). Empty for plain text messages; providers
    /// that support blocks prefer them over `content` when present.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub blocks: Vec<ContentBlock>,
}

impl Message {
    pub fn system(content: impl Into<String>) -> Message {
        Message { role: "system".into(), content: content.into(), blocks: Vec::new() }
    }
    pub fn user(content: impl Into<String>) -> Message {
        Message { role: "user".into(), content: content.into(), blocks: Vec::new() }
    }
    pub fn assistant(content: impl Into<String>) -> Message {
        Message { role: "assistant".into(), content: content.into(), blocks: Vec::new() }
    }
    /// A message carrying image blocks plus a text instruction.
    pub fn user_with_image(text: impl Into<String>, media_type: impl Into<String>, data_base64: impl Into<String>) -> Message {
        let text = text.into();
        Message {
            role: "user".into(),
            content: text.clone(),
            blocks: vec![
                ContentBlock::Text { text },
                ContentBlock::Image { media_type: media_type.into(), data_base64: data_base64.into() },
            ],
        }
    }
    /// All text the message carries (content plus text blocks), for
    /// token estimation and providers without block support.
    pub fn plain_text(&self) -> String {
        let mut out = self.content.clone();
        for b in &self.blocks {
            if let ContentBlock::Text { text } = b {
                if !out.contains(text.as_str()) {
                    out.push_str(text);
                }
            }
        }
        out
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct CompletionRequest {
    pub model: String,
    pub messages: Vec<Message>,
    /// Tool schemas in provider wire format (`Registry::schemas_json`).
    #[serde(default)]
    pub tools: Vec<Value>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub json_schema: Option<Value>,
    /// Output token cap where the provider supports one (required by
    /// Anthropic; a hint elsewhere).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max_tokens: Option<u32>,
    /// Cooperative cancellation: streaming providers check it between
    /// deltas/tokens and abort with `ProviderError::Cancelled`.
    #[serde(skip)]
    pub cancel: Option<Arc<AtomicBool>>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct CompletionResponse {
    pub text: String,
    #[serde(default)]
    pub tool_calls: Vec<ToolCall>,
    pub input_tokens: u64,
    pub output_tokens: u64,
    pub model: String,
    #[serde(default = "default_finish")]
    pub finish_reason: String,
}

fn default_finish() -> String {
    "stop".into()
}

impl CompletionResponse {
    pub fn text_only(text: impl Into<String>, model: impl Into<String>) -> CompletionResponse {
        let text = text.into();
        let out = estimate_tokens(&text);
        CompletionResponse {
            text: text.clone(),
            tool_calls: Vec::new(),
            input_tokens: 0,
            output_tokens: out,
            model: model.into(),
            finish_reason: "stop".into(),
        }
    }
}

/// Rough token estimate for text with no reported usage (chars/4, the usual
/// heuristic). Only used when a provider does not report real counts.
pub fn estimate_tokens(text: &str) -> u64 {
    ((text.chars().count() as u64) + 3) / 4
}

/// The provider seam. `on_chunk` receives streamed text deltas as they
/// arrive; providers without streaming call it once with the full text.
pub trait LlmProvider: Send + Sync {
    fn name(&self) -> &str;
    fn complete(
        &self,
        req: &CompletionRequest,
        on_chunk: &mut dyn FnMut(&str),
    ) -> Result<CompletionResponse, ProviderError>;
}

// ─────────────────────────────────────────────────────────────────────────────
// FakeProvider — scripted, deterministic, the eval backbone
// ─────────────────────────────────────────────────────────────────────────────

/// A provider that plays back a fixed script. Records every request so
/// tests and evals can assert what *would* have been sent. Optionally
/// advances a fake clock per call (eval timing) and splits streamed text
/// into N chunks.
pub struct FakeProvider {
    name: String,
    script: Mutex<VecDeque<Result<CompletionResponse, ProviderError>>>,
    requests: Mutex<Vec<CompletionRequest>>,
    stream_chunks: usize,
    on_call: Option<Arc<dyn Fn() + Send + Sync>>,
}

impl FakeProvider {
    pub fn new(responses: Vec<CompletionResponse>) -> FakeProvider {
        FakeProvider {
            name: "fake".into(),
            script: Mutex::new(responses.into_iter().map(Ok).collect()),
            requests: Mutex::new(Vec::new()),
            stream_chunks: 1,
            on_call: None,
        }
    }

    /// Fail `times` times with `error`, then play `responses`.
    pub fn failing_then(times: usize, error: &str, responses: Vec<CompletionResponse>) -> FakeProvider {
        let mut script: VecDeque<Result<CompletionResponse, ProviderError>> =
            (0..times).map(|_| Err(ProviderError::Other(error.to_string()))).collect();
        script.extend(responses.into_iter().map(Ok));
        FakeProvider {
            name: "fake".into(),
            script: Mutex::new(script),
            requests: Mutex::new(Vec::new()),
            stream_chunks: 1,
            on_call: None,
        }
    }

    pub fn stream_chunks(mut self, n: usize) -> FakeProvider {
        self.stream_chunks = n.max(1);
        self
    }

    /// Run `f` on every call (evals use it to advance a `FakeClock`).
    pub fn on_call(mut self, f: Arc<dyn Fn() + Send + Sync>) -> FakeProvider {
        self.on_call = Some(f);
        self
    }

    pub fn requests(&self) -> Vec<CompletionRequest> {
        self.requests.lock().expect("requests poisoned").clone()
    }

    pub fn call_count(&self) -> usize {
        self.requests.lock().expect("requests poisoned").len()
    }
}

impl LlmProvider for FakeProvider {
    fn name(&self) -> &str {
        &self.name
    }

    fn complete(
        &self,
        req: &CompletionRequest,
        on_chunk: &mut dyn FnMut(&str),
    ) -> Result<CompletionResponse, ProviderError> {
        self.requests.lock().expect("requests poisoned").push(req.clone());
        if let Some(f) = &self.on_call {
            f();
        }
        let next = self
            .script
            .lock()
            .expect("script poisoned")
            .pop_front()
            .ok_or_else(|| ProviderError::Other("fake provider script exhausted".into()))?;
        let mut resp = next?;
        if resp.model.is_empty() {
            resp.model = req.model.clone();
        }
        if resp.input_tokens == 0 {
            resp.input_tokens = req.messages.iter().map(|m| estimate_tokens(&m.plain_text())).sum();
        }
        if !resp.text.is_empty() {
            let chunks = self.stream_chunks;
            if chunks <= 1 {
                on_chunk(&resp.text);
            } else {
                let step = (resp.text.len() + chunks - 1) / chunks;
                let mut i = 0;
                while i < resp.text.len() {
                    let end = (i + step).min(resp.text.len());
                    let mut e = end;
                    while e > i && !resp.text.is_char_boundary(e) {
                        e -= 1;
                    }
                    if e == i {
                        e = end;
                    }
                    on_chunk(&resp.text[i..e]);
                    i = e;
                }
            }
        }
        Ok(resp)
    }
}

// ─────────────────────────────────────────────────────────────────────────────
// Retry with backoff (recorded sleeps)
// ─────────────────────────────────────────────────────────────────────────────

pub trait Sleeper: Send + Sync {
    fn sleep_ms(&self, ms: u64);
}

pub struct RealSleeper;
impl Sleeper for RealSleeper {
    fn sleep_ms(&self, ms: u64) {
        std::thread::sleep(Duration::from_millis(ms));
    }
}

/// A sleeper that only records. Tests assert the backoff *schedule* without
/// waiting for it — the schedule is the behaviour under test.
pub struct RecordingSleeper {
    pub delays: Mutex<Vec<u64>>,
}

impl RecordingSleeper {
    pub fn new() -> RecordingSleeper {
        RecordingSleeper { delays: Mutex::new(Vec::new()) }
    }
}

impl Sleeper for RecordingSleeper {
    fn sleep_ms(&self, ms: u64) {
        self.delays.lock().expect("delays poisoned").push(ms);
    }
}

#[derive(Clone, Debug)]
pub struct RetryPolicy {
    pub max_attempts: usize,
    pub base_delay_ms: u64,
    /// Delay multiplier per attempt (2.0 = classic exponential backoff).
    pub factor: f64,
    /// Random extra milliseconds added to each backoff, drawn from a
    /// caller-seeded `JitterRng` (0 = deterministic schedule).
    pub jitter_ms: u64,
}

impl RetryPolicy {
    pub fn exponential(max_attempts: usize, base_delay_ms: u64) -> RetryPolicy {
        RetryPolicy { max_attempts: max_attempts.max(1), base_delay_ms, factor: 2.0, jitter_ms: 0 }
    }

    pub fn with_jitter(mut self, jitter_ms: u64) -> RetryPolicy {
        self.jitter_ms = jitter_ms;
        self
    }

    pub fn delay_for(&self, attempt: usize) -> u64 {
        (self.base_delay_ms as f64 * self.factor.powi(attempt as i32)) as u64
    }

    pub fn delay_with_jitter(&self, attempt: usize, rng: &mut JitterRng) -> u64 {
        self.delay_for(attempt) + rng.below(self.jitter_ms + 1)
    }
}

/// Only transient failures retry: rate limits, timeouts, connection
/// resets, 5xx. A programming error ("invalid arguments") fails at once —
/// retrying it would burn the budget proving the same thing.
pub fn is_retryable(error: &ProviderError) -> bool {
    match error {
        ProviderError::Timeout(_) | ProviderError::Transport(_) => true,
        ProviderError::Http { status, .. } => *status == 429 || *status >= 500,
        ProviderError::Parse(_) | ProviderError::Auth(_) | ProviderError::Cancelled => false,
        ProviderError::Other(m) => {
            let e = m.to_lowercase();
            ["429", "timeout", "timed out", "connection", "rate limit", "temporarily", "reset", "502", "503", "504", "500"]
                .iter()
                .any(|m| e.contains(m))
        }
    }
}

/// Tiny deterministic PRNG (xorshift64) for backoff jitter. Seeded per
/// provider from the call count/clock by callers; tests seed it directly
/// so the jitter schedule is reproducible. ponytail: full jitter needs no
/// crypto-grade randomness — it needs decorrelation between clients.
#[derive(Clone, Debug)]
pub struct JitterRng(u64);

impl JitterRng {
    pub fn new(seed: u64) -> JitterRng {
        JitterRng(if seed == 0 { 0x9E37_79B9_7F4A_7C15 } else { seed })
    }

    pub fn next_u64(&mut self) -> u64 {
        let mut x = self.0;
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        self.0 = x;
        x
    }

    /// Jitter in `[0, bound)`.
    pub fn below(&mut self, bound: u64) -> u64 {
        if bound == 0 {
            return 0;
        }
        self.next_u64() % bound
    }
}

pub struct RetryProvider {
    inner: std::sync::Arc<dyn LlmProvider>,
    policy: RetryPolicy,
    sleeper: std::sync::Arc<dyn Sleeper>,
    jitter: Mutex<JitterRng>,
}

impl RetryProvider {
    pub fn new(inner: std::sync::Arc<dyn LlmProvider>, policy: RetryPolicy) -> RetryProvider {
        RetryProvider { inner, policy, sleeper: std::sync::Arc::new(RealSleeper), jitter: Mutex::new(JitterRng::new(0xC0FFEE)) }
    }

    pub fn with_sleeper(
        inner: std::sync::Arc<dyn LlmProvider>,
        policy: RetryPolicy,
        sleeper: std::sync::Arc<dyn Sleeper>,
    ) -> RetryProvider {
        RetryProvider { inner, policy, sleeper, jitter: Mutex::new(JitterRng::new(0xC0FFEE)) }
    }
}

impl LlmProvider for RetryProvider {
    fn name(&self) -> &str {
        self.inner.name()
    }

    fn complete(
        &self,
        req: &CompletionRequest,
        on_chunk: &mut dyn FnMut(&str),
    ) -> Result<CompletionResponse, ProviderError> {
        let mut last_err = ProviderError::Other("no attempt made".into());
        for attempt in 0..self.policy.max_attempts {
            match self.inner.complete(req, on_chunk) {
                Ok(r) => return Ok(r),
                Err(e) => {
                    last_err = e;
                    let last = attempt + 1 >= self.policy.max_attempts;
                    if last || !is_retryable(&last_err) {
                        break;
                    }
                    let delay = {
                        let mut rng = self.jitter.lock().expect("jitter poisoned");
                        self.policy.delay_with_jitter(attempt, &mut rng)
                    };
                    self.sleeper.sleep_ms(delay);
                }
            }
        }
        Err(last_err)
    }
}

// ─────────────────────────────────────────────────────────────────────────────
// Structured output: parse, validate, bounded repair
// ─────────────────────────────────────────────────────────────────────────────

fn strip_fences(text: &str) -> &str {
    let t = text.trim();
    let t = t.strip_prefix("```json").or_else(|| t.strip_prefix("```")).unwrap_or(t);
    t.trim_end_matches("```").trim()
}

/// Ask for JSON matching `json_schema`; on a parse or schema failure, send
/// the error back for up to `max_repairs` repair turns. Returns the parsed
/// value. This is the loop SWE-agent/OpenHands-style harnesses rely on for
/// machine-readable sub-results (idea only; clean implementation here).
pub fn complete_json(
    provider: &dyn LlmProvider,
    req: &mut CompletionRequest,
    json_schema: &Value,
    max_repairs: usize,
) -> Result<Value, ProviderError> {
    req.json_schema = Some(json_schema.clone());
    let mut last_error = String::new();
    for repair in 0..=max_repairs {
        let resp = provider.complete(req, &mut |_| {})?;
        let raw = strip_fences(&resp.text);
        match serde_json::from_str::<Value>(raw) {
            Ok(value) => match schema::validate(&value, json_schema) {
                Ok(()) => return Ok(value),
                Err(e) => last_error = e,
            },
            Err(e) => last_error = format!("invalid JSON: {e}"),
        }
        if repair < max_repairs {
            req.messages.push(Message::assistant(resp.text.clone()));
            req.messages.push(Message::user(format!(
                "That reply did not match the required schema: {last_error}. Reply with ONLY the corrected JSON value, no prose."
            )));
        }
    }
    Err(ProviderError::Parse(format!(
        "structured output failed after {max_repairs} repair(s): {last_error}"
    )))
}

// ─────────────────────────────────────────────────────────────────────────────
// Cost ledger: tokens + money per run, persisted
// ─────────────────────────────────────────────────────────────────────────────

/// Price of one model in millicents (1/1000 of a cent) per 1M tokens, so
/// $0.15/1M input = 15_000. Integer money, no float drift.
#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq)]
pub struct ModelPrice {
    pub input_millicents_per_1m: i64,
    pub output_millicents_per_1m: i64,
}

#[derive(Clone, Debug, Serialize, Deserialize, Default, PartialEq)]
pub struct RunUsage {
    pub input_tokens: u64,
    pub output_tokens: u64,
    pub cost_millicents: i64,
    pub calls: u64,
    pub estimated_calls: u64,
    #[serde(default)]
    pub by_model: BTreeMap<String, ModelUsage>,
}

#[derive(Clone, Debug, Serialize, Deserialize, Default, PartialEq)]
pub struct ModelUsage {
    pub input_tokens: u64,
    pub output_tokens: u64,
    pub cost_millicents: i64,
    pub calls: u64,
}

/// Append-aware ledger persisted as one JSON document. Saving is
/// write-temp-then-rename so a crash never leaves half a ledger.
pub struct CostLedger {
    path: Option<PathBuf>,
    prices: BTreeMap<String, ModelPrice>,
    /// Price applied to unknown models; their usage is flagged estimated
    /// because the number is a guess wearing a uniform.
    fallback: ModelPrice,
    runs: Mutex<BTreeMap<String, RunUsage>>,
}

impl CostLedger {
    pub fn new() -> CostLedger {
        CostLedger {
            path: None,
            prices: BTreeMap::new(),
            fallback: ModelPrice { input_millicents_per_1m: 150_000, output_millicents_per_1m: 600_000 }, // $1.50/$6.00 per 1M
            runs: Mutex::new(BTreeMap::new()),
        }
    }

    pub fn with_path(mut self, path: PathBuf) -> Result<CostLedger, String> {
        if path.exists() {
            let text = std::fs::read_to_string(&path).map_err(|e| format!("{} unreadable: {e}", path.display()))?;
            let runs: BTreeMap<String, RunUsage> =
                serde_json::from_str(&text).map_err(|e| format!("ledger {} corrupt: {e}", path.display()))?;
            *self.runs.lock().expect("ledger poisoned") = runs;
        }
        self.path = Some(path);
        Ok(self)
    }

    /// Load a price table from JSON: `{ "model": {"input": 15000, "output": 60000} }`
    /// (millicents per 1M tokens). Unknown shapes are refused whole rather
    /// than half-applied — a half-priced ledger lies politely.
    pub fn prices_from_json(mut self, text: &str) -> Result<CostLedger, String> {
        let raw: BTreeMap<String, Value> =
            serde_json::from_str(text).map_err(|e| format!("price table JSON: {e}"))?;
        for (model, v) in &raw {
            let inp = v.get("input").and_then(Value::as_i64).ok_or_else(|| format!("price for {model}: missing integer input"))?;
            let out = v.get("output").and_then(Value::as_i64).ok_or_else(|| format!("price for {model}: missing integer output"))?;
            self.prices.insert(model.clone(), ModelPrice { input_millicents_per_1m: inp, output_millicents_per_1m: out });
        }
        Ok(self)
    }

    /// Estimate the cost of a hypothetical call without recording it
    /// (team-budget reservations use this). Second value: priced by the
    /// fallback table because the model is unknown.
    pub fn estimate_cost(&self, model: &str, input: u64, output: u64) -> (i64, bool) {
        self.cost_of(model, input, output)
    }

    pub fn price(mut self, model: &str, price: ModelPrice) -> CostLedger {
        self.prices.insert(model.to_string(), price);
        self
    }

    pub fn fallback_price(mut self, price: ModelPrice) -> CostLedger {
        self.fallback = price;
        self
    }

    fn cost_of(&self, model: &str, input: u64, output: u64) -> (i64, bool) {
        match self.prices.get(model) {
            Some(p) => (
                ((input as i64 * p.input_millicents_per_1m) + (output as i64 * p.output_millicents_per_1m)) / 1_000_000,
                false,
            ),
            None => (
                ((input as i64 * self.fallback.input_millicents_per_1m)
                    + (output as i64 * self.fallback.output_millicents_per_1m))
                    / 1_000_000,
                true,
            ),
        }
    }

    pub fn record(&self, run_id: &str, resp: &CompletionResponse) {
        let (cost, estimated) = self.cost_of(&resp.model, resp.input_tokens, resp.output_tokens);
        let mut runs = self.runs.lock().expect("ledger poisoned");
        let run = runs.entry(run_id.to_string()).or_default();
        run.input_tokens += resp.input_tokens;
        run.output_tokens += resp.output_tokens;
        run.cost_millicents += cost;
        run.calls += 1;
        if estimated {
            run.estimated_calls += 1;
        }
        let m = run.by_model.entry(resp.model.clone()).or_default();
        m.input_tokens += resp.input_tokens;
        m.output_tokens += resp.output_tokens;
        m.cost_millicents += cost;
        m.calls += 1;
    }

    pub fn usage(&self, run_id: &str) -> RunUsage {
        self.runs.lock().expect("ledger poisoned").get(run_id).cloned().unwrap_or_default()
    }

    pub fn total_cost_millicents(&self) -> i64 {
        self.runs.lock().expect("ledger poisoned").values().map(|r| r.cost_millicents).sum()
    }

    pub fn save(&self) -> Result<(), String> {
        let Some(path) = &self.path else { return Ok(()) };
        let runs = self.runs.lock().expect("ledger poisoned").clone();
        let text = serde_json::to_string_pretty(&runs).map_err(|e| e.to_string())?;
        let tmp = path.with_extension("tmp");
        std::fs::write(&tmp, text).map_err(|e| format!("cannot write {}: {e}", tmp.display()))?;
        std::fs::rename(&tmp, path).map_err(|e| format!("cannot rename into {}: {e}", path.display()))
    }
}

impl Default for CostLedger {
    fn default() -> CostLedger {
        CostLedger::new()
    }
}

// ─────────────────────────────────────────────────────────────────────────────
// Routing: the right model per task kind
// ─────────────────────────────────────────────────────────────────────────────

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TaskKind {
    /// Decompose a goal into steps — judgement-heavy, main model.
    Plan,
    /// The actual work conversation.
    Main,
    /// Bounded sub-agent work — cheap model by default.
    Subtask,
    /// A title, a label, a one-liner.
    Title,
    /// Compression of old turns — cheap, lossy by design.
    Summarize,
    /// Verification judgement — distinct model when configured.
    Verify,
}

/// Which model runs which kind of task. One object so a run's routing is
/// inspectable and journaled, not scattered string comparisons.
#[derive(Clone, Debug)]
pub struct ModelRouter {
    pub main: String,
    pub cheap: String,
    pub verify: Option<String>,
}

impl ModelRouter {
    pub fn new(main: impl Into<String>, cheap: impl Into<String>) -> ModelRouter {
        ModelRouter { main: main.into(), cheap: cheap.into(), verify: None }
    }

    pub fn with_verify(mut self, model: impl Into<String>) -> ModelRouter {
        self.verify = Some(model.into());
        self
    }

    pub fn model_for(&self, kind: TaskKind) -> &str {
        match kind {
            TaskKind::Plan | TaskKind::Main => &self.main,
            TaskKind::Subtask | TaskKind::Title | TaskKind::Summarize => &self.cheap,
            TaskKind::Verify => self.verify.as_deref().unwrap_or(&self.main),
        }
    }

    /// Stamp the routed model onto a request.
    pub fn apply(&self, req: &mut CompletionRequest, kind: TaskKind) {
        req.model = self.model_for(kind).to_string();
    }
}

// ─────────────────────────────────────────────────────────────────────────────
// HttpProvider: OpenAI-compatible streaming over std::net (http:// only)
// ─────────────────────────────────────────────────────────────────────────────

/// A minimal streaming client for localhost OpenAI-compatible servers.
/// ponytail ceiling: no TLS. An `https://` base is refused loudly instead
/// of being half-supported; use the desktop reqwest stack there.
pub struct HttpProvider {
    base_url: String,
    api_key: Option<String>,
    default_model: String,
    timeout: Duration,
}

impl HttpProvider {
    pub fn new(base_url: impl Into<String>, default_model: impl Into<String>) -> HttpProvider {
        HttpProvider {
            base_url: base_url.into(),
            api_key: None,
            default_model: default_model.into(),
            timeout: Duration::from_secs(120),
        }
    }

    pub fn with_api_key(mut self, key: impl Into<String>) -> HttpProvider {
        self.api_key = Some(key.into());
        self
    }
}

struct HostPort {
    host: String,
    port: u16,
    prefix: String,
}

fn parse_base(base: &str) -> Result<HostPort, String> {
    let rest = base.strip_prefix("http://").ok_or_else(|| {
        format!("HttpProvider speaks http:// only (got \"{base}\"); use the desktop provider for https")
    })?;
    let (authority, prefix) = match rest.find('/') {
        Some(i) => (&rest[..i], rest[i..].trim_end_matches('/')),
        None => (rest, ""),
    };
    let (host, port) = match authority.rsplit_once(':') {
        Some((h, p)) => {
            let port: u16 = p.parse().map_err(|_| format!("bad port in \"{base}\""))?;
            (h.to_string(), port)
        }
        None => (authority.to_string(), 80),
    };
    if host.is_empty() {
        return Err(format!("missing host in \"{base}\""));
    }
    Ok(HostPort { host, port, prefix: prefix.to_string() })
}

impl LlmProvider for HttpProvider {
    fn name(&self) -> &str {
        "http"
    }

    fn complete(
        &self,
        req: &CompletionRequest,
        on_chunk: &mut dyn FnMut(&str),
    ) -> Result<CompletionResponse, ProviderError> {
        let hp = parse_base(&self.base_url).map_err(ProviderError::Other)?;
        let model = if req.model.is_empty() { self.default_model.clone() } else { req.model.clone() };
        let mut req_json = json!({
            "model": model,
            "messages": req.messages.iter().map(|m| json!({"role": m.role, "content": m.plain_text()})).collect::<Vec<_>>(),
            "stream": true,
            "stream_options": {"include_usage": true},
        });
        if !req.tools.is_empty() {
            req_json["tools"] = json!(req.tools);
        }
        let body = req_json.to_string();
        let mut request = format!(
            "POST {}/chat/completions HTTP/1.1\r\nhost: {}:{}\r\ncontent-type: application/json\r\ncontent-length: {}\r\nconnection: close\r\n",
            hp.prefix, hp.host, hp.port, body.len()
        );
        if let Some(key) = &self.api_key {
            request.push_str(&format!("authorization: Bearer {key}\r\n"));
        }
        request.push_str("\r\n");
        request.push_str(&body);

        let mut stream = std::net::TcpStream::connect((hp.host.as_str(), hp.port))
            .map_err(|e| ProviderError::Transport(format!("connection to {}:{} failed: {e}", hp.host, hp.port)))?;
        stream.set_read_timeout(Some(self.timeout)).ok();
        stream.set_write_timeout(Some(self.timeout)).ok();
        stream.write_all(request.as_bytes()).map_err(|e| ProviderError::Transport(format!("write failed: {e}")))?;

        let mut reader = BufReader::new(stream);
        // Status line + headers.
        let mut status_line = String::new();
        reader.read_line(&mut status_line).map_err(|e| ProviderError::Transport(format!("read failed: {e}")))?;
        let status: u32 = status_line.split_whitespace().nth(1).and_then(|s| s.parse().ok()).unwrap_or(0);
        let mut chunked = false;
        loop {
            let mut line = String::new();
            let n = reader.read_line(&mut line).map_err(|e| ProviderError::Transport(format!("read failed: {e}")))?;
            if n == 0 || line == "\r\n" || line == "\n" {
                break;
            }
            if line.to_lowercase().starts_with("transfer-encoding:") && line.to_lowercase().contains("chunked") {
                chunked = true;
            }
        }
        if !(200..300).contains(&status) {
            let mut err_body = String::new();
            reader.read_to_string(&mut err_body).ok();
            return Err(ProviderError::Http {
                status: status as u16,
                body: err_body.trim().chars().take(300).collect(),
            });
        }
        let body_text = if chunked {
            read_chunked(&mut reader)?
        } else {
            let mut s = String::new();
            reader.read_to_string(&mut s).map_err(|e| ProviderError::Transport(format!("read failed: {e}")))?;
            s
        };
        Ok(parse_sse(&body_text, &model, on_chunk))
    }
}

fn read_chunked<R: BufRead>(reader: &mut R) -> Result<String, ProviderError> {
    let mut out = String::new();
    loop {
        let mut size_line = String::new();
        let n = reader.read_line(&mut size_line).map_err(|e| ProviderError::Transport(format!("chunk size read failed: {e}")))?;
        if n == 0 {
            break;
        }
        let size_hex = size_line.trim().split(';').next().unwrap_or("0");
        let size = usize::from_str_radix(size_hex, 16).map_err(|_| ProviderError::Parse(format!("bad chunk size \"{size_hex}\"")))?;
        if size == 0 {
            // Consume trailers until the blank line.
            loop {
                let mut line = String::new();
                let m = reader.read_line(&mut line).map_err(|e| ProviderError::Transport(format!("trailer read failed: {e}")))?;
                if m == 0 || line == "\r\n" || line == "\n" {
                    break;
                }
            }
            break;
        }
        let mut buf = vec![0u8; size];
        reader.read_exact(&mut buf).map_err(|e| ProviderError::Transport(format!("chunk read failed: {e}")))?;
        out.push_str(&String::from_utf8_lossy(&buf));
        // Trailing CRLF after each chunk.
        let mut crlf = [0u8; 2];
        reader.read_exact(&mut crlf).map_err(|e| ProviderError::Transport(format!("chunk terminator failed: {e}")))?;
    }
    Ok(out)
}

fn parse_sse(body: &str, model: &str, on_chunk: &mut dyn FnMut(&str)) -> CompletionResponse {
    let mut text = String::new();
    let mut tool_acc: BTreeMap<usize, (String, String)> = BTreeMap::new();
    let mut input_tokens = 0u64;
    let mut output_tokens = 0u64;
    let mut finish = "stop".to_string();
    for line in body.lines() {
        let Some(data) = line.strip_prefix("data:") else { continue };
        let data = data.trim();
        if data == "[DONE]" {
            break;
        }
        let Ok(v) = serde_json::from_str::<Value>(data) else { continue };
        if let Some(usage) = v.get("usage") {
            input_tokens = usage.get("prompt_tokens").and_then(Value::as_u64).unwrap_or(input_tokens);
            output_tokens = usage.get("completion_tokens").and_then(Value::as_u64).unwrap_or(output_tokens);
        }
        let Some(choice) = v.get("choices").and_then(Value::as_array).and_then(|a| a.first()) else { continue };
        if let Some(f) = choice.get("finish_reason").and_then(Value::as_str) {
            if f != "null" {
                finish = f.to_string();
            }
        }
        let Some(delta) = choice.get("delta") else { continue };
        if let Some(content) = delta.get("content").and_then(Value::as_str) {
            text.push_str(content);
            on_chunk(content);
        }
        if let Some(calls) = delta.get("tool_calls").and_then(Value::as_array) {
            for tc in calls {
                let idx = tc.get("index").and_then(Value::as_u64).unwrap_or(0) as usize;
                let entry = tool_acc.entry(idx).or_default();
                if let Some(name) = tc.pointer("/function/name").and_then(Value::as_str) {
                    entry.0.push_str(name);
                }
                if let Some(args) = tc.pointer("/function/arguments").and_then(Value::as_str) {
                    entry.1.push_str(args);
                }
            }
        }
    }
    let tool_calls = tool_acc
        .into_iter()
        .map(|(idx, (name, args))| ToolCall {
            id: format!("call_{idx}"),
            name,
            args: serde_json::from_str(&args).unwrap_or(Value::Null),
        })
        .collect();
    CompletionResponse {
        text,
        tool_calls,
        input_tokens,
        output_tokens,
        model: model.to_string(),
        finish_reason: finish,
    }
}

/// A clock-stamping helper for callers timing provider calls.
pub fn elapsed_ms(clock: &dyn Clock, start: i64) -> u64 {
    (clock.now_ms() - start).max(0) as u64
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::clock::FakeClock;
    use std::io::Write as IoWrite;

    fn req(model: &str) -> CompletionRequest {
        CompletionRequest {
            model: model.into(),
            messages: vec![Message::user("hi")],
            tools: vec![],
            json_schema: None,
            max_tokens: None,
            cancel: None,
        }
    }

    #[test]
    fn fake_streams_in_chunks_and_records_requests() {
        let p = FakeProvider::new(vec![CompletionResponse::text_only("abcdefgh", "m")]).stream_chunks(4);
        let mut seen = String::new();
        let r = p.complete(&req("m"), &mut |c| seen.push_str(c)).unwrap();
        assert_eq!(seen, "abcdefgh");
        assert_eq!(r.text, "abcdefgh");
        assert_eq!(p.call_count(), 1);
        assert_eq!(p.requests()[0].messages[0].content, "hi");
    }

    #[test]
    fn retry_recovers_from_transient_errors_with_recorded_backoff() {
        let inner = std::sync::Arc::new(FakeProvider::failing_then(
            2,
            "HTTP 429 rate limit",
            vec![CompletionResponse::text_only("ok", "m")],
        ));
        let sleeper = std::sync::Arc::new(RecordingSleeper::new());
        let retry = RetryProvider::with_sleeper(inner, RetryPolicy::exponential(4, 100), sleeper.clone());
        let r = retry.complete(&req("m"), &mut |_| {}).unwrap();
        assert_eq!(r.text, "ok");
        assert_eq!(*sleeper.delays.lock().unwrap(), vec![100, 200]);
    }

    #[test]
    fn jittered_backoff_is_deterministic_and_bounded() {
        let policy = RetryPolicy::exponential(5, 100).with_jitter(50);
        let mut a = JitterRng::new(0xC0FFEE);
        let mut b = JitterRng::new(0xC0FFEE);
        for attempt in 0..5 {
            let da = policy.delay_with_jitter(attempt, &mut a);
            let db = policy.delay_with_jitter(attempt, &mut b);
            assert_eq!(da, db, "same seed must replay the same schedule");
            let base = policy.delay_for(attempt);
            assert!((base..=base + 50).contains(&da), "delay {da} outside [{base}, {}]", base + 50);
            assert!(da > 0);
        }
    }

    #[test]
    fn retry_refuses_permanent_errors_immediately() {
        let inner = std::sync::Arc::new(FakeProvider::failing_then(
            3,
            "invalid arguments: bad schema",
            vec![CompletionResponse::text_only("ok", "m")],
        ));
        let sleeper = std::sync::Arc::new(RecordingSleeper::new());
        let retry = RetryProvider::with_sleeper(inner, RetryPolicy::exponential(4, 100), sleeper.clone());
        assert!(retry.complete(&req("m"), &mut |_| {}).is_err());
        assert!(sleeper.delays.lock().unwrap().is_empty());
    }

    #[test]
    fn structured_output_repairs_until_schema_matches() {
        let schema = json!({
            "type": "object",
            "properties": {"n": {"type": "integer"}},
            "required": ["n"],
            "additionalProperties": false
        });
        let p = FakeProvider::new(vec![
            CompletionResponse::text_only("not json at all", "m"),
            CompletionResponse::text_only("{\"n\": \"two\"}", "m"),
            CompletionResponse::text_only("{\"n\": 2}", "m"),
        ]);
        let mut r = req("m");
        let v = complete_json(&p, &mut r, &schema, 3).unwrap();
        assert_eq!(v["n"], 2);
        assert_eq!(p.call_count(), 3);
    }

    #[test]
    fn structured_output_gives_up_bounded() {
        let schema = json!({"type": "object", "required": ["n"], "properties": {"n": {"type": "integer"}}});
        let p = FakeProvider::new(vec![CompletionResponse::text_only("nope", "m"); 3]);
        let mut r = req("m");
        let err = complete_json(&p, &mut r, &schema, 2).unwrap_err();
        assert!(err.to_string().contains("repair"), "{err}");
        assert_eq!(p.call_count(), 3);
    }

    #[test]
    fn ledger_accounts_tokens_and_money_and_persists() {
        let dir = std::env::temp_dir().join(format!("harness-ledger-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("ledger.json");
        let price = ModelPrice { input_millicents_per_1m: 15_000, output_millicents_per_1m: 60_000 };
        let ledger = CostLedger::new().with_path(path.clone()).unwrap().price("m", price);
        let mut resp = CompletionResponse::text_only("x", "m");
        resp.input_tokens = 1_000_000;
        resp.output_tokens = 500_000;
        ledger.record("run1", &resp);
        let usage = ledger.usage("run1");
        // 1M in at $0.15/1M = 15_000 millicents; 0.5M out at $0.60/1M = 30_000 millicents.
        assert_eq!(usage.cost_millicents, 45_000);
        ledger.save().unwrap();
        let reopened = CostLedger::new().with_path(path).unwrap();
        assert_eq!(reopened.usage("run1").cost_millicents, 45_000);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn unknown_model_is_estimated_and_flagged() {
        let ledger = CostLedger::new();
        let mut resp = CompletionResponse::text_only("x", "mystery");
        resp.input_tokens = 1000;
        resp.output_tokens = 1000;
        ledger.record("r", &resp);
        assert_eq!(ledger.usage("r").estimated_calls, 1);
    }

    #[test]
    fn router_picks_cheap_for_subtasks_and_verify_model() {
        let router = ModelRouter::new("big", "small").with_verify("judge");
        assert_eq!(router.model_for(TaskKind::Plan), "big");
        assert_eq!(router.model_for(TaskKind::Main), "big");
        assert_eq!(router.model_for(TaskKind::Subtask), "small");
        assert_eq!(router.model_for(TaskKind::Title), "small");
        assert_eq!(router.model_for(TaskKind::Summarize), "small");
        assert_eq!(router.model_for(TaskKind::Verify), "judge");
        let plain = ModelRouter::new("big", "small");
        assert_eq!(plain.model_for(TaskKind::Verify), "big");
    }

    #[test]
    fn http_provider_rejects_https_loudly() {
        let p = HttpProvider::new("https://example.com/v1", "m");
        assert!(p.complete(&req("m"), &mut |_| {}).unwrap_err().to_string().contains("http:// only"));
    }

    #[test]
    fn http_provider_streams_sse_from_a_local_server() {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let server = std::thread::spawn(move || {
            let (mut sock, _) = listener.accept().unwrap();
            let mut buf = [0u8; 8192];
            let _ = sock.read(&mut buf);
            let payload = concat!(
                "data: {\"choices\":[{\"delta\":{\"content\":\"Hel\"}}]}\n\n",
                "data: {\"choices\":[{\"delta\":{\"content\":\"lo\"},\"finish_reason\":\"stop\"}]}\n\n",
                "data: {\"choices\":[],\"usage\":{\"prompt_tokens\":10,\"completion_tokens\":2}}\n\n",
                "data: [DONE]\n\n"
            );
            let mut framed = String::new();
            framed.push_str(&format!("{:x}\r\n{}\r\n", payload.len(), payload));
            framed.push_str("0\r\n\r\n");
            let response = format!(
                "HTTP/1.1 200 OK\r\ncontent-type: text/event-stream\r\ntransfer-encoding: chunked\r\nconnection: close\r\n\r\n{framed}"
            );
            sock.write_all(response.as_bytes()).unwrap();
        });
        let p = HttpProvider::new(format!("http://127.0.0.1:{port}/v1"), "m");
        let mut seen = String::new();
        let r = p.complete(&req("m"), &mut |c| seen.push_str(c)).unwrap();
        server.join().unwrap();
        assert_eq!(r.text, "Hello");
        assert_eq!(seen, "Hello");
        assert_eq!(r.input_tokens, 10);
        assert_eq!(r.output_tokens, 2);
    }

    #[test]
    fn elapsed_ms_uses_the_injected_clock() {
        let clock = FakeClock::new(1_000);
        clock.advance(37);
        assert_eq!(elapsed_ms(&clock, 1_000), 37);
    }
}
