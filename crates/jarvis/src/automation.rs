//! Visual automations: each workflow is a validated directed graph persisted as JSON.
//! Execution is bounded (80 nodes, 200 steps, capped delays), cancellable, and every step is
//! written to the run log. High-risk tool nodes need the owner's explicit pre-approval flag.

use crate::store::{log_activity, new_id, now};
use crate::{providers, tasks, telegram, tools, AppState};
use serde_json::{json, Value};
use std::collections::VecDeque;
use std::sync::Arc;
use std::time::Duration;
use tokio_util::sync::CancellationToken;

pub const KINDS: [&str; 9] = [
    "trigger",
    "condition",
    "branch",
    "ai",
    "tool",
    "delay",
    "notify",
    "approval",
    "complete",
];
const MAX_NODES: usize = 80;
const MAX_EDGES: usize = 200;
const MAX_STEPS: usize = 200;

#[derive(Clone, Debug)]
pub struct Node {
    pub id: String,
    pub kind: String,
    pub title: String,
    pub config: Value,
}

#[derive(Clone, Debug)]
pub struct Edge {
    pub source: String,
    pub target: String,
    pub handle: Option<String>,
}

#[derive(Clone, Debug)]
pub struct Graph {
    pub nodes: Vec<Node>,
    pub edges: Vec<Edge>,
}

/// Accepts the React Flow shape (`node.data.kind`) as well as the plain shape (`node.kind`), so the
/// editor can save and load the same JSON the engine validates.
pub fn validate(graph: &Value) -> Result<Graph, String> {
    let raw_nodes = graph["nodes"]
        .as_array()
        .ok_or_else(|| "graph.nodes must be an array".to_string())?;
    if raw_nodes.is_empty() {
        return Err("a workflow needs at least one node".into());
    }
    if raw_nodes.len() > MAX_NODES {
        return Err(format!("a workflow can hold at most {MAX_NODES} nodes"));
    }
    let mut nodes = Vec::new();
    let mut seen = std::collections::BTreeSet::new();
    for raw in raw_nodes {
        let id = raw["id"]
            .as_str()
            .filter(|id| !id.is_empty())
            .ok_or_else(|| "every node needs an id".to_string())?
            .to_string();
        if !seen.insert(id.clone()) {
            return Err(format!("duplicate node id: {id}"));
        }
        let data = &raw["data"];
        let kind = data["kind"]
            .as_str()
            .or_else(|| raw["kind"].as_str())
            .unwrap_or("")
            .to_string();
        if !KINDS.contains(&kind.as_str()) {
            return Err(format!("node {id} has unknown kind '{kind}'"));
        }
        let title = data["title"]
            .as_str()
            .or_else(|| raw["title"].as_str())
            .unwrap_or(&kind)
            .chars()
            .take(80)
            .collect();
        let config = if data["config"].is_object() {
            data["config"].clone()
        } else if raw["config"].is_object() {
            raw["config"].clone()
        } else {
            json!({})
        };
        nodes.push(Node {
            id,
            kind,
            title,
            config,
        });
    }
    if !nodes.iter().any(|node| node.kind == "trigger") {
        return Err("a workflow needs at least one trigger node".into());
    }
    let mut edges = Vec::new();
    if let Some(raw_edges) = graph["edges"].as_array() {
        if raw_edges.len() > MAX_EDGES {
            return Err(format!("a workflow can hold at most {MAX_EDGES} edges"));
        }
        for raw in raw_edges {
            let source = raw["source"].as_str().unwrap_or("").to_string();
            let target = raw["target"].as_str().unwrap_or("").to_string();
            if !seen.contains(&source) || !seen.contains(&target) {
                return Err(format!("edge {source} → {target} points at a missing node"));
            }
            if source == target {
                return Err(format!("edge {source} → {target} loops onto itself"));
            }
            let handle = raw["sourceHandle"]
                .as_str()
                .or_else(|| raw["handle"].as_str())
                .map(str::to_string);
            if let Some(handle) = &handle {
                if !matches!(handle.as_str(), "true" | "false") {
                    return Err(format!("edge handle '{handle}' must be 'true' or 'false'"));
                }
            }
            edges.push(Edge {
                source,
                target,
                handle,
            });
        }
    }
    Ok(Graph { nodes, edges })
}

fn as_string(value: &Value) -> String {
    match value {
        Value::String(text) => text.clone(),
        Value::Null => String::new(),
        other => other.to_string(),
    }
}

