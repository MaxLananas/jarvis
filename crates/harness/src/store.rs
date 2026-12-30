//! Durable run/step/tool-call storage in the app database.
//!
//! All tables are `harness_`-prefixed, additive, and created with
//! `IF NOT EXISTS` — this module never touches the host app's schema.
//! The store is the crash-resume surface:
//!
//! - **leases**: a step being executed carries an owner + expiry +
//!   heartbeat; a second live runtime refuses to steal a fresh lease,
//!   an explicit resume (the UI's "resume" action) takes over;
//! - **idempotency**: every tool call is recorded under a key derived
//!   from run + step + attempt + tool + args *before* its result is
//!   acted on, and completed results are replayed from the store on
//!   resume instead of re-executing side effects;
//! - **events**: append-only, sequence-numbered, queryable for the UI
//!   and for replay (`events_for` with a cursor).
//!
//! `RunState` (planner) is additionally snapshotted as JSON per run so
//! budgets/counters/context survive a process death exactly.

use crate::planner::{RunState, StepStatus};
use rusqlite::{params, Connection};
use serde_json::{json, Value};
use std::path::Path;
use std::sync::Mutex;

const SCHEMA: &str = r#"
CREATE TABLE IF NOT EXISTS harness_runs(
  run_id TEXT PRIMARY KEY,
  goal TEXT NOT NULL DEFAULT '',
  status TEXT NOT NULL DEFAULT 'running',
  detail TEXT NOT NULL DEFAULT '',
  state_json TEXT NOT NULL DEFAULT '',
  created_at INTEGER NOT NULL,
  updated_at INTEGER NOT NULL
);
CREATE TABLE IF NOT EXISTS harness_steps(
  run_id TEXT NOT NULL,
  step_id TEXT NOT NULL,
  idx INTEGER NOT NULL,
  title TEXT NOT NULL DEFAULT '',
  status TEXT NOT NULL DEFAULT 'pending',
  attempts INTEGER NOT NULL DEFAULT 0,
  detail TEXT NOT NULL DEFAULT '',
  output_json TEXT,
  lease_owner TEXT NOT NULL DEFAULT '',
  lease_until_ms INTEGER NOT NULL DEFAULT 0,
  heartbeat_ms INTEGER NOT NULL DEFAULT 0,
  updated_at INTEGER NOT NULL,
  PRIMARY KEY(run_id, step_id)
);
CREATE TABLE IF NOT EXISTS harness_tool_calls(
  idem_key TEXT PRIMARY KEY,
  run_id TEXT NOT NULL,
  call_id TEXT NOT NULL,
  step_id TEXT NOT NULL,
  tool TEXT NOT NULL,
  args_json TEXT NOT NULL,
  status TEXT NOT NULL DEFAULT 'started',
  result_json TEXT,
  error TEXT,
  ms INTEGER NOT NULL DEFAULT 0,
  created_at INTEGER NOT NULL,
  finished_at INTEGER
);
CREATE INDEX IF NOT EXISTS harness_tool_calls_run ON harness_tool_calls(run_id);
CREATE TABLE IF NOT EXISTS harness_events(
  seq INTEGER PRIMARY KEY AUTOINCREMENT,
  run_id TEXT NOT NULL,
  kind TEXT NOT NULL,
  payload TEXT NOT NULL,
  ts INTEGER NOT NULL
);
CREATE INDEX IF NOT EXISTS harness_events_run ON harness_events(run_id, seq);
CREATE TABLE IF NOT EXISTS harness_usage(
  id INTEGER PRIMARY KEY AUTOINCREMENT,
  run_id TEXT NOT NULL,
  model TEXT NOT NULL,
  input_tokens INTEGER NOT NULL,
  output_tokens INTEGER NOT NULL,
  cost_millicents INTEGER NOT NULL,
  estimated INTEGER NOT NULL DEFAULT 0,
  ts INTEGER NOT NULL
);
CREATE INDEX IF NOT EXISTS harness_usage_run ON harness_usage(run_id);
CREATE TABLE IF NOT EXISTS harness_team_budgets(
  run_id TEXT PRIMARY KEY,
  tokens_spent INTEGER NOT NULL DEFAULT 0,
  cost_spent INTEGER NOT NULL DEFAULT 0,
  updated_at INTEGER NOT NULL
);
"#;

