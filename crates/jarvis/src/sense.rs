//! # SENSE — Sens ambiant de Jarvis (boucle Ambient AI : Sense → Anticipate).
//!
//! Capture des signaux système (CPU, mémoire, disque, batterie) et des
//! signaux d'activité, puis évalue des déclencheurs proactifs : quand un
//! signal dépasse un seuil, Jarvis propose une action (sans jamais agir
//! seul sur une action à risque).

use crate::store::{new_id, now};
use rusqlite::{params, Connection};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Signal {
    pub id: String,
    pub kind: String, // cpu | memory | disk | battery | network | activity
    pub value: f64,
    pub unit: String,
    pub captured_at: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Trigger {
    pub id: String,
    pub name: String,
    pub condition: String, // ex: "cpu > 90"
    pub action: String,    // ex: "suggest_close_apps"
    pub enabled: bool,
    pub last_fired_at: Option<i64>,
    pub fire_count: i64,
}

pub fn init_schema(conn: &Connection) -> Result<(), String> {
    conn.execute_batch(
        "CREATE TABLE IF NOT EXISTS sense_signals(\n            id TEXT PRIMARY KEY,\n            kind TEXT NOT NULL,\n            value REAL NOT NULL,\n            unit TEXT NOT NULL DEFAULT '',\n            captured_at INTEGER NOT NULL\n        );\n        CREATE INDEX IF NOT EXISTS sense_kind_time ON sense_signals(kind, captured_at);\n        CREATE TABLE IF NOT EXISTS sense_triggers(\n            id TEXT PRIMARY KEY,\n            name TEXT NOT NULL,\n            condition TEXT NOT NULL,\n            action TEXT NOT NULL,\n            enabled INTEGER NOT NULL DEFAULT 1,\n            last_fired_at INTEGER,\n            fire_count INTEGER NOT NULL DEFAULT 0\n        );",
    )
    .map_err(|e| e.to_string())
}

pub fn record(conn: &Connection, kind: &str, value: f64, unit: &str) -> Result<Signal, String> {
    init_schema(conn)?;
    let kind = match kind {
        "cpu" | "memory" | "disk" | "battery" | "network" | "activity" => kind,
        _ => return Err("invalid signal kind".to_string()),
    };
    let id = new_id("sig");
    let ts = now();
    conn.execute(
        "INSERT INTO sense_signals(id, kind, value, unit, captured_at) VALUES (?1, ?2, ?3, ?4, ?5)",
        params![id, kind, value, unit, ts],
    )
    .map_err(|e| e.to_string())?;
    Ok(Signal {
        id,
        kind: kind.to_string(),
        value,
        unit: unit.to_string(),
        captured_at: ts,
    })
}

/// Dernière valeur connue pour chaque type de signal.
pub fn latest(conn: &Connection) -> Result<Vec<Signal>, String> {
    init_schema(conn)?;
    let mut stmt = conn
        .prepare("SELECT id, kind, value, unit, captured_at FROM sense_signals ORDER BY captured_at DESC")
        .map_err(|e| e.to_string())?;
    let rows = stmt
        .query_map([], |r| {
            Ok(Signal {
                id: r.get(0)?,
                kind: r.get(1)?,
                value: r.get(2)?,
                unit: r.get(3)?,
                captured_at: r.get(4)?,
            })
        })
        .map_err(|e| e.to_string())?;
    let mut seen = std::collections::HashSet::new();
    let mut out = Vec::new();
    for r in rows {
        let s = r.map_err(|e| e.to_string())?;
        if seen.insert(s.kind.clone()) {
            out.push(s);
        }
    }
    out.sort_by(|a, b| a.kind.cmp(&b.kind));
    Ok(out)
}

pub fn add_trigger(conn: &Connection, name: &str, condition: &str, action: &str) -> Result<Trigger, String> {
    init_schema(conn)?;
    let id = new_id("trg");
    conn.execute(
        "INSERT INTO sense_triggers(id, name, condition, action, enabled, last_fired_at, fire_count)\n         VALUES (?1, ?2, ?3, ?4, 1, NULL, 0)",
        params![id, name, condition, action],
    )
    .map_err(|e| e.to_string())?;
    Ok(Trigger {
        id,
        name: name.to_string(),
        condition: condition.to_string(),
        action: action.to_string(),
        enabled: true,
        last_fired_at: None,
        fire_count: 0,
    })
}

pub fn list_triggers(conn: &Connection) -> Result<Vec<Trigger>, String> {
    init_schema(conn)?;
    let mut stmt = conn
        .prepare("SELECT id, name, condition, action, enabled, last_fired_at, fire_count FROM sense_triggers ORDER BY name")
        .map_err(|e| e.to_string())?;
    let rows = stmt
        .query_map([], |r| {
            Ok(Trigger {
                id: r.get(0)?,
                name: r.get(1)?,
                condition: r.get(2)?,
                action: r.get(3)?,
                enabled: r.get::<_, i64>(4)? != 0,
                last_fired_at: r.get(5)?,
                fire_count: r.get(6)?,
            })
        })
        .map_err(|e| e.to_string())?;
    let mut out = Vec::new();
    for r in rows {
        out.push(r.map_err(|e| e.to_string())?);
    }
    Ok(out)
}

/// Évalue les déclencheurs actifs contre les derniers signaux.
/// Format de condition : "<kind> <op> <seuil>" (op : >, <, >=, <=).
/// Retourne les déclencheurs qui se sont déclenchés (et les marque).
pub fn evaluate(conn: &Connection) -> Result<Vec<Trigger>, String> {
    init_schema(conn)?;
    let signals = latest(conn)?;
    let triggers = list_triggers(conn)?;
    let mut fired = Vec::new();
    for t in triggers.iter().filter(|t| t.enabled) {
        let parts: Vec<&str> = t.condition.split_whitespace().collect();
        if parts.len() != 3 {
            continue;
        }
        let (kind, op, threshold) = (parts[0], parts[1], parts[2]);
        let Ok(threshold) = threshold.parse::<f64>() else { continue };
        let Some(sig) = signals.iter().find(|s| s.kind == kind) else { continue };
        let hit = match op {
            ">" => sig.value > threshold,
            "<" => sig.value < threshold,
            ">=" => sig.value >= threshold,
            "<=" => sig.value <= threshold,
            _ => false,
        };
        if hit {
            let ts = now();
            conn.execute(
                "UPDATE sense_triggers SET last_fired_at = ?1, fire_count = fire_count + 1 WHERE id = ?2",
                params![ts, t.id],
            )
            .map_err(|e| e.to_string())?;
            let mut t2 = t.clone();
            t2.last_fired_at = Some(ts);
            t2.fire_count += 1;
            fired.push(t2);
        }
    }
    Ok(fired)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn signals_and_triggers() {
        let conn = Connection::open_in_memory().unwrap();
        record(&conn, "cpu", 95.0, "%").unwrap();
        record(&conn, "memory", 60.0, "%").unwrap();
        let latest = latest(&conn).unwrap();
        assert_eq!(latest.len(), 2);

        add_trigger(&conn, "CPU élevée", "cpu > 90", "suggest_close_apps").unwrap();
        add_trigger(&conn, "Batterie faible", "battery < 20", "suggest_power_saver").unwrap();

        let fired = evaluate(&conn).unwrap();
        assert_eq!(fired.len(), 1);
        assert_eq!(fired[0].name, "CPU élevée");

        let triggers = list_triggers(&conn).unwrap();
        let cpu_trg = triggers.iter().find(|t| t.name == "CPU élevée").unwrap();
        assert_eq!(cpu_trg.fire_count, 1);
    }
}
