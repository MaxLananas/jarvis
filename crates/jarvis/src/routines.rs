//! # ROUTINES — Objectifs long-terme suivis dans le temps (style Ambi).
//!
//! Une Routine est une intention durable ("déménager à Lisbon au printemps")
//! que Jarvis suit, affine et fait avancer : jalons, signaux, points de
//! contrôle périodiques. Elle vit plus longtemps qu'une tâche.

use crate::store::{new_id, now};
use rusqlite::{params, Connection};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Routine {
    pub id: String,
    pub title: String,
    pub description: String,
    pub status: String, // active | paused | done | abandoned
    pub progress: i64,  // 0..100
    pub milestones: Vec<String>,
    pub signals: Vec<String>,
    pub last_checkin_at: Option<i64>,
    pub created_at: i64,
    pub updated_at: i64,
}

pub fn init_schema(conn: &Connection) -> Result<(), String> {
    conn.execute_batch(
        "CREATE TABLE IF NOT EXISTS routines(\n            id TEXT PRIMARY KEY,\n            title TEXT NOT NULL,\n            description TEXT NOT NULL DEFAULT '',\n            status TEXT NOT NULL DEFAULT 'active',\n            progress INTEGER NOT NULL DEFAULT 0,\n            milestones TEXT NOT NULL DEFAULT '[]',\n            signals TEXT NOT NULL DEFAULT '[]',\n            last_checkin_at INTEGER,\n            created_at INTEGER NOT NULL,\n            updated_at INTEGER NOT NULL\n        );\n        CREATE INDEX IF NOT EXISTS routines_status ON routines(status);",
    )
    .map_err(|e| e.to_string())
}

fn map_row(r: &rusqlite::Row<'_>) -> rusqlite::Result<Routine> {
    let ms: String = r.get(5)?;
    let sg: String = r.get(6)?;
    Ok(Routine {
        id: r.get(0)?,
        title: r.get(1)?,
        description: r.get(2)?,
        status: r.get(3)?,
        progress: r.get(4)?,
        milestones: serde_json::from_str(&ms).unwrap_or_default(),
        signals: serde_json::from_str(&sg).unwrap_or_default(),
        last_checkin_at: r.get(7)?,
        created_at: r.get(8)?,
        updated_at: r.get(9)?,
    })
}

pub fn create(
    conn: &Connection,
    title: &str,
    description: &str,
    milestones: &[String],
) -> Result<Routine, String> {
    init_schema(conn)?;
    let title = title.trim();
    if title.is_empty() {
        return Err("routine title is empty".to_string());
    }
    let id = new_id("rou");
    let ts = now();
    let ms_json = serde_json::to_string(milestones).unwrap_or_else(|_| "[]".to_string());
    conn.execute(
        "INSERT INTO routines(id, title, description, status, progress, milestones, signals, last_checkin_at, created_at, updated_at)\n         VALUES (?1, ?2, ?3, 'active', 0, ?4, '[]', NULL, ?5, ?5)",
        params![id, title, description, ms_json, ts],
    )
    .map_err(|e| e.to_string())?;
    Ok(Routine {
        id,
        title: title.to_string(),
        description: description.to_string(),
        status: "active".to_string(),
        progress: 0,
        milestones: milestones.to_vec(),
        signals: Vec::new(),
        last_checkin_at: None,
        created_at: ts,
        updated_at: ts,
    })
}

pub fn list(conn: &Connection, include_done: bool) -> Result<Vec<Routine>, String> {
    init_schema(conn)?;
    let sql = if include_done {
        "SELECT id, title, description, status, progress, milestones, signals, last_checkin_at, created_at, updated_at FROM routines ORDER BY updated_at DESC LIMIT 100"
    } else {
        "SELECT id, title, description, status, progress, milestones, signals, last_checkin_at, created_at, updated_at FROM routines WHERE status = 'active' ORDER BY updated_at DESC LIMIT 100"
    };
    let mut stmt = conn.prepare(sql).map_err(|e| e.to_string())?;
    let rows = stmt.query_map([], map_row).map_err(|e| e.to_string())?;
    let mut out = Vec::new();
    for r in rows {
        out.push(r.map_err(|e| e.to_string())?);
    }
    Ok(out)
}

/// Point de contrôle : ajoute un signal, met à jour la progression.
pub fn checkin(
    conn: &Connection,
    id: &str,
    signal: &str,
    progress: Option<i64>,
) -> Result<Routine, String> {
    init_schema(conn)?;
    let ts = now();
    // Lit les signaux actuels
    let signals_json: String = conn
        .query_row("SELECT signals FROM routines WHERE id = ?1", params![id], |r| r.get(0))
        .map_err(|e| e.to_string())?;
    let mut signals: Vec<String> = serde_json::from_str(&signals_json).unwrap_or_default();
    if !signal.trim().is_empty() {
        signals.push(format!("[{}] {}", ts, signal.trim()));
    }
    let signals_json = serde_json::to_string(&signals).unwrap_or_else(|_| "[]".to_string());
    if let Some(p) = progress {
        let p = p.clamp(0, 100);
        conn.execute(
            "UPDATE routines SET signals = ?1, progress = ?2, last_checkin_at = ?3, updated_at = ?3 WHERE id = ?4",
            params![signals_json, p, ts, id],
        )
    } else {
        conn.execute(
            "UPDATE routines SET signals = ?1, last_checkin_at = ?2, updated_at = ?2 WHERE id = ?3",
            params![signals_json, ts, id],
        )
    }
    .map_err(|e| e.to_string())?;
    let mut stmt = conn
        .prepare("SELECT id, title, description, status, progress, milestones, signals, last_checkin_at, created_at, updated_at FROM routines WHERE id = ?1")
        .map_err(|e| e.to_string())?;
    stmt.query_row(params![id], map_row).map_err(|e| e.to_string())
}

pub fn set_status(conn: &Connection, id: &str, status: &str) -> Result<(), String> {
    init_schema(conn)?;
    let status = match status {
        "active" | "paused" | "done" | "abandoned" => status,
        _ => return Err("invalid status".to_string()),
    };
    conn.execute(
        "UPDATE routines SET status = ?1, updated_at = ?2 WHERE id = ?3",
        params![status, now(), id],
    )
    .map_err(|e| e.to_string())?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn routine_lifecycle() {
        let conn = Connection::open_in_memory().unwrap();
        let r = create(&conn, "Déménager à Lisbon", "Au printemps", &["Budget".into(), "Quartiers".into()]).unwrap();
        assert_eq!(r.progress, 0);
        assert_eq!(r.milestones.len(), 2);

        let r2 = checkin(&conn, &r.id, "Quartier Alfama repéré", Some(25)).unwrap();
        assert_eq!(r2.progress, 25);
        assert_eq!(r2.signals.len(), 1);
        assert!(r2.last_checkin_at.is_some());

        set_status(&conn, &r.id, "paused").unwrap();
        let active = list(&conn, false).unwrap();
        assert_eq!(active.len(), 0);
        let all = list(&conn, true).unwrap();
        assert_eq!(all.len(), 1);
    }
}