/// Replace `{{last}}` and `{{input}}` in a string with values from the run context. This is plain
/// substitution: the result is data passed to a tool or model, never evaluated as code.
fn render(template: &str, context: &Value) -> String {
    let last = as_string(&context["last"]);
    let input = as_string(&context["input"]);
    template
        .replace("{{last}}", &last)
        .replace("{{input}}", &input)
}

fn render_value(value: &Value, context: &Value) -> Value {
    match value {
        Value::String(text) => Value::String(render(text, context)),
        Value::Array(items) => Value::Array(
            items
                .iter()
                .map(|item| render_value(item, context))
                .collect(),
        ),
        Value::Object(map) => {
            let mut out = serde_json::Map::new();
            for (key, item) in map {
                out.insert(key.clone(), render_value(item, context));
            }
            Value::Object(out)
        }
        other => other.clone(),
    }
}

fn evaluate(config: &Value, context: &Value) -> bool {
    let left = render(config["left"].as_str().unwrap_or("{{last}}"), context);
    let right = render(config["right"].as_str().unwrap_or(""), context);
    let left = left.trim().to_string();
    let right = right.trim().to_string();
    match config["op"].as_str().unwrap_or("contains") {
        "equals" => left.eq_ignore_ascii_case(&right),
        "not_equals" => !left.eq_ignore_ascii_case(&right),
        "exists" => !left.is_empty(),
        "empty" => left.is_empty(),
        "gt" => left
            .parse::<f64>()
            .ok()
            .zip(right.parse::<f64>().ok())
            .map(|(a, b)| a > b)
            .unwrap_or(false),
        "lt" => left
            .parse::<f64>()
            .ok()
            .zip(right.parse::<f64>().ok())
            .map(|(a, b)| a < b)
            .unwrap_or(false),
        "gte" => left
            .parse::<f64>()
            .ok()
            .zip(right.parse::<f64>().ok())
            .map(|(a, b)| a >= b)
            .unwrap_or(false),
        "lte" => left
            .parse::<f64>()
            .ok()
            .zip(right.parse::<f64>().ok())
            .map(|(a, b)| a <= b)
            .unwrap_or(false),
        _ => left.to_lowercase().contains(&right.to_lowercase()),
    }
}

