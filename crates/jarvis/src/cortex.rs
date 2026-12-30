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
    if crate::store::schema_ready(conn, "schema_cortex_v1") {
        return Ok(());
    }
    conn.execute_batch(
        "CREATE TABLE IF NOT EXISTS cortex_briefings(\n            id TEXT PRIMARY KEY,\n            kind TEXT NOT NULL,\n            title TEXT NOT NULL,\n            narrative TEXT NOT NULL,\n            highlights TEXT NOT NULL DEFAULT '[]',\n            created_at INTEGER NOT NULL\n        );\n        CREATE INDEX IF NOT EXISTS cortex_kind ON cortex_briefings(kind, created_at);",
    )
    .map_err(|e| e.to_string())?;
    crate::store::mark_schema_ready(conn, "schema_cortex_v1");
    Ok(())
}

fn lines_of(conn: &Connection, sql: &str) -> Vec<String> {
    let Ok(mut stmt) = conn.prepare(sql) else {
        return Vec::new();
    };
    let Ok(rows) = stmt.query_map([], |r| r.get::<_, String>(0)) else {
        return Vec::new();
    };
    rows.flatten().collect()
}

/// The day's real inputs, collected where the data lives (previously assembled ad hoc in
/// the Tauri command with an empty-query memory recall): due-soon tasks first, memories
/// ranked by proven use (access count), recent activity with errors surfaced first, the
/// night mission's last verdict and backlog, and active routines. Every source is
/// best-effort — a missing legacy table yields an empty section, never an error.
pub fn daily_sources(conn: &Connection) -> Vec<(String, String)> {
    let mut out: Vec<(String, String)> = Vec::new();
    let push = |out: &mut Vec<(String, String)>, label: &str, lines: Vec<String>| {
        if !lines.is_empty() {
            out.push((label.to_string(), lines.join("\n")));
        }
    };
    // Freshness-aware ordering (#16): overdue first, due within 24h next, then
    // most-recently-touched — a months-stale task no longer outranks one edited
    // this morning merely because of its due date.
    let tasks = lines_of(
        conn,
        "SELECT '- ' || title FROM tasks WHERE status <> 'done'
         ORDER BY CASE
           WHEN due_at IS NOT NULL AND due_at < CAST(strftime('%s','now') AS INTEGER) * 1000 THEN 0
           WHEN due_at IS NOT NULL AND due_at < CAST(strftime('%s','now') AS INTEGER) * 1000 + 86400000 THEN 1
           ELSE 2 END,
         updated_at DESC LIMIT 8",
    );
    push(&mut out, "Tâches ouvertes", tasks);

    let memories = lines_of(
        conn,
        "SELECT '- (' || layer || ') ' || title FROM memory_items
         WHERE IFNULL(archived,0) = 0
         ORDER BY IFNULL(access_count,0) DESC, updated_at DESC LIMIT 6",
    );
    push(&mut out, "Mémoire éprouvée", memories);

    let activity = lines_of(
        conn,
        "SELECT '- ' || title FROM activity
         ORDER BY (status = 'error') DESC, created_at DESC LIMIT 6",
    );
    push(&mut out, "Activité récente", activity);

    let mut night: Vec<String> = lines_of(
        conn,
        "SELECT '- dernier cycle: ' || summary FROM night_cycles
         WHERE summary <> '' ORDER BY ended_at DESC LIMIT 1",
    );
    if let Ok(n) = conn.query_row(
        "SELECT COUNT(*) FROM night_queue WHERE status = 'queued'",
        [],
        |r| r.get::<_, i64>(0),
    ) {
        if n > 0 {
            night.push(format!("- {n} travaux en file au moteur de nuit"));
        }
    }
    push(&mut out, "Mission de nuit", night);

    let routines: Vec<String> = crate::routines::list(conn, false)
        .unwrap_or_default()
        .iter()
        .take(6)
        .map(|r| format!("- {} ({}%)", r.title, r.progress))
        .collect();
    push(&mut out, "Routines actives", routines);
    out
}

/// Construit une synthèse de la journée à partir de toutes les sources.
/// `sources` est un vecteur de (label, texte) déjà collectés par l'appelant.
fn norm_key(s: &str) -> String {
    s.to_lowercase().chars().filter(|c| c.is_alphanumeric()).take(48).collect()
}

