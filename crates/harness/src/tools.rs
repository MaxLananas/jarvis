//! Unified tool runtime: typed registry, validated schemas, parallel calls,
//! timeouts and cancellation, journaled in/out, replay.
//!
//! The shape mirrors the existing desktop registry (`crates/jarvis/src/tools.rs`:
//! a catalog of name/description/risk/parameters, the model only ever
//! *proposes* a call). What this module adds for agent runs is the execution
//! contract the loop needs: schema validation before anything runs, a
//! timeout on every call, a cancel flag, parallel batches, and a journaled
//! call/result pair per invocation so a session can be replayed.
//!
//! Timeout mechanism: each call runs on its own thread and the caller waits
//! with a deadline. ponytail: a timed-out thread is detached, not killed —
//! Rust cannot kill threads safely. Built-in tools are short filesystem
//! operations that check the cancel flag; a tool that blocks forever is
//! reported as timed out immediately but keeps running in the background.
//! Ceiling lifted when a tool grows a cooperative stop of its own.

use crate::clock::{Clock, SystemClock};
use crate::journal::{Journal, JournalEvent};
use crate::schema;
use proxtrace_core::jail::Jail;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

/// How dangerous a tool is, judged before the machine is asked (same table
/// spirit as the desktop registry; the harness never lets the model approve).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Risk {
    Low,
    Medium,
    High,
}

/// One proposed tool invocation.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct ToolCall {
    #[serde(default)]
    pub id: String,
    pub name: String,
    pub args: Value,
}

/// The recorded outcome of one call. `output` is a JSON value so outcomes
/// journal, replay and cross process boundaries without conversion.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct ToolOutcome {
    pub call_id: String,
    pub tool: String,
    pub ok: bool,
    pub output: Value,
    pub error: Option<String>,
    pub ms: u64,
}

/// Who may approve a high-risk call (shell tiers, exec). Returns the
/// owner's verdict; `None` on the context means "nobody can approve",
/// which every risky tool must treat as a refusal.
pub type ToolApprover = Arc<dyn Fn(&str, &str) -> bool + Send + Sync>;

/// Everything a tool may need besides its arguments.
#[derive(Clone)]
pub struct ToolCtx {
    pub root: PathBuf,
    pub run_id: String,
    pub cancel: Arc<AtomicBool>,
    /// Write confinement: when set, file-mutating tools may only touch
    /// paths under one of these workspace-relative prefixes (team v2
    /// scopes, enforced HERE in the tool layer — not by the prompt).
    pub write_scope: Option<Vec<String>>,
    pub approver: Option<ToolApprover>,
}

/// Is `relative` (workspace-relative, `/`-separated) inside any scope
/// prefix? Prefix match on path segments, case-insensitive (Windows roots).
pub fn path_in_scope(relative: &str, scope: &[String]) -> bool {
    let rel = relative.replace('\\', "/").trim_matches('/').to_lowercase();
    scope.iter().any(|prefix| {
        let p = prefix.replace('\\', "/").trim_matches('/').to_lowercase();
        p.is_empty() || rel == p || rel.starts_with(&format!("{p}/"))
    })
}

/// Enforce the write scope for a jailed absolute path under `root`.
pub fn enforce_write_scope(ctx: &ToolCtx, absolute: &Path) -> Result<(), String> {
    let Some(scope) = &ctx.write_scope else { return Ok(()) };
    let root_canon = ctx.root.canonicalize().unwrap_or_else(|_| ctx.root.clone());
    let rel = absolute
        .strip_prefix(&root_canon)
        .or_else(|_| absolute.strip_prefix(&ctx.root))
        .map(|p| p.to_string_lossy().replace('\\', "/"))
        .unwrap_or_else(|_| absolute.to_string_lossy().replace('\\', "/"));
    if path_in_scope(&rel, scope) {
        Ok(())
    } else {
        Err(format!("SCOPE_VIOLATION: {rel} is outside this worker's write scope [{}]", scope.join(", ")))
    }
}

impl ToolCtx {
    pub fn is_cancelled(&self) -> bool {
        self.cancel.load(Ordering::Relaxed)
    }
}

