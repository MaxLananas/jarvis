//! # CORTEX — Le Cerveau unifié de Jarvis.
//!
//! Fusionne tous les sous-systèmes (tâches, mémoire, notes, activité, routines,
//! graphe, sens ambiant) en une synthèse cohérente de la journée.
//! Inspiré de la pile mémoire 7 couches 2026 et de la boucle Ambient AI
//! (Sense → Remember → Anticipate → Act) : le Cortex est le point où les
//! signaux deviennent une narration utile.

use crate::store::{new_id, now};
use rusqlite::{params, Connection};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Briefing {
    pub id: String,
    pub kind: String, // "morning" | "evening" | "synthesis"
    pub title: String,
    pub narrative: String,
    pub highlights: Vec<String>,
    pub created_at: i64,
}

pub fn init_schema(conn: &Connection) -> Result<(), String> {
    conn.execute_batch(
        "CREATE TABLE IF NOT EXISTS cortex_briefings(\n            id TEXT PRIMARY KEY,\n            kind TEXT NOT NULL,\n            title TEXT NOT NULL,\n            narrative TEXT NOT NULL,\n            highlights TEXT NOT NULL DEFAULT '[]',\n            created_at INTEGER NOT NULL\n        );\n        CREATE INDEX IF NOT EXISTS cortex_kind ON cortex_briefings(kind, created_at);",
    )
    .map_err(|e| e.to_string())
}

/// Construit une synthèse de la journée à partir de toutes les sources.
/// `sources` est un vecteur de (label, texte) déjà collectés par l'appelant.
pub fn synthesize(
    conn: &Connection,
    kind: &str,
    title: &str,
    sources: &[(String, String)],
) -> Result<Briefing, String> {
    init_schema(conn)?;
    let kind = match kind {
        "morning" | "evening" | "synthesis" => kind,
        _ => "synthesis",
    };
    let mut narrative = String::new();
    let mut highlights: Vec<String> = Vec::new();
    for (label, text) in sources {
        let trimmed = text.trim();
        if trimmed.is_empty() {
            continue;
        }
        narrative.push_str(&format!("## {}\n{}\n\n", label, trimmed));
        // Première ligne non vide = highlight
        if let Some(first) = trimmed.lines().next() {
            let first = first.trim();
            if !first.is_empty() {
                highlights.push(format!("{}: {}", label, first));
            }
        }
    }
    if narrative.trim().is_empty() {
        narrative = "Aucune donnée disponible pour cette synthèse.".to_string();
    }
    let id = new_id("brf");
    let ts = now();
    let hl_json = serde_json::to_string(&highlights).unwrap_or_else(|_| "[]".to_string());
    conn.execute(
        "INSERT INTO cortex_briefings(id, kind, title, narrative, highlights, created_at)\n         VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
        params![id, kind, title, narrative, hl_json, ts],
    )
    .map_err(|e| e.to_string())?;
    Ok(Briefing {
        id,
        kind: kind.to_string(),
        title: title.to_string(),
        narrative,
        highlights,
        created_at: ts,
    })
}

pub fn latest(conn: &Connection, kind: &str, limit: usize) -> Result<Vec<Briefing>, String> {
    init_schema(conn)?;
    let mut stmt = conn
        .prepare(
            "SELECT id, kind, title, narrative, highlights, created_at\n             FROM cortex_briefings\n             WHERE kind = ?1 ORDER BY created_at DESC LIMIT ?2",
        )
        .map_err(|e| e.to_string())?;
    let rows = stmt
        .query_map(params![kind, limit as i64], |r| {
            let hl: String = r.get(4)?;
            Ok(Briefing {
                id: r.get(0)?,
                kind: r.get(1)?,
                title: r.get(2)?,
                narrative: r.get(3)?,
                highlights: serde_json::from_str(&hl).unwrap_or_default(),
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

/// Compte les sources actives (pour le tableau de bord du Cortex).
pub fn source_counts(conn: &Connection) -> Result<serde_json::Value, String> {
    init_schema(conn)?;
    let count = |sql: &str| -> i64 {
        conn.query_row(sql, [], |r| r.get(0)).unwrap_or(0)
    };
    Ok(serde_json::json!({
        "tasks_open": count("SELECT COUNT(*) FROM tasks WHERE status != 'done'"),
        "memories": count("SELECT COUNT(*) FROM memory_items"),
        "notes": count("SELECT COUNT(*) FROM notes_meta"),
        "briefings": count("SELECT COUNT(*) FROM cortex_briefings"),
        "activity_today": count("SELECT COUNT(*) FROM activity WHERE created_at > (strftime('%s','now') - 86400) * 1000"),
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn synthesize_and_retrieve() {
        let conn = Connection::open_in_memory().unwrap();
        let sources = vec![
            ("Tâches".to_string(), "3 tâches ouvertes\n- Réviser le code".to_string()),
            ("Mémoire".to_string(), "Souvenir: utiliser vcvars64".to_string()),
        ];
        let b = synthesize(&conn, "morning", "Briefing du matin", &sources).unwrap();
        assert_eq!(b.kind, "morning");
        assert!(b.narrative.contains("Tâches"));
        assert_eq!(b.highlights.len(), 2);

        let found = latest(&conn, "morning", 5).unwrap();
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].title, "Briefing du matin");

        let counts = source_counts(&conn).unwrap();
        assert!(counts["briefings"].as_i64().unwrap() >= 1);
    }
}
