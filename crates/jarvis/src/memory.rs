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
        );\n        CREATE VIRTUAL TABLE IF NOT EXISTS memory_fts USING fts5(title, content, tags);\n        CREATE TRIGGER IF NOT EXISTS memory_fts_ai AFTER INSERT ON memory_items BEGIN\n            INSERT INTO memory_fts(rowid, title, content, tags) VALUES (new.rowid, new.title, new.content, new.tags);\n        END;\n        CREATE TRIGGER IF NOT EXISTS memory_fts_ad AFTER DELETE ON memory_items BEGIN\n            DELETE FROM memory_fts WHERE rowid = old.rowid;\n        END;\n        CREATE TRIGGER IF NOT EXISTS memory_fts_au AFTER UPDATE ON memory_items BEGIN\n            DELETE FROM memory_fts WHERE rowid = old.rowid;\n            INSERT INTO memory_fts(rowid, title, content, tags) VALUES (new.rowid, new.title, new.content, new.tags);\n        END;",
    )
    .map_err(|e| e.to_string())?;
    // Backfill rows written before the FTS index existed (idempotent: NOT IN guard).
    let _ = conn.execute(
        "INSERT INTO memory_fts(rowid, title, content, tags)
         SELECT rowid, title, content, tags FROM memory_items
         WHERE rowid NOT IN (SELECT rowid FROM memory_fts)",
        [],
    );
    Ok(())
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

fn row_to_item(r: &rusqlite::Row<'_>) -> rusqlite::Result<MemoryItem> {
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
}

/// Full-text recall: every term must appear somewhere in title/content/tags
/// (AND semantics across fields), ranked as before (importance, then recency).
/// Joining back to memory_items makes orphaned index rows harmless; the sync
/// triggers keep the index itself clean.
fn recall_fts(
    conn: &Connection,
    terms: &[String],
    layer: Option<&str>,
    limit: usize,
) -> Result<Vec<MemoryItem>, String> {
    let expr = terms
        .iter()
        .map(|t| format!("\"{t}\"*"))
        .collect::<Vec<_>>()
        .join(" AND ");
    let mut stmt = if let Some(_l) = layer {
        conn.prepare(
            "SELECT m.id, m.layer, m.title, m.content, m.tags, m.importance, m.created_at, m.updated_at
             FROM memory_items m JOIN memory_fts ON memory_fts.rowid = m.rowid
             WHERE memory_fts MATCH ?1 AND m.layer = ?2
             ORDER BY m.importance DESC, m.updated_at DESC LIMIT ?3",
        )
        .map_err(|e| e.to_string())?
    } else {
        conn.prepare(
            "SELECT m.id, m.layer, m.title, m.content, m.tags, m.importance, m.created_at, m.updated_at
             FROM memory_items m JOIN memory_fts ON memory_fts.rowid = m.rowid
             WHERE memory_fts MATCH ?1
             ORDER BY m.importance DESC, m.updated_at DESC LIMIT ?2",
        )
        .map_err(|e| e.to_string())?
    };
    let mut out = Vec::new();
    if let Some(l) = layer {
        let rows = stmt
            .query_map(params![expr, l, limit as i64], row_to_item)
            .map_err(|e| e.to_string())?;
        for r in rows {
            out.push(r.map_err(|e| e.to_string())?);
        }
    } else {
        let rows = stmt
            .query_map(params![expr, limit as i64], row_to_item)
            .map_err(|e| e.to_string())?;
        for r in rows {
            out.push(r.map_err(|e| e.to_string())?);
        }
    }
    Ok(out)
}

pub fn recall(
    conn: &Connection,
    query: &str,
    layer: Option<&str>,
    limit: usize,
) -> Result<Vec<MemoryItem>, String> {
    init_schema(conn)?;
    let terms: Vec<String> = query
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty())
        .map(str::to_string)
        .collect();
    if !terms.is_empty() {
        if let Ok(out) = recall_fts(conn, &terms, layer, limit) {
            return Ok(out);
        }
        // FTS hiccup (degenerate phrase): fall through to the LIKE path below.
    }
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
    let map_row = row_to_item;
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
    fn recall_matches_terms_across_title_and_content() {
        let conn = Connection::open_in_memory().unwrap();
        remember(&conn, "fact", "Compilation Rust", "vcvars64 requis pour MSVC", &["rust".into()], 9).unwrap();
        remember(&conn, "note", "Cuisine", "recette de soupe", &[], 5).unwrap();
        let found = recall(&conn, "Compilation MSVC", None, 10).unwrap();
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].title, "Compilation Rust");
    }

    #[test]
    fn fts_index_tracks_updates_and_deletes_without_orphans() {
        let conn = Connection::open_in_memory().unwrap();
        let a = remember(&conn, "note", "Bestiaire", "le hibou nocturne", &[], 5).unwrap();
        conn.execute("UPDATE memory_items SET content='le renard rusé' WHERE id=?1", params![a.id]).unwrap();
        assert_eq!(recall(&conn, "renard", None, 10).unwrap().len(), 1);
        assert_eq!(recall(&conn, "hibou", None, 10).unwrap().len(), 0);
        conn.execute("DELETE FROM memory_items WHERE id=?1", params![a.id]).unwrap();
        assert_eq!(recall(&conn, "renard", None, 10).unwrap().len(), 0);
        let dangling: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM memory_fts f WHERE NOT EXISTS (SELECT 1 FROM memory_items m WHERE m.rowid = f.rowid)",
                [],
                |r| r.get(0),
            )
            .unwrap_or(-1);
        assert_eq!(dangling, 0, "aucune ligne FTS orpheline");
    }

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
