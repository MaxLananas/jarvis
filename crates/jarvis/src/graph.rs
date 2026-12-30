//! # GRAPH — Graphe de connaissances temporel de Jarvis.
//!
//! Entités (personnes, projets, lieux, concepts) et relations avec arêtes
//! temporelles `valid_at` / `invalid_at` (pattern 2026 : quand un fait est
//! contredit, l'ancienne arête est invalidée, jamais écrasée).
//! Extraction automatique depuis notes et tâches (mentions @, #tags, Capitales).

use crate::store::{new_id, now};
use rusqlite::{params, Connection};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::HashMap;
use std::sync::Arc;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Entity {
    pub id: String,
    pub name: String,
    pub kind: String, // person | project | place | concept | org
    pub description: String,
    pub created_at: i64,
    pub updated_at: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Relation {
    pub id: String,
    pub from_id: String,
    pub to_id: String,
    pub relation: String,
    pub valid_at: i64,
    pub invalid_at: Option<i64>,
    pub source: String,
}

pub fn init_schema(conn: &Connection) -> Result<(), String> {
    if crate::store::schema_ready(conn, "schema_graph_v2") {
        return Ok(());
    }
    conn.execute_batch(
        "CREATE TABLE IF NOT EXISTS graph_entities(\n            id TEXT PRIMARY KEY,\n            name TEXT NOT NULL UNIQUE,\n            kind TEXT NOT NULL DEFAULT 'concept',\n            description TEXT NOT NULL DEFAULT '',\n            created_at INTEGER NOT NULL,\n            updated_at INTEGER NOT NULL\n        );\n        CREATE TABLE IF NOT EXISTS graph_relations(\n            id TEXT PRIMARY KEY,\n            from_id TEXT NOT NULL,\n            to_id TEXT NOT NULL,\n            relation TEXT NOT NULL,\n            valid_at INTEGER NOT NULL,\n            invalid_at INTEGER,\n            source TEXT NOT NULL DEFAULT 'user'\n        );\n        CREATE INDEX IF NOT EXISTS graph_rel_from ON graph_relations(from_id);\n        CREATE INDEX IF NOT EXISTS graph_rel_to ON graph_relations(to_id);\n        CREATE INDEX IF NOT EXISTS graph_rel_current ON graph_relations(invalid_at);\n        CREATE INDEX IF NOT EXISTS graph_rel_from_current ON graph_relations(from_id, invalid_at);\n        CREATE TABLE IF NOT EXISTS graph_aliases(\n            alias TEXT PRIMARY KEY COLLATE NOCASE,\n            entity_id TEXT NOT NULL REFERENCES graph_entities(id) ON DELETE CASCADE\n        );\n        CREATE INDEX IF NOT EXISTS graph_alias_entity ON graph_aliases(entity_id);",
    )
    .map_err(|e| e.to_string())?;
    crate::store::mark_schema_ready(conn, "schema_graph_v2");
    Ok(())
}

fn row_entity(r: &rusqlite::Row<'_>) -> rusqlite::Result<Entity> {
    Ok(Entity {
        id: r.get(0)?,
        name: r.get(1)?,
        kind: r.get(2)?,
        description: r.get(3)?,
        created_at: r.get(4)?,
        updated_at: r.get(5)?,
    })
}

fn entity_by_id(conn: &Connection, id: &str) -> Result<Entity, String> {
    conn.query_row(
        "SELECT id, name, kind, description, created_at, updated_at FROM graph_entities WHERE id = ?1",
        params![id],
        row_entity,
    )
    .map_err(|e| e.to_string())
}

pub fn upsert_entity(
    conn: &Connection,
    name: &str,
    kind: &str,
    description: &str,
) -> Result<Entity, String> {
    init_schema(conn)?;
    let name = name.trim();
    if name.is_empty() {
        return Err("entity name is empty".to_string());
    }
    let kind = match kind {
        "person" | "project" | "place" | "concept" | "org" => kind,
        _ => "concept",
    };
    let ts = now();
    // Case-insensitive resolution: "alice" and "Alice" are the same entity (UNIQUE(name)
    // is case-sensitive in SQLite, so without this the graph silently forks identities).
    let existing: Option<Entity> = conn
        .query_row(
            "SELECT id, name, kind, description, created_at, updated_at FROM graph_entities
             WHERE name = ?1 COLLATE NOCASE ORDER BY updated_at DESC LIMIT 1",
            params![name],
            row_entity,
        )
        .ok();
    if let Some(ent) = existing {
        conn.execute(
            "UPDATE graph_entities SET kind = ?1,
               description = CASE WHEN ?2 != '' THEN ?2 ELSE description END,
               updated_at = ?3
             WHERE id = ?4",
            params![kind, description, ts, ent.id],
        )
        .map_err(|e| e.to_string())?;
        return entity_by_id(conn, &ent.id);
    }
    let id = new_id("ent");
    conn.execute(
        "INSERT INTO graph_entities(id, name, kind, description, created_at, updated_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?5)",
        params![id, name, kind, description, ts],
    )
    .map_err(|e| e.to_string())?;
    entity_by_id(conn, &id)
}

pub fn list_entities(conn: &Connection, limit: usize) -> Result<Vec<Entity>, String> {
    init_schema(conn)?;
    let mut stmt = conn
        .prepare("SELECT id, name, kind, description, created_at, updated_at FROM graph_entities ORDER BY updated_at DESC LIMIT ?1")
        .map_err(|e| e.to_string())?;
    let rows = stmt
        .query_map(params![limit as i64], |r| {
            Ok(Entity {
                id: r.get(0)?,
                name: r.get(1)?,
                kind: r.get(2)?,
                description: r.get(3)?,
                created_at: r.get(4)?,
                updated_at: r.get(5)?,
            })
        })
        .map_err(|e| e.to_string())?;
    let mut out = Vec::new();
    for r in rows {
        out.push(r.map_err(|e| e.to_string())?);
    }
    Ok(out)
}

/// Ajoute une relation. Si une relation identique (même from/to/relation) est
/// déjà active, elle est invalidée (arête temporelle) avant insertion.
pub fn add_relation(
    conn: &Connection,
    from_name: &str,
    to_name: &str,
    relation: &str,
    source: &str,
) -> Result<Relation, String> {
    init_schema(conn)?;
    let from = upsert_entity(conn, from_name, "concept", "")?;
    let to = upsert_entity(conn, to_name, "concept", "")?;
    let ts = now();
    // Invalidation temporelle de l'ancienne arête identique
    conn.execute(
        "UPDATE graph_relations SET invalid_at = ?1\n         WHERE from_id = ?2 AND to_id = ?3 AND relation = ?4 AND invalid_at IS NULL",
        params![ts, from.id, to.id, relation],
    )
    .map_err(|e| e.to_string())?;
    let id = new_id("rel");
    conn.execute(
        "INSERT INTO graph_relations(id, from_id, to_id, relation, valid_at, invalid_at, source)\n         VALUES (?1, ?2, ?3, ?4, ?5, NULL, ?6)",
        params![id, from.id, to.id, relation, ts, source],
    )
    .map_err(|e| e.to_string())?;
    Ok(Relation {
        id,
        from_id: from.id,
        to_id: to.id,
        relation: relation.to_string(),
        valid_at: ts,
        invalid_at: None,
        source: source.to_string(),
    })
}

/// Relations actives (invalid_at IS NULL) touchant une entité.
pub fn neighbors(conn: &Connection, entity_name: &str) -> Result<Vec<Relation>, String> {
    init_schema(conn)?;
    // Direct indexed lookup (name is UNIQUE) — never scan a capped list.
    let ent_id: Option<String> = conn
        .query_row("SELECT id FROM graph_entities WHERE name = ?1", params![entity_name], |r| r.get(0))
        .ok();
    let Some(ent_id) = ent_id else {
        return Ok(Vec::new());
    };
    let mut stmt = conn
        .prepare(
            "SELECT id, from_id, to_id, relation, valid_at, invalid_at, source\n             FROM graph_relations\n             WHERE (from_id = ?1 OR to_id = ?1) AND invalid_at IS NULL\n             ORDER BY valid_at DESC LIMIT 50",
        )
        .map_err(|e| e.to_string())?;
    let rows = stmt
        .query_map(params![ent_id], |r| {
            Ok(Relation {
                id: r.get(0)?,
                from_id: r.get(1)?,
                to_id: r.get(2)?,
                relation: r.get(3)?,
                valid_at: r.get(4)?,
                invalid_at: r.get(5)?,
                source: r.get(6)?,
            })
        })
        .map_err(|e| e.to_string())?;
    let mut out = Vec::new();
    for r in rows {
        out.push(r.map_err(|e| e.to_string())?);
    }
    Ok(out)
}

/// Extraction heuristique d'entités depuis un texte : @mentions, #tags et
/// mots Capitalisés (≥ 2 occurrences ou en début de phrase).
pub fn extract_entities(text: &str) -> Vec<String> {
    use std::collections::HashMap;
    let mut counts: HashMap<String, usize> = HashMap::new();
    for word in text.split(|c: char| !c.is_alphanumeric() && c != '@' && c != '#' && c != '-' && c != '_') {
        let w = word.trim();
        if w.len() < 3 {
            continue;
        }
        let marked = w.starts_with('@') || w.starts_with('#');
        let capitalized = w.chars().next().map(|c| c.is_uppercase()).unwrap_or(false);
        if marked || capitalized {
            *counts.entry(w.to_string()).or_insert(0) += 1;
        }
    }
    // @mentions/#tags are deliberate (kept at 1 occurrence); bare Capitalized words need
    // >= 2 occurrences, as the docstring always promised — a single capitalised word in
    // prose is noise. Ranking is by frequency (the old alphabetical sort + truncate(20)
    // kept the alphabetically-first words, discarding the most-mentioned ones).
    let mut ranked: Vec<(String, usize)> = counts
        .into_iter()
        .filter(|(w, n)| w.starts_with('@') || w.starts_with('#') || *n >= 2)
        .collect();
    ranked.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
    ranked.into_iter().map(|(w, _)| w).take(20).collect()
}

/// Active relations touching an entity, with names/kinds of both ends resolved in ONE
/// join — the plain `neighbors` returns raw ids and forces callers into N+1 lookups.
/// Canonical entity name for a query name (#12): a direct NOCASE hit wins,
/// otherwise the alias table resolves ("NYC" → "New York", "MC" → "Marie Curie").
pub fn resolve_name(conn: &Connection, name: &str) -> Option<String> {
    init_schema(conn).ok()?;
    if let Ok(n) = conn.query_row(
        "SELECT name FROM graph_entities WHERE name = ?1 COLLATE NOCASE",
        params![name],
        |r| r.get::<_, String>(0),
    ) {
        return Some(n);
    }
    conn.query_row(
        "SELECT e.name FROM graph_aliases a JOIN graph_entities e ON e.id = a.entity_id WHERE a.alias = ?1 COLLATE NOCASE",
        params![name],
        |r| r.get::<_, String>(0),
    )
    .ok()
}

/// Register an alias for an existing entity (#12). The canonical entity must exist.
pub fn add_alias(conn: &Connection, alias: &str, canonical_name: &str) -> Result<Value, String> {
    init_schema(conn)?;
    let (id, canonical): (String, String) = conn
        .query_row(
            "SELECT id, name FROM graph_entities WHERE name = ?1 COLLATE NOCASE",
            params![canonical_name],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .map_err(|_| format!("entité canonique introuvable : {canonical_name}"))?;
    conn.execute(
        "INSERT OR REPLACE INTO graph_aliases(alias, entity_id) VALUES (?1, ?2)",
        params![alias.trim(), id],
    )
    .map_err(|e| e.to_string())?;
    Ok(json!({"alias": alias.trim(), "canonical": canonical}))
}

/// Link orphan entities (#13): extraction creates nodes without edges; for each
/// orphan, find a memory mentioning it alongside another known entity and add a
/// `co_mentioned` relation. Returns how many orphans got connected.
pub fn connect_orphans(conn: &Connection, limit: i64) -> Result<u32, String> {
    init_schema(conn)?;
    let orphans: Vec<String> = {
        let mut stmt = conn
            .prepare_cached(
                "SELECT name FROM graph_entities e
                 WHERE NOT EXISTS (SELECT 1 FROM graph_relations r WHERE r.from_id = e.id OR r.to_id = e.id)
                 ORDER BY updated_at DESC LIMIT ?1",
            )
            .map_err(|e| e.to_string())?;
        let rows = stmt.query_map(params![limit], |r| r.get::<_, String>(0)).map_err(|e| e.to_string())?;
        rows.flatten().collect()
    };
    // Known entity names, loaded once: candidates are existing entities
    // mentioned in the same texts (extract_entities needs >= 2 mentions —
    // far too strict for a single co-mention).
    let known: Vec<String> = {
        let mut v: Vec<String> = Vec::new();
        if let Ok(mut stmt) = conn.prepare("SELECT name FROM graph_entities LIMIT 10000") {
            if let Ok(rows) = stmt.query_map([], |r| r.get::<_, String>(0)) {
                v = rows.flatten().collect();
            }
        }
        v
    };
    let mut linked = 0u32;
    for name in orphans {
        let pat = format!("%{name}%");
        let texts: Vec<String> = match conn.prepare_cached(
            "SELECT title, content FROM memory_items WHERE IFNULL(archived,0) = 0 AND (title LIKE ?1 OR content LIKE ?1) ORDER BY updated_at DESC LIMIT 3",
        ) {
            Ok(mut stmt) => match stmt.query_map(params![pat], |r| Ok(format!("{} {}", r.get::<_, String>(0)?, r.get::<_, String>(1)?))) {
                Ok(rows) => rows.flatten().collect(),
                Err(_) => Vec::new(),
            },
            Err(_) => Vec::new(),
        };
        'outer: for text in &texts {
            let low_text = text.to_lowercase();
            for cand in &known {
                if cand.eq_ignore_ascii_case(&name) {
                    continue;
                }
                if low_text.contains(&cand.to_lowercase())
                    && add_relation(conn, &name, cand, "co_mentioned", "orphan-link").is_ok()
                {
                    linked += 1;
                    break 'outer;
                }
            }
        }
    }
    Ok(linked)
}

/// Relations that were true at `at_ms` (#14): valid_at <= at < invalid_at.
/// The graph stores history (valid_at/invalid_at) but nothing ever read it.
pub fn relations_as_of(conn: &Connection, entity_name: &str, at_ms: i64) -> Result<Vec<Value>, String> {
    init_schema(conn)?;
    let resolved = resolve_name(conn, entity_name);
    let entity_name = resolved.as_deref().unwrap_or(entity_name);
    let mut stmt = conn
        .prepare_cached(
            "SELECT r.id, r.relation, r.valid_at, r.invalid_at, r.source, fe.name, te.name
             FROM graph_relations r
             JOIN graph_entities e ON e.name = ?1 COLLATE NOCASE
             JOIN graph_entities fe ON fe.id = r.from_id
             JOIN graph_entities te ON te.id = r.to_id
             WHERE (r.from_id = e.id OR r.to_id = e.id)
               AND r.valid_at <= ?2 AND (r.invalid_at IS NULL OR r.invalid_at > ?2)
             ORDER BY r.valid_at DESC LIMIT 100",
        )
        .map_err(|e| e.to_string())?;
    let rows = stmt
        .query_map(params![entity_name, at_ms], |r| {
            Ok(json!({
                "id": r.get::<_, String>(0)?,
                "relation": r.get::<_, String>(1)?,
                "valid_at": r.get::<_, i64>(2)?,
                "invalid_at": r.get::<_, Option<i64>>(3)?,
                "source": r.get::<_, String>(4)?,
                "from": { "name": r.get::<_, String>(5)? },
                "to": { "name": r.get::<_, String>(6)? },
            }))
        })
        .map_err(|e| e.to_string())?;
    let mut out = Vec::new();
    for r in rows {
        out.push(r.map_err(|e| e.to_string())?);
    }
    Ok(out)
}

/// Every alias and the canonical entity it resolves to (for the UI).
pub fn list_aliases(conn: &Connection) -> Vec<(String, String)> {
    let _ = init_schema(conn);
    let mut out = Vec::new();
    if let Ok(mut stmt) = conn.prepare(
        "SELECT a.alias, e.name FROM graph_aliases a JOIN graph_entities e ON e.id = a.entity_id ORDER BY e.name, a.alias",
    ) {
        if let Ok(rows) = stmt.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?))) {
            for r in rows.flatten() {
                out.push(r);
            }
        }
    }
    out
}

