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
    /// Second connection for read-mostly paths (#71): WAL lets it read committed
    /// snapshots while the main connection is held by a long night write, so
    /// dashboards/recall stop queueing behind consolidate/resolve bursts.
    /// Writers still serialize through `lock()`; this is read-mostly by convention.
    read: Mutex<Connection>,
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
CREATE INDEX IF NOT EXISTS activity_status_time ON activity(status, created_at);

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
        let existed = path.exists();
        let conn = Connection::open(path).map_err(|e| format!("cannot open database: {e}"))?;
        // Fresh databases get 8192-byte pages (#75): fewer B-tree levels for our
        // wide rows (patchs, décisions, logs) and sequential scans touch half the
        // pages. Existing databases keep their page size (changing it needs a
        // VACUUM rebuild, deliberately not done silently at boot).
        if !existed {
            let _ = conn.execute_batch("PRAGMA page_size=8192;");
        }
        // WAL keeps readers from blocking the single writer. The pragma returns a row, so it is
        // queried rather than executed.
        let _: String = conn
            .query_row("PRAGMA journal_mode=WAL", [], |row| row.get(0))
            .unwrap_or_else(|_| "delete".into());
        let _ = conn.execute_batch("PRAGMA foreign_keys=ON; PRAGMA busy_timeout=5000;");
        // Perf profile for a single-writer desktop app: NORMAL sync is safe under WAL (only a
        // power loss at the wrong instant can lose the last transactions, jamais la base),
        // a 32 MiB page cache and memory-mapped I/O keep hot tables off the syscall path,
        // and temp B-trees for big sorts live in RAM instead of %TEMP%.
        let _ = conn.execute_batch(
            "PRAGMA synchronous=NORMAL; PRAGMA cache_size=-32768; PRAGMA mmap_size=268435456; PRAGMA temp_store=MEMORY;",
        );
        // WAL hygiene for a long-lived single-writer desktop app: a 2000-page
        // autocheckpoint trigger (~8 MiB) and a hard 64 MiB journal cap so a
        // checkpoint-starved WAL (long reader pinning frames) can never grow
        // without bound and fill the disk (SQLite hardening guides).
        let _ = conn.execute_batch("PRAGMA wal_autocheckpoint=2000; PRAGMA journal_size_limit=67108864;");
        conn.execute_batch(SCHEMA)
            .map_err(|e| format!("schema migration failed: {e}"))?;
        // Pre-migration safety net: a restorable snapshot BEFORE any schema bump is
        // applied to an existing database (fresh installs skip it — nothing to lose).
        // Migrations are idempotent, but a snapshot turns a bad migration from a
        // corruption story into a file-restore story.
        if existed && schema_version(&conn) < MIGRATIONS.len() as i64 {
            let snap = path.with_extension(format!("pre-migration-{}.sqlite", now()));
            let _ = backup_to(&conn, &snap);
        }
        migrate(&conn)?;
        // Un schéma qui passe ne prouve pas que les pages sont saines : quick_check le dit.
        let verdict: String = conn
            .query_row("PRAGMA quick_check", [], |row| row.get(0))
            .unwrap_or_else(|_| "illisible".to_string());
        if !verdict.eq_ignore_ascii_case("ok") {
            // #72: dump what is still readable BEFORE quarantine/fresh-start,
            // so a partial recovery stays possible for a human.
            rescue_dump(&conn, path);
            return Err(format!("base incohérente : {verdict}"));
        }
        // #65/#68: full integrity_check + retention sweep, at most weekly.
        // quick_check runs every boot; the full check also walks indexes.
        // Failures are logged, never fatal at this stage.
        {
            let last: i64 = kv_get(&conn, "integrity_last").and_then(|v| v.parse().ok()).unwrap_or(0);
            if now() - last > 7 * 86_400_000 {
                let full: String = conn
                    .query_row("PRAGMA integrity_check", [], |r| r.get(0))
                    .unwrap_or_else(|_| "illisible".to_string());
                let _ = kv_set(&conn, "integrity_last", &now().to_string());
                if !full.eq_ignore_ascii_case("ok") {
                    log_activity(&conn, "db.integrity", "store", "integrity_check hebdomadaire en échec", &full, "high", "error", None);
                }
            }
            retention_sweep(&conn);
        }
        let read_conn = Connection::open(path).unwrap_or_else(|_| {
            Connection::open_in_memory().expect("in-memory fallback connection")
        });
        let _ = read_conn.execute_batch(
            "PRAGMA busy_timeout=5000; PRAGMA cache_size=-32768; PRAGMA temp_store=MEMORY; PRAGMA mmap_size=268435456; PRAGMA synchronous=NORMAL;",
        );
        Ok(Store {
            conn: Mutex::new(conn),
            read: Mutex::new(read_conn),
        })
    }

    pub fn lock(&self) -> MutexGuard<'_, Connection> {
        self.conn
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    /// Read-mostly second connection (#71): snapshot reads under WAL without
    /// waiting for the writer-held main connection. Recall/status paths use it;
    /// NO writes should go through it (they would race the main connection's
    /// transactions invisibly to the in-process Mutex discipline).
    pub fn read_lock(&self) -> MutexGuard<'_, Connection> {
        self.read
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