async fn run_node(
    state: &Arc<AppState>,
    node: &Node,
    context: &Value,
    cancel: &CancellationToken,
) -> Result<(Value, Option<String>), String> {
    match node.kind.as_str() {
        "trigger" => Ok((context["input"].clone(), None)),
        "condition" | "branch" => {
            let result = evaluate(&node.config, context);
            Ok((
                json!({"result": result}),
                Some(if result {
                    "true".into()
                } else {
                    "false".into()
                }),
            ))
        }
        "ai" => {
            let prompt = render(node.config["prompt"].as_str().unwrap_or(""), context);
            if prompt.trim().is_empty() {
                return Err("the AI node has no prompt".into());
            }
            let system = node.config["system"].as_str().map(|s| render(s, context));
            let model = node.config["model"].as_str();
            let text = tokio::select! {
                _ = cancel.cancelled() => return Err("cancelled".into()),
                answer = providers::complete_once(state, &prompt, system.as_deref(), model) => answer?,
            };
            Ok((json!({"text": text}), None))
        }
        "tool" => {
            let name = node.config["tool"]
                .as_str()
                .ok_or_else(|| "the tool node has no tool name".to_string())?
                .to_string();
            let risk = tools::risk_of(&name).ok_or_else(|| format!("unknown tool: {name}"))?;
            if risk == tools::Risk::High && node.config["preApproved"].as_bool() != Some(true) {
                return Err(format!(
                    "tool '{name}' is high risk and this step is not pre-approved by the owner; edit the node and mark it pre-approved to allow it to run unattended"
                ));
            }
            let args = if node.config["args"].is_object() {
                render_value(&node.config["args"], context)
            } else {
                json!({})
            };
            let output = tokio::select! {
                _ = cancel.cancelled() => return Err("cancelled".into()),
                answer = tools::execute(state, &name, &args) => answer?,
            };
            Ok((output, None))
        }
        "delay" => {
            let ms = node.config["ms"].as_u64().unwrap_or(1000).min(600_000);
            tokio::select! {
                _ = cancel.cancelled() => return Err("cancelled".into()),
                _ = tokio::time::sleep(Duration::from_millis(ms)) => {}
            }
            Ok((json!({"sleptMs": ms}), None))
        }
        "notify" => {
            let title = render(node.config["title"].as_str().unwrap_or("Workflow"), context);
            let message = render(node.config["message"].as_str().unwrap_or(""), context);
            state.emit(
                "notification",
                json!({"title": title, "body": message, "level": "info"}),
            );
            let mut sent = false;
            if node.config["telegram"].as_bool().unwrap_or(false) {
                let text = if message.trim().is_empty() {
                    title.clone()
                } else {
                    format!("{title}\n{message}")
                };
                if telegram::notify_owner(state, &text).await.is_ok() {
                    sent = true;
                }
            }
            Ok((
                json!({"notified": true, "title": title, "telegram": sent}),
                None,
            ))
        }
        "approval" => {
            let message = render(
                node.config["message"]
                    .as_str()
                    .unwrap_or("Continue this workflow?"),
                context,
            );
            let timeout = node.config["timeoutSeconds"]
                .as_u64()
                .unwrap_or(120)
                .clamp(5, 600);
            let (id, rx) = state.ask_approval("workflow", &json!({"node": node.id}), &message);
            state.emit("approval.requested", json!({"id": id, "tool": "workflow", "args": {"node": node.id}, "explain": message}));
            let allowed = tokio::select! {
                answer = rx => answer.unwrap_or(false),
                _ = tokio::time::sleep(Duration::from_secs(timeout)) => {
                    state.approvals.lock().unwrap_or_else(|p| p.into_inner()).remove(&id);
                    false
                }
                _ = cancel.cancelled() => {
                    state.approvals.lock().unwrap_or_else(|p| p.into_inner()).remove(&id);
                    return Err("cancelled".into());
                }
            };
            if allowed {
                Ok((json!({"approved": true}), None))
            } else {
                Err("approval was denied or expired".into())
            }
        }
        "complete" => Ok((json!({"done": true}), None)),
        other => Err(format!("unsupported node kind: {other}")),
    }
}

fn save_log(state: &AppState, run_id: &str, log: &[Value]) {
    let conn = state.store.lock();
    let _ = conn.execute(
        "UPDATE workflow_runs SET log=?2 WHERE id=?1",
        rusqlite::params![run_id, Value::Array(log.to_vec()).to_string()],
    );
}

fn finish_run(state: &AppState, run_id: &str, log: &[Value], status: &str, error: Option<&str>) {
    let conn = state.store.lock();
    let _ = conn.execute(
        "UPDATE workflow_runs SET status=?2, ended_at=?3, log=?4, error=?5 WHERE id=?1",
        rusqlite::params![
            run_id,
            status,
            now(),
            Value::Array(log.to_vec()).to_string(),
            error
        ],
    );
}

