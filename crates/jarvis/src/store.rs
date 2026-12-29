//! SQLite storage: one connection behind a mutex, WAL mode, explicit migrations.
//! The database holds structured state (tasks, sessions, runs, activity). Notes stay as
//! portable Markdown files on disk; the database only indexes them.

use rusqlite::Connection;
use serde_json::Value;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard};

pub fn now() -> i64 {
    chrono::Utc::now().timestamp_millis()
}

pub fn new_id(prefix: &str) -> String {
    let raw = uuid::Uuid::new_v4().simple().to_string();
    format!("{}_{}", prefix, &raw[..12])
}

pub struct Store {
    conn: Mutex<Connection>,
}

pub const TEST_SCHEMA: &str = SCHEMA;

const SCHEMA: &str = r#"
CREATE TABLE IF NOT EXISTS kv(key TEXT PRIMARY KEY, value TEXT NOT NULL);

CREATE TABLE IF NOT EXISTS projects(
  id TEXT PRIMARY KEY, name TEXT NOT NULL, color TEXT NOT NULL DEFAULT '#5eead4',
  description TEXT NOT NULL DEFAULT '', archived INTEGER NOT NULL DEFAULT 0,
  created_at INTEGER NOT NULL, updated_at INTEGER NOT NULL
);

CREATE TABLE IF NOT EXISTS tasks(
  id TEXT PRIMARY KEY, project_id TEXT, parent_id TEXT,
  title TEXT NOT NULL, notes TEXT NOT NULL DEFAULT '',
  status TEXT NOT NULL DEFAULT 'todo', priority INTEGER NOT NULL DEFAULT 0,
  due_at INTEGER, estimate_minutes INTEGER, spent_minutes INTEGER NOT NULL DEFAULT 0,
  tags TEXT NOT NULL DEFAULT '[]', recurrence TEXT, eisenhower TEXT,
  created_at INTEGER NOT NULL, updated_at INTEGER NOT NULL, completed_at INTEGER,
  sort INTEGER NOT NULL DEFAULT 0
);
CREATE INDEX IF NOT EXISTS tasks_due ON tasks(due_at);
CREATE INDEX IF NOT EXISTS tasks_status ON tasks(status);

CREATE TABLE IF NOT EXISTS time_entries(
  id TEXT PRIMARY KEY, task_id TEXT, started_at INTEGER NOT NULL, ended_at INTEGER NOT NULL,
  minutes INTEGER NOT NULL, kind TEXT NOT NULL DEFAULT 'manual'
);

CREATE TABLE IF NOT EXISTS focus_sessions(
  id TEXT PRIMARY KEY, task_id TEXT, started_at INTEGER NOT NULL, ended_at INTEGER,
  mode TEXT NOT NULL DEFAULT 'pomodoro', minutes INTEGER NOT NULL DEFAULT 25
);

CREATE TABLE IF NOT EXISTS notes_meta(
  id TEXT PRIMARY KEY, title TEXT NOT NULL, favorite INTEGER NOT NULL DEFAULT 0,
  project_id TEXT, created_at INTEGER NOT NULL, updated_at INTEGER NOT NULL
);

CREATE VIRTUAL TABLE IF NOT EXISTS notes_fts USING fts5(id UNINDEXED, title, body);

CREATE VIRTUAL TABLE IF NOT EXISTS skills_fts USING fts5(name UNINDEXED, title, when_to_use, body);

CREATE TABLE IF NOT EXISTS subagent_runs(
  id TEXT PRIMARY KEY, name TEXT NOT NULL, task TEXT NOT NULL, model TEXT, preset TEXT,
  status TEXT NOT NULL, answer TEXT NOT NULL DEFAULT '', error TEXT,
  started_at INTEGER NOT NULL, ended_at INTEGER, ms INTEGER
);
CREATE INDEX IF NOT EXISTS subagent_runs_time ON subagent_runs(ended_at);