#[derive(Clone, Debug, PartialEq)]
pub struct RunRow {
    pub run_id: String,
    pub goal: String,
    pub status: String,
    pub detail: String,
    pub created_at: i64,
    pub updated_at: i64,
}

#[derive(Clone, Debug, PartialEq)]
pub struct StepRow {
    pub run_id: String,
    pub step_id: String,
    pub idx: i64,
    pub title: String,
    pub status: String,
    pub attempts: i64,
    pub detail: String,
    pub output: Option<Value>,
    pub lease_owner: String,
    pub lease_until_ms: i64,
    pub heartbeat_ms: i64,
}

/// The storage contract the executor depends on. `SqliteRunStore` is the
/// production implementation; tests and evals may use it on a temp file.
pub trait RunStore: Send + Sync {
    fn init_run(&self, run_id: &str, goal: &str, now: i64) -> Result<(), String>;
    fn set_run_status(&self, run_id: &str, status: &str, detail: &str, now: i64) -> Result<(), String>;
    fn save_state(&self, state: &RunState, now: i64) -> Result<(), String>;
    fn load_state(&self, run_id: &str) -> Result<Option<RunState>, String>;
    fn list_runs(&self, limit: usize) -> Result<Vec<RunRow>, String>;
    fn get_run(&self, run_id: &str) -> Result<Option<RunRow>, String>;
    fn begin_step(
        &self,
        run_id: &str,
        step_id: &str,
        idx: usize,
        title: &str,
        attempt: usize,
        owner: &str,
        lease_until_ms: i64,
        now: i64,
    ) -> Result<(), String>;
    fn step_lease(&self, run_id: &str, step_id: &str) -> Result<Option<(String, i64)>, String>;
    fn heartbeat(&self, run_id: &str, step_id: &str, owner: &str, lease_until_ms: i64, now: i64) -> Result<(), String>;
    fn finish_step(&self, run_id: &str, step_id: &str, status: &str, detail: &str, output: Option<&Value>, now: i64) -> Result<(), String>;
    fn steps_for(&self, run_id: &str) -> Result<Vec<StepRow>, String>;
    /// Returns the recorded result when this exact call already completed.
    fn completed_tool_result(&self, idem_key: &str) -> Result<Option<Value>, String>;
    fn record_tool_started(&self, idem_key: &str, run_id: &str, call_id: &str, step_id: &str, tool: &str, args: &Value, now: i64) -> Result<(), String>;
    fn record_tool_finished(&self, idem_key: &str, ok: bool, output: Option<&Value>, error: Option<&str>, ms: u64, now: i64) -> Result<(), String>;
    fn append_event(&self, run_id: &str, kind: &str, payload: &Value, ts: i64) -> Result<(), String>;
    fn events_for(&self, run_id: &str, since_seq: i64, limit: usize) -> Result<Vec<(i64, String, Value, i64)>, String>;
    fn record_usage(&self, run_id: &str, model: &str, input: u64, output: u64, cost_millicents: i64, estimated: bool, now: i64) -> Result<(), String>;
    fn team_budget_add(&self, run_id: &str, tokens: u64, cost_millicents: i64, now: i64) -> Result<(u64, i64), String>;
    fn team_budget_get(&self, run_id: &str) -> Result<(u64, i64), String>;
}

/// SQLite-backed store. One connection behind a mutex (same discipline as
/// the app store); WAL lets the UI read while a run writes.
pub struct SqliteRunStore {
    conn: Mutex<Connection>,
}

