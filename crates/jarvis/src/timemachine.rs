//! #3 Time-Machine: transactional file snapshots and 1-click rollback.
//! Stores before/after content in SQLite so any multi-step agent sequence can be undone cleanly.

use crate::store::{new_id, now};
use rusqlite::{params, Connection};
use serde::{Deserialize, Serialize};
use std::path::Path;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Snapshot {
    pub id: String,
    pub label: String,
    pub source: String,
    pub created_at: i64,
    pub file_count: usize,
    pub rolled_back: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SnapshotEntry {
    pub id: String,
    pub snapshot_id: String,
    pub path: String,
    pub existed_before: bool,
    pub before_content: Option<String>,
    pub after_content: Option<String>,
}

pub fn init_schema(conn: &Connection) -> Result<(), String> {
    conn.execute_batch(
        "CREATE TABLE IF NOT EXISTS tm_snapshots(
            id TEXT PRIMARY KEY,
            label TEXT NOT NULL,
            source TEXT NOT NULL DEFAULT 'agent',
            created_at INTEGER NOT NULL,
            rolled_back INTEGER NOT NULL DEFAULT 0
        );
        CREATE TABLE IF NOT EXISTS tm_entries(
            id TEXT PRIMARY KEY,
            snapshot_id TEXT NOT NULL,
            path TEXT NOT NULL,
            existed_before INTEGER NOT NULL,
            before_content TEXT,
            after_content TEXT
        );
        CREATE INDEX IF NOT EXISTS tm_entries_snap ON tm_entries(snapshot_id);",
    )
    .map_err(|e| e.to_string())
}

pub fn create_snapshot(conn: &Connection, label: &str, source: &str) -> Result<Snapshot, String> {
    init_schema(conn)?;
    let id = new_id("snap");
    let ts = now();
    conn.execute(
        "INSERT INTO tm_snapshots(id, label, source, created_at, rolled_back) VALUES (?1, ?2, ?3, ?4, 0)",
        params![id, label, source, ts],
    )
    .map_err(|e| e.to_string())?;
    Ok(Snapshot {
        id,
        label: label.to_string(),
        source: source.to_string(),
        created_at: ts,
        file_count: 0,
        rolled_back: false,
    })
}

pub fn record_file_change(
    conn: &Connection,
    snapshot_id: &str,
    path: &str,
    before_content: Option<&str>,
    after_content: Option<&str>,
) -> Result<String, String> {
    init_schema(conn)?;
    let id = new_id("tme");
    let existed = before_content.is_some();
    conn.execute(
        "INSERT INTO tm_entries(id, snapshot_id, path, existed_before, before_content, after_content)
          VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
        params![id, snapshot_id, path, existed as i64, before_content, after_content],
    )
    .map_err(|e| e.to_string())?;
    Ok(id)
}

pub fn list_snapshots(conn: &Connection, limit: usize) -> Result<Vec<Snapshot>, String> {
    init_schema(conn)?;
    let mut stmt = conn
        .prepare(
            "SELECT s.id, s.label, s.source, s.created_at, s.rolled_back,
                    (SELECT COUNT(*) FROM tm_entries e WHERE e.snapshot_id = s.id)
             FROM tm_snapshots s
             ORDER BY s.created_at DESC
             LIMIT ?1",
        )
        .map_err(|e| e.to_string())?;
    let rows = stmt
        .query_map(params![limit as i64], |r| {
            Ok(Snapshot {
                id: r.get(0)?,
                label: r.get(1)?,
                source: r.get(2)?,
                created_at: r.get(3)?,
                rolled_back: r.get::<_, i64>(4)? != 0,
                file_count: r.get::<_, i64>(5)? as usize,
            })
        })
        .map_err(|e| e.to_string())?;
    let mut out = Vec::new();
    for row in rows {
        out.push(row.map_err(|e| e.to_string())?);
    }
    Ok(out)
}

pub fn rollback_snapshot(conn: &Connection, snapshot_id: &str) -> Result<usize, String> {
    init_schema(conn)?;
    let mut stmt = conn
        .prepare(
            "SELECT path, existed_before, before_content FROM tm_entries
             WHERE snapshot_id = ?1 ORDER BY rowid DESC",
        )
        .map_err(|e| e.to_string())?;
    let rows = stmt
        .query_map(params![snapshot_id], |r| {
            Ok((
                r.get::<_, String>(0)?,
                r.get::<_, i64>(1)? != 0,
                r.get::<_, Option<String>>(2)?,
            ))
        })
        .map_err(|e| e.to_string())?;

    let mut restored = 0usize;
    for row in rows {
        let (path_str, existed_before, before_content) = row.map_err(|e| e.to_string())?;
        let p = Path::new(&path_str);
        if existed_before {
            if let Some(parent) = p.parent() {
                std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
            }
            if let Some(content) = before_content {
                std::fs::write(p, content).map_err(|e| e.to_string())?;
                restored += 1;
            }
        } else if p.exists() {
            std::fs::remove_file(p).map_err(|e| e.to_string())?;
            restored += 1;
        }
    }

    conn.execute(
        "UPDATE tm_snapshots SET rolled_back = 1 WHERE id = ?1",
        params![snapshot_id],
    )
    .map_err(|e| e.to_string())?;
    Ok(restored)
}

pub fn prune_snapshots(conn: &Connection, keep_last: usize) -> Result<usize, String> {
    init_schema(conn)?;
    let deleted = conn
        .execute(
            "DELETE FROM tm_snapshots WHERE id NOT IN (
                SELECT id FROM tm_snapshots ORDER BY created_at DESC LIMIT ?1
            )",
            params![keep_last as i64],
        )
        .map_err(|e| e.to_string())?;
    conn.execute(
        "DELETE FROM tm_entries WHERE snapshot_id NOT IN (SELECT id FROM tm_snapshots)",
        [],
    )
    .map_err(|e| e.to_string())?;
    Ok(deleted)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn snapshot_rollback_restores_modified_and_deletes_created() {
        let conn = Connection::open_in_memory().unwrap();
        let tmp_dir = std::env::temp_dir().join(format!("jarvis_tm_test_{}", now()));
        std::fs::create_dir_all(&tmp_dir).unwrap();
        let existing = tmp_dir.join("hello.txt");
        let created = tmp_dir.join("new.txt");
        std::fs::write(&existing, "before").unwrap();
        std::fs::write(&created, "temp").unwrap();

        let snap = create_snapshot(&conn, "test snap", "unit").unwrap();
        record_file_change(&conn, &snap.id, &existing.to_string_lossy(), Some("before"), Some("after")).unwrap();
        record_file_change(&conn, &snap.id, &created.to_string_lossy(), None, Some("temp")).unwrap();
        std::fs::write(&existing, "after").unwrap();

        let restored = rollback_snapshot(&conn, &snap.id).unwrap();
        assert_eq!(restored, 2);
        assert_eq!(std::fs::read_to_string(&existing).unwrap(), "before");
        assert!(!created.exists());

        let snaps = list_snapshots(&conn, 10).unwrap();
        assert!(snaps[0].rolled_back);
        let _ = std::fs::remove_dir_all(&tmp_dir);
    }
}