async fn execute_run(
    state: Arc<AppState>,
    run_id: String,
    workflow_id: String,
    graph: Graph,
    trigger: String,
    input: Value,
    cancel: CancellationToken,
) {
    let mut log: Vec<Value> = Vec::new();
    let mut context = json!({"input": input, "last": Value::Null});
    let mut frontier: VecDeque<String> = graph
        .nodes
        .iter()
        .filter(|node| node.kind == "trigger")
        .filter(|node| {
            let configured = node.config["trigger"].as_str().unwrap_or("manual");
            configured == trigger || (trigger == "manual" && configured == "manual")
        })
        .map(|node| node.id.clone())
        .collect();
    if frontier.is_empty() && trigger == "manual" {
        frontier = graph
            .nodes
            .iter()
            .filter(|node| node.kind == "trigger")
            .map(|node| node.id.clone())
            .collect();
    }
    if frontier.is_empty() {
        frontier = graph
            .nodes
            .iter()
            .filter(|node| node.kind == "trigger")
            .map(|node| node.id.clone())
            .collect();
    }

    let mut status = "succeeded";
    let mut error: Option<String> = None;
    let mut steps = 0usize;

    'outer: while let Some(node_id) = frontier.pop_front() {
        if cancel.is_cancelled() {
            status = "cancelled";
            error = Some("cancelled by the owner".into());
            break;
        }
        let Some(node) = graph.nodes.iter().find(|node| node.id == node_id).cloned() else {
            continue;
        };
        steps += 1;
        if steps > MAX_STEPS {
            status = "failed";
            error = Some(format!(
                "step limit reached ({MAX_STEPS}); the workflow may contain a loop"
            ));
            break;
        }
        let started = std::time::Instant::now();
        let attempts = node.config["retries"].as_u64().unwrap_or(0).min(3) as usize;
        let mut outcome = run_node(&state, &node, &context, &cancel).await;
        let mut attempt = 0;
        while outcome.is_err()
            && attempt < attempts
            && !cancel.is_cancelled()
            && outcome
                .as_ref()
                .err()
                .map(|e| e != "cancelled")
                .unwrap_or(false)
        {
            attempt += 1;
            let backoff = 300u64 * (1 << attempt.min(5) as u32);
            tokio::time::sleep(Duration::from_millis(backoff)).await;
            outcome = run_node(&state, &node, &context, &cancel).await;
        }
        let ms = started.elapsed().as_millis() as u64;
        match outcome {
            Ok((output, handle)) => {
                log.push(json!({
                    "nodeId": node.id, "title": node.title, "kind": node.kind, "status": "succeeded",
                    "attempts": attempt + 1, "ms": ms, "startedAt": now() - ms as i64,
                    "output": as_string(&output).chars().take(1200).collect::<String>(),
                }));
                save_log(&state, &run_id, &log);
                context["last"] = output.clone();
                state.emit("automation.step", json!({"runId": run_id, "workflowId": workflow_id, "nodeId": node.id, "status": "succeeded", "output": output}));
                if node.kind == "complete" {
                    break 'outer;
                }
                // Follow the chosen handle when there is one; otherwise follow every outgoing edge.
                let outgoing: Vec<&Edge> = graph
                    .edges
                    .iter()
                    .filter(|edge| edge.source == node.id)
                    .collect();
                let mut next: Vec<String> = Vec::new();
                if let Some(handle) = handle {
                    for edge in &outgoing {
                        if edge.handle.as_deref() == Some(handle.as_str())
                            || (edge.handle.is_none() && handle == "true")
                        {
                            next.push(edge.target.clone());
                        }
                    }
                } else {
                    for edge in outgoing {
                        next.push(edge.target.clone());
                    }
                }
                for target in next {
                    if !frontier.contains(&target) {
                        frontier.push_back(target);
                    }
                }
            }
            Err(message) => {
                log.push(json!({
                    "nodeId": node.id, "title": node.title, "kind": node.kind, "status": "failed",
                    "attempts": attempt + 1, "ms": ms, "startedAt": now() - ms as i64, "error": message,
                }));
                save_log(&state, &run_id, &log);
                if message == "cancelled" || cancel.is_cancelled() {
                    status = "cancelled";
                    error = Some("cancelled by the owner".into());
                } else {
                    status = "failed";
                    error = Some(format!("{}: {}", node.title, message));
                }
                state.emit("automation.step", json!({"runId": run_id, "workflowId": workflow_id, "nodeId": node.id, "status": "failed", "error": message}));
                break;
            }
        }
    }
    finish_run(&state, &run_id, &log, status, error.as_deref());
    state.finish_run(&run_id);
    {
        let conn = state.store.lock();
        log_activity(
            &conn,
            "automation.run",
            "automation",
            &format!("Workflow run {status}"),
            &format!("{workflow_id} ({trigger})"),
            "medium",
            if status == "succeeded" { "ok" } else { "error" },
            Some(&run_id),
        );
    }
    state.emit(
        "automation.run",
        json!({"runId": run_id, "workflowId": workflow_id, "status": status, "error": error}),
    );
}

pub fn start_run(
    state: Arc<AppState>,
    workflow_id: &str,
    trigger: &str,
    input: Value,
) -> Result<String, String> {
    let (graph_text, enabled): (String, i64) = {
        let conn = state.store.lock();
        conn.query_row(
            "SELECT graph, enabled FROM workflows WHERE id=?1",
            rusqlite::params![workflow_id],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )
        .map_err(|_| format!("workflow not found: {workflow_id}"))?
    };
    if enabled == 0 {
        return Err("this workflow is disabled".into());
    }
    let graph_value: Value = serde_json::from_str(&graph_text)
        .map_err(|e| format!("workflow graph is not valid JSON: {e}"))?;
    let graph = validate(&graph_value)?;
    let run_id = new_id("wr");
    {
        let conn = state.store.lock();
        conn.execute(
            "INSERT INTO workflow_runs(id, workflow_id, status, trigger, started_at, log) VALUES(?1,?2,'running',?3,?4,'[]')",
            rusqlite::params![run_id, workflow_id, trigger, now()],
        )
        .map_err(|e| e.to_string())?;
    }
    let token = CancellationToken::new();
    state
        .runs
        .lock()
        .unwrap_or_else(|p| p.into_inner())
        .insert(run_id.clone(), token.clone());
    let worker = state.clone();
    let rid = run_id.clone();
    let wid = workflow_id.to_string();
    let trig = trigger.to_string();
    crate::spawn_task(async move {
        execute_run(worker, rid, wid, graph, trig, input, token).await;
    });
    Ok(run_id)
}