impl SqliteRunStore {
    pub fn open(path: &Path) -> Result<SqliteRunStore, String> {
        let conn = Connection::open(path).map_err(|e| format!("cannot open {}: {e}", path.display()))?;
        let store = SqliteRunStore { conn: Mutex::new(conn) };
        store.init()?;
        Ok(store)
    }

    pub fn open_in_memory() -> Result<SqliteRunStore, String> {
        let conn = Connection::open_in_memory().map_err(|e| format!("in-memory db: {e}"))?;
        let store = SqliteRunStore { conn: Mutex::new(conn) };
        store.init()?;
        Ok(store)
    }

    fn init(&self) -> Result<(), String> {
        let conn = self.conn.lock().map_err(|_| "store poisoned".to_string())?;
        conn.pragma_update(None, "journal_mode", "WAL").ok();
        conn.execute_batch(SCHEMA).map_err(|e| format!("harness schema: {e}"))
    }

    fn lock(&self) -> Result<std::sync::MutexGuard<'_, Connection>, String> {
        self.conn.lock().map_err(|_| "store poisoned".to_string())
    }
}

fn status_str(s: &StepStatus) -> &'static str {
    match s {
        StepStatus::Pending => "pending",
        StepStatus::Running => "running",
        StepStatus::Done => "done",
        StepStatus::Failed => "failed",
        StepStatus::Interrupted => "interrupted",
    }
}

impl RunStore for SqliteRunStore {
    fn init_run(&self, run_id: &str, goal: &str, now: i64) -> Result<(), String> {
        let conn = self.lock()?;
        conn.execute(
            "INSERT INTO harness_runs(run_id, goal, status, created_at, updated_at) VALUES(?1,?2,'running',?3,?3) \
             ON CONFLICT(run_id) DO NOTHING",
            params![run_id, goal, now],
        )
        .map_err(|e| e.to_string())?;
        Ok(())
    }

    fn set_run_status(&self, run_id: &str, status: &str, detail: &str, now: i64) -> Result<(), String> {
        let conn = self.lock()?;
        conn.execute(
            "UPDATE harness_runs SET status=?2, detail=?3, updated_at=?4 WHERE run_id=?1",
            params![run_id, status, detail, now],
        )
        .map_err(|e| e.to_string())?;
        Ok(())
    }

    fn save_state(&self, state: &RunState, now: i64) -> Result<(), String> {
        let conn = self.lock()?;
        let blob = serde_json::to_string(state).map_err(|e| e.to_string())?;
        conn.execute(
            "UPDATE harness_runs SET state_json=?2, goal=?3, updated_at=?4 WHERE run_id=?1",
            params![state.run_id, blob, state.goal, now],
        )
        .map_err(|e| e.to_string())?;
        Ok(())
    }

    fn load_state(&self, run_id: &str) -> Result<Option<RunState>, String> {
        let conn = self.lock()?;
        let blob: Option<String> = conn
            .query_row("SELECT state_json FROM harness_runs WHERE run_id=?1", params![run_id], |r| r.get(0))
            .ok();
        match blob {
            Some(b) if !b.is_empty() => Ok(Some(serde_json::from_str(&b).map_err(|e| format!("state blob corrupt: {e}"))?)),
            _ => Ok(None),
        }
    }

    fn list_runs(&self, limit: usize) -> Result<Vec<RunRow>, String> {
        let conn = self.lock()?;
        let mut stmt = conn
            .prepare("SELECT run_id, goal, status, detail, created_at, updated_at FROM harness_runs ORDER BY updated_at DESC LIMIT ?1")
            .map_err(|e| e.to_string())?;
        let rows = stmt
            .query_map(params![limit as i64], |r| {
                Ok(RunRow {
                    run_id: r.get(0)?,
                    goal: r.get(1)?,
                    status: r.get(2)?,
                    detail: r.get(3)?,
                    created_at: r.get(4)?,
                    updated_at: r.get(5)?,
                })
            })
            .map_err(|e| e.to_string())?;
        let mut out = Vec::new();
        for row in rows {
            out.push(row.map_err(|e| e.to_string())?);
        }
        Ok(out)
    }

