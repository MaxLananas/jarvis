//! MCP client over stdio, implemented by hand on serde_json.
//!
//! No SDK dependency: JSON-RPC 2.0 newline-delimited over the child's
//! stdin/stdout, a reader thread demultiplexing responses by id, and a
//! per-request timeout. Lifecycle: `initialize` handshake → `tools/list`
//! → each server tool becomes a harness `Tool` named `mcp_<server>_<tool>`
//! whose `tools/call` results come back as text content.
//!
//! Servers are declared in config (`McpServerConfig`); a server that
//! fails to start is reported in the connect result, never panics the
//! registry, and never blocks the other servers.

use crate::tools::{Risk, Tool, ToolCtx};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::HashMap;
use std::io::{BufRead, BufReader, Write};
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{mpsc, Arc, Mutex};
use std::time::Duration;

pub const DEFAULT_TIMEOUT_MS: u64 = 30_000;

#[derive(Clone, Debug, PartialEq)]
pub enum McpError {
    Spawn(String),
    Timeout(String),
    Closed(String),
    Rpc { code: i64, message: String },
    Parse(String),
}

impl std::fmt::Display for McpError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            McpError::Spawn(m) => write!(f, "mcp spawn failed: {m}"),
            McpError::Timeout(m) => write!(f, "mcp timeout: {m}"),
            McpError::Closed(m) => write!(f, "mcp connection closed: {m}"),
            McpError::Rpc { code, message } => write!(f, "mcp rpc error {code}: {message}"),
            McpError::Parse(m) => write!(f, "mcp parse error: {m}"),
        }
    }
}

impl std::error::Error for McpError {}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct McpServerConfig {
    pub name: String,
    /// argv: program first, then arguments.
    pub command: Vec<String>,
    #[serde(default = "default_timeout")]
    pub timeout_ms: u64,
}

fn default_timeout() -> u64 {
    DEFAULT_TIMEOUT_MS
}

#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase")] // the wire spells it inputSchema
pub struct McpToolDef {
    pub name: String,
    #[serde(default)]
    pub description: String,
    #[serde(default = "default_schema")]
    pub input_schema: Value,
}

fn default_schema() -> Value {
    json!({"type": "object", "properties": {}, "additionalProperties": true})
}

type PendingMap = Arc<Mutex<HashMap<u64, mpsc::Sender<Result<Value, McpError>>>>>;

pub struct McpClient {
    name: String,
    stdin: Mutex<ChildStdin>,
    pending: PendingMap,
    next_id: AtomicU64,
    timeout_ms: u64,
    child: Mutex<Child>,
    server_info: Mutex<Option<Value>>,
}

impl McpClient {
    pub fn start(config: &McpServerConfig) -> Result<Arc<McpClient>, McpError> {
        let (program, args) = config
            .command
            .split_first()
            .ok_or_else(|| McpError::Spawn(format!("server {} has an empty command", config.name)))?;
        let mut child = Command::new(program)
            .args(args)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .map_err(|e| McpError::Spawn(format!("{} ({program}): {e}", config.name)))?;
        let stdin = child.stdin.take().ok_or_else(|| McpError::Spawn("no stdin pipe".into()))?;
        let stdout = child.stdout.take().ok_or_else(|| McpError::Spawn("no stdout pipe".into()))?;
        let pending: PendingMap = Arc::new(Mutex::new(HashMap::new()));
        let client = Arc::new(McpClient {
            name: config.name.clone(),
            stdin: Mutex::new(stdin),
            pending: pending.clone(),
            next_id: AtomicU64::new(1),
            timeout_ms: config.timeout_ms.max(100),
            child: Mutex::new(child),
            server_info: Mutex::new(None),
        });
        // Reader thread: demultiplex responses by id; notifications drop.
        let reader_pending = pending.clone();
        std::thread::spawn(move || {
            let mut lines = BufReader::new(stdout).lines();
            while let Some(Ok(line)) = lines.next() {
                let Ok(value) = serde_json::from_str::<Value>(&line) else { continue };
                let Some(id) = value.get("id").and_then(Value::as_u64) else { continue };
                let sender = reader_pending.lock().expect("pending poisoned").remove(&id);
                let Some(sender) = sender else { continue };
                if let Some(err) = value.get("error") {
                    let _ = sender.send(Err(McpError::Rpc {
                        code: err.get("code").and_then(Value::as_i64).unwrap_or(-32000),
                        message: err.get("message").and_then(Value::as_str).unwrap_or("unknown error").to_string(),
                    }));
                } else {
                    let _ = sender.send(Ok(value.get("result").cloned().unwrap_or(Value::Null)));
                }
            }
            // EOF: fail everything still pending so callers never hang.
            let mut map = reader_pending.lock().expect("pending poisoned");
            for (_, sender) in map.drain() {
                let _ = sender.send(Err(McpError::Closed("server closed stdout".into())));
            }
        });
        Ok(client)
    }

