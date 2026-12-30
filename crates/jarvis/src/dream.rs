//! # DREAM — Cycle de rêve nocturne de Jarvis (style PIN-AI "dreaming agents").
//!
//! Pendant la nuit, Jarvis consolide la journée : résumé du jour, extraction
//! de faits vers la mémoire, mise à jour du graphe, préparation du briefing
//! du lendemain. Un journal de rêves rend chaque cycle inspectable.

use crate::store::{new_id, now};
use rusqlite::{params, Connection};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Dream {
    pub id: String,
    pub day: String, // YYYY-MM-DD
    pub summary: String,
    pub facts_extracted: i64,
    pub graph_updates: i64,
    pub tomorrow_prep: String,
    pub created_at: i64,
}

pub fn init_schema(conn: &Connection) -> Result<(), String> {
    conn.execute_batch(
        "CREATE TABLE IF NOT EXISTS dream_journal(\n            id TEXT PRIMARY KEY,\n            day TEXT NOT NULL UNIQUE,\n            summary TEXT NOT NULL,\n            facts_extracted INTEGER NOT NULL DEFAULT 0,\n            graph_updates INTEGER NOT NULL DEFAULT 0,\n            tomorrow_prep TEXT NOT NULL DEFAULT '',\n            created_at INTEGER NOT NULL\n        );",
    )
    .map_err(|e| e.to_string())
}

/// Exécute un cycle de rêve pour une journée donnée.
/// `day_inputs` : (label, texte) — activité, notes, tâches du jour.
pub fn dream_cycle(
    conn: &Connection,
    day: &str,
    day_inputs: &[(String, String)],
) -> Result<Dream, String> {
    init_schema(conn)?;
    let mut summary = String::new();
    let mut facts = 0i64;
    let mut graph_updates = 0i64;

    for (label, text) in day_inputs {
        let trimmed = text.trim();
        if trimmed.is_empty() {
            continue;
        }
        summary.push_str(&format!("{}: {}\n", label, trimmed.lines().next().unwrap_or("")));
        // Extraction de faits : chaque ligne significative devient un fait.
        // Dedupe within the input and cap per input: a pasted log dump used to flood
        // the fact layer with hundreds of near-identical rows (recall noise forever).
        let mut seen: std::collections::HashSet<String> = std::collections::HashSet::new();
        let mut taken = 0i64;
        for line in trimmed.lines() {
            if taken >= 25 {
                break;
            }
            let line = line.trim();
            if line.len() >= 12 && !line.starts_with('-') && seen.insert(line.to_string()) {
                // Confirmation-aware layering (#11): log-shaped lines (errors,
                // timestamps, tracebacks) are observations, not learned facts —
                // they land as low-importance notes; prose lines earn "fact".
                let low = line.to_lowercase();
                let log_shaped = ["error", "panic", "exception", "traceback", "failed", " warn ", " info "]
                    .iter()
                    .any(|p| low.contains(p))
                    || line.chars().take(2).all(|c| c.is_ascii_digit());
                let (layer, imp) = if log_shaped { ("note", 2) } else { ("fact", 4) };
                crate::memory::remember(conn, layer, &format!("{} — {}", day, label), line, &[], imp)?;
                facts += 1;
                taken += 1;
            }
        }
        // Extraction d'entités vers le graphe
        let entities = crate::graph::extract_entities(trimmed);
        for ent in entities.iter().take(5) {
            crate::graph::upsert_entity(conn, ent, "concept", &format!("Vu le {}", day))?;
            graph_updates += 1;
        }
    }

    // Orphan entities from extraction get linked (#13) instead of floating.
    let _ = crate::graph::connect_orphans(conn, 20);

    if summary.trim().is_empty() {
        summary = "Journée calme, aucune donnée à consolider.".to_string();
    }
    let tomorrow_prep = format!(
        "Préparer le briefing du lendemain à partir de {} faits et {} entités consolidés.",
        facts, graph_updates
    );

    let id = new_id("drm");
    let ts = now();
    conn.execute(
        "INSERT INTO dream_journal(id, day, summary, facts_extracted, graph_updates, tomorrow_prep, created_at)\n         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)\n         ON CONFLICT(day) DO UPDATE SET summary=excluded.summary,\n           facts_extracted=excluded.facts_extracted,\n           graph_updates=excluded.graph_updates,\n           tomorrow_prep=excluded.tomorrow_prep,\n           created_at=excluded.created_at",
        params![id, day, summary, facts, graph_updates, tomorrow_prep, ts],
    )
    .map_err(|e| e.to_string())?;

    Ok(Dream {
        id,
        day: day.to_string(),
        summary,
        facts_extracted: facts,
        graph_updates,
        tomorrow_prep,
        created_at: ts,
    })
}