pub fn neighbors_named(conn: &Connection, entity_name: &str) -> Result<Vec<Value>, String> {
    init_schema(conn)?;
    let resolved = resolve_name(conn, entity_name);
    let entity_name = resolved.as_deref().unwrap_or(entity_name);
    let mut stmt = conn
        .prepare_cached(
            "SELECT r.id, r.relation, r.valid_at, r.source, fe.name, fe.kind, te.name, te.kind
             FROM graph_relations r
             JOIN graph_entities e ON e.name = ?1 COLLATE NOCASE
             JOIN graph_entities fe ON fe.id = r.from_id
             JOIN graph_entities te ON te.id = r.to_id
             WHERE (r.from_id = e.id OR r.to_id = e.id) AND r.invalid_at IS NULL
             ORDER BY r.valid_at DESC LIMIT 50",
        )
        .map_err(|e| e.to_string())?;
    let rows = stmt
        .query_map(params![entity_name], |r| {
            Ok(json!({
                "id": r.get::<_, String>(0)?,
                "relation": r.get::<_, String>(1)?,
                "valid_at": r.get::<_, i64>(2)?,
                "source": r.get::<_, String>(3)?,
                "from": { "name": r.get::<_, String>(4)?, "kind": r.get::<_, String>(5)? },
                "to": { "name": r.get::<_, String>(6)?, "kind": r.get::<_, String>(7)? },
            }))
        })
        .map_err(|e| e.to_string())?;
    let mut out = Vec::new();
    for r in rows {
        out.push(r.map_err(|e| e.to_string())?);
    }
    Ok(out)
}