/// Schedule checks run every 20 seconds. `dailyAt` uses the owner's timezone.
pub fn start_scheduler(state: Arc<AppState>) {
    crate::spawn_task(async move {
        let mut ticker = tokio::time::interval(Duration::from_secs(20));
        loop {
            ticker.tick().await;
            tick_schedules(&state);
        }
    });
}

fn tick_schedules(state: &Arc<AppState>) {
    let workflows: Vec<(String, String)> = {
        let conn = state.store.lock();
        let Ok(mut stmt) = conn.prepare("SELECT id, graph FROM workflows WHERE enabled=1") else {
            return;
        };
        stmt.query_map([], |row| {
            Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?))
        })
        .map(|rows| rows.flatten().collect())
        .unwrap_or_default()
    };
    let local = tasks::local_now();
    let date = local.format("%Y-%m-%d").to_string();
    let hm = local.format("%H:%M").to_string();
    for (id, text) in workflows {
        let Ok(graph) = serde_json::from_str::<Value>(&text).and_then(|value| {
            validate(&value).map_err(|e| {
                serde_json::Error::io(std::io::Error::new(std::io::ErrorKind::InvalidData, e))
            })
        }) else {
            continue;
        };
        for node in graph.nodes.iter().filter(|node| {
            node.kind == "trigger" && node.config["trigger"].as_str() == Some("schedule")
        }) {
            let key = format!("schedule:{}:{}", id, node.id);
            let last = state.setting(&key).unwrap_or_default();
            let due = if let Some(at) = node.config["dailyAt"]
                .as_str()
                .filter(|s| !s.trim().is_empty())
            {
                at.trim() == hm && last != date
            } else if let Some(minutes) = node.config["everyMinutes"].as_u64().filter(|m| *m >= 1) {
                let last_ms: i64 = last.parse().unwrap_or(0);
                now() - last_ms >= (minutes as i64) * 60_000
            } else {
                false
            };
            if due {
                let stamp = if node.config["everyMinutes"].as_u64().is_some() {
                    now().to_string()
                } else {
                    date.clone()
                };
                let _ = state.set_setting(&key, &stamp);
                if let Err(error) = start_run(
                    state.clone(),
                    &id,
                    "schedule",
                    json!({"triggeredAt": now()}),
                ) {
                    let conn = state.store.lock();
                    log_activity(
                        &conn,
                        "automation.schedule",
                        "automation",
                        "Scheduled run could not start",
                        &error,
                        "medium",
                        "error",
                        None,
                    );
                }
            }
        }
    }
}

pub fn list_workflows(state: &AppState) -> Vec<Value> {
    let conn = state.store.lock();
    let Ok(mut stmt) = conn.prepare(
        "SELECT w.id, w.name, w.description, w.graph, w.version, w.enabled, w.created_at, w.updated_at,
           (SELECT status FROM workflow_runs r WHERE r.workflow_id=w.id ORDER BY r.started_at DESC LIMIT 1)
         FROM workflows w ORDER BY w.updated_at DESC",
    ) else {
        return Vec::new();
    };
    stmt.query_map([], |row| {
        let graph: String = row.get(3)?;
        Ok(json!({
            "id": row.get::<_, String>(0)?,
            "name": row.get::<_, String>(1)?,
            "description": row.get::<_, String>(2)?,
            "graph": serde_json::from_str::<Value>(&graph).unwrap_or(json!({"nodes": [], "edges": []})),
            "version": row.get::<_, i64>(4)?,
            "enabled": row.get::<_, i64>(5)? != 0,
            "createdAt": row.get::<_, i64>(6)?,
            "updatedAt": row.get::<_, i64>(7)?,
            "lastStatus": row.get::<_, Option<String>>(8)?,
        }))
    })
    .map(|rows| rows.flatten().collect())
    .unwrap_or_default()
}