/// A tool: a name, a JSON schema for its arguments, and a synchronous run.
/// Synchronous on purpose: the whole harness core is sync, so evals and
/// replay are deterministic and thread-per-call gives parallelism + timeouts.
pub trait Tool: Send + Sync {
    fn name(&self) -> &str;
    fn description(&self) -> &str;
    fn parameters(&self) -> Value;
    fn risk(&self) -> Risk;
    fn run(&self, args: &Value, ctx: &ToolCtx) -> Result<Value, String>;
}

/// The registry plus the execution contract around it.
pub struct Registry {
    tools: BTreeMap<String, Arc<dyn Tool>>,
    journal: Option<Arc<Journal>>,
    clock: Arc<dyn Clock>,
    pub default_timeout_ms: u64,
    pub write_scope: Option<Vec<String>>,
    pub approver: Option<ToolApprover>,
}

impl Clone for Registry {
    fn clone(&self) -> Registry {
        Registry {
            tools: self.tools.clone(),
            journal: self.journal.clone(),
            clock: self.clock.clone(),
            default_timeout_ms: self.default_timeout_ms,
            write_scope: self.write_scope.clone(),
            approver: self.approver.clone(),
        }
    }
}

impl Registry {
    pub fn new() -> Registry {
        Registry {
            tools: BTreeMap::new(),
            journal: None,
            clock: Arc::new(SystemClock),
            default_timeout_ms: 30_000,
            write_scope: None,
            approver: None,
        }
    }

    pub fn with_journal(mut self, journal: Arc<Journal>) -> Registry {
        self.journal = Some(journal);
        self
    }

    /// A copy of this registry confined to `scope` for writes (team
    /// workers). Tools, journal and clock are shared; only the
    /// confinement differs — enforcement lives in the tools themselves.
    pub fn for_scope(&self, scope: Vec<String>) -> Registry {
        let mut copy = self.clone();
        copy.write_scope = Some(scope);
        copy
    }

    /// A copy whose risky tools ask `approver` first. The desktop bridge
    /// wires this to the app's AskDesk approval flow.
    pub fn with_approver(&self, approver: ToolApprover) -> Registry {
        let mut copy = self.clone();
        copy.approver = Some(approver);
        copy
    }

    /// Is `journal` the registry's own journal? The executor uses this
    /// to avoid double-recording tool events when the registry already
    /// journals into the run journal.
    pub fn journal_is(&self, journal: &Arc<Journal>) -> bool {
        match &self.journal {
            Some(existing) => Arc::ptr_eq(existing, journal),
            None => false,
        }
    }

    pub fn with_clock(mut self, clock: Arc<dyn Clock>) -> Registry {
        self.clock = clock;
        self
    }

    pub fn register(&mut self, tool: Arc<dyn Tool>) -> Result<(), String> {
        let name = tool.name().to_string();
        if self.tools.contains_key(&name) {
            return Err(format!("tool \"{name}\" is already registered"));
        }
        self.tools.insert(name, tool);
        Ok(())
    }

    pub fn names(&self) -> Vec<String> {
        self.tools.keys().cloned().collect()
    }

    pub fn get(&self, name: &str) -> Option<Arc<dyn Tool>> {
        self.tools.get(name).cloned()
    }

    /// Tool schemas in provider wire format (OpenAI-compatible function list).
    pub fn schemas_json(&self) -> Vec<Value> {
        self.tools
            .values()
            .map(|t| {
                json!({
                    "type": "function",
                    "function": {
                        "name": t.name(),
                        "description": t.description(),
                        "parameters": t.parameters(),
                    }
                })
            })
            .collect()
    }

    fn record(&self, ev: JournalEvent) {
        if let Some(j) = &self.journal {
            j.record(ev);
        }
    }

