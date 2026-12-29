//! #6 5-Layer Cognitive Memory stored locally in SQLite.
//! Layers: working (short-term), fact (verified), note (searchable chunk), link (graph edge), lesson (distilled).

use crate::store::{new_id, now};
use rusqlite::{params, Connection};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MemoryItem {
    pub id: String,
    pub layer: String,
    pub title: String,
    pub content: String,
    pub tags: Vec<String>,
    pub importance: i64,
    pub created_at: i64,
    pub updated_at: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MemoryLink {
    pub id: String,
    pub from_id: String,
    pub to_id: String,
    pub relation: String,
    pub created_at: i64,
}

pub fn init_schema(conn: &Connection) -> Result<(), String> {
    conn.execute_batch(
        "CREATE TABLE IF NOT EXISTS memory_items(
            id TEXT PRIMARY KEY,
            layer TEXT NOT NULL,
            title TEXT NOT NULL,
            content TEXT NOT NULL,
            tags TEXT NOT NULL DEFAULT '[]',
            importance INTEGER NOT NULL DEFAULT 5,
            created_at INTEGER NOT NULL,
            updated_at INTEGER NOT NULL
        );
        CREATE INDEX IF NOT EXISTS memory_layer ON memory_items(layer);
        CREATE TABLE IF NOT EXISTS memory_links(
            id TEXT PRIMARY KEY,
            from_id TEXT NOT NULL,
            to_id TEXT NOT NULL,
            relation TEXT NOT NULL,
            created_at INTEGER NOT NULL
        );",
    )
    .map_err(|e| e.to_string())
}

pub fn remember(
    conn: &Connection,
    layer: &str,
    title: &str,
    content: &str,
    tags: &[String],
    importance: i64,
) -> Result<MemoryItem, String> {
    init_schema(conn)?;
    let valid_layer = match layer {
        "working" | "fact" | "note" | "lesson" | "procedure" => layer,
        _ => "note",
    };
    let id = new_id("mem");
    let ts = now();
    let tags_json = serde_json::to_string(tags).unwrap_or_else(|_| "[]".to_string());
    let imp = importance.clamp(1, 10);
    conn.execute(
        "INSERT INTO memory_items(id, layer, title, content, tags, importance, created_at, updated_at)
          VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?7)",
        params![id, valid_layer, title, content, tags_json, imp, ts],
    )
    .map_err(|e| e.to_string())?;
    Ok(MemoryItem {
        id,
        layer: valid_layer.to_string(),
        title: title.to_string(),
        content: content.to_string(),
        tags: tags.to_vec(),
        importance: imp,
        created_at: ts,
        updated_at: ts,
    })
}

pub fn recall(
    conn: &Connection,
    query: &str,
    layer: Option<&str>,
    limit: usize,
) -> Result<Vec<MemoryItem>, String> {
    init_schema(conn)?;
    let pattern = format!("%{}%", query.trim());
    let sql = if layer.is_some() {
        "SELECT id, layer, title, content, tags, importance, created_at, updated_at
         FROM memory_items
         WHERE layer = ?1 AND (title LIKE ?2 OR content LIKE ?2 OR tags LIKE ?2)
         ORDER BY importance DESC, updated_at DESC LIMIT ?3"
    } else {
        "SELECT id, layer, title, content, tags, importance, created_at, updated_at
         FROM memory_items
         WHERE title LIKE ?1 OR content LIKE ?1 OR tags LIKE ?1
         ORDER BY importance DESC, updated_at DESC LIMIT ?2"
    };

    let mut stmt = conn.prepare(sql).map_err(|e| e.to_string())?;
    let mut out = Vec::new();
    let map_row = |r: &rusqlite::Row<'_>| -> rusqlite::Result<MemoryItem> {
        let tags_str: String = r.get(4)?;
        let tags: Vec<String> = serde_json::from_str(&tags_str).unwrap_or_default();
        Ok(MemoryItem {
            id: r.get(0)?,
            layer: r.get(1)?,
            title: r.get(2)?,
            content: r.get(3)?,
            tags,
            importance: r.get(5)?,
            created_at: r.get(6)?,
            updated_at: r.get(7)?,
        })
    };
    if let Some(l) = layer {
        let rows = stmt
            .query_map(params![l, pattern, limit as i64], map_row)
            .map_err(|e| e.to_string())?;
        for r in rows {
            out.push(r.map_err(|e| e.to_string())?);
        }
    } else {
        let rows = stmt
            .query_map(params![pattern, limit as i64], map_row)
            .map_err(|e| e.to_string())?;
        for r in rows {
            out.push(r.map_err(|e| e.to_string())?);
        }
    }
    Ok(out)
}

pub fn link(conn: &Connection, from_id: &str, to_id: &str, relation: &str) -> Result<MemoryLink, String> {
    init_schema(conn)?;
    // Refuse les liens orphelins : les deux extrémités doivent exister.
    for (label, endpoint) in [("from", from_id), ("to", to_id)] {
        let exists: i64 = conn
            .query_row("SELECT COUNT(*) FROM memory_items WHERE id = ?1", params![endpoint], |r| r.get(0))
            .unwrap_or(0);
        if exists == 0 {
            return Err(format!("memory.link: {label}_id '{endpoint}' does not exist"));
        }
    }
    let id = new_id("lnk");
    let ts = now();
    conn.execute(
        "INSERT INTO memory_links(id, from_id, to_id, relation, created_at) VALUES (?1, ?2, ?3, ?4, ?5)",
        params![id, from_id, to_id, relation, ts],
    )
    .map_err(|e| e.to_string())?;
    Ok(MemoryLink {
        id,
        from_id: from_id.to_string(),
        to_id: to_id.to_string(),
        relation: relation.to_string(),
        created_at: ts,
    })
}

pub fn build_context_block(conn: &Connection, query: &str, max_items: usize) -> Result<String, String> {
    let items = recall(conn, query, None, max_items)?;
    if items.is_empty() {
        return Ok(String::new());
    }
    let mut lines = vec!["[Mémoire locale Jarvis]".to_string()];
    for item in items {
        lines.push(format!("- ({}) {}: {}", item.layer, item.title, item.content));
    }
    Ok(lines.join("
"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn link_refuses_an_unknown_endpoint() {
        let conn = Connection::open_in_memory().unwrap();
        let a = remember(&conn, "fact", "Ancre", "contenu ancre", &[], 5).unwrap();
        let err = link(&conn, &a.id, "mem-inexistante", "relates_to").unwrap_err();
        assert!(err.contains("does not exist"), "{err}");
        let err2 = link(&conn, "mem-inexistante", &a.id, "relates_to").unwrap_err();
        assert!(err2.contains("does not exist"), "{err2}");
    }

    #[test]
    fn remember_recall_and_context_block() {
        let conn = Connection::open_in_memory().unwrap();
        let a = remember(&conn, "fact", "Rust toolchain", "Use vcvars64 for MSVC builds", &["rust".into()], 9).unwrap();
        let b = remember(&conn, "lesson", "Build speed", "Parallel tsc+vite cuts build time in half", &["desktop".into()], 8).unwrap();
        let _lnk = link(&conn, &a.id, &b.id, "relates_to").unwrap();

        let found = recall(&conn, "vcvars64", Some("fact"), 10).unwrap();
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].id, a.id);

        let ctx = build_context_block(&conn, "Build", 5).unwrap();
        assert!(ctx.contains("Build speed"));
    }
}