    fn get_run(&self, run_id: &str) -> Result<Option<RunRow>, String> {
        Ok(self.list_runs(10_000)?.into_iter().find(|r| r.run_id == run_id))
    }

    fn begin_step(&self, run_id: &str, step_id: &str, idx: usize, title: &str, attempt: usize, owner: &str, lease_until_ms: i64, now: i64) -> Result<(), String> {
        let conn = self.lock()?;
        conn.execute(
            "INSERT INTO harness_steps(run_id, step_id, idx, title, status, attempts, lease_owner, lease_until_ms, heartbeat_ms, updated_at) \
             VALUES(?1,?2,?3,?4,'running',?5,?6,?7,?8,?8) \
             ON CONFLICT(run_id, step_id) DO UPDATE SET status='running', attempts=?5, lease_owner=?6, lease_until_ms=?7, heartbeat_ms=?8, updated_at=?8",
            params![run_id, step_id, idx as i64, title, attempt as i64, owner, lease_until_ms, now],
        )
        .map_err(|e| e.to_string())?;
        Ok(())
    }

    fn step_lease(&self, run_id: &str, step_id: &str) -> Result<Option<(String, i64)>, String> {
        let conn = self.lock()?;
        let row = conn
            .query_row(
                "SELECT lease_owner, lease_until_ms FROM harness_steps WHERE run_id=?1 AND step_id=?2",
                params![run_id, step_id],
                |r| Ok((r.get::<_, String>(0)?, r.get::<_, i64>(1)?)),
            )
            .ok();
        Ok(row)
    }

    fn heartbeat(&self, run_id: &str, step_id: &str, owner: &str, lease_until_ms: i64, now: i64) -> Result<(), String> {
        let conn = self.lock()?;
        conn.execute(
            "UPDATE harness_steps SET heartbeat_ms=?4, lease_until_ms=?5, lease_owner=?3, updated_at=?4 WHERE run_id=?1 AND step_id=?2",
            params![run_id, step_id, owner, now, lease_until_ms],
        )
        .map_err(|e| e.to_string())?;
        Ok(())
    }

    fn finish_step(&self, run_id: &str, step_id: &str, status: &str, detail: &str, output: Option<&Value>, now: i64) -> Result<(), String> {
        let conn = self.lock()?;
        conn.execute(
            "UPDATE harness_steps SET status=?3, detail=?4, output_json=?5, lease_owner='', lease_until_ms=0, updated_at=?6 WHERE run_id=?1 AND step_id=?2",
            params![run_id, step_id, status, detail, output.map(|v| v.to_string()), now],
        )
        .map_err(|e| e.to_string())?;
        Ok(())
    }

    fn steps_for(&self, run_id: &str) -> Result<Vec<StepRow>, String> {
        let conn = self.lock()?;
        let mut stmt = conn
            .prepare(
                "SELECT run_id, step_id, idx, title, status, attempts, detail, output_json, lease_owner, lease_until_ms, heartbeat_ms \
                 FROM harness_steps WHERE run_id=?1 ORDER BY idx",
            )
            .map_err(|e| e.to_string())?;
        let rows = stmt
            .query_map(params![run_id], |r| {
                let out_s: Option<String> = r.get(7)?;
                Ok(StepRow {
                    run_id: r.get(0)?,
                    step_id: r.get(1)?,
                    idx: r.get(2)?,
                    title: r.get(3)?,
                    status: r.get(4)?,
                    attempts: r.get(5)?,
                    detail: r.get(6)?,
                    output: out_s.and_then(|s| serde_json::from_str(&s).ok()),
                    lease_owner: r.get(8)?,
                    lease_until_ms: r.get(9)?,
                    heartbeat_ms: r.get(10)?,
                })
            })
            .map_err(|e| e.to_string())?;
        let mut out = Vec::new();
        for row in rows {
            out.push(row.map_err(|e| e.to_string())?);
        }
        Ok(out)
    }