    /// Execute one call with validation, journaling, timeout and cancel.
    /// Never panics on tool failure: every path lands in a `ToolOutcome`.
    pub fn call(
        &self,
        call: &ToolCall,
        root: &Path,
        run_id: &str,
        timeout_ms: Option<u64>,
        cancel: &Arc<AtomicBool>,
    ) -> ToolOutcome {
        let started = self.clock.now_ms();
        let finish = |ok: bool, output: Value, error: Option<String>, reg: &Registry| -> ToolOutcome {
            let ms = (reg.clock.now_ms() - started).max(0) as u64;
            reg.record(JournalEvent::ToolResult {
                run_id: run_id.to_string(),
                call_id: call.id.clone(),
                tool: call.name.clone(),
                ok,
                output: output.clone(),
                ms,
                ts: reg.clock.now_ms(),
            });
            ToolOutcome { call_id: call.id.clone(), tool: call.name.clone(), ok, output, error, ms }
        };

        self.record(JournalEvent::ToolCall {
            run_id: run_id.to_string(),
            call_id: call.id.clone(),
            tool: call.name.clone(),
            args: call.args.clone(),
            ts: started,
        });

        if cancel.load(Ordering::Relaxed) {
            return finish(false, Value::Null, Some("cancelled before execution".into()), self);
        }
        let Some(tool) = self.tools.get(&call.name) else {
            return finish(false, Value::Null, Some(format!("unknown tool \"{}\"", call.name)), self);
        };
        if let Err(e) = schema::validate(&call.args, &tool.parameters()) {
            return finish(false, Value::Null, Some(format!("invalid arguments: {e}")), self);
        }

        let ctx = ToolCtx {
            root: root.to_path_buf(),
            run_id: run_id.to_string(),
            cancel: cancel.clone(),
            write_scope: self.write_scope.clone(),
            approver: self.approver.clone(),
        };
        let (tx, rx) = std::sync::mpsc::channel();
        let tool = tool.clone();
        let args = call.args.clone();
        std::thread::spawn(move || {
            let _ = tx.send(tool.run(&args, &ctx));
        });
        let budget = Duration::from_millis(timeout_ms.unwrap_or(self.default_timeout_ms));
        match rx.recv_timeout(budget) {
            Ok(Ok(output)) => finish(true, output, None, self),
            Ok(Err(e)) => finish(false, Value::Null, Some(e), self),
            Err(_) => finish(
                false,
                Value::Null,
                Some(format!("tool \"{}\" timed out after {budget:?}", call.name)),
                self,
            ),
        }
    }

    /// Execute a batch concurrently (one thread per call, seeded through
    /// `call`), returning outcomes in request order. A slow call never
    /// blocks its neighbours beyond its own timeout.
    pub fn call_parallel(
        &self,
        calls: &[ToolCall],
        root: &Path,
        run_id: &str,
        timeout_ms: Option<u64>,
        cancel: &Arc<AtomicBool>,
    ) -> Vec<ToolOutcome> {
        self.call_parallel_scoped(calls, root, run_id, timeout_ms, cancel)
    }

    fn call_parallel_scoped(
        &self,
        calls: &[ToolCall],
        root: &Path,
        run_id: &str,
        timeout_ms: Option<u64>,
        cancel: &Arc<AtomicBool>,
    ) -> Vec<ToolOutcome> {
        let results: Arc<Mutex<Vec<(usize, ToolOutcome)>>> = Arc::new(Mutex::new(Vec::new()));
        std::thread::scope(|scope| {
            for (i, call) in calls.iter().enumerate() {
                let results = results.clone();
                scope.spawn(move || {
                    let outcome = self.call(call, root, run_id, timeout_ms, cancel);
                    results.lock().expect("results poisoned").push((i, outcome));
                });
            }
        });
        let mut indexed = results.lock().expect("results poisoned").clone();
        indexed.sort_by_key(|(i, _)| *i);
        indexed.into_iter().map(|(_, o)| o).collect()
    }
}

impl Default for Registry {
    fn default() -> Registry {
        Registry::new()
    }
}