const WALK_CTE: &str = "WITH RECURSIVE walk(id, depth) AS (
    SELECT id, 0 FROM graph_entities WHERE name = ?1 COLLATE NOCASE
    UNION
    SELECT CASE WHEN r.from_id = w.id THEN r.to_id ELSE r.from_id END, w.depth + 1
    FROM walk w
    JOIN graph_relations r ON (r.from_id = w.id OR r.to_id = w.id) AND r.invalid_at IS NULL
    WHERE w.depth < ?2
)";

/// Multi-hop neighbourhood: every entity reachable within `depth` hops (1..=5) over active
/// edges, with the minimum depth per node and the induced edges between them (names, not ids).
pub fn expand(conn: &Connection, entity_name: &str, depth: i64) -> Result<Value, String> {
    init_schema(conn)?;
    let depth = depth.clamp(1, 5);
    let resolved = resolve_name(conn, entity_name);
    let entity_name = resolved.as_deref().unwrap_or(entity_name);
    let mut stmt = conn
        .prepare(&format!(
            "{WALK_CTE}
             SELECT e.id, e.name, e.kind, MIN(w.depth) AS d
             FROM walk w JOIN graph_entities e ON e.id = w.id
             GROUP BY e.id ORDER BY d, e.name"
        ))
        .map_err(|e| e.to_string())?;
    let rows = stmt
        .query_map(params![entity_name, depth], |r| {
            Ok((
                r.get::<_, String>(0)?,
                r.get::<_, String>(1)?,
                r.get::<_, String>(2)?,
                r.get::<_, i64>(3)?,
            ))
        })
        .map_err(|e| e.to_string())?;
    let mut names: HashMap<String, String> = HashMap::new();
    let mut nodes: Vec<Value> = Vec::new();
    for row in rows {
        let (id, name, kind, d) = row.map_err(|e| e.to_string())?;
        names.insert(id.clone(), name.clone());
        nodes.push(json!({"id": id, "name": name, "kind": kind, "depth": d}));
    }
    drop(stmt);
    if nodes.is_empty() {
        return Ok(json!({"found": false, "center": entity_name, "depth": depth, "nodes": [], "edges": []}));
    }
    let mut stmt2 = conn
        .prepare(&format!(
            "{WALK_CTE}
             SELECT r.from_id, r.to_id, r.relation
             FROM graph_relations r
             WHERE r.invalid_at IS NULL
               AND r.from_id IN (SELECT id FROM walk)
               AND r.to_id IN (SELECT id FROM walk)
             ORDER BY r.relation, r.from_id, r.to_id"
        ))
        .map_err(|e| e.to_string())?;
    let erows = stmt2
        .query_map(params![entity_name, depth], |r| {
            Ok((
                r.get::<_, String>(0)?,
                r.get::<_, String>(1)?,
                r.get::<_, String>(2)?,
            ))
        })
        .map_err(|e| e.to_string())?;
    let mut edges: Vec<Value> = Vec::new();
    for row in erows {
        let (f, t, rel) = row.map_err(|e| e.to_string())?;
        edges.push(json!({
            "from": names.get(&f).cloned().unwrap_or(f),
            "to": names.get(&t).cloned().unwrap_or(t),
            "relation": rel,
        }));
    }
    Ok(json!({"found": true, "center": entity_name, "depth": depth, "nodes": nodes, "edges": edges}))
}

