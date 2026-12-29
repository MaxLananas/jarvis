//! # AGENTLOOP — Boucle agent persistante Perceive → Plan → Act → Reflect.
//!
//! Chaque cycle est journalisé : ce que Jarvis a perçu, ce qu'il a planifié,
//! ce qu'il a fait, et ce qu'il en a appris. Les réflexions alimentent la
//! mémoire "lesson" (boucle d'apprentissage auto, style Hermes Agent).

use crate::store::{new_id, now};
use rusqlite::{params, Connection};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Cycle {
    pub id: String,
    pub phase: String, // perceive | plan | act | reflect
    pub perception: String,
    pub plan: String,
    pub action: String,
    pub reflection: String,
    pub lesson_learned: bool,
    pub created_at: i64,
}

pub fn init_schema(conn: &Connection) -> Result<(), String> {
    conn.execute_batch(
        "CREATE TABLE IF NOT EXISTS agent_cycles(\n            id TEXT PRIMARY KEY,\n            phase TEXT NOT NULL,\n            perception TEXT NOT NULL DEFAULT '',\n            plan TEXT NOT NULL DEFAULT '',\n            action TEXT NOT NULL DEFAULT '',\n            reflection TEXT NOT NULL DEFAULT '',\n            lesson_learned INTEGER NOT NULL DEFAULT 0,\n            created_at INTEGER NOT NULL\n        );\n        CREATE INDEX IF NOT EXISTS cycles_time ON agent_cycles(created_at);",
    )
    .map_err(|e| e.to_string())
}

/// Exécute un cycle complet. `perception` est fourni par l'appelant (signaux
/// du moment) ; plan/action/reflection sont générés de façon déterministe
/// à partir de la perception et de l'état courant (sans LLM requis).
pub fn run_cycle(conn: &Connection, perception: &str) -> Result<Cycle, String> {
    init_schema(conn)?;
    let ts = now();

    // PLAN : priorités déterministes selon l'état
    let open_tasks: i64 = conn
        .query_row("SELECT COUNT(*) FROM tasks WHERE status != 'done'", [], |r| r.get(0))
        .unwrap_or(0);
    let plan = if open_tasks > 5 {
        format!("Réduire la charge : {} tâches ouvertes, prioriser les plus urgentes", open_tasks)
    } else if open_tasks > 0 {
        format!("Avancer sur {} tâches ouvertes", open_tasks)
    } else {
        "Aucune tâche ouverte : proposer une revue de la mémoire".to_string()
    };

    // ACT : exécution réelle — un artefact de synthèse est écrit en mémoire
    // (lecture seule sur le reste du système) ; la réflexion le cite par id.
    crate::memory::init_schema(conn)?;
    let lessons_count: i64 = conn
        .query_row("SELECT COUNT(*) FROM memory_items WHERE layer = 'lesson'", [], |r| r.get(0))
        .unwrap_or(0);
    let artefact = crate::memory::remember(
        conn,
        "working",
        "Artefact du cycle agent",
        &format!(
            "Synthèse ACT: {} tâches ouvertes, {} leçons mémorisées. Perception: {}",
            open_tasks, lessons_count, perception
        ),
        &["agentloop".to_string()],
        3,
    )?;
    let action = format!(
        "Artefact {} écrit en mémoire ({} tâches ouvertes, {} leçons, lecture seule)",
        artefact.id, open_tasks, lessons_count
    );

    // REFLECT : leçon si la perception contient un signal fort
    let lesson_learned = perception.contains("erreur") || perception.contains("échec") || perception.contains("warning");
    let reflection = if lesson_learned {
        format!("Signal d'alerte détecté : leçon enregistrée (artefact {})", artefact.id)
    } else {
        format!("Cycle nominal, aucune anomalie (artefact {})", artefact.id)
    };

    if lesson_learned {
        crate::memory::remember(
            conn,
            "lesson",
            "Leçon du cycle agent",
            &format!("Perception: {} → Réflexion: {}", perception, reflection),
            &["agentloop".to_string()],
            7,
        )?;
    }

    let id = new_id("cyc");
    conn.execute(
        "INSERT INTO agent_cycles(id, phase, perception, plan, action, reflection, lesson_learned, created_at)\n         VALUES (?1, 'complete', ?2, ?3, ?4, ?5, ?6, ?7)",
        params![id, perception, plan, action, reflection, lesson_learned as i64, ts],
    )
    .map_err(|e| e.to_string())?;

    Ok(Cycle {
        id,
        phase: "complete".to_string(),
        perception: perception.to_string(),
        plan,
        action,
        reflection,
        lesson_learned,
        created_at: ts,
    })
}

pub fn history(conn: &Connection, limit: usize) -> Result<Vec<Cycle>, String> {
    init_schema(conn)?;
    let mut stmt = conn
        .prepare(
            "SELECT id, phase, perception, plan, action, reflection, lesson_learned, created_at\n             FROM agent_cycles ORDER BY created_at DESC LIMIT ?1",
        )
        .map_err(|e| e.to_string())?;
    let rows = stmt
        .query_map(params![limit as i64], |r| {
            Ok(Cycle {
                id: r.get(0)?,
                phase: r.get(1)?,
                perception: r.get(2)?,
                plan: r.get(3)?,
                action: r.get(4)?,
                reflection: r.get(5)?,
                lesson_learned: r.get::<_, i64>(6)? != 0,
                created_at: r.get(7)?,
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
    fn act_writes_a_real_artefact_that_the_cycle_cites() {
        let conn = Connection::open_in_memory().unwrap();
        crate::memory::init_schema(&conn).unwrap();
        let c = run_cycle(&conn, "rien de spécial").unwrap();
        let artefacts = crate::memory::recall(&conn, "Artefact du cycle agent", Some("working"), 5).unwrap();
        assert_eq!(artefacts.len(), 1, "ACT doit écrire un artefact réel en mémoire");
        assert!(c.action.contains(&artefacts[0].id), "l'action doit citer l'artefact: {}", c.action);
        assert!(c.reflection.contains(&artefacts[0].id), "la réflexion doit citer l'artefact: {}", c.reflection);
    }

    #[test]
    fn cycle_runs_and_learns() {
        let conn = Connection::open_in_memory().unwrap();
        let c = run_cycle(&conn, "CPU à 95%, erreur de compilation détectée").unwrap();
        assert!(c.lesson_learned);
        assert!(!c.plan.is_empty());

        // La leçon a été écrite en mémoire
        let lessons = crate::memory::recall(&conn, "cycle agent", Some("lesson"), 5).unwrap();
        assert_eq!(lessons.len(), 1);

        let h = history(&conn, 10).unwrap();
        assert_eq!(h.len(), 1);
    }
}