/// Replay a recorded run: re-execute every journaled tool call and compare
/// with the recorded result. Returns (total, matched, mismatch details).
/// Read-only tools replay exactly; `fs_write` replays idempotently; a tool
/// whose output legitimately changed (clock, network) shows up here as a
/// mismatch rather than being hidden — that is the point of the exercise.
pub fn replay(events: &[JournalEvent], registry: &Registry, root: &Path, new_run_id: &str) -> (usize, usize, Vec<String>) {
    let mut recorded: BTreeMap<String, (String, bool, Value)> = BTreeMap::new();
    let mut order: Vec<ToolCall> = Vec::new();
    for ev in events {
        match ev {
            JournalEvent::ToolCall { call_id, tool, args, .. } => {
                order.push(ToolCall { id: call_id.clone(), name: tool.clone(), args: args.clone() });
            }
            JournalEvent::ToolResult { call_id, tool, ok, output, .. } => {
                recorded.insert(call_id.clone(), (tool.clone(), *ok, output.clone()));
            }
            _ => {}
        }
    }
    let cancel = Arc::new(AtomicBool::new(false));
    let mut matched = 0usize;
    let mut mismatches = Vec::new();
    for call in &order {
        let Some((tool, ok, output)) = recorded.get(&call.id) else {
            mismatches.push(format!("call {} ({}) has no recorded result", call.id, call.name));
            continue;
        };
        let outcome = registry.call(call, root, new_run_id, None, &cancel);
        if outcome.tool == *tool && outcome.ok == *ok && &outcome.output == output {
            matched += 1;
        } else {
            mismatches.push(format!(
                "call {} ({}): recorded ok={ok} output={output}, replay ok={} output={}",
                call.id, call.name, outcome.ok, outcome.output
            ));
        }
    }
    (order.len(), matched, mismatches)
}

// ─────────────────────────────────────────────────────────────────────────────
// Built-in filesystem tools, jailed to the run root.
// ─────────────────────────────────────────────────────────────────────────────

/// Public schema helper for tool authors outside this module.
pub fn obj_schema(properties: Value, required: &[&str]) -> Value {
    obj(properties, required)
}

fn obj(properties: Value, required: &[&str]) -> Value {
    json!({"type": "object", "properties": properties, "required": required, "additionalProperties": false})
}

/// The jail: lexical admission (reused from proxtrace-core) gives a
/// backslash-relative path; we re-join it under the platform root and, when
/// the target exists, verify the canonical path is still inside.
/// Public jail admission for tool modules (returns the absolute path).
pub fn jailed_path(root: &Path, requested: &str) -> Result<PathBuf, String> {
    jailed(root, requested)
}

fn jailed(root: &Path, requested: &str) -> Result<PathBuf, String> {
    let canonical_root = root.canonicalize().map_err(|e| format!("root {} unreadable: {e}", root.display()))?;
    let jail = Jail::new(canonical_root.to_string_lossy().to_string(), cfg!(windows));
    let admitted = jail.admit(requested).map_err(|r| format!("{} ({})", r.detail, r.code()))?;
    let mut path = canonical_root.clone();
    if !admitted.relative.is_empty() {
        for part in admitted.relative.split('\\') {
            if !part.is_empty() {
                path.push(part);
            }
        }
    }
    if path.exists() {
        let real = path.canonicalize().map_err(|e| format!("cannot resolve {}: {e}", path.display()))?;
        if !real.starts_with(&canonical_root) {
            return Err(format!("{} resolves outside the workspace", requested));
        }
    }
    Ok(path)
}

fn path_arg(args: &Value) -> Result<String, String> {
    args.get("path")
        .and_then(Value::as_str)
        .map(str::to_string)
        .ok_or_else(|| "missing \"path\"".to_string())
}

