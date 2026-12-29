//! # GRAPH — Graphe de connaissances temporel de Jarvis.
//!
//! Entités (personnes, projets, lieux, concepts) et relations avec arêtes
//! temporelles `valid_at` / `invalid_at` (pattern 2026 : quand un fait est
//! contredit, l'ancienne arête est invalidée, jamais écrasée).
//! Extraction automatique depuis notes et tâches (mentions @, #tags, Capitales).

use crate::store::{new_id, now};
use rusqlite::{params, Connection};
use serde::{Deserialize, Serialize};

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
    conn.execute_batch(
        "CREATE TABLE IF NOT EXISTS graph_entities(\n            id TEXT PRIMARY KEY,\n            name TEXT NOT NULL UNIQUE,\n            kind TEXT NOT NULL DEFAULT 'concept',\n            description TEXT NOT NULL DEFAULT '',\n            created_at INTEGER NOT NULL,\n            updated_at INTEGER NOT NULL\n        );\n        CREATE TABLE IF NOT EXISTS graph_relations(\n            id TEXT PRIMARY KEY,\n            from_id TEXT NOT NULL,\n            to_id TEXT NOT NULL,\n            relation TEXT NOT NULL,\n            valid_at INTEGER NOT NULL,\n            invalid_at INTEGER,\n            source TEXT NOT NULL DEFAULT 'user'\n        );\n        CREATE INDEX IF NOT EXISTS graph_rel_from ON graph_relations(from_id);\n        CREATE INDEX IF NOT EXISTS graph_rel_to ON graph_relations(to_id);\n        CREATE INDEX IF NOT EXISTS graph_rel_current ON graph_relations(invalid_at);",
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
    conn.execute(
        "INSERT INTO graph_entities(id, name, kind, description, created_at, updated_at)\n         VALUES (?1, ?2, ?3, ?4, ?5, ?5)\n         ON CONFLICT(name) DO UPDATE SET kind=excluded.kind,\n           description=CASE WHEN excluded.description != '' THEN excluded.description ELSE graph_entities.description END,\n           updated_at=excluded.updated_at",
        params![new_id("ent"), name, kind, description, ts],
    )
    .map_err(|e| e.to_string())?;
    let mut stmt = conn
        .prepare("SELECT id, name, kind, description, created_at, updated_at FROM graph_entities WHERE name = ?1")
        .map_err(|e| e.to_string())?;
    stmt.query_row(params![name], |r| {
        Ok(Entity {
            id: r.get(0)?,
            name: r.get(1)?,
            kind: r.get(2)?,
            description: r.get(3)?,
            created_at: r.get(4)?,
            updated_at: r.get(5)?,
        })
    })
    .map_err(|e| e.to_string())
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
        if w.starts_with('@') || w.starts_with('#') {
            *counts.entry(w.to_string()).or_insert(0) += 1;
        } else if w.chars().next().map(|c| c.is_uppercase()).unwrap_or(false) {
            *counts.entry(w.to_string()).or_insert(0) += 1;
        }
    }
    let mut out: Vec<String> = counts
        .into_iter()
        .filter(|(_, n)| *n >= 1)
        .map(|(w, _)| w)
        .collect();
    out.sort();
    out.dedup();
    out.truncate(20);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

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
