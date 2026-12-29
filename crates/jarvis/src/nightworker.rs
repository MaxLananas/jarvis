//! #8 Overnight Autonomous Worker with automatic free-provider rotation & rate-limit control.
//! Designed for leaving a PC running overnight: rotates across free AI tiers, backs off on HTTP 429,
//! tracks daily/minute quotas, and never auto-merges changes without human approval.

use crate::store::{new_id, now};
use rusqlite::{params, Connection};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProviderSlot {
    pub id: String,
    pub name: String,
    pub endpoint: String,
    pub model: String,
    pub rpm_limit: u32,
    pub rpd_limit: u32,
    pub used_today: u32,
    pub cooldown_until_ms: i64,
    pub last_status: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct NightJob {
    pub id: String,
    pub task_prompt: String,
    pub status: String,
    pub provider_used: Option<String>,
    pub result_summary: Option<String>,
    pub attempts: u32,
    pub created_at: i64,
    pub updated_at: i64,
}

pub fn default_free_providers() -> Vec<ProviderSlot> {
    vec![
        ProviderSlot {
            id: "openrouter_free".into(),
            name: "OpenRouter (:free)".into(),
            endpoint: "https://openrouter.ai/api/v1/chat/completions".into(),
            model: "openrouter/free".into(),
            rpm_limit: 20,
            rpd_limit: 50,
            used_today: 0,
            cooldown_until_ms: 0,
            last_status: "ready".into(),
        },
        ProviderSlot {
            id: "gemini_free".into(),
            name: "Google AI Studio (Free)".into(),
            endpoint: "https://generativelanguage.googleapis.com/v1beta/openai/chat/completions".into(),
            model: "gemini-2.5-flash".into(),
            rpm_limit: 15,
            rpd_limit: 250,
            used_today: 0,
            cooldown_until_ms: 0,
            last_status: "ready".into(),
        },
        ProviderSlot {
            id: "groq_free".into(),
            name: "Groq (Free Tier)".into(),
            endpoint: "https://api.groq.com/openai/v1/chat/completions".into(),
            model: "qwen/qwen3-32b".into(),
            rpm_limit: 30,
            rpd_limit: 1000,
            used_today: 0,
            cooldown_until_ms: 0,
            last_status: "ready".into(),
        },
        ProviderSlot {
            id: "ollama_local".into(),
            name: "Ollama Local (Unlimited)".into(),
            endpoint: "http://127.0.0.1:11434/v1/chat/completions".into(),
            model: "qwen2.5-coder:7b".into(),
            rpm_limit: 120,
            rpd_limit: 999_999,
            used_today: 0,
            cooldown_until_ms: 0,
            last_status: "ready".into(),
        },
    ]
}

pub fn pick_next_provider(slots: &[ProviderSlot], current_ms: i64) -> Option<usize> {
    slots.iter().enumerate().find_map(|(idx, s)| {
        if s.cooldown_until_ms <= current_ms && s.used_today < s.rpd_limit {
            Some(idx)
        } else {
            None
        }
    })
}

pub fn mark_rate_limited(slot: &mut ProviderSlot, retry_after_secs: u64, current_ms: i64) {
    let wait_ms = (retry_after_secs.max(60) as i64) * 1000;
    slot.cooldown_until_ms = current_ms + wait_ms;
    slot.last_status = format!("rate_limited (wait {}s)", retry_after_secs.max(60));
}

pub fn mark_success(slot: &mut ProviderSlot) {
    slot.used_today = slot.used_today.saturating_add(1);
    slot.cooldown_until_ms = 0;
    slot.last_status = "ok".into();
}

pub fn init_schema(conn: &Connection) -> Result<(), String> {
    conn.execute_batch(
        "CREATE TABLE IF NOT EXISTS night_jobs(
            id TEXT PRIMARY KEY,
            task_prompt TEXT NOT NULL,
            status TEXT NOT NULL DEFAULT 'queued',
            provider_used TEXT,
            result_summary TEXT,
            attempts INTEGER NOT NULL DEFAULT 0,
            created_at INTEGER NOT NULL,
            updated_at INTEGER NOT NULL
        );",
    )
    .map_err(|e| e.to_string())
}

pub fn enqueue_job(conn: &Connection, task_prompt: &str) -> Result<NightJob, String> {
    init_schema(conn)?;
    let id = new_id("night");
    let ts = now();
    conn.execute(
        "INSERT INTO night_jobs(id, task_prompt, status, attempts, created_at, updated_at)
          VALUES (?1, ?2, 'queued', 0, ?3, ?3)",
        params![id, task_prompt, ts],
    )
    .map_err(|e| e.to_string())?;
    Ok(NightJob {
        id,
        task_prompt: task_prompt.to_string(),
        status: "queued".into(),
        provider_used: None,
        result_summary: None,
        attempts: 0,
        created_at: ts,
        updated_at: ts,
    })
}

pub fn list_jobs(conn: &Connection, limit: usize) -> Result<Vec<NightJob>, String> {
    init_schema(conn)?;
    let mut stmt = conn
        .prepare(
            "SELECT id, task_prompt, status, provider_used, result_summary, attempts, created_at, updated_at
             FROM night_jobs ORDER BY created_at DESC LIMIT ?1",
        )
        .map_err(|e| e.to_string())?;
    let rows = stmt
        .query_map(params![limit as i64], |r| {
            Ok(NightJob {
                id: r.get(0)?,
                task_prompt: r.get(1)?,
                status: r.get(2)?,
                provider_used: r.get(3)?,
                result_summary: r.get(4)?,
                attempts: r.get::<_, i64>(5)? as u32,
                created_at: r.get(6)?,
                updated_at: r.get(7)?,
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
    fn rotation_skips_rate_limited_and_exhausted() {
        let mut slots = default_free_providers();
        let now_ms = 1_000_000;
        assert_eq!(pick_next_provider(&slots, now_ms), Some(0));

        mark_rate_limited(&mut slots[0], 120, now_ms);
        assert_eq!(pick_next_provider(&slots, now_ms), Some(1));

        slots[1].used_today = slots[1].rpd_limit;
        assert_eq!(pick_next_provider(&slots, now_ms), Some(2));

        // After cooldown expires, slot 0 becomes eligible again
        assert_eq!(pick_next_provider(&slots, now_ms + 121_000), Some(0));
    }

    #[test]
    fn enqueue_and_list_jobs_roundtrip() {
        let conn = Connection::open_in_memory().unwrap();
        let job = enqueue_job(&conn, "Check warnings and draft report").unwrap();
        assert_eq!(job.status, "queued");
        let list = list_jobs(&conn, 10).unwrap();
        assert_eq!(list.len(), 1);
        assert_eq!(list[0].id, job.id);
    }
}