struct FsList;
impl Tool for FsList {
    fn name(&self) -> &str { "fs_list" }
    fn description(&self) -> &str { "List one folder inside the workspace. Paths are relative to the workspace." }
    fn parameters(&self) -> Value {
        obj(
            json!({"path": {"type": "string", "description": "Relative folder, '.' for the workspace root"}}),
            &["path"],
        )
    }
    fn risk(&self) -> Risk { Risk::Low }
    fn run(&self, args: &Value, ctx: &ToolCtx) -> Result<Value, String> {
        let rel = path_arg(args)?;
        let dir = if rel == "." { ctx.root.clone() } else { jailed(&ctx.root, &rel)? };
        let mut entries = Vec::new();
        let rd = std::fs::read_dir(&dir).map_err(|e| format!("cannot list {}: {e}", dir.display()))?;
        for entry in rd.flatten() {
            let name = entry.file_name().to_string_lossy().to_string();
            let is_dir = entry.file_type().map(|t| t.is_dir()).unwrap_or(false);
            entries.push(json!({"name": name, "dir": is_dir}));
        }
        entries.sort_by(|a, b| a["name"].as_str().cmp(&b["name"].as_str()));
        Ok(json!({"path": rel, "entries": entries}))
    }
}

struct FsRead;
impl Tool for FsRead {
    fn name(&self) -> &str { "fs_read" }
    fn description(&self) -> &str { "Read one text file inside the workspace." }
    fn parameters(&self) -> Value { obj(json!({"path": {"type": "string"}}), &["path"]) }
    fn risk(&self) -> Risk { Risk::Low }
    fn run(&self, args: &Value, ctx: &ToolCtx) -> Result<Value, String> {
        let rel = path_arg(args)?;
        let path = jailed(&ctx.root, &rel)?;
        let bytes = std::fs::read(&path).map_err(|e| format!("cannot read {rel}: {e}"))?;
        let text = String::from_utf8(bytes).map_err(|_| format!("{rel} is not UTF-8 text"))?;
        Ok(json!({"path": rel, "text": text}))
    }
}

struct FsWrite;
impl Tool for FsWrite {
    fn name(&self) -> &str { "fs_write" }
    fn description(&self) -> &str { "Create or replace one text file inside the workspace. Parent folders are created." }
    fn parameters(&self) -> Value {
        obj(json!({"path": {"type": "string"}, "text": {"type": "string"}}), &["path", "text"])
    }
    fn risk(&self) -> Risk { Risk::Medium }
    fn run(&self, args: &Value, ctx: &ToolCtx) -> Result<Value, String> {
        let rel = path_arg(args)?;
        let text = args.get("text").and_then(Value::as_str).ok_or("missing \"text\"")?;
        let path = jailed(&ctx.root, &rel)?;
        enforce_write_scope(ctx, &path)?;
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).map_err(|e| format!("cannot create {}: {e}", parent.display()))?;
            // Re-admit after creating parents: the lexical check ran on a
            // path that did not exist; the canonical check runs now.
            let path = jailed(&ctx.root, &rel)?;
            std::fs::write(&path, text).map_err(|e| format!("cannot write {rel}: {e}"))?;
            return Ok(json!({"path": rel, "bytes": text.len()}));
        }
        std::fs::write(&path, text).map_err(|e| format!("cannot write {rel}: {e}"))?;
        Ok(json!({"path": rel, "bytes": text.len()}))
    }
}

struct FsSearch;
impl Tool for FsSearch {
    fn name(&self) -> &str { "fs_search" }
    fn description(&self) -> &str { "Search text file contents inside the workspace for a needle. Returns up to 50 matches." }
    fn parameters(&self) -> Value {
        obj(
            json!({"needle": {"type": "string"}, "path": {"type": "string", "description": "Folder to search, '.' for the root"}}),
            &["needle"],
        )
    }
    fn risk(&self) -> Risk { Risk::Low }
    fn run(&self, args: &Value, ctx: &ToolCtx) -> Result<Value, String> {
        let needle = args.get("needle").and_then(Value::as_str).ok_or("missing \"needle\"")?;
        let rel = args.get("path").and_then(Value::as_str).unwrap_or(".");
        let base = if rel == "." { ctx.root.clone() } else { jailed(&ctx.root, rel)? };
        let mut hits = Vec::new();
        search_walk(&base, &ctx.root, needle, &mut hits);
        hits.truncate(50);
        Ok(json!({"needle": needle, "matches": hits}))
    }
}

