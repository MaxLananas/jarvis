//! Operations console backend: database integrity/backup/repair, the performance report
//! (measured on the live database, never guessed), and multi-provider fan-out comparison.

use crate::nightengine::bump_quota;
use crate::providers::{complete_once_with_target, ProviderTarget};
use crate::store;
use crate::AppState;
use serde_json::{json, Value};
use std::sync::Arc;
use std::time::{Duration, Instant};

fn has_table(conn: &rusqlite::Connection, name: &str) -> bool {
    conn.query_row(
        "SELECT COUNT(*) FROM sqlite_master WHERE type='table' AND name=?1",
        rusqlite::params![name],
        |r| r.get::<_, i64>(0),
    )
    .map(|n| n > 0)
    .unwrap_or(false)
}

#[tauri::command]
pub fn db_integrity(state: tauri::State<'_, Arc<AppState>>) -> Result<Value, String> {
    let conn = state.store.lock();
    Ok(store::integrity_report(&conn))
}

#[tauri::command]
pub fn db_backup(state: tauri::State<'_, Arc<AppState>>) -> Result<Value, String> {
    let dest = state
        .home
        .join("sauvegardes")
        .join(format!("jarvis-{}.sqlite", store::now()));
    let path = {
        let conn = state.store.lock();
        store::backup_to(&conn, &dest)?
    };
    let bytes = std::fs::metadata(&dest).map(|m| m.len()).unwrap_or(0);
    {
        let conn = state.store.lock();
        store::log_activity(
            &conn,
            "db.backup",
            "owner",
            "Sauvegarde manuelle de la base",
            &path,
            "low",
            "ok",
            None,
        );
    }
    Ok(json!({ "path": path, "bytes": bytes }))
}

#[tauri::command]
pub fn db_repair(state: tauri::State<'_, Arc<AppState>>) -> Result<Value, String> {
    let (report, summary) = {
        let conn = state.store.lock();
        let report = store::repair_orphans(&conn);
        let summary = format!(
            "{} liens orphelins, {} décisions orphelines supprimés",
            report["deletedLinks"], report["deletedDecisions"]
        );
        (report, summary)
    };
    let conn = state.store.lock();
    store::log_activity(&conn, "db.repair", "owner", "Réparation orphelins", &summary, "medium", "ok", None);
    Ok(report)
}

fn timed_ms<F: FnMut()>(mut f: F, reps: u32) -> f64 {
    let mut best = f64::MAX;
    for _ in 0..reps.max(1) {
        let started = Instant::now();
        f();
        best = best.min(started.elapsed().as_secs_f64() * 1000.0);
    }
    (best * 1000.0).round() / 1000.0
}

fn dir_bytes(path: &std::path::Path) -> u64 {
    let mut total = 0u64;
    let Ok(entries) = std::fs::read_dir(path) else {
        return 0;
    };
    for entry in entries.flatten() {
        let p = entry.path();
        if p.is_dir() {
            total += dir_bytes(&p);
        } else if let Ok(meta) = entry.metadata() {
            total += meta.len();
        }
    }
    total
}

