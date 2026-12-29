//! #16 MCP Hub: registry and JSON-RPC 2.0 request builders for Model Context Protocol servers.

use crate::store::{new_id, now};
use rusqlite::{params, Connection};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct McpServerConfig {
    pub id: String,
    pub name: String,
    pub transport: String, // "stdio" or "http"
    pub endpoint_or_cmd: String,
    pub enabled: bool,
    pub created_at: i64,
}

pub fn init_schema(conn: &Connection) -> Result<(), String> {
    conn.execute_batch(
        "CREATE TABLE IF NOT EXISTS mcp_servers(
            id TEXT PRIMARY KEY,
            name TEXT NOT NULL,
            transport TEXT NOT NULL,
            endpoint_or_cmd TEXT NOT NULL,
            enabled INTEGER NOT NULL DEFAULT 1,
            created_at INTEGER NOT NULL
        );",
    )
    .map_err(|e| e.to_string())
}

pub fn register_server(
    conn: &Connection,
    name: &str,
    transport: &str,
    endpoint_or_cmd: &str,
) -> Result<McpServerConfig, String> {
    init_schema(conn)?;
    let id = new_id("mcp");
    let ts = now();
    let tr = if transport == "http" { "http" } else { "stdio" };
    conn.execute(
        "INSERT INTO mcp_servers(id, name, transport, endpoint_or_cmd, enabled, created_at)
          VALUES (?1, ?2, ?3, ?4, 1, ?5)",
        params![id, name, tr, endpoint_or_cmd, ts],
    )
    .map_err(|e| e.to_string())?;
    Ok(McpServerConfig {
        id,
        name: name.to_string(),
        transport: tr.to_string(),
        endpoint_or_cmd: endpoint_or_cmd.to_string(),
        enabled: true,
        created_at: ts,
    })
}

pub fn list_servers(conn: &Connection) -> Result<Vec<McpServerConfig>, String> {
    init_schema(conn)?;
    let mut stmt = conn
        .prepare("SELECT id, name, transport, endpoint_or_cmd, enabled, created_at FROM mcp_servers ORDER BY created_at DESC")
        .map_err(|e| e.to_string())?;
    let rows = stmt
        .query_map([], |r| {
            Ok(McpServerConfig {
                id: r.get(0)?,
                name: r.get(1)?,
                transport: r.get(2)?,
                endpoint_or_cmd: r.get(3)?,
                enabled: r.get::<_, i64>(4)? != 0,
                created_at: r.get(5)?,
            })
        })
        .map_err(|e| e.to_string())?;
    let mut out = Vec::new();
    for r in rows {
        out.push(r.map_err(|e| e.to_string())?);
    }
    Ok(out)
}

pub fn build_tools_list_request(req_id: u64) -> Value {
    json!({
        "jsonrpc": "2.0",
        "id": req_id,
        "method": "tools/list",
        "params": {}
    })
}

pub fn build_tool_call_request(req_id: u64, tool_name: &str, arguments: Value) -> Value {
    json!({
        "jsonrpc": "2.0",
        "id": req_id,
        "method": "tools/call",
        "params": {
            "name": tool_name,
            "arguments": arguments
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn register_list_and_jsonrpc_builders() {
        let conn = Connection::open_in_memory().unwrap();
        register_server(&conn, "github", "stdio", "npx -y @modelcontextprotocol/server-github").unwrap();
        let list = list_servers(&conn).unwrap();
        assert_eq!(list.len(), 1);
        assert_eq!(list[0].name, "github");
        let req = build_tools_list_request(7);
        assert_eq!(req["method"], "tools/list");
        assert_eq!(req["id"], 7);
    }
}