fn search_walk(dir: &Path, root: &Path, needle: &str, hits: &mut Vec<Value>) {
    let Ok(rd) = std::fs::read_dir(dir) else { return };
    for entry in rd.flatten() {
        if hits.len() >= 50 {
            return;
        }
        let p = entry.path();
        if entry.file_type().map(|t| t.is_dir()).unwrap_or(false) {
            let name = entry.file_name().to_string_lossy().to_string();
            if name != ".git" && name != "target" && name != "node_modules" {
                search_walk(&p, root, needle, hits);
            }
        } else if let Ok(text) = std::fs::read_to_string(&p) {
            if text.contains(needle) {
                let rel = p.strip_prefix(root).unwrap_or(&p).to_string_lossy().to_string();
                hits.push(json!({"path": rel}));
            }
        }
    }
}

struct FsStat;
impl Tool for FsStat {
    fn name(&self) -> &str { "fs_stat" }
    fn description(&self) -> &str { "Size and kind of one path inside the workspace, without reading it." }
    fn parameters(&self) -> Value { obj(json!({"path": {"type": "string"}}), &["path"]) }
    fn risk(&self) -> Risk { Risk::Low }
    fn run(&self, args: &Value, ctx: &ToolCtx) -> Result<Value, String> {
        let rel = path_arg(args)?;
        let path = jailed(&ctx.root, &rel)?;
        let md = std::fs::metadata(&path).map_err(|e| format!("cannot stat {rel}: {e}"))?;
        Ok(json!({"path": rel, "bytes": md.len(), "dir": md.is_dir()}))
    }
}