    pub fn name(&self) -> &str {
        &self.name
    }

    pub fn server_info(&self) -> Option<Value> {
        self.server_info.lock().expect("info poisoned").clone()
    }

    fn request(&self, method: &str, params: Value) -> Result<Value, McpError> {
        self.request_timeout(method, params, self.timeout_ms)
    }

    fn request_timeout(&self, method: &str, params: Value, timeout_ms: u64) -> Result<Value, McpError> {
        let id = self.next_id.fetch_add(1, Ordering::SeqCst);
        let (tx, rx) = mpsc::channel();
        self.pending.lock().expect("pending poisoned").insert(id, tx);
        let message = json!({"jsonrpc": "2.0", "id": id, "method": method, "params": params});
        let line = format!("{message}\n");
        {
            let mut stdin = self.stdin.lock().expect("stdin poisoned");
            if let Err(e) = stdin.write_all(line.as_bytes()).and_then(|_| stdin.flush()) {
                self.pending.lock().expect("pending poisoned").remove(&id);
                return Err(McpError::Closed(format!("write to {} failed: {e}", self.name)));
            }
        }
        match rx.recv_timeout(Duration::from_millis(timeout_ms.max(1))) {
            Ok(result) => result,
            Err(mpsc::RecvTimeoutError::Timeout) => {
                self.pending.lock().expect("pending poisoned").remove(&id);
                Err(McpError::Timeout(format!("{method} on {} exceeded {timeout_ms} ms", self.name)))
            }
            Err(mpsc::RecvTimeoutError::Disconnected) => Err(McpError::Closed(format!("{} dropped the reply channel", self.name))),
        }
    }

    fn notify(&self, method: &str, params: Value) {
        let message = json!({"jsonrpc": "2.0", "method": method, "params": params});
        let mut stdin = self.stdin.lock().expect("stdin poisoned");
        let _ = stdin.write_all(format!("{message}\n").as_bytes());
        let _ = stdin.flush();
    }

    /// MCP `initialize` handshake + `notifications/initialized`.
    pub fn initialize(&self) -> Result<Value, McpError> {
        let result = self.request(
            "initialize",
            json!({
                "protocolVersion": "2024-11-05",
                "capabilities": {},
                "clientInfo": {"name": "jarvis-harness", "version": "0.2.0"}
            }),
        )?;
        *self.server_info.lock().expect("info poisoned") = Some(result.clone());
        self.notify("notifications/initialized", json!({}));
        Ok(result)
    }

    pub fn list_tools(&self) -> Result<Vec<McpToolDef>, McpError> {
        let result = self.request("tools/list", json!({}))?;
        let tools = result.get("tools").and_then(Value::as_array).cloned().unwrap_or_default();
        let mut out = Vec::new();
        for t in &tools {
            match serde_json::from_value::<McpToolDef>(t.clone()) {
                Ok(def) => out.push(def),
                Err(_) => {} // a malformed tool entry must not sink the list
            }
        }
        Ok(out)
    }

    pub fn call_tool(&self, name: &str, arguments: Value) -> Result<Value, McpError> {
        self.request_timeout("tools/call", json!({"name": name, "arguments": arguments}), self.timeout_ms)
    }
}