pub fn journal(conn: &Connection, limit: usize) -> Result<Vec<Dream>, String> {
    init_schema(conn)?;
    let mut stmt = conn
        .prepare(
            "SELECT id, day, summary, facts_extracted, graph_updates, tomorrow_prep, created_at\n             FROM dream_journal ORDER BY day DESC LIMIT ?1",
        )
        .map_err(|e| e.to_string())?;
    let rows = stmt
        .query_map(params![limit as i64], |r| {
            Ok(Dream {
                id: r.get(0)?,
                day: r.get(1)?,
                summary: r.get(2)?,
                facts_extracted: r.get(3)?,
                graph_updates: r.get(4)?,
                tomorrow_prep: r.get(5)?,
                created_at: r.get(6)?,
            })
        })
        .map_err(|e| e.to_string())?;
    let mut out = Vec::new();
    for r in rows {
        out.push(r.map_err(|e| e.to_string())?);
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dream_consolidates_day() {
        let conn = Connection::open_in_memory().unwrap();
        let inputs = vec![
            ("Activité".to_string(), "Compilation Rust réussie en 13 secondes".to_string()),
            ("Notes".to_string(), "Alice a validé le design @Bob".to_string()),
        ];
        let d = dream_cycle(&conn, "2026-12-28", &inputs).unwrap();
        assert!(d.facts_extracted >= 1);
        assert!(d.summary.contains("Activité"));

        let j = journal(&conn, 10).unwrap();
        assert_eq!(j.len(), 1);
        assert_eq!(j[0].day, "2026-12-28");

        // Le graphe a bien reçu des entités
        let ents = crate::graph::list_entities(&conn, 50).unwrap();
        assert!(!ents.is_empty());
    }

    #[test]
    fn dream_log_lines_become_notes_not_facts() {
        let conn = Connection::open_in_memory().unwrap();
        let inputs = vec![(
            "Journal".to_string(),
            "ERROR failed to compile the crate in 42 seconds due to a linker issue\nAlice a valide le nouveau design du panneau lateral".to_string(),
        )];
        dream_cycle(&conn, "2026-12-28", &inputs).unwrap();
        let notes: i64 = conn.query_row("SELECT COUNT(*) FROM memory_items WHERE layer='note'", [], |r| r.get(0)).unwrap();
        let facts: i64 = conn.query_row("SELECT COUNT(*) FROM memory_items WHERE layer='fact'", [], |r| r.get(0)).unwrap();
        assert_eq!(notes, 1, "log line stored as low-trust note");
        assert_eq!(facts, 1, "prose line stored as fact");
    }

    #[test]
    fn dream_dedupes_lines_and_caps_facts_per_input() {
        let conn = Connection::open_in_memory().unwrap();
        let mut body = String::new();
        for _ in 0..3 {
            body.push_str("le même fait répété plusieurs fois\n");
        }
        for i in 0..40 {
            body.push_str(&format!("fait distinct numéro {i} avec du contenu\n"));
        }
        let inputs = vec![("Journal".to_string(), body)];
        let d = dream_cycle(&conn, "2026-12-29", &inputs).unwrap();
        assert_eq!(d.facts_extracted, 25, "1 unique repeated line + cap at 25 per input");
        let n: i64 = conn
            .query_row("SELECT COUNT(*) FROM memory_items WHERE layer='fact'", [], |r| r.get(0))
            .unwrap_or(-1);
        assert_eq!(n, 25);
        // Re-running the same day is idempotent in storage (memory dedupes at source):
        // the journal counts attempts, but no new rows appear.
        let d2 = dream_cycle(&conn, "2026-12-29", &inputs).unwrap();
        assert_eq!(d2.facts_extracted, 25);
        let n2: i64 = conn
            .query_row("SELECT COUNT(*) FROM memory_items WHERE layer='fact'", [], |r| r.get(0))
            .unwrap_or(-1);
        assert_eq!(n2, 25, "same-day rerun adds no rows");
    }
}
