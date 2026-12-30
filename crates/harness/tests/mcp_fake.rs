//! MCP client proven against the fake stdio server binary built from
//! `src/bin/fake_mcp_server.rs` — real processes, real JSON-RPC.

use proxtrace_harness::clock::FakeClock;
use proxtrace_harness::journal::Journal;
use proxtrace_harness::mcp::{connect_all, McpServerConfig};
use proxtrace_harness::tools::{builtin_registry, ToolCall};
use serde_json::json;
use std::sync::atomic::AtomicBool;
use std::sync::Arc;

fn fake_config() -> McpServerConfig {
    McpServerConfig {
        name: "fake".into(),
        command: vec![env!("CARGO_BIN_EXE_fake_mcp_server").to_string()],
        timeout_ms: 5_000,
    }
}

#[test]
fn client_handshakes_lists_and_calls_tools() {
    let dir = std::env::temp_dir().join(format!("harness-mcp-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let mut reg = builtin_registry(&dir)
        .unwrap()
        .with_journal(Arc::new(Journal::in_memory()))
        .with_clock(Arc::new(FakeClock::new(0)));
    let report = connect_all(&[fake_config()], &mut reg);
    assert!(report.errors.is_empty(), "{:?}", report.errors);
    assert!(report.registered.contains(&"mcp_fake_echo".to_string()), "{:?}", report.registered);
    assert!(report.registered.contains(&"mcp_fake_boom".to_string()));

    let cancel = Arc::new(AtomicBool::new(false));
    let echo = reg.call(
        &ToolCall { id: "1".into(), name: "mcp_fake_echo".into(), args: json!({"text": "ping-pong"}) },
        &dir,
        "r",
        None,
        &cancel,
    );
    assert!(echo.ok, "{}", echo.error.clone().unwrap_or_default());
    assert_eq!(echo.output["text"], "ping-pong");

    let boom = reg.call(
        &ToolCall { id: "2".into(), name: "mcp_fake_boom".into(), args: json!({}) },
        &dir,
        "r",
        None,
        &cancel,
    );
    assert!(boom.ok, "tool ran and reported its own error");
    assert_eq!(boom.output["is_error"], true);
    assert!(boom.output["text"].as_str().unwrap_or("").contains("kaboom"));

    // Schema validation still applies to MCP tools (registered names).
    let bad = reg.call(
        &ToolCall { id: "3".into(), name: "mcp_fake_echo".into(), args: json!({"text": 42}) },
        &dir,
        "r",
        None,
        &cancel,
    );
    assert!(!bad.ok);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn broken_server_is_reported_not_fatal() {
    let dir = std::env::temp_dir().join(format!("harness-mcp-bad-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let mut reg = builtin_registry(&dir).unwrap();
    let bad = McpServerConfig {
        name: "ghost".into(),
        command: vec!["definitely-not-a-real-binary-jarvis-harness".into()],
        timeout_ms: 1_000,
    };
    let report = connect_all(&[bad, fake_config()], &mut reg);
    assert_eq!(report.errors.len(), 1);
    assert!(report.errors[0].contains("ghost"), "{:?}", report.errors);
    assert!(report.registered.contains(&"mcp_fake_echo".to_string()));
    let _ = std::fs::remove_dir_all(&dir);
}