/// Shortest path (fewest hops, cap 8) between two entities over active edges, as an
/// ordered list of names. One recursive CTE — the depth cap bounds the search.
pub fn shortest_path(conn: &Connection, a_name: &str, b_name: &str) -> Result<Value, String> {
    init_schema(conn)?;
    let found: Option<(String, i64)> = conn
        .query_row(
            "WITH RECURSIVE find(id, depth, path) AS (
               SELECT id, 0, id FROM graph_entities WHERE name = ?1 COLLATE NOCASE
               UNION ALL
               SELECT CASE WHEN r.from_id = f.id THEN r.to_id ELSE r.from_id END,
                      f.depth + 1,
                      f.path || '|' || CASE WHEN r.from_id = f.id THEN r.to_id ELSE r.from_id END
               FROM find f
               JOIN graph_relations r ON (r.from_id = f.id OR r.to_id = f.id) AND r.invalid_at IS NULL
               WHERE f.depth < 8
             )
             SELECT path, depth FROM find
             WHERE id = (SELECT id FROM graph_entities WHERE name = ?2 COLLATE NOCASE)
             ORDER BY depth ASC LIMIT 1",
            params![a_name, b_name],
            |r| Ok((r.get::<_, String>(0)?, r.get::<_, i64>(1)?)),
        )
        .ok();
    let Some((path_ids, hops)) = found else {
        return Ok(json!({"found": false, "hops": null, "path": []}));
    };
    let ids: Vec<String> = path_ids.split('|').map(|s| s.to_string()).collect();
    let mut by_id: HashMap<String, String> = HashMap::new();
    for id in &ids {
        if !by_id.contains_key(id) {
            if let Ok(ent) = entity_by_id(conn, id) {
                by_id.insert(id.clone(), ent.name);
            }
        }
    }
    let names: Vec<String> = ids.iter().map(|id| by_id.get(id).cloned().unwrap_or_else(|| id.clone())).collect();
    Ok(json!({"found": true, "hops": hops, "path": names}))
}