CREATE TABLE IF NOT EXISTS chat_sessions(
  id TEXT PRIMARY KEY, title TEXT NOT NULL, model TEXT, agent TEXT NOT NULL DEFAULT 'orchestrator',
  created_at INTEGER NOT NULL, updated_at INTEGER NOT NULL
);

CREATE TABLE IF NOT EXISTS messages(
  id TEXT PRIMARY KEY, session_id TEXT NOT NULL, role TEXT NOT NULL, content TEXT NOT NULL DEFAULT '',
  tool_calls TEXT, tool_call_id TEXT, tool_name TEXT, created_at INTEGER NOT NULL
);
CREATE INDEX IF NOT EXISTS messages_session ON messages(session_id, created_at);

CREATE TABLE IF NOT EXISTS activity(
  id TEXT PRIMARY KEY, kind TEXT NOT NULL, actor TEXT NOT NULL, title TEXT NOT NULL,
  detail TEXT NOT NULL DEFAULT '', risk TEXT NOT NULL DEFAULT 'low',
  status TEXT NOT NULL DEFAULT 'ok', correlation_id TEXT, created_at INTEGER NOT NULL
);
CREATE INDEX IF NOT EXISTS activity_time ON activity(created_at);

CREATE TABLE IF NOT EXISTS workflows(
  id TEXT PRIMARY KEY, name TEXT NOT NULL, description TEXT NOT NULL DEFAULT '',
  graph TEXT NOT NULL, version INTEGER NOT NULL DEFAULT 1, enabled INTEGER NOT NULL DEFAULT 1,
  created_at INTEGER NOT NULL, updated_at INTEGER NOT NULL
);

CREATE TABLE IF NOT EXISTS workflow_runs(
  id TEXT PRIMARY KEY, workflow_id TEXT NOT NULL, status TEXT NOT NULL,
  trigger TEXT NOT NULL DEFAULT 'manual', started_at INTEGER NOT NULL, ended_at INTEGER,
  log TEXT NOT NULL DEFAULT '[]', error TEXT
);

CREATE TABLE IF NOT EXISTS memories(
  id TEXT PRIMARY KEY, kind TEXT NOT NULL DEFAULT 'fact', text TEXT NOT NULL,
  source TEXT NOT NULL DEFAULT 'user', created_at INTEGER NOT NULL
);

CREATE TABLE IF NOT EXISTS telegram_updates(update_id INTEGER PRIMARY KEY, at INTEGER NOT NULL);

CREATE TABLE IF NOT EXISTS approvals(
  id TEXT PRIMARY KEY, channel TEXT NOT NULL, tool TEXT NOT NULL, args TEXT NOT NULL,
  explain TEXT NOT NULL DEFAULT '', status TEXT NOT NULL DEFAULT 'pending',
  created_at INTEGER NOT NULL, decided_at INTEGER
);
"#;

impl Store {
    /// Ouvre la base, et si elle est illisible, la met de côté intacte puis en ouvre une neuve.
    ///
    /// Une base abîmée — coupure de courant, deux instances qui écrivaient ensemble, disque qui
    /// ment — ne doit pas condamner l'application : l'ancienne est conservée sous un nom daté pour
    /// qu'on puisse encore y regarder, et le travail reprend sur une base saine.
    pub fn open(path: &Path) -> Result<Store, String> {
        match Store::open_once(path) {
            Ok(store) => Ok(store),
            Err(first) => {
                let kept = quarantine(path)?;
                Store::open_once(path).map_err(|second| {
                    format!(
                        "{first}; l'ancienne base est gardée sous {}; la nouvelle ne s'ouvre pas non plus : {second}",
                        kept.display()
                    )
                })
            }
        }
    }