/// A registry preloaded with the five built-in filesystem tools.
pub fn builtin_registry(root: &Path) -> Result<Registry, String> {
    let mut reg = Registry::new();
    for tool in [
        Arc::new(FsList) as Arc<dyn Tool>,
        Arc::new(FsRead),
        Arc::new(FsWrite),
        Arc::new(FsSearch),
        Arc::new(FsStat),
    ] {
        reg.register(tool)?;
    }
    // The root must exist for the jail's canonicalisation; creating it is
    // the caller's workspace decision, made explicit here.
    let _ = root;
    Ok(reg)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::clock::FakeClock;
    use crate::journal::Journal;
    use std::sync::atomic::AtomicBool;

    struct Echo;
    impl Tool for Echo {
        fn name(&self) -> &str { "echo" }
        fn description(&self) -> &str { "Echo text back." }
        fn parameters(&self) -> Value {
            obj(json!({"text": {"type": "string"}}), &["text"])
        }
        fn risk(&self) -> Risk { Risk::Low }
        fn run(&self, args: &Value, _ctx: &ToolCtx) -> Result<Value, String> {
            Ok(json!({"echo": args["text"]}))
        }
    }

    struct Sleeper;
    impl Tool for Sleeper {
        fn name(&self) -> &str { "sleep_ms" }
        fn description(&self) -> &str { "Sleep then answer." }
        fn parameters(&self) -> Value {
            obj(json!({"ms": {"type": "integer", "minimum": 0}}), &["ms"])
        }
        fn risk(&self) -> Risk { Risk::Low }
        fn run(&self, args: &Value, _ctx: &ToolCtx) -> Result<Value, String> {
            let ms = args["ms"].as_u64().unwrap_or(0);
            std::thread::sleep(Duration::from_millis(ms));
            Ok(json!({"slept": ms}))
        }
    }

    fn setup() -> (Registry, std::path::PathBuf, Arc<Journal>) {
        let dir = std::env::temp_dir().join(format!("harness-tools-{}-{:?}", std::process::id(), std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos()));
        std::fs::create_dir_all(&dir).unwrap();
        let journal = Arc::new(Journal::in_memory());
        let mut reg = builtin_registry(&dir).unwrap().with_journal(journal.clone()).with_clock(Arc::new(FakeClock::new(0)));
        reg.register(Arc::new(Echo)).unwrap();
        reg.register(Arc::new(Sleeper)).unwrap();
        (reg, dir, journal)
    }

    fn call(id: &str, name: &str, args: Value) -> ToolCall {
        ToolCall { id: id.into(), name: name.into(), args }
    }

    #[test]
    fn builtin_fs_tools_round_trip_inside_the_jail() {
        let (reg, dir, _j) = setup();
        let cancel = Arc::new(AtomicBool::new(false));
        let w = reg.call(&call("1", "fs_write", json!({"path": "sub/a.txt", "text": "bonjour"})), &dir, "r", None, &cancel);
        assert!(w.ok, "{}", w.error.clone().unwrap_or_default());
        let r = reg.call(&call("2", "fs_read", json!({"path": "sub/a.txt"})), &dir, "r", None, &cancel);
        assert_eq!(r.output["text"], "bonjour");
        let l = reg.call(&call("3", "fs_list", json!({"path": "sub"})), &dir, "r", None, &cancel);
        assert_eq!(l.output["entries"][0]["name"], "a.txt");
        let s = reg.call(&call("4", "fs_search", json!({"needle": "bonjour"})), &dir, "r", None, &cancel);
        assert_eq!(s.output["matches"].as_array().unwrap().len(), 1);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn escapes_and_bad_arguments_are_refused_before_execution() {
        let (reg, dir, _j) = setup();
        let cancel = Arc::new(AtomicBool::new(false));
        let esc = reg.call(&call("1", "fs_read", json!({"path": "../secret.txt"})), &dir, "r", None, &cancel);
        assert!(!esc.ok);
        let bad = reg.call(&call("2", "echo", json!({"text": 3})), &dir, "r", None, &cancel);
        assert!(!bad.ok && bad.error.unwrap().contains("invalid arguments"));
        let extra = reg.call(&call("3", "echo", json!({"text": "x", "surprise": true})), &dir, "r", None, &cancel);
        assert!(!extra.ok);
        let unknown = reg.call(&call("4", "nope", json!({})), &dir, "r", None, &cancel);
        assert!(!unknown.ok && unknown.error.unwrap().contains("unknown tool"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn timeout_and_cancel_are_reported_not_hung() {
        let (reg, dir, _j) = setup();
        let cancel = Arc::new(AtomicBool::new(false));
        let slow = reg.call(&call("1", "sleep_ms", json!({"ms": 5000})), &dir, "r", Some(30), &cancel);
        assert!(!slow.ok && slow.error.unwrap().contains("timed out"));
        cancel.store(true, Ordering::Relaxed);
        let cancelled = reg.call(&call("2", "echo", json!({"text": "x"})), &dir, "r", None, &cancel);
        assert!(!cancelled.ok && cancelled.error.unwrap().contains("cancelled"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn parallel_batch_keeps_order_and_isolates_failures() {
        let (reg, dir, _j) = setup();
        let cancel = Arc::new(AtomicBool::new(false));
        let calls = vec![
            call("a", "echo", json!({"text": "one"})),
            call("b", "fs_read", json!({"path": "missing.txt"})),
            call("c", "echo", json!({"text": "three"})),
        ];
        let out = reg.call_parallel(&calls, &dir, "r", None, &cancel);
        assert_eq!(out.len(), 3);
        assert_eq!(out[0].call_id, "a");
        assert!(out[0].ok && !out[1].ok && out[2].ok);
        assert_eq!(out[2].output["echo"], "three");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn journal_replay_matches_recorded_session() {
        let (reg, dir, journal) = setup();
        let cancel = Arc::new(AtomicBool::new(false));
        reg.call(&call("1", "fs_write", json!({"path": "x.txt", "text": "data"})), &dir, "run-1", None, &cancel);
        reg.call(&call("2", "fs_read", json!({"path": "x.txt"})), &dir, "run-1", None, &cancel);
        reg.call(&call("3", "echo", json!({"text": "hi"})), &dir, "run-1", None, &cancel);
        let events = journal.events_for("run-1");
        let (total, matched, mismatches) = replay(&events, &reg, &dir, "run-replay");
        assert_eq!(total, 3);
        assert_eq!(matched, 3, "mismatches: {mismatches:?}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn duplicate_registration_is_refused() {
        let (mut reg, dir, _j) = setup();
        assert!(reg.register(Arc::new(Echo)).is_err());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
