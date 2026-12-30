//! A fake MCP server for tests: newline JSON-RPC on stdio implementing
//! `initialize`, `tools/list`, `tools/call` (echo), `ping`, and an
//! error case (`boom`) so client error paths are exercised for real.
//! Built as a binary target; integration tests spawn it via
//! `CARGO_BIN_EXE_fake_mcp_server`.

use serde_json::{json, Value};
use std::io::{BufRead, BufReader, Write};

fn main() {
    let stdin = std::io::stdin();
    let mut stdout = std::io::stdout();
    for line in BufReader::new(stdin).lines() {
        let Ok(line) = line else { break };
        let Ok(req) = serde_json::from_str::<Value>(&line) else { continue };
        let Some(id) = req.get("id").cloned() else { continue }; // notification
        let method = req.get("method").and_then(Value::as_str).unwrap_or("");
        let reply = match method {
            "initialize" => json!({
                "jsonrpc": "2.0", "id": id,
                "result": {
                    "protocolVersion": "2024-11-05",
                    "capabilities": {"tools": {}},
                    "serverInfo": {"name": "fake-mcp", "version": "1.0.0"}
                }
            }),
            "tools/list" => json!({
                "jsonrpc": "2.0", "id": id,
                "result": {"tools": [
                    {"name": "echo", "description": "Echo text back", "inputSchema": {"type": "object", "properties": {"text": {"type": "string"}}, "required": ["text"], "additionalProperties": false}},
                    {"name": "boom", "description": "Always fails like a real tool error", "inputSchema": {"type": "object", "properties": {}, "additionalProperties": false}}
                ]}
            }),
            "tools/call" => {
                let name = req.pointer("/params/name").and_then(Value::as_str).unwrap_or("");
                if name == "boom" {
                    json!({"jsonrpc": "2.0", "id": id, "result": {"content": [{"type": "text", "text": "kaboom"}], "isError": true}})
                } else {
                    let text = req.pointer("/params/arguments/text").and_then(Value::as_str).unwrap_or("");
                    json!({"jsonrpc": "2.0", "id": id, "result": {"content": [{"type": "text", "text": text}], "isError": false}})
                }
            }
            "ping" => json!({"jsonrpc": "2.0", "id": id, "result": {}}),
            other => json!({"jsonrpc": "2.0", "id": id, "error": {"code": -32601, "message": format!("method not found: {other}")}}),
        };
        let _ = writeln!(stdout, "{reply}");
        let _ = stdout.flush();
    }
}