    fn open_once(path: &Path) -> Result<Store, String> {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)
                .map_err(|e| format!("cannot create data folder: {e}"))?;
        }
        let conn = Connection::open(path).map_err(|e| format!("cannot open database: {e}"))?;
        // WAL keeps readers from blocking the single writer. The pragma returns a row, so it is
        // queried rather than executed.
        let _: String = conn
            .query_row("PRAGMA journal_mode=WAL", [], |row| row.get(0))
            .unwrap_or_else(|_| "delete".into());
        let _ = conn.execute_batch("PRAGMA foreign_keys=ON; PRAGMA busy_timeout=4000;");
        conn.execute_batch(SCHEMA)
            .map_err(|e| format!("schema migration failed: {e}"))?;
        // Un schéma qui passe ne prouve pas que les pages sont saines : quick_check le dit.
        let verdict: String = conn
            .query_row("PRAGMA quick_check", [], |row| row.get(0))
            .unwrap_or_else(|_| "illisible".to_string());
        if !verdict.eq_ignore_ascii_case("ok") {
            return Err(format!("base incohérente : {verdict}"));
        }
        Ok(Store {
            conn: Mutex::new(conn),
        })
    }

    pub fn lock(&self) -> MutexGuard<'_, Connection> {
        self.conn
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    /// Check that the database still answers and its pages are consistent. Used by the settings
    /// screen and the backup command.
    pub fn integrity(&self) -> Result<String, String> {
        let conn = self.lock();
        let answer: String = conn
            .query_row("PRAGMA integrity_check", [], |row| row.get(0))
            .map_err(|e| e.to_string())?;
        Ok(answer)
    }
}

/// Met une base illisible de côté, avec ses journaux, sous un nom daté. Rien n'est supprimé :
/// une base abîmée peut encore contenir ce que la personne croyait avoir perdu.
pub fn quarantine(path: &Path) -> Result<PathBuf, String> {
    let mut base = path.as_os_str().to_os_string();
    base.push(format!(".corrompue-{}", now()));
    let destination = PathBuf::from(base);
    let mut moved = false;
    for suffix in ["", "-wal", "-shm"] {
        let mut from = path.as_os_str().to_os_string();
        from.push(suffix);
        let from = PathBuf::from(from);
        if from.exists() {
            let mut to = destination.as_os_str().to_os_string();
            to.push(suffix);
            std::fs::rename(&from, PathBuf::from(to)).map_err(|e| {
                format!("{} ne peut pas être mis de côté : {e}", from.display())
            })?;
            moved = true;
        }
    }
    let _ = moved;
    Ok(destination)
}

pub fn kv_get(conn: &Connection, key: &str) -> Option<String> {
    conn.query_row("SELECT value FROM kv WHERE key=?1", [key], |row| row.get(0))
        .ok()
}

pub fn kv_set(conn: &Connection, key: &str, value: &str) -> Result<(), String> {
    conn.execute(
        "INSERT INTO kv(key, value) VALUES(?1, ?2) ON CONFLICT(key) DO UPDATE SET value=excluded.value",
        rusqlite::params![key, value],
    )
    .map_err(|e| e.to_string())?;
    Ok(())
}

/// Append one audit row. Every agent action and every refusal goes through here, so the Activity
/// screen is a complete record rather than a curated feed.
pub fn log_activity(
    conn: &Connection,
    kind: &str,
    actor: &str,
    title: &str,
    detail: &str,
    risk: &str,
    status: &str,
    correlation_id: Option<&str>,
) {
    let id = new_id("act");
    let _ = conn.execute(
        "INSERT INTO activity(id, kind, actor, title, detail, risk, status, correlation_id, created_at)
         VALUES(?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
        rusqlite::params![id, kind, actor, title, detail, risk, status, correlation_id, now()],
    );
}

pub fn activity_row(row: &rusqlite::Row<'_>) -> rusqlite::Result<Value> {
    Ok(serde_json::json!({
        "id": row.get::<_, String>(0)?,
        "kind": row.get::<_, String>(1)?,
        "actor": row.get::<_, String>(2)?,
        "title": row.get::<_, String>(3)?,
        "detail": row.get::<_, String>(4)?,
        "risk": row.get::<_, String>(5)?,
        "status": row.get::<_, String>(6)?,
        "correlationId": row.get::<_, Option<String>>(7)?,
        "createdAt": row.get::<_, i64>(8)?,
    }))
}