    fn completed_tool_result(&self, idem_key: &str) -> Result<Option<Value>, String> {
        let conn = self.lock()?;
        let row: Option<Option<String>> = conn
            .query_row("SELECT result_json FROM harness_tool_calls WHERE idem_key=?1 AND status='completed'", params![idem_key], |r| r.get(0))
            .ok();
        match row {
            Some(Some(s)) => Ok(Some(serde_json::from_str(&s).map_err(|e| e.to_string())?)),
            _ => Ok(None),
        }
    }

    fn record_tool_started(&self, idem_key: &str, run_id: &str, call_id: &str, step_id: &str, tool: &str, args: &Value, now: i64) -> Result<(), String> {
        let conn = self.lock()?;
        conn.execute(
            "INSERT INTO harness_tool_calls(idem_key, run_id, call_id, step_id, tool, args_json, status, created_at) \
             VALUES(?1,?2,?3,?4,?5,?6,'started',?7) ON CONFLICT(idem_key) DO NOTHING",
            params![idem_key, run_id, call_id, step_id, tool, args.to_string(), now],
        )
        .map_err(|e| e.to_string())?;
        Ok(())
    }

    fn record_tool_finished(&self, idem_key: &str, ok: bool, output: Option<&Value>, error: Option<&str>, ms: u64, now: i64) -> Result<(), String> {
        let conn = self.lock()?;
        conn.execute(
            "UPDATE harness_tool_calls SET status=?2, result_json=?3, error=?4, ms=?5, finished_at=?6 WHERE idem_key=?1",
            params![
                idem_key,
                if ok { "completed" } else { "failed" },
                output.map(|v| v.to_string()),
                error,
                ms as i64,
                now
            ],
        )
        .map_err(|e| e.to_string())?;
        Ok(())
    }

    fn append_event(&self, run_id: &str, kind: &str, payload: &Value, ts: i64) -> Result<(), String> {
        let conn = self.lock()?;
        conn.execute(
            "INSERT INTO harness_events(run_id, kind, payload, ts) VALUES(?1,?2,?3,?4)",
            params![run_id, kind, payload.to_string(), ts],
        )
        .map_err(|e| e.to_string())?;
        Ok(())
    }

    fn events_for(&self, run_id: &str, since_seq: i64, limit: usize) -> Result<Vec<(i64, String, Value, i64)>, String> {
        let conn = self.lock()?;
        let mut stmt = conn
            .prepare("SELECT seq, kind, payload, ts FROM harness_events WHERE run_id=?1 AND seq>?2 ORDER BY seq LIMIT ?3")
            .map_err(|e| e.to_string())?;
        let rows = stmt
            .query_map(params![run_id, since_seq, limit as i64], |r| {
                let payload_s: String = r.get(2)?;
                Ok((
                    r.get::<_, i64>(0)?,
                    r.get::<_, String>(1)?,
                    serde_json::from_str(&payload_s).unwrap_or(Value::Null),
                    r.get::<_, i64>(3)?,
                ))
            })
            .map_err(|e| e.to_string())?;
        let mut out = Vec::new();
        for row in rows {
            out.push(row.map_err(|e| e.to_string())?);
        }
        Ok(out)
    }

    fn record_usage(&self, run_id: &str, model: &str, input: u64, output: u64, cost_millicents: i64, estimated: bool, now: i64) -> Result<(), String> {
        let conn = self.lock()?;
        conn.execute(
            "INSERT INTO harness_usage(run_id, model, input_tokens, output_tokens, cost_millicents, estimated, ts) VALUES(?1,?2,?3,?4,?5,?6,?7)",
            params![run_id, model, input as i64, output as i64, cost_millicents, estimated as i64, now],
        )
        .map_err(|e| e.to_string())?;
        Ok(())
    }