/// Measured numbers from the live database: page-integrity time, the night queue's
/// priority pick, recent activity lookup, base size, uptime since boot, and the built
/// frontend's size. Best-of-N timings, so a noisy moment does not poison the report.
#[tauri::command]
pub fn perf_report(state: tauri::State<'_, Arc<AppState>>) -> Result<Value, String> {
    let conn = state.store.lock();
    let integrity_ms = timed_ms(
        || {
            let _ = conn.query_row("PRAGMA integrity_check", [], |r| r.get::<_, String>(0));
        },
        3,
    );
    let queue_pick_ms = if has_table(&conn, "night_queue") {
        timed_ms(
            || {
                let _ = conn.query_row(
                    "SELECT id FROM night_queue ORDER BY priority DESC, created_at ASC LIMIT 1",
                    [],
                    |r| r.get::<_, String>(0),
                );
            },
            20,
        )
    } else {
        0.0
    };
    let activity_ms = timed_ms(
        || {
            let _ = conn.query_row(
                "SELECT id FROM activity ORDER BY created_at DESC LIMIT 1",
                [],
                |r| r.get::<_, String>(0),
            );
        },
        20,
    );
    let memory_rows: i64 = if has_table(&conn, "memory_items") {
        conn.query_row("SELECT COUNT(*) FROM memory_items", [], |r| r.get(0))
            .unwrap_or(0)
    } else {
        0
    };
    let db_path = state.home.join("jarvis.sqlite");
    let db_bytes = std::fs::metadata(&db_path).map(|m| m.len()).unwrap_or(0);
    let boot_at: i64 = store::kv_get(&conn, "boot_at")
        .and_then(|v| v.parse().ok())
        .unwrap_or(0);
    let uptime_s = if boot_at > 0 {
        ((store::now() - boot_at) / 1000).max(0)
    } else {
        0
    };
    let frontend_bytes: Option<u64> = state
        .setting("proxtrace.repo")
        .map(|repo| dir_bytes(&std::path::Path::new(&repo).join("desktop").join("dist")));
    drop(conn);
    let schema_version = {
        let conn = state.store.lock();
        store::schema_version(&conn)
    };
    Ok(json!({
        "integrityMs": integrity_ms,
        "queuePickMs": queue_pick_ms,
        "activityMs": activity_ms,
        "memoryRows": memory_rows,
        "dbBytes": db_bytes,
        "uptimeS": uptime_s,
        "bootAt": boot_at,
        "frontendBytes": frontend_bytes,
        "schemaVersion": schema_version,
    }))
}

/// Ask the same prompt to several providers in parallel and return every answer side by
/// side — the honest way to compare models instead of trusting one lucky sample.
/// Each call is quota-bumped exactly like a night call.
#[tauri::command]
pub async fn fanout_compare(
    state: tauri::State<'_, Arc<AppState>>,
    prompt: String,
    presets: Option<Vec<String>>,
) -> Result<Value, String> {
    let wanted: Vec<String> = match presets {
        Some(list) if !list.is_empty() => list,
        _ => ["groq", "vireonix", "kilo", "apisfreellm", "pollinations-text"]
            .iter()
            .map(|s| s.to_string())
            .collect(),
    };
    let st = state.inner().clone();
    let mut futs = Vec::new();
    for preset in wanted {
        let st2 = st.clone();
        let prompt2 = prompt.clone();
        futs.push(async move {
            let started = Instant::now();
            let elapsed = |started: Instant| started.elapsed().as_millis() as u64;
            let target = match ProviderTarget::from_preset(&st2, &preset, None) {
                Ok(t) => t,
                Err(e) => {
                    return json!({"preset": preset, "model": null, "answer": "", "error": e, "ms": elapsed(started)})
                }
            };
            let model_name = target.model.clone();
            let res = tokio::time::timeout(
                Duration::from_secs(60),
                complete_once_with_target(&st2, &target, &prompt2, None, None),
            )
            .await;
            match res {
                Ok(Ok(text)) if !text.trim().is_empty() => {
                    bump_quota(&st2, &preset, true, None, "admin");
                    json!({"preset": preset, "model": model_name, "answer": text, "error": null, "ms": elapsed(started)})
                }
                Ok(Ok(_)) => {
                    bump_quota(&st2, &preset, false, None, "admin");
                    json!({"preset": preset, "model": model_name, "answer": "", "error": "réponse vide", "ms": elapsed(started)})
                }
                Ok(Err(e)) => {
                    bump_quota(&st2, &preset, false, None, "admin");
                    json!({"preset": preset, "model": model_name, "answer": "", "error": e, "ms": elapsed(started)})
                }
                Err(_) => {
                    bump_quota(&st2, &preset, false, None, "admin");
                    json!({"preset": preset, "model": model_name, "answer": "", "error": "délai de 60 s dépassé", "ms": elapsed(started)})
                }
            }
        });
    }
    let results = futures_util::future::join_all(futs).await;
    Ok(json!({ "results": results }))
}