/// Score candidate highlight lines (#15): informative length, signal words
/// (urgency/errors/completion), digits, sane casing, earlier lines favoured.
/// Returns candidates best-first in original text form (leading "- " kept off).
fn score_lines(text: &str) -> Vec<String> {
    const SIGNALS: &[&str] = &[
        "urgent", "erreur", "error", "échec", "failed", "bloqué", "terminé", "nouveau", "deadline", "aujourd'hui",
        "demain", "validé", "panne", "ko",
    ];
    let mut scored: Vec<(i64, usize, String)> = Vec::new();
    for (idx, raw) in text.lines().enumerate() {
        let line = raw.trim().trim_start_matches('-').trim();
        let len = line.chars().count();
        if !(30..=220).contains(&len) {
            continue;
        }
        let low = line.to_lowercase();
        let mut score: i64 = 100 - (idx.min(20) as i64) * 2;
        if SIGNALS.iter().any(|s| low.contains(s)) {
            score += 40;
        }
        if line.chars().any(|c| c.is_ascii_digit()) {
            score += 10;
        }
        let upper = line.chars().filter(|c| c.is_uppercase()).count();
        if len > 0 && upper * 2 > len {
            score -= 50;
        }
        scored.push((score, idx, line.to_string()));
    }
    scored.sort_by(|a, b| b.0.cmp(&a.0).then(a.1.cmp(&b.1)));
    scored.into_iter().map(|(_, _, l)| l).collect()
}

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
    // Anti-repetition (#17): normalised keys of the previous briefing's
    // highlights are filtered out — saying the same line every morning is
    // how briefings become wallpaper nobody reads.
    let prev_keys: Vec<String> = conn
        .query_row("SELECT highlights FROM cortex_briefings ORDER BY created_at DESC LIMIT 1", [], |r| r.get::<_, String>(0))
        .ok()
        .and_then(|h| serde_json::from_str::<Vec<String>>(&h).ok())
        .map(|v| v.iter().map(|s| norm_key(s.split_once(": ").map(|(_, rest)| rest).unwrap_or(s))).collect())
        .unwrap_or_default();
    for (label, text) in sources {
        let trimmed = text.trim();
        if trimmed.is_empty() {
            continue;
        }
        narrative.push_str(&format!("## {}\n{}\n\n", label, trimmed));
        // Highlights are scored (#15) and de-duplicated against yesterday (#17).
        let ranked = score_lines(trimmed);
        let mut picked: Vec<String> = Vec::new();
        for cand in &ranked {
            if picked.len() >= 2 {
                break;
            }
            let key = norm_key(cand);
            if prev_keys.iter().any(|p| p == &key) {
                continue;
            }
            picked.push(cand.clone());
        }
        if picked.is_empty() {
            // Fallback: no line passed the score (short sources) — take the best
            // raw line instead of emitting nothing (legacy behaviour, #15).
            for line in trimmed.lines() {
                let cand = line.trim().trim_start_matches("- ").trim();
                if cand.chars().count() < 8 {
                    continue;
                }
                let key = norm_key(cand);
                if prev_keys.iter().any(|p| p == &key) {
                    continue;
                }
                picked.push(cand.to_string());
                break;
            }
        }
        if picked.is_empty() {
            if let Some(best) = ranked.into_iter().next() {
                picked.push(best);
            }
        }
        for cand in picked {
            highlights.push(format!("{}: {}", label, cand));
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
    fn synthesize_scores_highlights_and_avoids_repeating_yesterday() {
        let conn = Connection::open_in_memory().unwrap();
        let src = vec![(
            "Journal".to_string(),
            "ok\nCompilation terminee sans erreur apres douze secondes de build complet\nLe build de production a echoue avec une erreur de liaison critique\nNote administrative sans interet particulier pour personne".to_string(),
        )];
        let b1 = synthesize(&conn, "morning", "Matin 1", &src).unwrap();
        let s1 = serde_json::to_string(&b1.highlights).unwrap();
        assert!(s1.contains("echoue avec une erreur"), "signal word wins over position: {}", s1);
        let b2 = synthesize(&conn, "morning", "Matin 2", &src).unwrap();
        let s2 = serde_json::to_string(&b2.highlights).unwrap();
        assert_ne!(s1, s2, "second briefing does not repeat the first verbatim");
        assert!(!s2.contains("echoue avec une erreur"), "yesterday's top line filtered out: {s2}");
    }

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

    #[test]
    fn daily_sources_collects_tasks_memory_activity_and_night() {
        let conn = Connection::open_in_memory().unwrap();
        conn.execute_batch(crate::store::TEST_SCHEMA).unwrap();
        crate::memory::init_schema(&conn).unwrap();
        crate::nightengine::ensure_schema(&conn).unwrap();
        conn.execute(
            "INSERT INTO tasks(id, title, status, created_at, updated_at) VALUES('t1','Relire le diff','todo',1,2)",
            [],
        )
        .unwrap();
        crate::memory::remember(&conn, "fact", "vcvars requis", "MSVC via vcvars64", &[], 8).unwrap();
        conn.execute(
            "INSERT INTO activity(id, kind, actor, title, status, created_at) VALUES('a1','test','jarvis','Build cassé ce matin','error',1)",
            [],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO night_cycles(id, started_at, ended_at, summary) VALUES('c1',1,2,'3 PRs mergées, CI verte')",
            [],
        )
        .unwrap();
        let sources = daily_sources(&conn);
        let labels: Vec<&str> = sources.iter().map(|(l, _)| l.as_str()).collect();
        assert!(labels.contains(&"Tâches ouvertes"), "labels: {labels:?}");
        assert!(labels.contains(&"Mémoire éprouvée"), "labels: {labels:?}");
        assert!(labels.contains(&"Activité récente"), "labels: {labels:?}");
        assert!(labels.contains(&"Mission de nuit"), "labels: {labels:?}");
        let all = sources.iter().map(|(_, t)| t.as_str()).collect::<Vec<_>>().join("\n");
        assert!(all.contains("Relire le diff"), "tâche présente: {all}");
        assert!(all.contains("vcvars requis"), "mémoire présente: {all}");
        assert!(all.contains("3 PRs mergées"), "nuit présente: {all}");
    }
}