    fn team_budget_add(&self, run_id: &str, tokens: u64, cost_millicents: i64, now: i64) -> Result<(u64, i64), String> {
        let conn = self.lock()?;
        conn.execute(
            "INSERT INTO harness_team_budgets(run_id, tokens_spent, cost_spent, updated_at) VALUES(?1,?2,?3,?4) \
             ON CONFLICT(run_id) DO UPDATE SET tokens_spent=tokens_spent+?2, cost_spent=cost_spent+?3, updated_at=?4",
            params![run_id, tokens as i64, cost_millicents, now],
        )
        .map_err(|e| e.to_string())?;
        let row: (i64, i64) = conn
            .query_row("SELECT tokens_spent, cost_spent FROM harness_team_budgets WHERE run_id=?1", params![run_id], |r| {
                Ok((r.get(0)?, r.get(1)?))
            })
            .map_err(|e| e.to_string())?;
        Ok((row.0.max(0) as u64, row.1))
    }

    fn team_budget_get(&self, run_id: &str) -> Result<(u64, i64), String> {
        let conn = self.lock()?;
        let row: Option<(i64, i64)> = conn
            .query_row("SELECT tokens_spent, cost_spent FROM harness_team_budgets WHERE run_id=?1", params![run_id], |r| {
                Ok((r.get(0)?, r.get(1)?))
            })
            .ok();
        Ok(row.map(|(t, c)| (t.max(0) as u64, c)).unwrap_or((0, 0)))
    }
}

/// Idempotency key for one tool execution within one attempt:
/// FNV-1a over run|step|attempt|tool|args. (ponytail: no hash dep for
/// 40 bytes of input; collision risk is bounded by the args content.)
pub fn idempotency_key(run_id: &str, step_id: &str, attempt: usize, tool: &str, args: &Value) -> String {
    let material = format!("{run_id}|{step_id}|{attempt}|{tool}|{args}");
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for b in material.as_bytes() {
        hash ^= *b as u64;
        hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
    }
    format!("{hash:016x}")
}

/// Describe a stored step status for the UI/API payloads.
pub fn step_status_json(row: &StepRow) -> Value {
    json!({
        "stepId": row.step_id,
        "idx": row.idx,
        "title": row.title,
        "status": row.status,
        "attempts": row.attempts,
        "detail": row.detail,
        "output": row.output,
        "leaseOwner": row.lease_owner,
        "leaseUntilMs": row.lease_until_ms,
        "heartbeatMs": row.heartbeat_ms,
    })
}

pub fn run_status_str(state: &RunState) -> &'static str {
    let _ = state;
    "running"
}