/// `init_schema` in the brain modules used to re-run its whole DDL batch — including an
/// FTS backfill anti-join — on EVERY call (remember/recall/link/...). This kv flag makes
/// schema setup a one-time cost per database: first call initializes and marks, later
/// calls are a single indexed PK lookup. Databases without a kv table (bare in-memory
/// connections in tests) simply never see the flag and always run the full init — safe.
pub fn schema_ready(conn: &Connection, key: &str) -> bool {
    kv_get(conn, key).is_some()
}

pub fn mark_schema_ready(conn: &Connection, key: &str) {
    let _ = kv_set(conn, key, "1");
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
    // Every activity line passes the secret scanner (#79): a credential pasted
    // by a model/provider error can never reach the journal verbatim.
    let title = crate::security::redact_secrets(title);
    let detail = crate::security::redact_secrets(detail);
    let (title, detail) = (title.as_str(), detail.as_str());
    let id = new_id("act");
    let _ = conn.execute(
        "INSERT INTO activity(id, kind, actor, title, detail, risk, status, correlation_id, created_at)
         VALUES(?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
        rusqlite::params![id, kind, actor, title, detail, risk, status, correlation_id, now()],
    );
}

// ─────────────────────────────────────────────────────────────────────────────
// Data integrity v2: versioned migrations, orphan report/repair, VACUUM backup.
// The base SCHEMA stays the "create everything fresh" path; MIGRATIONS are the numbered,
// idempotent steps applied to existing databases, tracked by kv `schema_version`.
// ─────────────────────────────────────────────────────────────────────────────

const MIGRATIONS: &[&str] = &[
    "CREATE INDEX IF NOT EXISTS tasks_project_status ON tasks(project_id, status);",
    "CREATE INDEX IF NOT EXISTS subagent_runs_name_time ON subagent_runs(name, ended_at DESC); \
     CREATE INDEX IF NOT EXISTS activity_kind_time ON activity(kind, created_at DESC); \
     CREATE INDEX IF NOT EXISTS messages_role_time ON messages(role, created_at DESC);",
];

pub fn schema_version(conn: &Connection) -> i64 {
    kv_get(conn, "schema_version")
        .and_then(|v| v.parse::<i64>().ok())
        .unwrap_or(0)
}

/// Apply every migration newer than the recorded version. Idempotent by construction:
/// every statement is CREATE ... IF NOT EXISTS, so re-running after a crash mid-way is safe.
pub fn migrate(conn: &Connection) -> Result<i64, String> {
    let mut version = schema_version(conn);
    while (version as usize) < MIGRATIONS.len() {
        conn.execute_batch(MIGRATIONS[version as usize])
            .map_err(|e| format!("migration {} failed: {e}", version + 1))?;
        version += 1;
    }
    kv_set(conn, "schema_version", &version.to_string())?;
    Ok(version)
}

fn try_count(conn: &Connection, sql: &str) -> i64 {
    conn.query_row(sql, [], |row| row.get::<_, i64>(0))
        .unwrap_or(0)
}

/// One-shot health picture of the whole database: page integrity, FK violations, orphan rows
/// in the link/history tables (which carry no enforced FK), and the big tables' sizes.
/// Tables that do not exist yet (fresh install paths) simply report 0 — never an error.
pub fn integrity_report(conn: &Connection) -> Value {
    let integrity: String = conn
        .query_row("PRAGMA integrity_check", [], |row| row.get(0))
        .unwrap_or_else(|_| "inconnue".to_string());
    let fk_violations: i64 = conn
        .prepare("PRAGMA foreign_key_check")
        .and_then(|mut stmt| {
            let mut rows = stmt.query([])?;
            let mut n = 0i64;
            while let Ok(Some(_row)) = rows.next() {
                n += 1;
            }
            Ok(n)
        })
        .unwrap_or(0);
    let orphan_queries: &[(&str, &str)] = &[
        ("forgePrsWithoutIssue", "SELECT COUNT(*) FROM forge_prs p WHERE NOT EXISTS (SELECT 1 FROM forge_issues i WHERE i.id = p.issue_id)"),
        ("nightDecisionsWithoutJob", "SELECT COUNT(*) FROM night_decisions d WHERE NOT EXISTS (SELECT 1 FROM night_queue q WHERE q.id = d.job_id)"),
        ("memoryLinksWithoutItem", "SELECT COUNT(*) FROM memory_links l WHERE NOT EXISTS (SELECT 1 FROM memory_items m WHERE m.id = l.from_id) OR NOT EXISTS (SELECT 1 FROM memory_items m WHERE m.id = l.to_id)"),
        ("messagesWithoutSession", "SELECT COUNT(*) FROM messages m WHERE NOT EXISTS (SELECT 1 FROM chat_sessions s WHERE s.id = m.session_id)"),
        ("tasksWithoutProject", "SELECT COUNT(*) FROM tasks t WHERE t.project_id IS NOT NULL AND NOT EXISTS (SELECT 1 FROM projects p WHERE p.id = t.project_id)"),
        ("graphRelationsWithoutEntity", "SELECT COUNT(*) FROM graph_relations r WHERE NOT EXISTS (SELECT 1 FROM graph_entities e WHERE e.id = r.from_id) OR NOT EXISTS (SELECT 1 FROM graph_entities e WHERE e.id = r.to_id)"),
    ];
    let mut orphans = serde_json::Map::new();
    for (key, sql) in orphan_queries {
        orphans.insert(key.to_string(), Value::from(try_count(conn, sql)));
    }
    let mut tables = serde_json::Map::new();
    for name in ["activity", "messages", "night_queue", "night_cycles", "memory_items", "subagent_runs", "forge_prs", "forge_issues", "tasks"] {
        tables.insert(name.to_string(), Value::from(try_count(conn, &format!("SELECT COUNT(*) FROM {name}"))));
    }
    serde_json::json!({
        "integrity": integrity,
        "fkViolations": fk_violations,
        "orphans": Value::Object(orphans),
        "tables": Value::Object(tables),
        "schemaVersion": schema_version(conn),
    })
}

/// Delete the orphan rows that are pure bookkeeping (links and decision history pointing at
/// things that no longer exist). User content (messages, tasks, PRs) is reported, never deleted.
pub fn repair_orphans(conn: &Connection) -> Value {
    let links = conn
        .execute(
            "DELETE FROM memory_links WHERE NOT EXISTS (SELECT 1 FROM memory_items m WHERE m.id = memory_links.from_id) \
             OR NOT EXISTS (SELECT 1 FROM memory_items m WHERE m.id = memory_links.to_id)",
            [],
        )
        .unwrap_or(0);
    let decisions = conn
        .execute(
            "DELETE FROM night_decisions WHERE NOT EXISTS (SELECT 1 FROM night_queue q WHERE q.id = night_decisions.job_id)",
            [],
        )
        .unwrap_or(0);
    serde_json::json!({ "deletedLinks": links, "deletedDecisions": decisions })
}

/// A consistent snapshot via SQLite itself (VACUUM INTO works while WAL is live, unlike a
/// raw file copy). The destination is replaced atomically through a `.partiel` sibling.
/// Central DB-error reporting (#67): swallowed `let _ =` writes made outages
/// invisible (counters at 0, bumps lost). Critical write paths call this so the
/// failure lands in the activity journal instead of vanishing.
pub fn warn_db(conn: &Connection, ctx: &str, err: &str) {
    log_activity(conn, "db.error", "store", &format!("Erreur DB ({ctx})"), err, "medium", "warn", None);
}

/// Retention policy (#68): activity and night cycles are append-only by
/// default; without a sweep the file grows forever. Keeps ~180 days and a
/// hard 200k-row cap on activity. Gated to weekly inside (kv timestamp).
pub fn retention_sweep(conn: &Connection) {
    let last: i64 = kv_get(conn, "retention_last").and_then(|v| v.parse().ok()).unwrap_or(0);
    if now() - last <= 7 * 86_400_000 {
        return;
    }
    let _ = kv_set(conn, "retention_last", &now().to_string());
    let cutoff = now() - 180 * 86_400_000;
    let _ = conn.execute("DELETE FROM activity WHERE created_at < ?1", rusqlite::params![cutoff]);
    let _ = conn.execute(
        "DELETE FROM activity WHERE id IN (SELECT id FROM activity ORDER BY created_at ASC LIMIT MAX(0, (SELECT COUNT(*) FROM activity) - 200000))",
        [],
    );
    // night_cycles belongs to the night engine schema; may not exist yet.
    let _ = conn.execute("DELETE FROM night_cycles WHERE ended_at < ?1", rusqlite::params![cutoff]);
}

/// Best-effort partial rescue (#72): count readable rows of the core tables
/// before a corrupt database is quarantined, so the loss is measurable and a
/// human can see what was salvageable. Never fails the caller.
fn rescue_dump(conn: &Connection, db_path: &Path) {
    let dest = db_path.with_extension(format!("rescue-{}.json", now()));
    let mut tables = serde_json::Map::new();
    for t in ["kv", "projects", "memories", "activity", "tasks", "approvals", "telegram_updates"] {
        let n: i64 = conn
            .query_row(&format!("SELECT COUNT(*) FROM {t}"), [], |r| r.get(0))
            .unwrap_or(-1);
        tables.insert(t.to_string(), serde_json::json!(n));
    }
    let payload = serde_json::json!({
        "dumped_at": now(),
        "rows_readable": tables,
        "note": "comptages des lignes lisibles avant quarantaine (#72)",
    });
    let _ = std::fs::write(&dest, serde_json::to_string_pretty(&payload).unwrap_or_default());
}

/// Free bytes on the volume holding `dir` (Windows GetDiskFreeSpaceExW).
#[cfg(windows)]
fn free_disk_bytes(dir: &Path) -> Option<u64> {
    use std::os::windows::ffi::OsStrExt;
    extern "system" {
        fn GetDiskFreeSpaceExW(
            lp_directory_name: *const u16,
            lp_free_bytes_available: *mut u64,
            lp_total_number_of_bytes: *mut u64,
            lp_total_number_of_free_bytes: *mut u64,
        ) -> i32;
    }
    let mut wide: Vec<u16> = dir.as_os_str().encode_wide().collect();
    wide.push(0);
    let mut free: u64 = 0;
    let ok = unsafe { GetDiskFreeSpaceExW(wide.as_ptr(), &mut free, std::ptr::null_mut(), std::ptr::null_mut()) };
    if ok != 0 { Some(free) } else { None }
}

/// Refuse a backup that cannot finish (#73): the caller computes the needed
/// bytes (~2.2x the live database); when the volume cannot hold it, fail fast
/// with a clear message instead of a half-written VACUUM INTO.
fn ensure_disk_space(dest: &Path, need_bytes: u64) -> Result<(), String> {
    #[cfg(windows)]
    {
        let probe = dest.parent().map(|p| p.to_path_buf()).unwrap_or_else(|| PathBuf::from("."));
        if let Some(free) = free_disk_bytes(&probe) {
            if free < need_bytes {
                return Err(format!(
                    "espace disque insuffisant pour la sauvegarde : {free} o libres, ~{need_bytes} o requis"
                ));
            }
        }
    }
    #[cfg(not(windows))]
    {
        let _ = (dest, need_bytes);
    }
    Ok(())
}

pub fn backup_to(conn: &Connection, dest: &Path) -> Result<String, String> {
    if let Some(parent) = dest.parent() {
        std::fs::create_dir_all(parent).map_err(|e| format!("cannot create backup folder: {e}"))?;
    }
    {
        let page_size: i64 = conn.query_row("PRAGMA page_size", [], |r| r.get(0)).unwrap_or(4096);
        let pages: i64 = conn.query_row("PRAGMA page_count", [], |r| r.get(0)).unwrap_or(0);
        ensure_disk_space(dest, (page_size.max(0) * pages.max(0)) as u64 * 11 / 5)?;
    }
    let mut part_os = dest.as_os_str().to_os_string();
    part_os.push(".partiel");
    let part = PathBuf::from(part_os);
    let _ = std::fs::remove_file(&part);
    conn.execute(
        "VACUUM INTO ?1",
        rusqlite::params![part.to_string_lossy().to_string()],
    )
    .map_err(|e| format!("backup failed: {e}"))?;
    let _ = std::fs::remove_file(dest);
    std::fs::rename(&part, dest).map_err(|e| format!("cannot install backup: {e}"))?;
    Ok(dest.display().to_string())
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

#[cfg(test)]
mod tests {
    use super::*;

    fn tmp_store(tag: &str) -> (Store, PathBuf) {
        let mut path = std::env::temp_dir();
        path.push(format!("jarvis-store-{tag}-{}.sqlite", &new_id("t")[2..]));
        let _ = std::fs::remove_file(&path);
        (Store::open(&path).expect("open temp store"), path)
    }

    #[test]
    fn perf_pragmas_are_applied() {
        let (store, path) = tmp_store("prag");
        let conn = store.lock();
        let sync: i64 = conn.query_row("PRAGMA synchronous", [], |r| r.get(0)).unwrap_or(-1);
        assert_eq!(sync, 1, "synchronous=NORMAL (1) under WAL");
        let cache: i64 = conn.query_row("PRAGMA cache_size", [], |r| r.get(0)).unwrap_or(0);
        assert_eq!(cache, -32768, "32 MiB page cache");
        let mmap: i64 = conn.query_row("PRAGMA mmap_size", [], |r| r.get(0)).unwrap_or(0);
        assert_eq!(mmap, 268435456, "256 MiB mmap window");
        let tmp: i64 = conn.query_row("PRAGMA temp_store", [], |r| r.get(0)).unwrap_or(-1);
        assert_eq!(tmp, 2, "temp_store=MEMORY (2)");
        let wal_trig: i64 = conn.query_row("PRAGMA wal_autocheckpoint", [], |r| r.get(0)).unwrap_or(-1);
        assert_eq!(wal_trig, 2000, "wal_autocheckpoint sized for the desktop");
        let jsl: i64 = conn.query_row("PRAGMA journal_size_limit", [], |r| r.get(0)).unwrap_or(-1);
        assert_eq!(jsl, 67108864, "WAL hard cap 64 MiB");
        drop(conn);
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn pre_migration_snapshot_taken_on_version_bump() {
        let (store, path) = tmp_store("presnap");
        drop(store);
        // Simulate an old database: version marker gone, a migration index absent.
        {
            let conn = Connection::open(&path).unwrap();
            conn.execute_batch("DELETE FROM kv WHERE key='schema_version'; DROP INDEX IF EXISTS tasks_project_status;").unwrap();
        }
        let reopened = Store::open(&path).expect("reopen");
        let dir = path.parent().unwrap().to_path_buf();
        let stamp = path.file_stem().unwrap().to_string_lossy().into_owned();
        let mut snap: Option<PathBuf> = None;
        if let Ok(rd) = std::fs::read_dir(&dir) {
            for e in rd.flatten() {
                let n = e.file_name().to_string_lossy().into_owned();
                if n.contains("pre-migration") && n.contains(&stamp) {
                    snap = Some(e.path());
                }
            }
        }
        let snap = snap.expect("a pre-migration snapshot file must exist");
        let bytes = std::fs::read(&snap).unwrap();
        assert!(bytes.len() > 100 && &bytes[..16] == b"SQLite format 3\0", "snapshot is a real SQLite db");
        let conn = reopened.lock();
        let idx: i64 = conn
            .query_row("SELECT COUNT(*) FROM sqlite_master WHERE type='index' AND name='tasks_project_status'", [], |r| r.get(0))
            .unwrap_or(0);
        assert_eq!(idx, 1, "migrations re-applied after the snapshot");
        drop(conn);
        let _ = std::fs::remove_file(&snap);
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn read_connection_sees_committed_writes() {
        let (store, path) = tmp_store("readconn");
        {
            let conn = store.lock();
            conn.execute("INSERT INTO kv(key, value) VALUES('rk', 'rv')", []).unwrap();
        }
        let read = store.read_lock();
        let v: String = read.query_row("SELECT value FROM kv WHERE key='rk'", [], |r| r.get(0)).unwrap();
        assert_eq!(v, "rv", "second connection reads committed data without the writer lock");
        drop(read);
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn activity_status_index_exists() {
        let (store, path) = tmp_store("actidx");
        let conn = store.lock();
        let n: i64 = conn.query_row(
            "SELECT COUNT(*) FROM sqlite_master WHERE type='index' AND name='activity_status_time'",
            [],
            |r| r.get(0),
        )
        .unwrap();
        assert_eq!(n, 1);
        drop(conn);
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn retention_sweep_purges_old_activity_keeps_recent() {
        let (store, path) = tmp_store("reten");
        {
            let conn = store.lock();
            let old_ts = now() - 200 * 86_400_000;
            conn.execute("INSERT INTO activity(id, kind, actor, title, detail, risk, status, created_at) VALUES('a-old','t','x','old','d','low','ok',?1)", rusqlite::params![old_ts]).unwrap();
            conn.execute("INSERT INTO activity(id, kind, actor, title, detail, risk, status, created_at) VALUES('a-new','t','x','new','d','low','ok',?1)", rusqlite::params![now()]).unwrap();
            // The boot sweep already stamped the weekly gate — clear it so
            // this explicit call actually runs.
            let _ = conn.execute("DELETE FROM kv WHERE key='retention_last'", []);
            retention_sweep(&conn);
            let kept: i64 = conn.query_row("SELECT COUNT(*) FROM activity WHERE id='a-old'", [], |r| r.get(0)).unwrap();
            assert_eq!(kept, 0, "200d-old activity purged by the 180d policy");
            let fresh: i64 = conn.query_row("SELECT COUNT(*) FROM activity WHERE id='a-new'", [], |r| r.get(0)).unwrap();
            assert_eq!(fresh, 1, "recent activity kept");
        }
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn migrations_are_versioned_and_idempotent() {
        let (store, path) = tmp_store("mig");
        let conn = store.lock();
        let v1 = migrate(&conn).expect("migrate");
        assert_eq!(v1, MIGRATIONS.len() as i64);
        let v2 = migrate(&conn).expect("migrate again");
        assert_eq!(v2, v1, "re-running migrations must be a no-op");
        let idx: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM sqlite_master WHERE type='index' AND name='tasks_project_status'",
                [],
                |r| r.get(0),
            )
            .unwrap_or(0);
        assert_eq!(idx, 1, "the migration index must exist");
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn integrity_report_and_repair_and_backup() {
        let (store, path) = tmp_store("rep");
        {
            let conn = store.lock();
            crate::memory::init_schema(&conn).expect("memory schema");
            let report = integrity_report(&conn);
            assert_eq!(report["integrity"], "ok");
            assert!(report["orphans"].is_object());
            conn.execute(
                "INSERT INTO memory_links(id, from_id, to_id, relation, created_at) VALUES('lnk-ghost','ghost','ghost2','x',1)",
                [],
            )
            .expect("insert orphan link");
            let repaired = repair_orphans(&conn);
            assert_eq!(repaired["deletedLinks"], 1, "the ghost link must be removed");
        }
        let mut dest = std::env::temp_dir();
        dest.push(format!("jarvis-backup-{}.sqlite", &new_id("b")[2..]));
        {
            let conn = store.lock();
            backup_to(&conn, &dest).expect("backup");
        }
        let bytes = std::fs::read(&dest).expect("read backup");
        assert!(bytes.len() > 100 && &bytes[..16] == b"SQLite format 3\0", "a real SQLite snapshot");
        let _ = std::fs::remove_file(&dest);
        let _ = std::fs::remove_file(&path);
    }
}