#[tauri::command]
pub fn graph_expand(
    state: tauri::State<'_, Arc<crate::AppState>>,
    entity_name: String,
    depth: Option<i64>,
) -> Result<Value, String> {
    let conn = state.store.lock();
    expand(&conn, &entity_name, depth.unwrap_or(2))
}

#[tauri::command]
pub fn graph_path(
    state: tauri::State<'_, Arc<crate::AppState>>,
    a: String,
    b: String,
) -> Result<Value, String> {
    let conn = state.store.lock();
    shortest_path(&conn, &a, &b)
}

#[cfg(test)]
mod tests {
    use super::*;

        #[test]
    fn aliases_resolve_to_canonical_entity() {
        let conn = Connection::open_in_memory().unwrap();
        add_relation(&conn, "Marie Curie", "Radium", "discovered", "test").unwrap();
        add_alias(&conn, "MC", "Marie Curie").unwrap();
        let via_alias = neighbors_named(&conn, "MC").unwrap();
        assert!(!via_alias.is_empty(), "alias MC resolves to Marie Curie neighbours");
        assert!(add_alias(&conn, "XX", "Entité Inexistante").is_err(), "canonical must exist");
    }

    #[test]
    fn relations_as_of_reads_history() {
        let conn = Connection::open_in_memory().unwrap();
        let r1 = add_relation(&conn, "Alice", "Bob", "knows", "test").unwrap();
        std::thread::sleep(std::time::Duration::from_millis(6));
        let r2 = add_relation(&conn, "Alice", "Bob", "knows", "test2").unwrap();
        assert!(r2.valid_at >= r1.valid_at);
        let at_first = relations_as_of(&conn, "Alice", r1.valid_at).unwrap();
        assert_eq!(at_first.len(), 1, "exactly the first edge was true then: {at_first:?}");
        assert_eq!(at_first[0]["id"].as_str().unwrap(), r1.id);
        let at_second = relations_as_of(&conn, "Alice", r2.valid_at).unwrap();
        assert_eq!(at_second.len(), 1);
        assert_eq!(at_second[0]["id"].as_str().unwrap(), r2.id, "superseding edge replaced the first");
        let before = relations_as_of(&conn, "Alice", r1.valid_at - 1).unwrap();
        assert!(before.is_empty(), "nothing was true before the first edge");
    }