pub fn step_status_name_serde(s: &StepStatus) -> &'static str {
    status_str(s)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::planner::{Context, StepState};

    #[test]
    fn schema_is_additive_and_state_round_trips() {
        let store = SqliteRunStore::open_in_memory().unwrap();
        store.init_run("r1", "goal", 100).unwrap();
        let mut state = RunState {
            run_id: "r1".into(),
            goal: "goal".into(),
            plan: None,
            steps: vec![StepState {
                id: "s1".into(),
                title: "t".into(),
                status: StepStatus::Running,
                attempts: 1,
                last_detail: "working".into(),
                output: None,
            }],
            context: Context::default(),
            tokens_used: 12,
            cost_millicents: 34,
            executions: 1,
            finished: false,
        };
        state.context.add_decision("pinned");
        store.save_state(&state, 110).unwrap();
        let loaded = store.load_state("r1").unwrap().unwrap();
        assert_eq!(loaded.tokens_used, 12);
        // Backfill path: a state without a plan gets one from the next save.
        state.plan = Some(crate::planner::Plan { goal: "goal".into(), steps: vec![] });
        store.save_state(&state, 120).unwrap();
        let loaded = store.load_state("r1").unwrap().unwrap();
        assert_eq!(loaded.plan.as_ref().map(|p| p.goal.as_str()), Some("goal"));
        assert_eq!(loaded.context.decisions, vec!["pinned".to_string()]);
        assert!(store.load_state("nope").unwrap().is_none());
    }

    #[test]
    fn steps_leases_and_tool_idempotency_persist() {
        let store = SqliteRunStore::open_in_memory().unwrap();
        store.init_run("r1", "g", 0).unwrap();
        store.begin_step("r1", "s1", 0, "step one", 1, "owner-a", 5_000, 100).unwrap();
        let (owner, until) = store.step_lease("r1", "s1").unwrap().unwrap();
        assert_eq!(owner, "owner-a");
        assert_eq!(until, 5_000);
        store.heartbeat("r1", "s1", "owner-a", 9_000, 200).unwrap();
        assert_eq!(store.step_lease("r1", "s1").unwrap().unwrap().1, 9_000);

        let key = idempotency_key("r1", "s1", 1, "fs_write", &json!({"path": "a.txt"}));
        assert!(store.completed_tool_result(&key).unwrap().is_none());
        store.record_tool_started(&key, "r1", "c1", "s1", "fs_write", &json!({"path": "a.txt"}), 300).unwrap();
        store.record_tool_finished(&key, true, Some(&json!({"bytes": 3})), None, 5, 400).unwrap();
        assert_eq!(store.completed_tool_result(&key).unwrap().unwrap()["bytes"], 3);
        // Different attempt => different key (correction retries DO re-run).
        let key2 = idempotency_key("r1", "s1", 2, "fs_write", &json!({"path": "a.txt"}));
        assert_ne!(key, key2);

        store.finish_step("r1", "s1", "done", "verified", Some(&json!({"x": 1})), 500).unwrap();
        let steps = store.steps_for("r1").unwrap();
        assert_eq!(steps.len(), 1);
        assert_eq!(steps[0].status, "done");
        assert_eq!(steps[0].lease_owner, "");
    }

    #[test]
    fn events_are_sequenced_and_queryable_by_cursor() {
        let store = SqliteRunStore::open_in_memory().unwrap();
        store.init_run("r1", "g", 0).unwrap();
        store.append_event("r1", "tool_call", &json!({"tool": "fs_read"}), 1).unwrap();
        store.append_event("r1", "tool_result", &json!({"ok": true}), 2).unwrap();
        store.append_event("r1", "tool_result", &json!({"ok": true}), 3).unwrap();
        let all = store.events_for("r1", 0, 10).unwrap();
        assert_eq!(all.len(), 3);
        let tail = store.events_for("r1", all[1].0, 10).unwrap();
        assert_eq!(tail.len(), 1);
        assert_eq!(tail[0].3, 3);
    }

    #[test]
    fn usage_and_team_budget_accumulate() {
        let store = SqliteRunStore::open_in_memory().unwrap();
        store.init_run("r1", "g", 0).unwrap();
        store.record_usage("r1", "m", 100, 50, 7, false, 1).unwrap();
        let (t1, c1) = store.team_budget_add("r1", 150, 7, 2).unwrap();
        let (t2, c2) = store.team_budget_add("r1", 10, 1, 3).unwrap();
        assert_eq!((t1, c1), (150, 7));
        assert_eq!((t2, c2), (160, 8));
        assert_eq!(store.team_budget_get("r1").unwrap(), (160, 8));
        assert_eq!(store.team_budget_get("unknown").unwrap(), (0, 0));
    }

    #[test]
    fn runs_list_newest_first() {
        let store = SqliteRunStore::open_in_memory().unwrap();
        store.init_run("old", "g1", 100).unwrap();
        store.init_run("new", "g2", 200).unwrap();
        store.set_run_status("old", "done", "ok", 300).unwrap();
        let runs = store.list_runs(10).unwrap();
        assert_eq!(runs[0].run_id, "old"); // most recently updated first
        assert_eq!(runs[0].status, "done");
    }
}