impl Drop for McpClient {
    fn drop(&mut self) {
        if let Ok(mut child) = self.child.try_lock() {
            let _ = child.kill();
        }
    }
}

/// One MCP server tool as a harness tool.
struct McpToolAdapter {
    client: Arc<McpClient>,
    def: McpToolDef,
    harness_name: String,
}

fn sanitize(part: &str) -> String {
    part.chars()
        .map(|c| if c.is_ascii_alphanumeric() || c == '_' { c } else { '_' })
        .collect()
}

impl Tool for McpToolAdapter {
    fn name(&self) -> &str {
        &self.harness_name
    }
    fn description(&self) -> &str {
        if self.def.description.is_empty() {
            "MCP tool (no description from server)"
        } else {
            &self.def.description
        }
    }
    fn parameters(&self) -> Value {
        self.def.input_schema.clone()
    }
    fn risk(&self) -> Risk {
        // Remote code by definition: the desktop approval flow decides;
        // the harness journal records every call regardless.
        Risk::High
    }
    fn run(&self, args: &Value, _ctx: &ToolCtx) -> Result<Value, String> {
        let result = self.client.call_tool(&self.def.name, args.clone()).map_err(|e| e.to_string())?;
        // MCP results: content blocks; flatten text, keep structure visible.
        let text = result
            .get("content")
            .and_then(Value::as_array)
            .map(|blocks| {
                blocks
                    .iter()
                    .filter_map(|b| b.get("text").and_then(Value::as_str))
                    .collect::<Vec<_>>()
                    .join("\n")
            })
            .unwrap_or_default();
        Ok(json!({
            "server": self.client.name(),
            "tool": self.def.name,
            "is_error": result.get("isError").and_then(Value::as_bool).unwrap_or(false),
            "text": crate::context::compress_output(&text, 16_000),
            "raw": result,
        }))
    }
}

pub struct McpConnectReport {
    pub registered: Vec<String>,
    pub errors: Vec<String>,
}

/// Connect every configured server, register their tools. Failures are
/// collected per server; one bad server never blocks the others.
pub fn connect_all(configs: &[McpServerConfig], registry: &mut crate::tools::Registry) -> McpConnectReport {
    let mut report = McpConnectReport { registered: Vec::new(), errors: Vec::new() };
    for config in configs {
        match McpClient::start(config) {
            Ok(client) => {
                if let Err(e) = client.initialize() {
                    report.errors.push(format!("{}: initialize failed: {e}", config.name));
                    continue;
                }
                match client.list_tools() {
                    Ok(tools) => {
                        for def in tools {
                            let harness_name = format!("mcp_{}_{}", sanitize(&config.name), sanitize(&def.name));
                            let adapter = McpToolAdapter { client: client.clone(), def, harness_name: harness_name.clone() };
                            match registry.register(Arc::new(adapter)) {
                                Ok(()) => report.registered.push(harness_name),
                                Err(e) => report.errors.push(format!("{harness_name}: {e}")),
                            }
                        }
                    }
                    Err(e) => report.errors.push(format!("{}: tools/list failed: {e}", config.name)),
                }
            }
            Err(e) => report.errors.push(format!("{}: {e}", config.name)),
        }
    }
    report
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sanitize_makes_tool_names_wire_safe() {
        assert_eq!(sanitize("my-server.v2"), "my_server_v2");
        assert_eq!(sanitize("echo"), "echo");
    }

    #[test]
    fn empty_command_is_a_spawn_error_not_a_panic() {
        let cfg = McpServerConfig { name: "x".into(), command: vec![], timeout_ms: 1000 };
        assert!(matches!(McpClient::start(&cfg), Err(McpError::Spawn(_))));
    }

    #[test]
    fn missing_binary_is_a_spawn_error() {
        let cfg = McpServerConfig {
            name: "nope".into(),
            command: vec!["definitely-not-a-real-binary-jarvis-harness".into()],
            timeout_ms: 1000,
        };
        assert!(matches!(McpClient::start(&cfg), Err(McpError::Spawn(_))));
    }
}