    #[test]
    fn orphan_entities_get_connected_via_comention() {
        let conn = Connection::open_in_memory().unwrap();
        add_relation(&conn, "Marie Curie", "Radium", "discovered", "test").unwrap();
        upsert_entity(&conn, "Zanzibar", "place", "").unwrap();
        crate::memory::remember(&conn, "note", "Voyage", "Marie Curie a parle de Zanzibar lors du congrès", &[], 5).unwrap();
        let linked = connect_orphans(&conn, 10).unwrap();
        assert!(linked >= 1, "orphan Zanzibar connected");
        let neigh = neighbors_named(&conn, "Zanzibar").unwrap();
        assert!(!neigh.is_empty(), "Zanzibar is no longer orphaned");
    }

#[test]
    fn neighbors_finds_entities_beyond_the_first_thousand() {
        let conn = Connection::open_in_memory().unwrap();
        for i in 0..1005 {
            upsert_entity(&conn, &format!("Entite{i}"), "concept", "").unwrap();
            add_relation(&conn, &format!("Entite{i}"), "Cible", "relates_to", "test").unwrap();
        }
        for i in [0usize, 1, 500, 1003, 1004] {
            let neigh = neighbors(&conn, &format!("Entite{i}")).unwrap();
            assert_eq!(neigh.len(), 1, "Entite{i} doit être retrouvée par lookup direct");
        }
    }