pub fn save_workflow(
    state: &AppState,
    id: Option<&str>,
    name: &str,
    description: &str,
    graph: &Value,
    enabled: bool,
) -> Result<Value, String> {
    let name = name.trim();
    if name.is_empty() {
        return Err("a workflow needs a name".into());
    }
    validate(graph)?;
    let stamp = now();
    let id = match id {
        Some(existing) if !existing.is_empty() => existing.to_string(),
        _ => new_id("wf"),
    };
    let conn = state.store.lock();
    let exists: i64 = conn
        .query_row(
            "SELECT COUNT(*) FROM workflows WHERE id=?1",
            rusqlite::params![id],
            |row| row.get(0),
        )
        .unwrap_or(0);
    if exists == 0 {
        conn.execute(
            "INSERT INTO workflows(id, name, description, graph, version, enabled, created_at, updated_at) VALUES(?1,?2,?3,?4,1,?5,?6,?6)",
            rusqlite::params![id, name.chars().take(80).collect::<String>(), description.chars().take(400).collect::<String>(), graph.to_string(), enabled as i64, stamp],
        )
        .map_err(|e| e.to_string())?;
    } else {
        conn.execute(
            "UPDATE workflows SET name=?2, description=?3, graph=?4, version=version+1, enabled=?5, updated_at=?6 WHERE id=?1",
            rusqlite::params![id, name.chars().take(80).collect::<String>(), description.chars().take(400).collect::<String>(), graph.to_string(), enabled as i64, stamp],
        )
        .map_err(|e| e.to_string())?;
    }
    log_activity(
        &conn,
        "automation.saved",
        "owner",
        &format!("Workflow saved: {name}"),
        "",
        "low",
        "ok",
        None,
    );
    drop(conn);
    list_workflows(state)
        .into_iter()
        .find(|workflow| workflow["id"] == id)
        .ok_or_else(|| "workflow disappeared after saving".to_string())
}

pub fn list_runs(state: &AppState, workflow_id: Option<&str>, limit: usize) -> Vec<Value> {
    let conn = state.store.lock();
    let limit = limit.clamp(1, 200) as i64;
    let sql = "SELECT id, workflow_id, status, trigger, started_at, ended_at, log, error FROM workflow_runs
               WHERE (?1 IS NULL OR workflow_id = ?1) ORDER BY started_at DESC LIMIT ?2";
    let Ok(mut stmt) = conn.prepare(sql) else {
        return Vec::new();
    };
    stmt.query_map(rusqlite::params![workflow_id, limit], |row| {
        let log: String = row.get(6)?;
        Ok(json!({
            "id": row.get::<_, String>(0)?,
            "workflowId": row.get::<_, String>(1)?,
            "status": row.get::<_, String>(2)?,
            "trigger": row.get::<_, String>(3)?,
            "startedAt": row.get::<_, i64>(4)?,
            "endedAt": row.get::<_, Option<i64>>(5)?,
            "log": serde_json::from_str::<Value>(&log).unwrap_or(json!([])),
            "error": row.get::<_, Option<String>>(7)?,
        }))
    })
    .map(|rows| rows.flatten().collect())
    .unwrap_or_default()
}

pub fn delete_workflow(state: &AppState, id: &str) -> Result<(), String> {
    let conn = state.store.lock();
    conn.execute(
        "DELETE FROM workflow_runs WHERE workflow_id=?1",
        rusqlite::params![id],
    )
    .map_err(|e| e.to_string())?;
    conn.execute("DELETE FROM workflows WHERE id=?1", rusqlite::params![id])
        .map_err(|e| e.to_string())?;
    Ok(())
}

