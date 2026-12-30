//! Live smoke tests — `#[ignore]`d, run manually with real keys:
//!
//! ```sh
//! ANTHROPIC_API_KEY=… cargo test -p proxtrace-harness --test smoke -- --ignored --nocapture
//! OPENAI_COMPAT_BASE_URL=http://localhost:3001/v1 OPENAI_COMPAT_MODEL=auto \
//!   cargo test -p proxtrace-harness --test smoke -- --ignored --nocapture
//! OLLAMA_BASE_URL=http://localhost:11434/v1 OLLAMA_MODEL=llama3.1 \
//!   cargo test -p proxtrace-harness --test smoke -- --ignored --nocapture
//! ```
//!
//! They are listed in the PR body and never run without keys: each test
//! returns early (pass) when its env is absent, so even `--ignored`
//! without keys is safe on a keyless machine.

use proxtrace_harness::provider::{CompletionRequest, LlmProvider, Message};
use proxtrace_harness::real::{env_api_key, AnthropicProvider, OpenAiCompatProvider};
use std::time::Duration;

fn ping_req(model: &str) -> CompletionRequest {
    CompletionRequest {
        model: model.to_string(),
        messages: vec![
            Message::system("Answer in one short sentence."),
            Message::user("Say hello and name the model family you are."),
        ],
        tools: vec![],
        json_schema: None,
        max_tokens: Some(128),
        cancel: None,
    }
}

#[test]
#[ignore = "live Anthropic smoke — needs ANTHROPIC_API_KEY"]
fn anthropic_live() {
    let Some(key) = env_api_key(&["ANTHROPIC_API_KEY"]) else {
        eprintln!("skipped: ANTHROPIC_API_KEY unset");
        return;
    };
    let model = std::env::var("ANTHROPIC_MODEL").unwrap_or_else(|_| "claude-haiku-4-5".into());
    let provider = AnthropicProvider::with_options(key, "https://api.anthropic.com", model.clone(), Duration::from_secs(60), true)
        .expect("provider builds");
    let mut streamed = String::new();
    let resp = provider.complete(&ping_req(&model), &mut |c| streamed.push_str(c)).expect("anthropic live call");
    assert!(!resp.text.is_empty(), "empty reply");
    assert_eq!(streamed, resp.text, "streamed deltas must reassemble to the reply");
    assert!(resp.input_tokens > 0 && resp.output_tokens > 0, "usage reported: {resp:?}");
}

#[test]
#[ignore = "live OpenAI-compatible smoke — needs OPENAI_COMPAT_BASE_URL/MODEL"]
fn openai_compat_live() {
    let base = std::env::var("OPENAI_COMPAT_BASE_URL").unwrap_or_else(|_| "http://localhost:3001/v1".into());
    let model = std::env::var("OPENAI_COMPAT_MODEL").unwrap_or_default();
    if model.is_empty() && std::env::var("OPENAI_COMPAT_BASE_URL").is_err() {
        eprintln!("skipped: set OPENAI_COMPAT_BASE_URL and OPENAI_COMPAT_MODEL");
        return;
    }
    let provider = OpenAiCompatProvider::with_timeout(
        base,
        env_api_key(&["OPENAI_COMPAT_API_KEY", "OPENAI_API_KEY"]),
        model.clone(),
        Duration::from_secs(60),
    )
    .expect("provider builds");
    let resp = provider.complete(&ping_req(&model), &mut |_| {}).expect("openai-compat live call");
    assert!(!resp.text.is_empty(), "empty reply");
}

#[test]
#[ignore = "live Ollama smoke — needs a local Ollama on OLLAMA_BASE_URL"]
fn ollama_live() {
    let base = std::env::var("OLLAMA_BASE_URL").unwrap_or_else(|_| "http://localhost:11434/v1".into());
    let model = std::env::var("OLLAMA_MODEL").unwrap_or_default();
    if model.is_empty() {
        eprintln!("skipped: set OLLAMA_MODEL (e.g. llama3.1)");
        return;
    }
    let provider = OpenAiCompatProvider::with_timeout(base, None, model.clone(), Duration::from_secs(120))
        .expect("provider builds");
    let resp = provider.complete(&ping_req(&model), &mut |_| {}).expect("ollama live call");
    assert!(!resp.text.is_empty(), "empty reply");
}