    #[test]
    fn upsert_resolves_case_insensitive_identity() {
        let conn = Connection::open_in_memory().unwrap();
        let a = upsert_entity(&conn, "Marie Curie", "person", "physicienne").unwrap();
        let b = upsert_entity(&conn, "marie curie", "person", "").unwrap();
        assert_eq!(a.id, b.id, "same entity under different casing");
        assert_eq!(b.description, "physicienne", "empty description never erases");
        let n: i64 = conn.query_row("SELECT COUNT(*) FROM graph_entities", [], |r| r.get(0)).unwrap();
        assert_eq!(n, 1);
    }

    #[test]
    fn expand_and_shortest_path_over_active_edges() {
        let conn = Connection::open_in_memory().unwrap();
        add_relation(&conn, "Alice", "Bob", "works_with", "test").unwrap();
        add_relation(&conn, "Bob", "Carol", "knows", "test").unwrap();
        add_relation(&conn, "Carol", "Dave", "knows", "test").unwrap();
        add_relation(&conn, "Isolé", "Perdu", "knows", "test").unwrap();

        let e1 = expand(&conn, "alice", 1).unwrap();
        let names1: Vec<&str> = e1["nodes"].as_array().unwrap().iter().map(|n| n["name"].as_str().unwrap()).collect();
        assert!(names1.contains(&"Alice") && names1.contains(&"Bob") && !names1.contains(&"Carol"), "depth 1: {names1:?}");

        let e2 = expand(&conn, "Alice", 2).unwrap();
        let names2: Vec<&str> = e2["nodes"].as_array().unwrap().iter().map(|n| n["name"].as_str().unwrap()).collect();
        assert!(names2.contains(&"Carol") && !names2.contains(&"Dave"), "depth 2: {names2:?}");
        let carol = e2["nodes"].as_array().unwrap().iter().find(|n| n["name"] == "Carol").unwrap();
        assert_eq!(carol["depth"].as_i64(), Some(2));
        assert_eq!(e2["edges"].as_array().unwrap().len(), 2, "induced edges Alice-Bob, Bob-Carol");

        let named = neighbors_named(&conn, "Bob").unwrap();
        assert_eq!(named.len(), 2);
        let pair_names: Vec<String> = named
            .iter()
            .map(|r| format!("{}|{}", r["from"]["name"].as_str().unwrap_or(""), r["to"]["name"].as_str().unwrap_or("")))
            .collect();
        assert!(pair_names.contains(&"Alice|Bob".to_string()) && pair_names.contains(&"Bob|Carol".to_string()), "named pairs: {pair_names:?}");

        let path = shortest_path(&conn, "Alice", "Dave").unwrap();
        assert_eq!(path["found"], json!(true));
        assert_eq!(path["hops"].as_i64(), Some(3));
        assert_eq!(path["path"].as_array().unwrap(), &vec![json!("Alice"), json!("Bob"), json!("Carol"), json!("Dave")]);

        let none = shortest_path(&conn, "Alice", "Isolé").unwrap();
        assert_eq!(none["found"], json!(false));

        let ghost = expand(&conn, "EntitéFantôme", 2).unwrap();
        assert_eq!(ghost["found"], json!(false));
    }