/// Templates the editor offers as starting points.
pub fn templates() -> Value {
    json!([
        {
            "name": "Daily briefing",
            "description": "Every morning at 08:00: read today's tasks, ask the model for priorities, send the summary on Telegram.",
            "graph": {
                "nodes": [
                    {"id": "trigger-1", "type": "viz", "position": {"x": 40, "y": 180}, "data": {"kind": "trigger", "title": "Every day 08:00", "config": {"trigger": "schedule", "dailyAt": "08:00"}}},
                    {"id": "tool-1", "type": "viz", "position": {"x": 300, "y": 180}, "data": {"kind": "tool", "title": "Read today's tasks", "config": {"tool": "tasks_list", "args": {"filter": "today"}}}},
                    {"id": "ai-1", "type": "viz", "position": {"x": 560, "y": 180}, "data": {"kind": "ai", "title": "Prepare priorities", "config": {"prompt": "Here are today's tasks as JSON. Write a short plan with the three most important priorities first.\n\n{{last}}"}}},
                    {"id": "notify-1", "type": "viz", "position": {"x": 820, "y": 180}, "data": {"kind": "notify", "title": "Send the briefing", "config": {"title": "Daily briefing", "message": "{{last}}", "telegram": true}}},
                    {"id": "done-1", "type": "viz", "position": {"x": 1080, "y": 180}, "data": {"kind": "complete", "title": "Done", "config": {}}}
                ],
                "edges": [
                    {"id": "e1", "source": "trigger-1", "target": "tool-1"},
                    {"id": "e2", "source": "tool-1", "target": "ai-1"},
                    {"id": "e3", "source": "ai-1", "target": "notify-1"},
                    {"id": "e4", "source": "notify-1", "target": "done-1"}
                ]
            }
        },
        {
            "name": "Build check",
            "description": "Manual trigger: compile the workspace, analyse errors with the model if the build fails.",
            "graph": {
                "nodes": [
                    {"id": "trigger-1", "type": "viz", "position": {"x": 40, "y": 180}, "data": {"kind": "trigger", "title": "Manual start", "config": {"trigger": "manual"}}},
                    {"id": "tool-1", "type": "viz", "position": {"x": 300, "y": 180}, "data": {"kind": "tool", "title": "cargo check", "config": {"tool": "process_run", "args": {"program": "cargo", "args": ["check"], "explain": "Compile-check the Rust workspace", "timeout_seconds": 120}, "preApproved": true}}},
                    {"id": "branch-1", "type": "viz", "position": {"x": 560, "y": 180}, "data": {"kind": "branch", "title": "Did it pass?", "config": {"left": "{{last}}", "op": "contains", "right": "\"ok\":true"}}},
                    {"id": "ai-1", "type": "viz", "position": {"x": 820, "y": 80}, "data": {"kind": "ai", "title": "Explain errors", "config": {"prompt": "This Rust build failed. List the errors and the smallest fixes:\n\n{{last}}"}}},
                    {"id": "notify-1", "type": "viz", "position": {"x": 1040, "y": 200}, "data": {"kind": "notify", "title": "Report", "config": {"title": "Build check", "message": "{{last}}", "telegram": true}}},
                    {"id": "done-1", "type": "viz", "position": {"x": 1260, "y": 200}, "data": {"kind": "complete", "title": "Done", "config": {}}}
                ],
                "edges": [
                    {"id": "e1", "source": "trigger-1", "target": "tool-1"},
                    {"id": "e2", "source": "tool-1", "target": "branch-1"},
                    {"id": "e3", "source": "branch-1", "target": "ai-1", "sourceHandle": "false"},
                    {"id": "e4", "source": "branch-1", "target": "notify-1", "sourceHandle": "true"},
                    {"id": "e5", "source": "ai-1", "target": "notify-1"},
                    {"id": "e6", "source": "notify-1", "target": "done-1"}
                ]
            }
        }
    ])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn validation_refuses_broken_graphs() {
        assert!(validate(&json!({"nodes": [], "edges": []})).is_err());
        assert!(
            validate(&json!({"nodes": [{"id": "a", "kind": "condition"}], "edges": []})).is_err(),
            "needs a trigger"
        );
        assert!(validate(&json!({"nodes": [{"id": "a", "kind": "trigger"}, {"id": "b", "kind": "unknown"}], "edges": []})).is_err());
        assert!(validate(&json!({"nodes": [{"id": "a", "kind": "trigger"}], "edges": [{"source": "a", "target": "ghost"}]})).is_err());
        assert!(validate(&json!({"nodes": [{"id": "a", "kind": "trigger"}], "edges": [{"source": "a", "target": "a"}]})).is_err());
        assert!(validate(&json!({"nodes": [{"id": "a", "kind": "trigger"}], "edges": []})).is_ok());
    }

    #[test]
    fn conditions_compare_rendered_values() {
        let context = json!({"last": "Build failed with 3 errors", "input": ""});
        assert!(evaluate(
            &json!({"op": "contains", "right": "errors"}),
            &context
        ));
        assert!(!evaluate(&json!({"op": "equals", "right": "ok"}), &context));
        assert!(evaluate(
            &json!({"left": "42", "op": "gt", "right": "10"}),
            &context
        ));
        assert!(evaluate(&json!({"op": "exists"}), &context));
    }

    #[test]
    fn templates_are_valid_workflows() {
        for template in templates().as_array().unwrap() {
            validate(&template["graph"]).expect("every template must validate");
        }
    }

    #[tokio::test]
    async fn a_workflow_with_an_unapproved_high_risk_tool_fails_instead_of_running_it() {
        let home = std::env::temp_dir().join(format!("jarvis-wf-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&home);
        let state = AppState::new(home.clone(), Arc::new(|_, _| {})).unwrap();
        let graph = json!({
            "nodes": [
                {"id": "t", "kind": "trigger", "title": "start", "config": {"trigger": "manual"}},
                {"id": "x", "kind": "tool", "title": "shell", "config": {"tool": "shell_pwsh", "args": {"command": "echo hi", "explain": "test"}}}
            ],
            "edges": [{"source": "t", "target": "x"}]
        });
        let saved = save_workflow(&state, None, "Unsafe", "", &graph, true).unwrap();
        let id = saved["id"].as_str().unwrap().to_string();
        let run = start_run(state.clone(), &id, "manual", json!({})).unwrap();
        for _ in 0..100 {
            let runs = list_runs(&state, Some(&id), 1);
            if runs[0]["status"] != "running" {
                assert_eq!(runs[0]["status"], "failed");
                assert!(
                    runs[0]["error"]
                        .as_str()
                        .unwrap_or("")
                        .contains("pre-approved"),
                    "{}",
                    runs[0]["error"]
                );
                let steps = runs[0]["log"].as_array().unwrap();
                let tool_step = steps
                    .iter()
                    .find(|step| step["nodeId"] == "x")
                    .expect("the tool node must be logged");
                assert_eq!(tool_step["status"], "failed");
                assert_eq!(
                    steps.iter().find(|step| step["nodeId"] == "t").unwrap()["status"],
                    "succeeded"
                );
                let _ = std::fs::remove_dir_all(&home);
                return;
            }
            tokio::time::sleep(Duration::from_millis(30)).await;
        }
        panic!("run {run} did not finish");
    }

    #[tokio::test]
    async fn a_branch_runs_only_the_chosen_path_and_logs_each_step() {
        let home = std::env::temp_dir().join(format!("jarvis-wf-branch-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&home);
        let state = AppState::new(home.clone(), Arc::new(|_, _| {})).unwrap();
        let graph = json!({
            "nodes": [
                {"id": "t", "kind": "trigger", "title": "start", "config": {"trigger": "manual"}},
                {"id": "c", "kind": "branch", "title": "check", "config": {"left": "{{last}}", "op": "contains", "right": "never"}},
                {"id": "yes", "kind": "notify", "title": "unused", "config": {"title": "unused", "message": "unused"}},
                {"id": "no", "kind": "notify", "title": "taken", "config": {"title": "taken", "message": "went false"}}
            ],
            "edges": [
                {"source": "t", "target": "c"},
                {"source": "c", "target": "yes", "sourceHandle": "true"},
                {"source": "c", "target": "no", "sourceHandle": "false"}
            ]
        });
        let saved = save_workflow(&state, None, "Branch test", "", &graph, true).unwrap();
        let id = saved["id"].as_str().unwrap().to_string();
        let _ = start_run(state.clone(), &id, "manual", json!({"note": "hello"})).unwrap();
        for _ in 0..100 {
            let runs = list_runs(&state, Some(&id), 1);
            if runs[0]["status"] != "running" {
                assert_eq!(runs[0]["status"], "succeeded", "{}", runs[0]);
                let log = runs[0]["log"].as_array().unwrap();
                let titles: Vec<&str> = log
                    .iter()
                    .map(|step| step["title"].as_str().unwrap_or(""))
                    .collect();
                assert!(titles.contains(&"taken"));
                assert!(!titles.contains(&"unused"));
                let _ = std::fs::remove_dir_all(&home);
                return;
            }
            tokio::time::sleep(Duration::from_millis(30)).await;
        }
        panic!("run did not finish");
    }
}