    #[test]
    fn extract_ranks_by_frequency_and_requires_two_capitalised_mentions() {
        let out = extract_entities("Alice aime @Bob et #Jarvis. Alice code. Bob semble parti. Alice revient.");
        assert_eq!(out.first().map(|s| s.as_str()), Some("Alice"), "most frequent first: {out:?}");
        assert!(out.iter().any(|e| e == "@Bob") && out.iter().any(|e| e == "#Jarvis"), "mentions kept: {out:?}");
        assert!(!out.iter().any(|e| e == "Bob"), "single capitalised mention is noise: {out:?}");
    }

    #[test]
    fn entities_relations_and_temporal_edges() {
        let conn = Connection::open_in_memory().unwrap();
        let alice = upsert_entity(&conn, "Alice", "person", "Designer").unwrap();
        let _bob = upsert_entity(&conn, "Bob", "person", "").unwrap();
        assert_eq!(alice.kind, "person");

        let r1 = add_relation(&conn, "Alice", "Bob", "works_with", "user").unwrap();
        assert!(r1.invalid_at.is_none());

        // Ré-ajout de la même relation : l'ancienne est invalidée
        let _r2 = add_relation(&conn, "Alice", "Bob", "works_with", "user").unwrap();
        let neigh = neighbors(&conn, "Alice").unwrap();
        assert_eq!(neigh.len(), 1); // seule l'arête active

        let extracted = extract_entities("Alice aime @Bob et #Jarvis. Alice code.");
        assert!(extracted.iter().any(|e| e == "@Bob"));
        assert!(extracted.iter().any(|e| e == "#Jarvis"));
    }
}
