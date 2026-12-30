//! # Night Engineering Engine — JARVIS autonomous, persistent self-improvement.
//!
//! A durable, always-on orchestrator that, during idle/night windows, continuously drives
//! Jarvis to improve *itself*: find bugs, research, refactor, write tests, consolidate memory
//! and propose verified changes — using the multi-provider network as a team of specialised
//! collaborators (architect / researcher / critic / implementer / verifier / orchestrator).
//!
//! Design is grounded in 2026 research:
//! - Anthropic "Components of Agent Memory": a *deterministic* dreaming pass checks notes against
//!   transcripts, merges duplicates, fixes contradictions and promotes only a few verified notes;
//!   the injected layer stays small (more memory was worse).
//! - Temporal durable execution: job state + completed results live in the DB, so a retry resumes
//!   mid-task; crash-resume looks identical to human-resume (idempotent activities + dedup).
//! - Graphiti bi-temporal knowledge graph: a contradicting fact *closes* the old edge (invalid_at),
//!   never deletes it; retirement is scoped to edges that could plausibly replace it (#1728 fix).
//! - Hermes procedural learning: observe -> distill -> reuse -> refine; skills are proposed after
//!   repeated patterns and gated behind owner approval to avoid a junk-drawer.
//!
//! Safety invariants (never violated):
//! - Experiments are isolated (worktree/branch); changes are NEVER auto-merged into stable code.
//! - A protected-file/secret guard rejects any proposed change that touches protections.
//! - Provider routing prefers keyless presets and never triggers paid calls without a configured key.

use crate::skills;
use crate::store::{log_activity, new_id, now};
use crate::AppState;
use futures_util::future::BoxFuture;
use rusqlite::{params, Connection};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::{HashMap, HashSet};
use std::sync::Arc;
use std::time::Duration;
use tauri::async_runtime;
use tokio_util::sync::CancellationToken;

// ─────────────────────────────────────────────────────────────────────────────
// Roles & job taxonomy
// ─────────────────────────────────────────────────────────────────────────────

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Role {
    Architect,
    Researcher,
    Critic,
    Implementer,
    Verifier,
    Orchestrator,
}

impl Role {
    fn name(self) -> &'static str {
        match self {
            Role::Architect => "architect",
            Role::Researcher => "researcher",
            Role::Critic => "critic",
            Role::Implementer => "implementer",
            Role::Verifier => "verifier",
            Role::Orchestrator => "orchestrator",
        }
    }
}

/// Job kinds. Stored as snake_case strings in `night_queue.kind`.
pub const KINDS: &[&str] = &[
    "improve_code",
    "find_bug",
    "research",
    "refactor",
    "write_tests",
    "consolidate",
    "self_analyze",
    "security",
    "performance",
    "quality",
    "explore",
    "verify",
    "cross_critique",
    "team_run",
];

fn primary_role_of(kind: &str) -> Role {
    match kind {
        "research" => Role::Researcher,
        "find_bug" | "security" | "performance" | "quality" => Role::Architect,
        "improve_code" | "refactor" | "write_tests" => Role::Implementer,
        "consolidate" | "self_analyze" | "explore" => Role::Orchestrator,
        "verify" | "cross_critique" => Role::Critic,
        _ => Role::Orchestrator,
    }
}

/// Kinds that benefit from an independent adversarial critic (a *different* provider).
fn needs_critique(kind: &str) -> bool {
    matches!(
        kind,
        "improve_code" | "refactor" | "write_tests" | "find_bug" | "security" | "performance" | "quality"
    )
}

// ─────────────────────────────────────────────────────────────────────────────
// Persistent state types
// ─────────────────────────────────────────────────────────────────────────────

#[derive(Clone, Debug)]
pub struct Job {
    pub id: String,
    pub parent_id: Option<String>,
    pub title: String,
    pub kind: String,
    pub objective: String,
    pub role: String,
    pub status: String,
    pub priority: i32,
    pub attempts: u32,
    pub max_attempts: u32,
    pub created_at: i64,
    pub updated_at: i64,
    pub checkpoint: Value,
    pub result: Value,
    pub validation: Option<String>,
    pub proposed_patch: Option<String>,
    pub provider_used: Option<String>,
    pub critic_provider: Option<String>,
    pub cancel_requested: bool,
    pub failure_sig: String,
    pub failure_sig_count: u32,
    /// Provenance (#98): id of the cycle that created this job ('' = manual/seeded by hand).
    pub cycle_id: String,
}

impl Job {
    fn from_row(r: &rusqlite::Row<'_>) -> rusqlite::Result<Job> {
        let checkpoint: String = r.get(12)?;
        let result: String = r.get(13)?;
        Ok(Job {
            id: r.get(0)?,
            parent_id: r.get(1)?,
            title: r.get(2)?,
            kind: r.get(3)?,
            objective: r.get(4)?,
            role: r.get(5)?,
            status: r.get(6)?,
            priority: r.get::<_, i64>(7)? as i32,
            attempts: r.get::<_, i64>(8)? as u32,
            max_attempts: r.get::<_, i64>(9)? as u32,
            created_at: r.get(10)?,
            updated_at: r.get(11)?,
            checkpoint: serde_json::from_str(&checkpoint).unwrap_or(Value::Null),
            result: serde_json::from_str(&result).unwrap_or(Value::Null),
            validation: r.get(14)?,
            proposed_patch: r.get(15)?,
            provider_used: r.get(16)?,
            critic_provider: r.get(17)?,
            cancel_requested: r.get::<_, i64>(18).unwrap_or(0) != 0,
            failure_sig: r.get::<_, String>(19).unwrap_or_default(),
            failure_sig_count: r.get::<_, i64>(20).unwrap_or(0) as u32,
            cycle_id: r.get::<_, String>(21).unwrap_or_default(),
        })
    }

    pub fn to_json(&self) -> Value {
        json!({
            "id": self.id,
            "parent_id": self.parent_id,
            "title": self.title,
            "kind": self.kind,
            "objective": self.objective,
            "role": self.role,
            "status": self.status,
            "priority": self.priority,
            "attempts": self.attempts,
            "max_attempts": self.max_attempts,
            "created_at": self.created_at,
            "updated_at": self.updated_at,
            "checkpoint": self.checkpoint,
            "result": self.result,
            "validation": self.validation,
            "proposed_patch": self.proposed_patch,
            "provider_used": self.provider_used,
            "critic_provider": self.critic_provider,
            "failure_sig": self.failure_sig,
            "cycle_id": self.cycle_id,
            "failure_sig_count": self.failure_sig_count,
            "cancel_requested": self.cancel_requested,
        })
    }
}

#[derive(Clone, Debug, Serialize, Deserialize, Default)]
pub struct Decision {
    pub why: String,
    pub problem_solved: bool,
    pub better_architecture: Option<String>,
    pub new_bugs_risk: String,
    pub tests_cover: bool,
    pub models_agree: Option<bool>,
    pub perf_note: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Verification {
    pub passed: bool,
    pub method: String,
    pub log: String,
}

#[derive(Clone, Debug, Serialize, Deserialize, Default)]
pub struct Cycle {
    pub id: String,
    pub started_at: i64,
    pub ended_at: i64,
    pub jobs_done: u32,
    pub bugs_found: u32,
    pub improvements: u32,
    pub disagreements: u32,
    pub remaining: u32,
    pub summary: String,
}

#[derive(Clone, Debug)]
pub struct ProviderQuota {
    pub preset: String,
    pub used_today: u32,
    /// Requests attempted in the current clock-minute window.
    pub used_this_minute: u32,
    /// Epoch minute (now_ms / 60_000) that used_this_minute belongs to.
    pub minute_window: i64,
    pub cooldown_until_ms: i64,
    pub last_status: String,
    /// Consecutive failures since the last success (drives exponential backoff).
    pub consecutive_failures: u32,
    /// Epoch ms of the last successful call (0 = never succeeded).
    pub last_success_ms: i64,
    /// Lifetime outcomes (#80 reliability scoring, Laplace-smoothed at pick time).
    pub ok_total: u32,
    pub fail_total: u32,
}

// ─────────────────────────────────────────────────────────────────────────────
// Constants
// ─────────────────────────────────────────────────────────────────────────────

/// Seconds between autonomous cycles when the engine is enabled.
const CYCLE_INTERVAL: u64 = 20;
/// Version of the role system prompts (#86): surfaced in the engine status and
/// usage summary so a quality dip can be correlated with a prompt change.
pub const PROMPT_VERSION: &str = "v3-2026-12";
const DEFAULT_MAX_ATTEMPTS: u32 = 2;
/// Files / tokens the engine is forbidden from modifying — protects its own safety systems.
const PROTECTED: &[&str] = &[
    "robust.rs",
    "gateway.rs",
    "lib.rs",
    "protect_secret",
    "unprotect_secret",
    "ask_approval",
    "resolve_approval",
    "fn secret(",
    "DPAPI",
    "secret(",
];

/// Conservative per-minute request budgets for the free tiers (RPM).
/// Checked BEFORE a call (pick_provider) and revised after it (bump_quota);
/// failed attempts count too — providers bill them against RPM.
fn minute_limit(preset: &str) -> u32 {
    match preset {
        "ollama" => 120,
        "groq" => 30,
        "ovh" => 10,
        "kilo" => 10,
        "blockrun" => 10,
        "vexa" => 10,
        "llm7" => 5,
        "pollinations-text" => 5,
        _ => 10,
    }
}

/// Minute-window usage effective at `now_ms`: a quota stamped with an older
/// window reads as 0 (the clock-minute rolled over).
fn effective_minute_used(q: &ProviderQuota, now_ms: i64) -> u32 {
    if q.minute_window == now_ms / 60_000 {
        q.used_this_minute
    } else {
        0
    }
}

fn daily_limit(preset: &str) -> u32 {
    match preset {
        "groq" => 1000,
        "ovh" => 400,
        "kilo" => 300,
        "blockrun" => 200,
        "vexa" => 200,
        "llm7" => 120,
        "pollinations-text" => 120,
        "ollama" => 100_000,
        _ => 200,
    }
}

/// Candidate presets per role, ordered by *measured* behaviour on the owner's machine
/// (live probe 2026-12-29, no configured key): vireonix / apisfreellm / kilo / aihorde / vexa
/// answered OK; blockrun & ovh returned 429 (free-tier rate limits, handled by quota
/// cooldown); grexlabs returned a Cloudflare 403 wall and is dropped; `gcf` points at a
/// local bridge (http://localhost:8787/v1) that is usually down, so it stays last-resort
/// only. `groq` (gpt-oss-120b) remains first when a key is configured. `LiveModel` walks
/// the whole list until one provider actually answers, so a dead entry never aborts a
/// cycle. `pollinations` is image-only and never used here.
fn role_candidates(role: Role) -> &'static [&'static str] {
    match role {
        Role::Architect => &["groq", "kilo", "vireonix", "vexa", "blockrun", "ovh", "apisfreellm", "llm7", "pollinations-text", "gcf", "ollama"],
        Role::Researcher => &["kilo", "vireonix", "apisfreellm", "vexa", "blockrun", "ovh", "aihorde", "llm7", "pollinations-text", "gcf", "ollama"],
        Role::Implementer => &["groq", "kilo", "vireonix", "blockrun", "vexa", "ovh", "apisfreellm", "llm7", "pollinations-text", "gcf", "ollama"],
        Role::Critic => &["vireonix", "apisfreellm", "vexa", "kilo", "aihorde", "llm7", "pollinations-text", "gcf", "ollama"],
        Role::Orchestrator => &["kilo", "vireonix", "ovh", "groq", "vexa", "blockrun", "llm7", "pollinations-text", "gcf", "ollama"],
        Role::Verifier => &["vireonix", "kilo", "apisfreellm", "ollama"],
    }
}

const EXPLORE_DIMENSIONS: &[&str] = &[
    "performance",
    "security",
    "quality",
    "architecture",
    "research",
    "refactor",
];

// ─────────────────────────────────────────────────────────────────────────────
// Schema & recovery
// ─────────────────────────────────────────────────────────────────────────────

fn ensure_column(conn: &Connection, table: &str, col: &str, ddl: &str) {
    let has = conn
        .query_row(
            &format!("SELECT COUNT(*) FROM pragma_table_info('{table}') WHERE name=?1"),
            params![col],
            |r| r.get::<_, i64>(0),
        )
        .map(|n| n > 0)
        .unwrap_or(false);
    if !has {
        let _ = conn.execute(ddl, []);
    }
}

pub fn ensure_schema(conn: &Connection) -> Result<(), String> {
    ensure_column(conn, "night_queue", "cycle_id", "ALTER TABLE night_queue ADD COLUMN cycle_id TEXT NOT NULL DEFAULT ''");
    conn.execute_batch(
        "CREATE TABLE IF NOT EXISTS night_queue(
            id TEXT PRIMARY KEY,
            parent_id TEXT,
            title TEXT NOT NULL,
            kind TEXT NOT NULL,
            objective TEXT NOT NULL DEFAULT '',
            role TEXT NOT NULL DEFAULT '',
            status TEXT NOT NULL DEFAULT 'queued',
            priority INTEGER NOT NULL DEFAULT 0,
            attempts INTEGER NOT NULL DEFAULT 0,
            max_attempts INTEGER NOT NULL DEFAULT 2,
            created_at INTEGER NOT NULL,
            updated_at INTEGER NOT NULL,
            checkpoint_json TEXT NOT NULL DEFAULT 'null',
            result_json TEXT NOT NULL DEFAULT 'null',
            validation TEXT,
            proposed_patch TEXT,
            provider_used TEXT,
            critic_provider TEXT,
            cancel_requested INTEGER NOT NULL DEFAULT 0,
            failure_sig TEXT NOT NULL DEFAULT '',
            failure_sig_count INTEGER NOT NULL DEFAULT 0,
            cycle_id TEXT NOT NULL DEFAULT ''
        );
        CREATE INDEX IF NOT EXISTS night_queue_status ON night_queue(status, priority DESC, created_at);
        CREATE TABLE IF NOT EXISTS night_decisions(
            id TEXT PRIMARY KEY,
            job_id TEXT NOT NULL,
            why TEXT NOT NULL DEFAULT '',
            problem_solved INTEGER NOT NULL DEFAULT 0,
            better_architecture TEXT,
            new_bugs_risk TEXT NOT NULL DEFAULT '',
            tests_cover INTEGER NOT NULL DEFAULT 0,
            models_agree INTEGER,
            perf_note TEXT NOT NULL DEFAULT '',
            created_at INTEGER NOT NULL
        );
        CREATE TABLE IF NOT EXISTS night_cycles(
            id TEXT PRIMARY KEY,
            started_at INTEGER NOT NULL,
            ended_at INTEGER NOT NULL,
            jobs_done INTEGER NOT NULL DEFAULT 0,
            bugs_found INTEGER NOT NULL DEFAULT 0,
            improvements INTEGER NOT NULL DEFAULT 0,
            disagreements INTEGER NOT NULL DEFAULT 0,
            remaining INTEGER NOT NULL DEFAULT 0,
            summary TEXT NOT NULL DEFAULT ''
        );
        CREATE INDEX IF NOT EXISTS night_decisions_job ON night_decisions(job_id);
        CREATE INDEX IF NOT EXISTS night_cycles_ended ON night_cycles(ended_at DESC);
        CREATE TABLE IF NOT EXISTS night_quota(
            preset TEXT PRIMARY KEY,
            used_today INTEGER NOT NULL DEFAULT 0,
            used_this_minute INTEGER NOT NULL DEFAULT 0,
            minute_window INTEGER NOT NULL DEFAULT 0,
            cooldown_until_ms INTEGER NOT NULL DEFAULT 0,
            last_status TEXT NOT NULL DEFAULT 'ready',
            consecutive_failures INTEGER NOT NULL DEFAULT 0,
            last_success_ms INTEGER NOT NULL DEFAULT 0
        );
        CREATE TABLE IF NOT EXISTS night_skill_traces(
            id TEXT PRIMARY KEY,
            session_id TEXT NOT NULL,
            fingerprint TEXT NOT NULL,
            tool_count INTEGER NOT NULL DEFAULT 0,
            at INTEGER NOT NULL
        );
        CREATE INDEX IF NOT EXISTS night_trace_fp ON night_skill_traces(fingerprint);
        CREATE TABLE IF NOT EXISTS night_usage(
            id TEXT PRIMARY KEY,
            job_id TEXT NOT NULL DEFAULT '',
            provider TEXT NOT NULL,
            role TEXT NOT NULL DEFAULT '',
            prompt_tokens INTEGER NOT NULL DEFAULT 0,
            completion_tokens INTEGER NOT NULL DEFAULT 0,
            estimated INTEGER NOT NULL DEFAULT 0,
            at INTEGER NOT NULL
        );
        CREATE INDEX IF NOT EXISTS night_usage_at ON night_usage(at);
        CREATE INDEX IF NOT EXISTS night_usage_job ON night_usage(job_id);
        CREATE TABLE IF NOT EXISTS night_quota_role(
            role TEXT NOT NULL,
            preset TEXT NOT NULL,
            day INTEGER NOT NULL DEFAULT 0,
            used_today INTEGER NOT NULL DEFAULT 0,
            ok_total INTEGER NOT NULL DEFAULT 0,
            fail_total INTEGER NOT NULL DEFAULT 0,
            PRIMARY KEY(role, preset)
        );
        CREATE TABLE IF NOT EXISTS night_cache(
            key TEXT PRIMARY KEY,
            response TEXT NOT NULL,
            provider TEXT NOT NULL,
            at INTEGER NOT NULL
        );",
    )
    .map_err(|e| e.to_string())?;
    ensure_column(
        conn,
        "night_queue",
        "cancel_requested",
        "ALTER TABLE night_queue ADD COLUMN cancel_requested INTEGER NOT NULL DEFAULT 0",
    );
    // Loop-guard state (#21): fingerprint of the last failure + consecutive count.
    ensure_column(
        conn,
        "night_queue",
        "failure_sig",
        "ALTER TABLE night_queue ADD COLUMN failure_sig TEXT NOT NULL DEFAULT ''",
    );
    ensure_column(
        conn,
        "night_queue",
        "failure_sig_count",
        "ALTER TABLE night_queue ADD COLUMN failure_sig_count INTEGER NOT NULL DEFAULT 0",
    );
    // Dream proposals (additive; rollback = DROP TABLE dream_proposals). Nothing touches graph
    // state from here until a human decides: see `decide_dream_proposal`.
    conn.execute_batch(
        "CREATE TABLE IF NOT EXISTS dream_proposals(
            id TEXT PRIMARY KEY,
            kind TEXT NOT NULL,
            target TEXT NOT NULL,
            payload TEXT NOT NULL,
            status TEXT NOT NULL DEFAULT 'pending',
            created_at INTEGER NOT NULL,
            decided_at INTEGER,
            UNIQUE(kind, target)
        );
        CREATE INDEX IF NOT EXISTS dream_proposals_status ON dream_proposals(status);",
    )
    .map_err(|e| e.to_string())?;
    Ok(())
}

/// Mark interrupted/running jobs as queued again so the engine can resume them. This is what makes
/// a crash look identical to a normal continuation: the durable history (DB) is the source of truth.
pub fn recover(conn: &Connection) -> Result<u32, String> {
    ensure_schema(conn)?;
    // Poison orphans (#39): already stamped orphaned once and back to 'running'
    // untouched means a systematic timeout — fail it for good instead of
    // requeueing it forever.
    let _ = conn.execute(
        "UPDATE night_queue SET status='failed', updated_at=?1 WHERE status='running' AND checkpoint_json LIKE '%orphaned_recovered%'",
        params![now()],
    );
    // Orphaned claims (#56): still 'running' but untouched for 15 min and stuck
    // at an early stage — stamp the checkpoint so the morning reader sees WHY
    // this job came back, instead of a silent requeue.
    let _ = conn.execute(
        "UPDATE night_queue SET checkpoint_json=?2 WHERE status='running' AND updated_at < ?1 - 900000 AND checkpoint_json LIKE '%claimed%'",
        params![
            now(),
            serde_json::to_string(&json!({"stage": "orphaned_recovered", "at": now()})).unwrap_or_else(|_| "null".into())
        ],
    );
    // An interrupted attempt still counts: a job that crashes the engine every time must
    // eventually exhaust its budget instead of looping forever (bounded retries).
    let n = conn
        .execute(
            "UPDATE night_queue SET status=CASE WHEN attempts+1>=max_attempts THEN 'failed' ELSE 'queued' END, attempts=attempts+1, updated_at=?1 WHERE status IN ('running','interrupted')",
            params![now()],
        )
        .map_err(|e| e.to_string())?;
    // Audit 2026-12-29: a cycle dropped by the loop timeout never reaches the failure
    // branch that checks max_attempts, so the cap MUST live here on the recovery path
    // (once produced 38 attempts for a cap of 6). Orphaned team runs (dropped futures
    // never called finish_row) are swept after 10 min; a legitimate long run that ends
    // later simply overwrites the status again, so the sweep is cosmetic-safe.
    let _ = conn.execute(
        "UPDATE team_runs SET status='failed', ended_at=COALESCE(ended_at, ?1) WHERE status='running' AND started_at < ?1 - 600000",
        params![now()],
    );
    Ok(n as u32)
}

// ─────────────────────────────────────────────────────────────────────────────
// Provider quota & routing
// ─────────────────────────────────────────────────────────────────────────────

/// Add the minute-window columns to pre-existing night_quota tables (idempotent).
fn ensure_quota_columns(conn: &Connection) {
    let has = |col: &str| -> bool {
        conn.query_row(
            "SELECT COUNT(*) FROM pragma_table_info('night_quota') WHERE name=?1",
            params![col],
            |r| r.get::<_, i64>(0),
        )
        .map(|n| n > 0)
        .unwrap_or(false)
    };
    if !has("used_this_minute") {
        let _ = conn.execute(
            "ALTER TABLE night_quota ADD COLUMN used_this_minute INTEGER NOT NULL DEFAULT 0",
            [],
        );
    }
    if !has("minute_window") {
        let _ = conn.execute(
            "ALTER TABLE night_quota ADD COLUMN minute_window INTEGER NOT NULL DEFAULT 0",
            [],
        );
    }
    if !has("consecutive_failures") {
        let _ = conn.execute(
            "ALTER TABLE night_quota ADD COLUMN consecutive_failures INTEGER NOT NULL DEFAULT 0",
            [],
        );
    }
    if !has("last_success_ms") {
        let _ = conn.execute(
            "ALTER TABLE night_quota ADD COLUMN last_success_ms INTEGER NOT NULL DEFAULT 0",
            [],
        );
    }
    if !has("ok_total") {
        let _ = conn.execute("ALTER TABLE night_quota ADD COLUMN ok_total INTEGER NOT NULL DEFAULT 0", []);
    }
    if !has("fail_total") {
        let _ = conn.execute("ALTER TABLE night_quota ADD COLUMN fail_total INTEGER NOT NULL DEFAULT 0", []);
    }
}

fn load_quotas(conn: &Connection) -> HashMap<String, ProviderQuota> {
    ensure_quota_columns(conn);
    let mut map = HashMap::new();
    if let Ok(mut stmt) = conn.prepare("SELECT preset, used_today, cooldown_until_ms, last_status, used_this_minute, minute_window, consecutive_failures, last_success_ms, ok_total, fail_total FROM night_quota") {
        if let Ok(rows) = stmt.query_map([], |r| {
            Ok(ProviderQuota {
                preset: r.get(0)?,
                used_today: r.get::<_, i64>(1)? as u32,
                cooldown_until_ms: r.get(2)?,
                last_status: r.get(3)?,
                used_this_minute: r.get::<_, i64>(4)? as u32,
                minute_window: r.get(5)?,
                consecutive_failures: r.get::<_, i64>(6)? as u32,
                last_success_ms: r.get(7)?,
                ok_total: r.get::<_, i64>(8).unwrap_or(0) as u32,
                fail_total: r.get::<_, i64>(9).unwrap_or(0) as u32,
            })
        }) {
            for q in rows.flatten() {
                map.insert(q.preset.clone(), q);
            }
        }
    }
    map
}

fn save_quota(conn: &Connection, q: &ProviderQuota) -> Result<(), String> {
    ensure_quota_columns(conn);
    conn.execute(
        "INSERT INTO night_quota(preset, used_today, cooldown_until_ms, last_status, used_this_minute, minute_window, consecutive_failures, last_success_ms, ok_total, fail_total)
         VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9,?10)
         ON CONFLICT(preset) DO UPDATE SET used_today=?2, cooldown_until_ms=?3, last_status=?4, used_this_minute=?5, minute_window=?6, consecutive_failures=?7, last_success_ms=?8, ok_total=?9, fail_total=?10",
        params![q.preset, q.used_today as i64, q.cooldown_until_ms, q.last_status, q.used_this_minute as i64, q.minute_window, q.consecutive_failures as i64, q.last_success_ms, q.ok_total as i64, q.fail_total as i64],
    )
    .map(|_| ())
    .map_err(|e| e.to_string())
}

/// Update a provider's quota after a call: success resets cooldown & counts; failure cools it down.
pub fn bump_quota(state: &Arc<AppState>, preset: &str, success: bool, err_kind: Option<&str>, role_name: &str) {
    let conn = state.store.lock();
    let _ = ensure_schema(&conn);
    let mut quotas = load_quotas(&conn);
    let mut q = quotas.remove(preset).unwrap_or(ProviderQuota {
        preset: preset.to_string(),
        used_today: 0,
        used_this_minute: 0,
        minute_window: 0,
        cooldown_until_ms: 0,
        last_status: "ready".into(),
        consecutive_failures: 0,
        last_success_ms: 0,
        ok_total: 0,
        fail_total: 0,
    });
    // Every attempt counts against the minute window (providers bill failed
    // requests against RPM too); roll the window over when the minute flips.
    let window = now() / 60_000;
    if q.minute_window != window {
        q.minute_window = window;
        q.used_this_minute = 0;
    }
    q.used_this_minute = q.used_this_minute.saturating_add(1);
    if success {
        q.used_today = q.used_today.saturating_add(1);
        q.cooldown_until_ms = 0;
        q.consecutive_failures = 0;
        q.last_success_ms = now();
        q.last_status = "ok".into();
        q.ok_total = q.ok_total.saturating_add(1);
    } else {
        q.consecutive_failures = q.consecutive_failures.saturating_add(1);
        q.fail_total = q.fail_total.saturating_add(1);
        // Backoff exponentiel persisté (10 min -> 20 -> 40 -> 80 min cap) : un provider
        // mort ne coûte plus un essai par cycle toute la nuit ; le compteur repart
        // à zéro dès le premier succès.
        let shift = q.consecutive_failures.saturating_sub(1).min(3);
        let backoff_ms = match err_kind {
            Some("rate_limit") => 50_000i64,
            Some("server") => 120_000i64 << shift,
            Some("empty") | Some("parse") => 300_000i64 << shift,
            _ => 600_000i64 << shift,
        };
        q.cooldown_until_ms = now().saturating_add(backoff_ms);
        // Error taxonomy (#82) is persisted in last_status (err:<kind>) so the
        // morning reader can tell rate-limits from auth from dead bridges.
        q.last_status = match err_kind {
            Some(k) => format!("err:{k}"),
            None => "error".into(),
        };
    }
    let _ = save_quota(&conn, &q);
    // Per-role ledger (#45/#80): daily usage + lifetime outcomes per preset×role,
    // so one noisy role cannot silently starve the others on the same preset.
    let today = now() / 86_400_000;
    let (ok_inc, fail_inc): (i64, i64) = if success { (1, 0) } else { (0, 1) };
    let _ = conn.execute(
        "INSERT INTO night_quota_role(role, preset, day, used_today, ok_total, fail_total) VALUES(?1,?2,?3,1,?4,?5)
         ON CONFLICT(role, preset) DO UPDATE SET
           used_today = CASE WHEN night_quota_role.day = ?3 THEN night_quota_role.used_today + 1 ELSE 1 END,
           day = ?3,
           ok_total = night_quota_role.ok_total + ?4,
           fail_total = night_quota_role.fail_total + ?5",
        params![role_name, preset, today, ok_inc, fail_inc],
    );
}

/// preset -> (used_today for this role, ok_total, fail_total)
fn load_role_quotas(conn: &Connection, role_name: &str) -> HashMap<String, (u32, u32, u32)> {
    let _ = ensure_schema(conn);
    let today = now() / 86_400_000;
    let mut map = HashMap::new();
    if let Ok(mut stmt) = conn.prepare("SELECT preset, day, used_today, ok_total, fail_total FROM night_quota_role WHERE role=?1") {
        if let Ok(rows) = stmt.query_map(params![role_name], |r| {
            Ok((
                r.get::<_, String>(0)?,
                r.get::<_, i64>(1)?,
                r.get::<_, i64>(2)? as u32,
                r.get::<_, i64>(3)? as u32,
                r.get::<_, i64>(4)? as u32,
            ))
        }) {
            for r in rows.flatten() {
                let used = if r.1 == today { r.2 } else { 0 };
                map.insert(r.0, (used, r.3, r.4));
            }
        }
    }
    map
}

/// Choose the best eligible provider for a role, excluding ones already used (so the critic is a
/// genuinely different model). Skips keyed providers without a key, cooled-down, and exhausted ones.
pub fn pick_provider(state: &Arc<AppState>, role: Role, exclude: &[String]) -> Result<String, String> {
    pick_provider_ex(state, role, exclude, Tier::Mid)
}

/// Difficulty tier of a job (#27): estimated from the primary prompt's task line.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Tier {
    Flagship,
    Mid,
    Light,
}

pub fn classify_tier(prompt: &str) -> Tier {
    let low = prompt.to_lowercase();
    if low.contains("write rust unit tests") || low.contains("research the objective") || low.contains("analyse the objective") {
        Tier::Light
    } else if low.contains("security") || low.contains("refactor") || low.contains("architecture") || low.contains("migration") {
        Tier::Flagship
    } else {
        Tier::Mid
    }
}

fn tier_penalty(preset: &str, tier: Tier) -> f64 {
    const FLAGSHIP: &[&str] = &["groq", "kilo"];
    const LIGHT: &[&str] = &["llm7", "pollinations-text", "gcf", "ollama", "aihorde"];
    match tier {
        Tier::Flagship if LIGHT.contains(&preset) => 0.35,
        Tier::Light if FLAGSHIP.contains(&preset) => 0.35,
        Tier::Light => 0.0,
        _ => 0.0,
    }
}

/// Model family for critic independence (#28): two presets of the same family
/// share weights/blind spots even under different names.
fn provider_family(preset: &str) -> &str {
    match preset {
        "pollinations" | "pollinations-text" => "pollinations",
        other => other,
    }
}

fn pick_provider_ex(state: &Arc<AppState>, role: Role, exclude: &[String], tier: Tier) -> Result<String, String> {
    let candidates = role_candidates(role);
    // NOTE: `provider_key()` locks the store internally, so the quota snapshot must be taken in a
    // scoped block and the guard dropped first — std Mutex is not reentrant (deadlock otherwise).
    let (quotas, role_quotas) = {
        let conn = state.store.lock();
        let rq = load_role_quotas(&conn, role.name());
        (load_quotas(&conn), rq)
    };
    let has_key = state.provider_key().is_some();
    let role_cap: u32 = state
        .setting("night_engine.role_daily_cap")
        .and_then(|v| v.parse().ok())
        .unwrap_or(0);
    let now_ms = now();
    // Load-aware choice among the eligible: pressure = worst of daily/minute
    // utilisation, list position breaks ties. Fresh quotas => pressure 0 everywhere
    // => the historical first-fit preference order wins unchanged; as the preferred
    // provider heats up, load spreads BEFORE it hits its wall (each avoided 429 is
    // failover churn the cycle does not pay).
    let mut best: Option<(f64, usize, &str)> = None;
    for (idx, c) in candidates.iter().enumerate() {
        if exclude.iter().any(|x| x == c) {
            continue;
        }
        if *c == "groq" && !has_key {
            continue;
        }
        // Critic independence (#28): same family as the primary is excluded too.
        if matches!(role, Role::Critic) {
            if let Some(primary) = exclude.first() {
                if provider_family(c) == provider_family(primary) {
                    continue;
                }
            }
        }
        // Per-role daily budget (#45): a noisy role stops consuming this preset.
        if role_cap > 0 {
            if let Some((used_today, _, _)) = role_quotas.get(*c) {
                if *used_today >= role_cap {
                    continue;
                }
            }
        }
        let q = quotas.get(*c);
        let dead = q
            .map(|x| x.consecutive_failures >= 12 || (x.consecutive_failures >= 6 && x.last_success_ms == 0))
            .unwrap_or(false);
        let cooldown = q.map(|x| x.cooldown_until_ms).unwrap_or(0);
        // Half-open rearm (#84): a dead preset whose backoff expired earns rare
        // trial calls (pressure penalty) instead of a silent permanent exile.
        if dead && cooldown > now_ms {
            continue;
        }
        let trial_penalty: f64 = if dead { 0.6 } else { 0.0 };
        let used = q.map(|x| x.used_today).unwrap_or(0);
        if cooldown > now_ms {
            continue;
        }
        if used >= daily_limit(c) {
            continue;
        }
        let minute_used = q.map(|x| effective_minute_used(x, now_ms)).unwrap_or(0);
        if minute_used >= minute_limit(c) {
            continue;
        }
        // Reliability (#80) + tier (#27) + half-open trial (#84) blend into the
        // load pressure: learned success nudges choice without removing the
        // load-spreading that prevents 429 walls.
        let (ok, fail) = q.map(|x| (x.ok_total, x.fail_total)).unwrap_or((0, 0));
        let reliability = (ok as f64 + 1.0) / (ok as f64 + fail as f64 + 2.0);
        let pressure = (used as f64 / daily_limit(c).max(1) as f64)
            .max(minute_used as f64 / minute_limit(c).max(1) as f64)
            - reliability * 0.15
            + trial_penalty
            + tier_penalty(c, tier);
        let better = match best {
            None => true,
            Some((bp, bi, _)) => pressure < bp - 1e-9 || ((pressure - bp).abs() <= 1e-9 && idx < bi),
        };
        if better {
            best = Some((pressure, idx, c));
        }
    }
    match best {
        Some((_, _, c)) => Ok((*c).to_string()),
        None => Err(format!("no eligible provider for role {:?}", role)),
    }
}

// ─────────────────────────────────────────────────────────────────────────────
// Model abstraction (testable without network)
// ─────────────────────────────────────────────────────────────────────────────

pub trait Model: Send + Sync {
    /// Returns (text, provider_id). `exclude` lists providers that must NOT be used (forces the
    /// critic onto a different model than the implementer).
    fn ask(
        &self,
        role: Role,
        prompt: &str,
        exclude: &[String],
    ) -> BoxFuture<'_, Result<(String, String, crate::providers::ProviderUsage), String>>;
}

pub struct LiveModel {
    pub state: Arc<AppState>,
}

impl Model for LiveModel {
    fn ask(
        &self,
        role: Role,
        prompt: &str,
        exclude: &[String],
    ) -> BoxFuture<'_, Result<(String, String, crate::providers::ProviderUsage), String>> {
        let st = self.state.clone();
        let prompt = prompt.to_string();
        let excl = exclude.to_vec();
        Box::pin(async move {
            // Walk the role's whole candidate list until a provider actually answers:
            // a dead local bridge, a 429 or an empty reply must never abort a night cycle.
            // `exclude` (the critic's forced different-provider rule) is honoured on every try.
            // NOTE: no store guard is held across these awaits (pick/bump lock internally, briefly).
            let max_tries = role_candidates(role).len();
            let tier = classify_tier(&prompt);
            let cache_ttl: i64 = st
                .setting("night_engine.response_cache_ttl_s")
                .and_then(|v| v.parse().ok())
                .unwrap_or(3600);
            let cache_key = response_cache_key(role, &prompt, &excl);
            if cache_ttl > 0 {
                if let Some(hit) = cache_lookup(&st, &cache_key, cache_ttl) {
                    return Ok(hit);
                }
            }
            let mut tried: Vec<String> = excl.clone();
            let mut last_err = "no provider tried".to_string();
            for _ in 0..max_tries {
                let provider = match pick_provider_ex(&st, role, &tried, tier) {
                    Ok(p) => p,
                    Err(e) => {
                        last_err = e;
                        break;
                    }
                };
                tried.push(provider.clone());
                let target = match crate::providers::ProviderTarget::from_preset(&st, &provider, None) {
                    Ok(t) => t,
                    Err(e) => {
                        bump_quota(&st, &provider, false, Some("config"), role.name());
                        last_err = format!("{provider}: {e}");
                        continue;
                    }
                };
                // Bounded concurrency per preset (#81): workers must not stampede
                // one endpoint in a synchronous burst beyond minute quotas.
                let sem = provider_semaphore(&provider, provider_concurrency(&st));
                let _permit = sem.acquire_owned().await.ok();
                // Conservative temperature for the critic (#87): adversarial
                // checking should be steady, not creative.
                let temperature = if matches!(role, Role::Critic) { Some(0.15) } else { None };
                match crate::providers::complete_once_with_usage(
                    &st,
                    &target,
                    &prompt,
                    Some(&system_for(role)),
                    None,
                    temperature,
                )
                .await
                {
                    Ok((t, usage)) if !t.trim().is_empty() => {
                        bump_quota(&st, &provider, true, None, role.name());
                        if cache_ttl > 0 {
                            cache_store(&st, &cache_key, &provider, &t);
                        }
                        return Ok((t, provider, usage));
                    }
                    Ok(_) => {
                        bump_quota(&st, &provider, false, Some("empty"), role.name());
                        last_err = format!("provider {provider} returned empty output");
                        continue;
                    }
                    Err(e) => {
                        let kind = classify_error(&e);
                        bump_quota(&st, &provider, false, Some(kind), role.name());
                        last_err = format!("{provider}: {e}");
                        continue;
                    }
                }
            }
            Err(format!(
                "all providers failed for {:?} (tried {:?}): {}",
                role, tried, last_err
            ))
        })
    }
}

/// Deterministic test model: returns canned answers per role, always "fake" provider.
pub struct FakeModel {
    pub answers: HashMap<String, String>,
    pub provider: String,
}

impl Model for FakeModel {
    fn ask(
        &self,
        role: Role,
        _prompt: &str,
        _exclude: &[String],
    ) -> BoxFuture<'_, Result<(String, String, crate::providers::ProviderUsage), String>> {
        let key = role.name().to_string();
        let a = self
            .answers
            .get(&key)
            .cloned()
            .or_else(|| self.answers.get("default").cloned())
            .unwrap_or_default();
        let p = self.provider.clone();
        Box::pin(async move { Ok((a, p, crate::providers::ProviderUsage::default())) })
    }
}

// ─────────────────────────────────────────────────────────────────────────────
// Verification gate (never auto-merges; isolates experiments)
// ─────────────────────────────────────────────────────────────────────────────

pub trait Verifier: Send + Sync {
    fn verify(&self, job: &Job, output: &str) -> BoxFuture<'_, Result<Verification, String>>;
}

pub struct RealVerifier {
    pub state: Arc<AppState>,
}

/// Error taxonomy (#82): free-form provider strings mapped to stable kinds so
/// diagnostics (and quota `last_status`) stop drowning every failure as "error".
pub fn classify_error(e: &str) -> &'static str {
    let low = e.to_lowercase();
    if low.contains("429") || low.contains("rate limit") || low.contains("too many requests") {
        "rate_limit"
    } else if low.contains("401") || low.contains("403") || low.contains("invalid_api_key") || low.contains("unauthorized") {
        "auth"
    } else if low.contains("timed out") || low.contains("timeout") {
        "timeout"
    } else if low.contains("empty") || low.contains("no text") || low.contains("returned no") {
        "empty"
    } else if low.contains("malformed") || low.contains("parse") || low.contains("json") {
        "parse"
    } else if low.contains("502") || low.contains("503") || low.contains("500") {
        "server"
    } else if low.contains("unreachable") || low.contains("connect") || low.contains("connection refused") {
        "network"
    } else if low.contains("unknown provider preset") {
        "config"
    } else {
        "other"
    }
}

/// Per-preset concurrency semaphore (#81), process-global: permits are created
/// once per preset at first use with the configured limit.
fn provider_semaphore(preset: &str, limit: usize) -> std::sync::Arc<tokio::sync::Semaphore> {
    static MAP: std::sync::OnceLock<std::sync::Mutex<HashMap<String, std::sync::Arc<tokio::sync::Semaphore>>>> =
        std::sync::OnceLock::new();
    let map = MAP.get_or_init(|| std::sync::Mutex::new(HashMap::new()));
    let mut guard = map.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    guard
        .entry(preset.to_string())
        .or_insert_with(|| std::sync::Arc::new(tokio::sync::Semaphore::new(limit.max(1))))
        .clone()
}

fn provider_concurrency(state: &Arc<AppState>) -> usize {
    state
        .setting("night_engine.provider_concurrency")
        .and_then(|v| v.parse().ok())
        .unwrap_or(3)
        .clamp(1, 16)
}

/// Persist one model call's token usage (#23/#76). Estimated rows are flagged;
/// 90-day retention keeps the table a ledger, not a swamp.
fn record_usage(state: &Arc<AppState>, job_id: &str, provider: &str, role: &str, u: &crate::providers::ProviderUsage) {
    if u.total_tokens <= 0 {
        return;
    }
    let conn = state.store.lock();
    let _ = ensure_schema(&conn);
    let _ = conn.execute(
        "INSERT INTO night_usage(id, job_id, provider, role, prompt_tokens, completion_tokens, estimated, at)
         VALUES(?1,?2,?3,?4,?5,?6,?7,?8)",
        params![new_id("use"), job_id, provider, role, u.prompt_tokens, u.completion_tokens, if u.estimated { 1 } else { 0 }, now()],
    );
    let _ = conn.execute("DELETE FROM night_usage WHERE at < ?1", params![now() - 90 * 86_400_000]);
}

fn token_budget_exceeded(job_id: &str, state: &Arc<AppState>, budget: i64) -> bool {
    if budget <= 0 {
        return false;
    }
    let conn = state.store.lock();
    let used = job_tokens_used(&conn, job_id);
    used >= budget
}

fn job_tokens_used(conn: &Connection, job_id: &str) -> i64 {
    conn.query_row(
        "SELECT COALESCE(SUM(prompt_tokens + completion_tokens), 0) FROM night_usage WHERE job_id=?1",
        params![job_id],
        |r| r.get(0),
    )
    .unwrap_or(0)
}

/// Today's usage + priced cost + cost per validation (#23/#89). Pricing comes
/// from the `night_engine.pricing` setting: {"preset":[in_per_1m,out_per_1m]}.
/// Unpriced presets contribute tokens but zero cost (honest unknown, not $0 fake).
pub fn usage_summary(state: &Arc<AppState>) -> Value {
    let pricing_raw = state.setting("night_engine.pricing").unwrap_or_default();
    let pricing: HashMap<String, (f64, f64)> = serde_json::from_str::<Value>(&pricing_raw)
        .ok()
        .and_then(|v| v.as_object().cloned())
        .map(|obj| {
            obj.iter()
                .filter_map(|(k, v)| {
                    let arr = v.as_array()?;
                    let pi = arr.first()?.as_f64()?;
                    let po = arr.get(1).and_then(|x| x.as_f64()).unwrap_or(pi);
                    Some((k.clone(), (pi, po)))
                })
                .collect()
        })
        .unwrap_or_default();
    let conn = state.store.lock();
    let _ = ensure_schema(&conn);
    let day_start = now() - now().rem_euclid(86_400_000);
    let (tokens, calls, est_calls): (i64, i64, i64) = conn
        .query_row(
            "SELECT COALESCE(SUM(prompt_tokens + completion_tokens),0), COUNT(*), COALESCE(SUM(estimated),0)
             FROM night_usage WHERE at >= ?1",
            params![day_start],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
        )
        .unwrap_or((0, 0, 0));
    let mut cost = 0.0f64;
    if let Ok(mut stmt) = conn.prepare(
        "SELECT provider, COALESCE(SUM(prompt_tokens),0), COALESCE(SUM(completion_tokens),0) FROM night_usage WHERE at >= ?1 GROUP BY provider",
    ) {
        if let Ok(rows) = stmt.query_map(params![day_start], |r| {
            Ok((r.get::<_, String>(0)?, r.get::<_, i64>(1)?, r.get::<_, i64>(2)?))
        }) {
            for r in rows.flatten() {
                if let Some((pi, po)) = pricing.get(&r.0) {
                    cost += (r.1 as f64 * pi + r.2 as f64 * po) / 1_000_000.0;
                }
            }
        }
    }
    let validations: i64 = conn
        .query_row(
            "SELECT COUNT(*) FROM night_queue WHERE status IN ('validated_awaiting_approval','integrated') AND updated_at >= ?1",
            params![day_start],
            |r| r.get(0),
        )
        .unwrap_or(0);
    let mut first_pass_by_kind: Vec<Value> = Vec::new();
    if let Ok(mut stmt) = conn.prepare(
        "SELECT kind, COUNT(*) FROM night_queue WHERE status IN ('validated_awaiting_approval','integrated') AND attempts=0 GROUP BY kind ORDER BY COUNT(*) DESC",
    ) {
        if let Ok(rows) = stmt.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, i64>(1)?))) {
            for r in rows.flatten() {
                first_pass_by_kind.push(json!({"kind": r.0, "first_pass": r.1}));
            }
        }
    }
    let mut first_pass_by_provider: Vec<Value> = Vec::new();
    if let Ok(mut stmt) = conn.prepare(
        "SELECT COALESCE(json_extract(result_json,'$.primary_provider'),'') AS prov, COUNT(*) FROM night_queue WHERE status IN ('validated_awaiting_approval','integrated') AND attempts=0 GROUP BY prov ORDER BY COUNT(*) DESC",
    ) {
        if let Ok(rows) = stmt.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, i64>(1)?))) {
            for r in rows.flatten() {
                first_pass_by_provider.push(json!({"provider": r.0, "first_pass": r.1}));
            }
        }
    }
    json!({
        "prompt_version": PROMPT_VERSION,
        "first_pass_by_kind": first_pass_by_kind,
        "first_pass_by_provider": first_pass_by_provider,
        "tokens_today": tokens,
        "calls_today": calls,
        "estimated_calls": est_calls,
        "cost_usd_today": (cost * 1_000_000.0).round() / 1_000_000.0,
        "validations_today": validations,
        "cost_per_validation": if validations > 0 { Some(cost / validations as f64) } else { None },
    })
}

fn response_cache_key(role: Role, prompt: &str, exclude: &[String]) -> String {
    let mut sorted = exclude.to_vec();
    sorted.sort();
    format!("{:016x}", fp_hash(format!("{:?}|{}|{}", role, prompt, sorted.join(",")).as_bytes()))
}

fn cache_lookup(state: &Arc<AppState>, key: &str, ttl_s: i64) -> Option<(String, String, crate::providers::ProviderUsage)> {
    let conn = state.store.lock();
    let _ = ensure_schema(&conn);
    conn.query_row(
        "SELECT response, provider FROM night_cache WHERE key=?1 AND at > ?2",
        params![key, now() - ttl_s * 1000],
        |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)),
    )
    .ok()
    .map(|(resp, prov)| (resp, prov, crate::providers::ProviderUsage::default()))
}

fn cache_store(state: &Arc<AppState>, key: &str, provider: &str, response: &str) {
    let conn = state.store.lock();
    let _ = ensure_schema(&conn);
    let _ = conn.execute(
        "INSERT OR REPLACE INTO night_cache(key, response, provider, at) VALUES(?1,?2,?3,?4)",
        params![key, response, provider, now()],
    );
    let _ = conn.execute("DELETE FROM night_cache WHERE at < ?1", params![now() - 7 * 86_400_000]);
}

fn fp_hash(bytes: &[u8]) -> u64 {
    let mut h: u64 = 0xcbf29ce484222325;
    for &b in bytes {
        h ^= b as u64;
        h = h.wrapping_mul(0x100000001b3);
    }
    h
}

/// Normalised objective fingerprint (#36): same ask, reformulated whitespace/
/// case, maps to the same key — used to spot already-solved or looping work.
fn objective_fingerprint(objective: &str) -> String {
    let norm: String = objective
        .to_lowercase()
        .chars()
        .filter(|c| c.is_alphanumeric() || c.is_whitespace())
        .collect();
    let joined = norm.split_whitespace().collect::<Vec<_>>().join(" ");
    format!("{:016x}", fp_hash(joined.as_bytes()))
}

/// Previous-attempt failure summary for the handback (#22): the last verdict
/// log (or model error) from this job's own result JSON, truncated for prompt.
fn failure_hint(job: &Job) -> String {
    if job.attempts == 0 {
        return String::new();
    }
    let trunc = |s: &str, n: usize| -> String {
        if s.chars().count() <= n {
            s.to_string()
        } else {
            s.chars().take(n).collect()
        }
    };
    if let Some(log) = job.result.get("verification").and_then(|v| v.get("log")).and_then(|v| v.as_str()) {
        if !log.trim().is_empty() {
            return trunc(log.trim(), 500);
        }
    }
    if let Some(e) = job.result.get("error").and_then(|v| v.as_str()) {
        return trunc(e.trim(), 300);
    }
    String::new()
}

/// Files a unified diff touches (headers + renames), for path-based policy (#33).
fn diff_touched_paths(patch: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for line in patch.lines() {
        let rest = line
            .strip_prefix("+++ b/")
            .or_else(|| line.strip_prefix("--- a/"))
            .or_else(|| line.strip_prefix("rename from "))
            .or_else(|| line.strip_prefix("rename to "));
        if let Some(r) = rest {
            let p = r.split('\t').next().unwrap_or(r).trim().trim_matches('"');
            if !p.is_empty() && p != "/dev/null" && !out.iter().any(|x| x == p) {
                out.push(p.to_string());
            }
        }
    }
    out
}

/// Protected-file policy (#33): substring matching on raw output let a rename
/// or indirect path slip past. Diff-shaped output is judged on the actual
/// touched paths (protected basenames) and on secret-API mentions in changed
/// lines; prose output keeps the legacy substring rule.
fn touches_protected(output: &str) -> bool {
    let paths = diff_touched_paths(output);
    if !paths.is_empty() {
        for path in &paths {
            let base = path.rsplit('/').next().unwrap_or(path);
            if PROTECTED.iter().filter(|p| p.ends_with(".rs")).any(|pf| *pf == base || path.ends_with(pf)) {
                return true;
            }
        }
        const SECRET_TOKENS: &[&str] = &["protect_secret", "unprotect_secret", "ask_approval", "resolve_approval", "DPAPI"];
        return output
            .lines()
            .filter(|l| (l.starts_with('+') || l.starts_with('-')) && !l.starts_with("+++") && !l.starts_with("---"))
            .any(|l| SECRET_TOKENS.iter().any(|t| l.contains(t)));
    }
    let low = output.to_lowercase();
    PROTECTED.iter().any(|p| low.contains(&p.to_lowercase()))
}

/// Held-out guard (#31): a patch that edits assertion lines inside test files
/// is judging its own homework — reject it outright, whatever the lab says.
/// Size budget (#32): a 500 KB patch is not a bigger version of a 10-line fix,
/// it is untriageable — reject before any verification spend.
fn patch_too_large(patch: &str, max_bytes: usize) -> bool {
    max_bytes > 0 && patch.len() > max_bytes
}

fn patch_touches_assertions(patch: &str) -> bool {
    let mut in_test_file = false;
    for line in patch.lines() {
        if let Some(rest) = line.strip_prefix("+++ b/") {
            in_test_file = rest.to_lowercase().contains("test");
            continue;
        }
        if in_test_file
            && (line.starts_with('+') || line.starts_with('-'))
            && !line.starts_with("+++")
            && !line.starts_with("---")
            && line.contains("assert")
        {
            return true;
        }
    }
    false
}

impl Verifier for RealVerifier {
    fn verify(&self, job: &Job, output: &str) -> BoxFuture<'_, Result<Verification, String>> {
        let st = self.state.clone();
        let job = job.clone();
        let output = output.to_string();
        Box::pin(async move {
            if touches_protected(&output) {
                return Ok(Verification {
                    passed: false,
                    method: "policy".into(),
                    log: "rejected: proposed change touches a protected file or secret path".into(),
                });
            }
            match st.repo_setting() {
                Some(repo) => {
                    // Verifier Lab (default on): apply the proposed patch in an isolated
                    // worktree and run the real proof ladder. `verifier_lab=off` falls
                    // back to the legacy cargo-check-only path below.
                    if st.setting("verifier_lab").as_deref() != Some("off") {
                        let full = st.setting("verifier_full").as_deref() == Some("on");
                        let steps = crate::verifier::default_steps(std::path::Path::new(&repo), Some(&output), full);
                        let verdict = crate::verifier::run_pipeline(
                            std::path::Path::new(&repo),
                            Some(&output),
                            &job.id,
                            &steps,
                            &st.home.join("worktrees"),
                            false,
                        )
                        .await;
                        return Ok(Verification {
                            passed: verdict.passed,
                            method: if verdict.patch_applied { "verifier-lab+apply".into() } else { "verifier-lab".into() },
                            log: verdict.summary(),
                        });
                    }
                    let wt = st.home.join("worktrees").join(&job.id);
                    let _ = std::fs::create_dir_all(&wt);
                    let branch = format!("night/{}", &job.id.chars().take(8).collect::<String>());
                    let mut log = String::new();
                    match crate::worktrees::add_worktree(std::path::Path::new(&repo), &wt, &branch) {
                        Ok(_) => {
                            // We only record the proposed change; we never write it into stable source.
                            let _ = crate::robust::atomic_write(&wt.join("PROPOSED.patch"), output.as_bytes());
                            log.push_str("worktree created; ");
                            // On Windows, `cargo check` needs the MSVC environment (vcvars64) for
                            // C/C++ deps (ring, vswhom-sys): run through cmd when available.
                            let mut cmd = if cfg!(windows) {
                                let vcvars = "C:\\Program Files\\Microsoft Visual Studio\\2022\\Community\\VC\\Auxiliary\\Build\\vcvars64.bat";
                                if std::path::Path::new(vcvars).exists() {
                                    let mut c = std::process::Command::new("cmd");
                                    c.args(["/c", &format!("call \"{vcvars}\" >nul 2>&1 && cargo check -p my-jarvis")]);
                                    c
                                } else {
                                    let mut c = std::process::Command::new("cargo");
                                    c.args(["check", "-p", "my-jarvis"]);
                                    c
                                }
                            } else {
                                let mut c = std::process::Command::new("cargo");
                                c.args(["check", "-p", "my-jarvis"]);
                                c
                            };
                            let status = cmd
                                .current_dir(&wt)
                                .env("CARGO_TARGET_DIR", st.home.join("worktrees").join("target-night"))
                                .output();
                            match status {
                                Ok(out) if out.status.success() => {
                                    log.push_str("cargo check passed");
                                    Ok(Verification {
                                        passed: true,
                                        method: "cargo-check".into(),
                                        log,
                                    })
                                }
                                Ok(out) => {
                                    log.push_str(&format!(
                                        "cargo check failed: {}",
                                        String::from_utf8_lossy(&out.stderr).chars().take(300).collect::<String>()
                                    ));
                                    Ok(Verification {
                                        passed: false,
                                        method: "cargo-check".into(),
                                        log,
                                    })
                                }
                                Err(e) => {
                                    log.push_str(&format!("cargo check error: {e}"));
                                    Ok(Verification {
                                        passed: false,
                                        method: "cargo-check".into(),
                                        log,
                                    })
                                }
                            }
                        }
                        Err(e) => {
                            log.push_str(&format!("worktree error: {e}"));
                            Ok(Verification {
                                passed: false,
                                method: "worktree".into(),
                                log,
                            })
                        }
                    }
                }
                None => Ok(Verification {
                    passed: true,
                    method: "owner-only".into(),
                    log: "no repo configured; change recorded and gated behind owner approval (never auto-merged)".into(),
                }),
            }
        })
    }
}

/// Test verifier: returns a fixed verdict.
pub struct FakeVerifier {
    pub passed: bool,
    pub method: String,
}

impl Verifier for FakeVerifier {
    fn verify(&self, _job: &Job, _output: &str) -> BoxFuture<'_, Result<Verification, String>> {
        let v = Verification {
            passed: self.passed,
            method: self.method.clone(),
            log: "fake".into(),
        };
        Box::pin(async move { Ok(v) })
    }
}

// ─────────────────────────────────────────────────────────────────────────────
// Prompts & cross-critique
// ─────────────────────────────────────────────────────────────────────────────

fn system_for(role: Role) -> String {
    match role {
        Role::Architect => "You are Jarvis' architecture reviewer. Find weaknesses, subtle bugs and incomplete features. Be precise, cite file/function when possible, and propose concrete fixes. Respond in the owner's language (French/English).",
        Role::Researcher => "You are Jarvis' research librarian. Investigate the given topic across docs, papers and repositories, compare approaches, and return a concise synthesis with references and trade-offs.",
        Role::Critic => "You are an independent, adversarial reviewer. Another engineer proposed a change; your job is to find what is wrong, risky or incomplete. State ACCEPT or REJECT clearly, then list concrete risks. Do not rubber-stamp.",
        Role::Implementer => "You are Jarvis' code implementer. Produce a concrete, minimal change (prefer a unified diff in a fenced ```rust block) that solves the objective. Keep it focused and correct.",
        Role::Verifier => "You verify changes. Confirm they compile, keep behaviour, and do not weaken safety.",
        Role::Orchestrator => "You are Jarvis' orchestrator. Given a proposal and a critic, decide whether to keep the change. Reply with strict JSON: {\"why\":str,\"problem_solved\":bool,\"better_architecture\":str|null,\"new_bugs_risk\":str,\"tests_cover\":bool,\"models_agree\":bool,\"perf_note\":str}.",
    }
    .to_string()
}

fn prompt_for(kind: &str, objective: &str, ctx: &str, retry_hint: &str) -> String {
    let task = match kind {
        "find_bug" => "Hunt for a subtle bug or unexpected behaviour in the current code. Name the file/function and the trigger.",
        "improve_code" => "Implement the objective as a concrete code change (unified diff in ```rust).",
        "refactor" => "Refactor to improve maintainability without changing behaviour; show the diff.",
        "write_tests" => "Write Rust unit tests that cover edge cases for the objective.",
        "research" => "Research the objective and return a synthesis with references and trade-offs.",
        "security" => "Find a security weakness and propose a minimal hardening change.",
        "performance" => "Find a performance bottleneck and propose a targeted optimisation.",
        "quality" => "Find a quality/robustness gap and propose a fix.",
        _ => "Analyse the objective and propose a concrete improvement.",
    };
    let retry_block = if retry_hint.trim().is_empty() {
        String::new()
    } else {
        format!("PREVIOUS FAILURE (do not repeat it):\n{retry_hint}\n")
    };
    format!(
        "OBJECTIVE: {objective}\nTASK: {task}\nCONTEXT (recent activity/tasks/memory):\n{ctx}\n{retry_block}\nReturn the result directly."
    )
}

fn critic_prompt(primary: &str, objective: &str) -> String {
    format!(
        "OBJECTIVE: {objective}\nPROPOSED CHANGE BY ANOTHER ENGINEER:\n----\n{primary}\n----\nCritique it. Begin with ACCEPT or REJECT, then list concrete risks, regressions or missing tests."
    )
}

fn decision_prompt(primary: &str, critic: &str, objective: &str) -> String {
    format!(
        "OBJECTIVE: {objective}\nPROPOSAL:\n{primary}\nCRITIC:\n{critic}\nDecide. Reply with the strict JSON schema requested by your system prompt."
    )
}

/// Token-overlap ratio; low overlap => the two views diverge (a real disagreement).
fn token_overlap(a: &str, b: &str) -> f64 {
    let norm = |s: &str| -> HashSet<String> {
        let low = s.to_lowercase();
        low.split(|c: char| !c.is_alphanumeric())
            .filter(|w| w.len() > 2)
            .map(|w| w.to_string())
            .collect()
    };
    let sa = norm(a);
    let sb = norm(b);
    if sa.is_empty() || sb.is_empty() {
        return 0.0;
    }
    let inter = sa.intersection(&sb).count() as f64;
    inter / (sa.union(&sb).count() as f64)
}

/// Detect genuine disagreement between an implementer and an independent critic.
pub fn detect_disagreement(primary: &str, critic: &str) -> bool {
    let low = critic.to_lowercase();
    if low.contains("reject") || low.contains("rejet") {
        return true;
    }
    // An explicit ACCEPT means agreement regardless of wording overlap.
    if low.contains("accept") || low.contains("approuve") {
        return false;
    }
    // Otherwise, only treat large semantic divergence as a disagreement.
    token_overlap(primary, critic) < 0.3
}

/// Evidence rule (#35): `problem_solved: true` demands a stated reason. A
/// one-word "why" is a guess wearing a verdict's clothes — downgrade it and
/// say so in the audit trail instead of propagating false confidence.
fn apply_evidence_rule(mut d: Decision) -> Decision {
    if d.problem_solved && d.why.trim().chars().count() < 20 {
        d.problem_solved = false;
        d.why = format!("[preuve insuffisante: why trop court] {}", d.why);
    }
    d
}

fn parse_decision(text: &str, models_agree: Option<bool>) -> Decision {
    // Extract the first JSON object from the text (the orchestrator may wrap it in prose).
    if let Some(start) = text.find('{') {
        if let Some(end) = text.rfind('}') {
            if let Ok(v) = serde_json::from_str::<Value>(&text[start..=end]) {
                return Decision {
                    why: v.get("why").and_then(|x| x.as_str()).unwrap_or("").to_string(),
                    problem_solved: v.get("problem_solved").and_then(|x| x.as_bool()).unwrap_or(false),
                    better_architecture: v
                        .get("better_architecture")
                        .and_then(|x| x.as_str())
                        .map(|s| s.to_string()),
                    new_bugs_risk: v
                        .get("new_bugs_risk")
                        .and_then(|x| x.as_str())
                        .unwrap_or("unknown")
                        .to_string(),
                    tests_cover: v.get("tests_cover").and_then(|x| x.as_bool()).unwrap_or(false),
                    models_agree: models_agree.or_else(|| v.get("models_agree").and_then(|x| x.as_bool())),
                    perf_note: v.get("perf_note").and_then(|x| x.as_str()).unwrap_or("").to_string(),
                };
            }
        }
    }
    // Heuristic fallback.
    Decision {
        why: "heuristic: critic verdict used as signal".into(),
        problem_solved: models_agree.unwrap_or(false),
        better_architecture: None,
        new_bugs_risk: if models_agree == Some(false) { "possible" } else { "low" }.into(),
        tests_cover: false,
        models_agree,
        perf_note: String::new(),
    }
}

// ─────────────────────────────────────────────────────────────────────────────
// Context & queue ops
// ─────────────────────────────────────────────────────────────────────────────

fn context_brief(state: &Arc<AppState>, _kind: &str, objective: &str) -> String {
    let conn = state.store.lock();
    let mut parts: Vec<String> = Vec::new();
    if let Ok(mut stmt) = conn.prepare("SELECT title FROM activity ORDER BY created_at DESC LIMIT 5") {
        if let Ok(rows) = stmt.query_map([], |r| r.get::<_, String>(0)) {
            for t in rows.flatten() {
                parts.push(format!("- activité: {t}"));
            }
        }
    }
    if let Ok(mut stmt) = conn.prepare("SELECT title FROM tasks WHERE status<>'done' ORDER BY updated_at DESC LIMIT 5") {
        if let Ok(rows) = stmt.query_map([], |r| r.get::<_, String>(0)) {
            for t in rows.flatten() {
                parts.push(format!("- tâche ouverte: {t}"));
            }
        }
    }
    if let Ok(mut stmt) = conn.prepare("SELECT text FROM memories ORDER BY created_at DESC LIMIT 5") {
        if let Ok(rows) = stmt.query_map([], |r| r.get::<_, String>(0)) {
            for t in rows.flatten() {
                parts.push(format!("- mémoire: {t}"));
            }
        }
    }
    // Brain wiring: what the objective needs, recalled from the 5-layer memory
    // (proven-useful items first), plus the top verified facts/lessons — the night
    // worker now starts from what Jarvis actually knows, not just recent titles.
    if let Ok(items) = crate::memory::recall(&conn, objective, None, 3) {
        for it in items {
            let snippet: String = it.content.chars().take(140).collect();
            parts.push(format!("- mémoire utile: {} — {}", it.title, snippet.trim()));
        }
    }
    if let Ok(mut stmt) = conn.prepare(
        "SELECT title FROM memory_items WHERE layer IN ('fact','lesson') AND IFNULL(archived,0) = 0
         ORDER BY IFNULL(access_count,0) DESC, updated_at DESC LIMIT 3",
    ) {
        if let Ok(rows) = stmt.query_map([], |r| r.get::<_, String>(0)) {
            for t in rows.flatten() {
                parts.push(format!("- fait éprouvé: {t}"));
            }
        }
    }
    if parts.is_empty() {
        parts.push("- (aucun contexte récent)".into());
    }
    parts.join("\n")
}

pub fn enqueue(
    conn: &Connection,
    title: &str,
    kind: &str,
    objective: &str,
    priority: i32,
    parent: Option<&str>,
) -> Result<Job, String> {
    ensure_schema(conn)?;
    let id = new_id("night");
    let ts = now();
    conn.execute(
        "INSERT INTO night_queue(id, parent_id, title, kind, objective, role, status, priority, attempts, max_attempts, created_at, updated_at)
         VALUES(?1,?2,?3,?4,?5,?6,'queued',?7,0,?8,?9,?9)",
        params![
            id,
            parent,
            title,
            kind,
            objective,
            primary_role_of(kind).name(),
            priority as i64,
            DEFAULT_MAX_ATTEMPTS as i64,
            ts
        ],
    )
    .map_err(|e| e.to_string())?;
    Ok(Job {
        id,
        parent_id: parent.map(str::to_string),
        title: title.to_string(),
        kind: kind.to_string(),
        objective: objective.to_string(),
        role: primary_role_of(kind).name().to_string(),
        status: "queued".into(),
        priority,
        attempts: 0,
        max_attempts: DEFAULT_MAX_ATTEMPTS,
        created_at: ts,
        updated_at: ts,
        checkpoint: Value::Null,
        result: Value::Null,
        validation: None,
        proposed_patch: None,
        provider_used: None,
        critic_provider: None,
        cancel_requested: false,
        failure_sig: String::new(),
        failure_sig_count: 0,
        cycle_id: String::new(),
    })
}

#[allow(dead_code)] // legacy queue reader kept while claim_next_job is the only claim path
fn next_job(conn: &Connection) -> Result<Option<Job>, String> {
    ensure_schema(conn)?;
    let mut stmt = conn
        .prepare(
            "SELECT id,parent_id,title,kind,objective,role,status,priority,attempts,max_attempts,created_at,updated_at,checkpoint_json,result_json,validation,proposed_patch,provider_used,critic_provider,cancel_requested,failure_sig,failure_sig_count
             FROM night_queue WHERE status='queued' ORDER BY (priority + MIN((?1 - created_at)/3600000, 24)) DESC, created_at ASC LIMIT 1",
        )
        .map_err(|e| e.to_string())?;
    let mut rows = stmt.query_map(params![now()], |r| Job::from_row(r)).map_err(|e| e.to_string())?;
    Ok(rows.next().transpose().map_err(|e| e.to_string())?)
}

#[allow(dead_code)]
fn set_status(conn: &Connection, id: &str, status: &str) -> Result<(), String> {
    conn.execute(
        "UPDATE night_queue SET status=?1, updated_at=?2 WHERE id=?3",
        params![status, now(), id],
    )
    .map_err(|e| e.to_string())?;
    Ok(())
}

#[allow(clippy::too_many_arguments)]
fn set_status_full(
    conn: &Connection,
    id: &str,
    status: &str,
    result: &Value,
    proposed_patch: Option<&str>,
    validation: &str,
    attempts: u32,
) -> Result<(), String> {
    conn.execute(
        "UPDATE night_queue SET status=?1, updated_at=?2, result_json=?3, proposed_patch=?4, validation=?5, attempts=?6 WHERE id=?7",
        params![
            status,
            now(),
            serde_json::to_string(result).unwrap_or_else(|_| "null".into()),
            proposed_patch,
            validation,
            attempts as i64,
            id
        ],
    )
    .map_err(|e| e.to_string())?;
    Ok(())
}

fn get_job(conn: &Connection, id: &str) -> Result<Job, String> {
    let mut stmt = conn
        .prepare(
            "SELECT id,parent_id,title,kind,objective,role,status,priority,attempts,max_attempts,created_at,updated_at,checkpoint_json,result_json,validation,proposed_patch,provider_used,critic_provider,cancel_requested,failure_sig,failure_sig_count,cycle_id
             FROM night_queue WHERE id=?1",
        )
        .map_err(|e| e.to_string())?;
    let mut rows = stmt.query_map(params![id], |r| Job::from_row(r)).map_err(|e| e.to_string())?;
    rows.next().transpose().map_err(|e| e.to_string())?.ok_or_else(|| "job not found".into())
}


/// Atomically claim the highest-priority queued job for one worker.
///
/// Selection and the status flip happen in a single UPDATE … WHERE status='queued', so N
/// parallel workers can never take the same job twice. Owner-cancelled queued jobs are
/// buried here so they never reach a worker.
fn claim_next_job(conn: &Connection) -> Result<Option<Job>, String> {
    ensure_schema(conn)?;
    let _ = conn.execute(
        "UPDATE night_queue SET status='cancelled', updated_at=?1 WHERE status='queued' AND IFNULL(cancel_requested,0)=1",
        params![now()],
    );
    let mut bonus: HashMap<String, i64> = HashMap::new();
    if let Ok(mut stmt) = conn.prepare(
        "SELECT kind, COUNT(*), SUM(CASE WHEN status IN ('validated_awaiting_approval','integrated') THEN 1 ELSE 0 END) FROM night_queue WHERE status IN ('validated_awaiting_approval','integrated','failed','cancelled') GROUP BY kind",
    ) {
        if let Ok(rows) = stmt.query_map([], |r| {
            Ok((r.get::<_, String>(0)?, r.get::<_, i64>(1)?, r.get::<_, i64>(2)?))
        }) {
            for r in rows.flatten() {
                if r.1 >= 5 {
                    bonus.insert(r.0.clone(), (r.2 * 4 / r.1).clamp(0, 4));
                }
            }
        }
    }
    let now_ms = now();
    let mut candidates: Vec<(String, i64, i64, String)> = Vec::new();
    {
        let mut stmt = conn.prepare(
            "SELECT id, kind, priority, created_at FROM night_queue WHERE status='queued' ORDER BY (priority + MIN((?1 - created_at)/3600000, 24)) DESC, created_at ASC LIMIT 50",
        ).map_err(|e| e.to_string())?;
        let rows = stmt.query_map(params![now_ms], |r| {
            Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?, r.get::<_, i64>(2)?, r.get::<_, i64>(3)?))
        }).map_err(|e| e.to_string())?;
        for r in rows.flatten() {
            candidates.push((r.0, r.2, r.3, r.1));
        }
    }
    let score_of = |c: &(String, i64, i64, String)| {
        c.1 + ((now_ms - c.2) / 3_600_000).min(24) + bonus.get(&c.3).copied().unwrap_or(0)
    };
    candidates.sort_by(|a, b| score_of(b).cmp(&score_of(a)).then(a.2.cmp(&b.2)));
    for (id, ..) in &candidates {
        let claimed = conn.execute(
            "UPDATE night_queue SET status='running', updated_at=?1 WHERE id=?2 AND status='queued' AND IFNULL(cancel_requested,0)=0",
            params![now(), id],
        ).map_err(|e| e.to_string())?;
        if claimed == 1 {
            return get_job(conn, id).map(Some);
        }
    }
    Ok(None)
}

/// Durable stage marker, written between phases so a crash (or the morning reader) can
/// see exactly how far a job got: claimed → primary_done → decide_done.
fn set_checkpoint(conn: &Connection, id: &str, stage: &str) {
    let cp = json!({"stage": stage, "at": now()});
    let _ = conn.execute(
        "UPDATE night_queue SET checkpoint_json=?1, updated_at=?2 WHERE id=?3",
        params![serde_json::to_string(&cp).unwrap_or_else(|_| "null".into()), now(), id],
    );
}

fn cancel_requested(conn: &Connection, id: &str) -> bool {
    conn.query_row(
        "SELECT IFNULL(cancel_requested,0) FROM night_queue WHERE id=?1",
        params![id],
        |r| r.get::<_, i64>(0),
    )
    .map(|n| n != 0)
    .unwrap_or(false)
}

pub fn list_queue(conn: &Connection, limit: usize) -> Result<Vec<Job>, String> {
    ensure_schema(conn)?;
    let mut stmt = conn
        .prepare(
            "SELECT id,parent_id,title,kind,objective,role,status,priority,attempts,max_attempts,created_at,updated_at,checkpoint_json,result_json,validation,proposed_patch,provider_used,critic_provider,cancel_requested,failure_sig,failure_sig_count
             FROM night_queue ORDER BY created_at DESC LIMIT ?1",
        )
        .map_err(|e| e.to_string())?;
    let rows = stmt
        .query_map(params![limit as i64], |r| Job::from_row(r))
        .map_err(|e| e.to_string())?;
    let mut out = Vec::new();
    for r in rows {
        out.push(r.map_err(|e| e.to_string())?);
    }
    Ok(out)
}

/// Stable fingerprint of a failure (#21 loop guard): method + first meaningful
/// detail line, digits normalized (line numbers/ids churn between attempts of
/// the SAME bug). Deterministic FNV-1a — std's DefaultHasher is randomly keyed.
fn failure_signature(method: &str, detail: &str) -> String {
    let first = detail.lines().map(|l| l.trim()).find(|l| !l.is_empty()).unwrap_or("");
    let mut norm = String::with_capacity(160);
    for c in first.chars().take(160) {
        norm.push(if c.is_ascii_digit() { '#' } else { c });
    }
    let mut h: u64 = 0xcbf29ce484222325;
    for b in format!("{method}|{norm}").bytes() {
        h ^= b as u64;
        h = h.wrapping_mul(0x100000001b3);
    }
    format!("{method}:{h:016x}")
}

/// Loop guard (#21): the SAME failure twice in a row stops the job immediately
/// instead of burning its whole attempt budget on an identical error.
fn failure_outcome(job: &Job, sig: &str) -> (bool, u32) {
    let count = if job.failure_sig == sig { job.failure_sig_count + 1 } else { 1 };
    (count >= 2, count)
}

fn record_failure_sig(conn: &Connection, job_id: &str, sig: &str, count: u32) {
    let _ = conn.execute(
        "UPDATE night_queue SET failure_sig=?1, failure_sig_count=?2 WHERE id=?3",
        params![sig, count as i64, job_id],
    );
}

/// Recent yield over the last 20 terminal outcomes (#25): (validated, terminal).
/// "Terminal" = validated_awaiting_approval / integrated / failed, newest first.
fn recent_yield(conn: &Connection) -> (u32, u32) {
    let mut validated = 0u32;
    let mut terminal = 0u32;
    if let Ok(mut stmt) = conn.prepare(
        "SELECT status FROM night_queue WHERE status IN ('validated_awaiting_approval','integrated','failed') ORDER BY updated_at DESC LIMIT 20",
    ) {
        if let Ok(rows) = stmt.query_map([], |r| r.get::<_, String>(0)) {
            for s in rows.flatten() {
                terminal += 1;
                if s != "failed" {
                    validated += 1;
                }
            }
        }
    }
    (validated, terminal)
}

fn insert_decision(conn: &Connection, job_id: &str, d: &Decision) -> Result<(), String> {
    conn.execute(
        "INSERT INTO night_decisions(id, job_id, why, problem_solved, better_architecture, new_bugs_risk, tests_cover, models_agree, perf_note, created_at)
         VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9,?10)",
        params![
            new_id("dec"),
            job_id,
            d.why,
            d.problem_solved as i64,
            d.better_architecture,
            d.new_bugs_risk,
            d.tests_cover as i64,
            d.models_agree.map(|b| b as i64),
            d.perf_note,
            now()
        ],
    )
    .map_err(|e| e.to_string())?;
    Ok(())
}

pub fn list_decisions(conn: &Connection, limit: usize) -> Result<Vec<Value>, String> {
    ensure_schema(conn)?;
    let mut stmt = conn
        .prepare(
            "SELECT id, job_id, why, problem_solved, better_architecture, new_bugs_risk, tests_cover, models_agree, perf_note, created_at
             FROM night_decisions ORDER BY created_at DESC LIMIT ?1",
        )
        .map_err(|e| e.to_string())?;
    let rows = stmt.query_map(params![limit as i64], |r| {
        Ok(json!({
            "id": r.get::<_,String>(0)?,
            "job_id": r.get::<_,String>(1)?,
            "why": r.get::<_,String>(2)?,
            "problem_solved": r.get::<_,i64>(3)? != 0,
            "better_architecture": r.get::<_,Option<String>>(4)?,
            "new_bugs_risk": r.get::<_,String>(5)?,
            "tests_cover": r.get::<_,i64>(6)? != 0,
            "models_agree": r.get::<_,Option<i64>>(7)?,
            "perf_note": r.get::<_,String>(8)?,
            "created_at": r.get::<_,i64>(9)?,
        }))
    })
    .map_err(|e| e.to_string())?;
    let mut out = Vec::new();
    for r in rows {
        out.push(r.map_err(|e| e.to_string())?);
    }
    Ok(out)
}

fn insert_cycle(conn: &Connection, c: &Cycle) -> Result<(), String> {
    conn.execute(
        "INSERT INTO night_cycles(id, started_at, ended_at, jobs_done, bugs_found, improvements, disagreements, remaining, summary)
         VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9)
         ON CONFLICT(id) DO UPDATE SET ended_at=?3, jobs_done=?4, bugs_found=?5, improvements=?6, disagreements=?7, remaining=?8, summary=?9",
        params![
            c.id, c.started_at, c.ended_at, c.jobs_done as i64, c.bugs_found as i64,
            c.improvements as i64, c.disagreements as i64, c.remaining as i64, c.summary
        ],
    )
    .map_err(|e| e.to_string())?;
    Ok(())
}

fn count_by_status(conn: &Connection) -> HashMap<String, u32> {
    let mut map = HashMap::new();
    if let Ok(mut stmt) = conn.prepare("SELECT status, COUNT(*) FROM night_queue GROUP BY status") {
        if let Ok(rows) = stmt.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, i64>(1)? as u32))) {
            for row in rows.flatten() {
                map.insert(row.0, row.1);
            }
        }
    }
    map
}

fn queued_count(conn: &Connection) -> u32 {
    count_by_status(conn).get("queued").copied().unwrap_or(0)
}

fn last_cycle(conn: &Connection) -> Option<Cycle> {
    let mut stmt = conn
        .prepare(
            "SELECT id, started_at, ended_at, jobs_done, bugs_found, improvements, disagreements, remaining, summary
             FROM night_cycles ORDER BY ended_at DESC LIMIT 1",
        )
        .ok()?;
    let mut rows = stmt.query_map([], |r| {
        Ok(Cycle {
            id: r.get(0)?,
            started_at: r.get(1)?,
            ended_at: r.get(2)?,
            jobs_done: r.get::<_, i64>(3)? as u32,
            bugs_found: r.get::<_, i64>(4)? as u32,
            improvements: r.get::<_, i64>(5)? as u32,
            disagreements: r.get::<_, i64>(6)? as u32,
            remaining: r.get::<_, i64>(7)? as u32,
            summary: r.get(8)?,
        })
    })
    .ok()?;
    rows.next().transpose().ok().flatten()
}

// ─────────────────────────────────────────────────────────────────────────────
// Self-analysis & never-stop exploration
// ─────────────────────────────────────────────────────────────────────────────

/// Autonomous seeding: read failures/errors/leftover work and turn them into concrete jobs.
/// This is how the engine finds its *own* next task instead of waiting for manual input.
/// Record which cycle created a job (#98 provenance; '' = manual, untouched).
fn stamp_job_cycle(conn: &Connection, job_id: &str, cycle_id: &str) {
    if !cycle_id.is_empty() {
        let _ = conn.execute("UPDATE night_queue SET cycle_id=?1 WHERE id=?2", params![cycle_id, job_id]);
    }
}

pub fn seed_self_analysis(state: &Arc<AppState>, cycle_id: &str) -> Result<u32, String> {
    let conn = state.store.lock();
    ensure_schema(&conn)?;
    // Backlog fuse (audit 2026-12-29): never seed while the owner already has a pile
    // of validated proposals to review (unbounded seeding produced 751 stale ones).
    if count_by_status(&conn).get("validated_awaiting_approval").copied().unwrap_or(0) >= 10 {
        return Ok(0);
    }
    // Dedup: same title already queued/running/awaiting -> do not enqueue again
    // (activity failures persist, so this used to refile identical investigations).
    // Normalised-title dedup (#37): digit runs collapse, so
    // "Investigate failure: X 1042" and "…X 987" are the same pending seed.
    let title_pending = |conn: &Connection, title: &str| -> bool {
        let norm = |s: &str| -> String {
            let low = s.to_lowercase();
            let mut out = String::new();
            let mut prev_digit = false;
            for c in low.chars() {
                let d = c.is_ascii_digit();
                if d && prev_digit {
                    continue;
                }
                prev_digit = d;
                if d {
                    out.push('#');
                } else {
                    out.push(c);
                }
            }
            out.split_whitespace().collect::<Vec<_>>().join(" ")
        };
        let want = norm(title);
        if let Ok(mut stmt) = conn.prepare(
            "SELECT title FROM night_queue WHERE status IN ('queued','running','validated_awaiting_approval') LIMIT 1000",
        ) {
            if let Ok(rows) = stmt.query_map([], |r| r.get::<_, String>(0)) {
                for t in rows.flatten() {
                    if norm(&t) == want {
                        return true;
                    }
                }
            }
        }
        false
    };
    // Fingerprint dedup (#36): same normalised objective already active -> skip
    // (enqueue stays permissive for forge/tests; the seed is the loop source).
    let objective_pending = |conn: &Connection, objective: &str| -> bool {
        let fp = objective_fingerprint(objective);
        if let Ok(mut stmt) = conn.prepare(
            "SELECT objective FROM night_queue WHERE status IN ('queued','running','validated_awaiting_approval') LIMIT 1000",
        ) {
            if let Ok(rows) = stmt.query_map([], |r| r.get::<_, String>(0)) {
                for o in rows.flatten() {
                    if objective_fingerprint(&o) == fp {
                        return true;
                    }
                }
            }
        }
        false
    };
    let mut added = 0u32;
    // Failures recorded in the activity log -> find the bug.
    if let Ok(mut stmt) = conn.prepare(
        "SELECT title FROM activity WHERE status='error' OR kind LIKE '%.error' OR title LIKE '%failed%' ORDER BY created_at DESC LIMIT 10",
    ) {
        if let Ok(rows) = stmt.query_map([], |r| r.get::<_, String>(0)) {
            for t in rows.flatten() {
                let title = format!("Investigate failure: {t}");
                let objective = format!("A failure was recorded: '{t}'. Reproduce the cause and propose a fix.");
                if title_pending(&conn, &title) || objective_pending(&conn, &objective) {
                    continue;
                }
                if let Ok(created) = enqueue(&conn, &title, "find_bug", &objective, 6, None) {
                    stamp_job_cycle(&conn, &created.id, cycle_id);
                    added += 1;
                }
            }
        }
    }
    // No recent dreaming -> consolidate memory.
    let dreamed = conn
        .prepare("SELECT COUNT(*) FROM night_cycles")
        .ok()
        .and_then(|mut s| s.query_row([], |r| r.get::<_, i64>(0)).ok())
        .unwrap_or(0);
    if dreamed == 0 && !title_pending(&conn, "Consolidate memory & knowledge graph") {
        let _ = enqueue(
            &conn,
            "Consolidate memory & knowledge graph",
            "consolidate",
            "Run the deterministic dreaming pass: merge duplicate memories, resolve contradictory graph edges, and promote a few verified facts.",
            4,
            None,
        );
        added += 1;
    }
    // Always keep at least one research frontier open — but only one (dedup above).
    if !title_pending(&conn, "Research an emerging agent architecture") {
        let _ = enqueue(
            &conn,
            "Research an emerging agent architecture",
            "research",
            "Survey one recent (2025-2026) autonomous-agent architecture (e.g. Temporal durable execution, Graphiti temporal KG, Hermes procedural learning) and extract one reusable idea for Jarvis.",
            3,
            None,
        );
        added += 1;
    }
    Ok(added)
}

/// When the queue runs low, keep momentum by exploring a new dimension (never stops).
fn enqueue_next_exploration(state: &Arc<AppState>, cycle_id: &str) -> Result<u32, String> {
    // `setting()`/`set_setting()` lock the store internally: touch them BEFORE taking our own guard.
    let idx = state
        .setting("night_engine.explore_idx")
        .and_then(|s| s.parse::<usize>().ok())
        .unwrap_or(0);
    let dim = EXPLORE_DIMENSIONS[idx % EXPLORE_DIMENSIONS.len()];
    let _ = state.set_setting(
        "night_engine.explore_idx",
        &((idx + 1) % EXPLORE_DIMENSIONS.len()).to_string(),
    );
    let conn = state.store.lock();
    ensure_schema(&conn)?;
    // Backlog fuse (audit 2026-12-29): the old gate counted only 'queued' rows, so
    // validated proposals piled up unbounded (752 in one night) while seeding went on.
    // Count everything awaiting a worker OR the owner, and stop seeding entirely once
    // the approval backlog is already large.
    let counts = count_by_status(&conn);
    let awaiting = counts.get("validated_awaiting_approval").copied().unwrap_or(0);
    if awaiting >= 10 {
        return Ok(0);
    }
    let queued = counts.get("queued").copied().unwrap_or(0);
    if queued + awaiting >= 3 {
        return Ok(0);
    }
    // Yield circuit-breaker (#25): 20 terminal outcomes with ZERO validations means
    // the engine is burning quota for nothing — stop seeding new work until the
    // owner looks. In-flight queued work still drains; only fresh seeding pauses.
    // Logged at most once per hour (activity throttle).
    let (yv, yt) = recent_yield(&conn);
    if yt >= 20 && yv == 0 {
        let last_log: i64 = conn
            .query_row("SELECT IFNULL(MAX(created_at),0) FROM activity WHERE kind='night.yield_breaker'", [], |r| r.get(0))
            .unwrap_or(0);
        if now() - last_log > 3_600_000 {
            log_activity(
                &conn,
                "night.yield_breaker",
                "engine",
                "Yield breaker tripped: 20 terminal jobs, 0 validations — seeding paused",
                &format!("validated={yv} terminal={yt}"),
                "high",
                "error",
                None,
            );
        }
        return Ok(0);
    }
    match enqueue(
        &conn,
        &format!("Explore: {dim}"),
        "explore",
        &format!("Examine the {dim} dimension of the Jarvis crate and propose one concrete, safe improvement with a rationale."),
        2,
        None,
    ) {
        Ok(created) => {
            stamp_job_cycle(&conn, &created.id, cycle_id);
            Ok(1)
        }
        Err(_) => Ok(0),
    }
}

// ─────────────────────────────────────────────────────────────────────────────
// Procedural learning (Hermes-style): detect repeated tool patterns -> skill candidates
// ─────────────────────────────────────────────────────────────────────────────

pub fn record_trace(state: &Arc<AppState>, session_id: &str, tools: &[String]) -> Result<(), String> {
    if tools.len() < 3 {
        return Ok(()); // too short to be a pattern
    }
    let mut sorted = tools.to_vec();
    sorted.sort();
    let fingerprint = sorted.join(">");
    let conn = state.store.lock();
    ensure_schema(&conn)?;
    conn.execute(
        "INSERT INTO night_skill_traces(id, session_id, fingerprint, tool_count, at) VALUES(?1,?2,?3,?4,?5)",
        params![new_id("tr"), session_id, fingerprint, tools.len() as i64, now()],
    )
    .map_err(|e| e.to_string())?;
    Ok(())
}

/// Return fingerprints seen >= `threshold` times (candidate skills), gated for owner approval.
pub fn scan_skill_candidates(state: &Arc<AppState>, threshold: u32) -> Result<Vec<Value>, String> {
    let conn = state.store.lock();
    ensure_schema(&conn)?;
    let mut stmt = conn
        .prepare(
            "SELECT fingerprint, COUNT(*) AS n, MAX(at) AS last_at FROM night_skill_traces GROUP BY fingerprint HAVING n >= ?1 ORDER BY n DESC LIMIT 20",
        )
        .map_err(|e| e.to_string())?;
    let rows = stmt
        .query_map(params![threshold as i64], |r| {
            Ok(json!({
                "fingerprint": r.get::<_, String>(0)?,
                "repetitions": r.get::<_, i64>(1)?,
                "last_at": r.get::<_, i64>(2)?,
                "gated": true,
            }))
        })
        .map_err(|e| e.to_string())?;
    let mut out = Vec::new();
    for r in rows {
        out.push(r.map_err(|e| e.to_string())?);
    }
    Ok(out)
}

/// Turn a validated improvement into a reusable skill, but only when the owner opted in
/// (`night_engine.auto_skill = on`); otherwise it is only recorded as a proposal (no junk-drawer).
fn maybe_write_skill(state: &Arc<AppState>, job: &Job, output: &str) {
    if state.setting("night_engine.auto_skill").as_deref() != Some("on") {
        return;
    }
    if !matches!(job.kind.as_str(), "consolidate" | "self_analyze" | "quality" | "improve_code" | "refactor") {
        return;
    }
    if !output.contains("##") && !output.contains("```") && !output.contains("1.") {
        return; // not a clear procedure
    }
    // Confidence gate (#24): a reusable procedure documents several steps —
    // a single heading or a stub does not earn a skill slot.
    let sections = output.matches("\n## ").count() + output.starts_with("## ") as usize;
    if sections < 2 || output.chars().count() < 400 {
        return;
    }
    let skill = skills::Skill::draft(
        &format!("night:{}", job.kind),
        &format!("Derived from night job '{}'", job.title),
        &format!("# {}\n\n{}\n\n## Verification\nValidate before reuse; this skill was auto-distilled by the Night Engine.", job.title, output),
    );
    let _ = state.skills.save(&skill);
}

// ─────────────────────────────────────────────────────────────────────────────
// Deterministic dreaming / consolidation (Anthropic + Graphiti grounding)
// ─────────────────────────────────────────────────────────────────────────────

#[allow(dead_code)] // invalid_at is loaded for completeness / future bi-temporal queries
struct Rel {
    id: String,
    from_id: String,
    to_id: String,
    relation: String,
    valid_at: i64,
    invalid_at: Option<i64>,
}

fn load_relations(conn: &Connection) -> Result<Vec<Rel>, String> {
    let mut stmt = conn
        .prepare("SELECT id, from_id, to_id, relation, valid_at, invalid_at FROM graph_relations WHERE invalid_at IS NULL")
        .map_err(|e| e.to_string())?;
    let rows = stmt
        .query_map([], |r| {
            Ok(Rel {
                id: r.get(0)?,
                from_id: r.get(1)?,
                to_id: r.get(2)?,
                relation: r.get(3)?,
                valid_at: r.get(4)?,
                invalid_at: r.get(5)?,
            })
        })
        .map_err(|e| e.to_string())?;
    let mut out = Vec::new();
    for r in rows {
        out.push(r.map_err(|e| e.to_string())?);
    }
    Ok(out)
}

/// Could `b` plausibly *replace* `a`? Same two entities (any direction), or one shared entity with
/// the same relation (a rename/port). Mirrors Graphiti but fixes issue #1728 (no collateral
/// retirement of unrelated facts).
#[allow(dead_code)] // used by the dream-proposal design notes; not wired into the current proposer
fn could_replace(a: &Rel, b: &Rel) -> bool {
    let unordered_same = (a.from_id == b.from_id && a.to_id == b.to_id)
        || (a.from_id == b.to_id && a.to_id == b.from_id);
    let shared = a.from_id == b.from_id || a.from_id == b.to_id || a.to_id == b.from_id || a.to_id == b.to_id;
    unordered_same || shared
}

/// Close (never delete) the older of two contradictory, overlapping, replaceable edges.
/// Propose (never apply) closing the older edge of every contradicting pair. Returns the number of
/// NEW proposals; graph_relations is not modified here (sacred rule: human validation first).
pub fn propose_graph_contradictions(conn: &Connection) -> Result<u32, String> {
    // The graph module creates `graph_relations` lazily; never assume it exists here.
    let _ = conn.execute_batch(
        "CREATE TABLE IF NOT EXISTS graph_relations(
            id TEXT PRIMARY KEY,
            from_id TEXT NOT NULL,
            to_id TEXT NOT NULL,
            relation TEXT NOT NULL,
            valid_at INTEGER NOT NULL,
            invalid_at INTEGER,
            source TEXT NOT NULL DEFAULT 'user'
        );",
    );
    let rels = load_relations(conn)?;
    // Candidate pairs by hashing instead of the historical O(n^2) double loop: only
    // pairs sharing BOTH relation and an endpoint can ever contradict. Pairs are
    // collected, deduped and sorted by (i, j), then played in the exact order the
    // old loop used — closures, timestamps and the resolved count are identical.
    let mut by_rel_entity: HashMap<(&str, &str), Vec<usize>> = HashMap::new();
    for (i, r) in rels.iter().enumerate() {
        by_rel_entity.entry((r.relation.as_str(), r.from_id.as_str())).or_default().push(i);
        if r.to_id != r.from_id {
            by_rel_entity.entry((r.relation.as_str(), r.to_id.as_str())).or_default().push(i);
        }
    }
    let mut pair_set: std::collections::HashSet<(usize, usize)> = std::collections::HashSet::new();
    for idxs in by_rel_entity.values() {
        for a in 0..idxs.len() {
            for b in (a + 1)..idxs.len() {
                pair_set.insert((idxs[a].min(idxs[b]), idxs[a].max(idxs[b])));
            }
        }
    }
    let mut ordered: Vec<(usize, usize)> = pair_set.into_iter().collect();
    ordered.sort_unstable();
    let mut resolved = 0u32;
    for (i, j) in ordered {
        let a = &rels[i];
        let b = &rels[j];
        let unordered_same = (a.from_id == b.from_id && a.to_id == b.to_id)
            || (a.from_id == b.to_id && a.to_id == b.from_id);
        if unordered_same {
            continue; // exact duplicate, not a contradiction
        }
        // Shared endpoint + same relation are guaranteed by construction (the #1728
        // unrelated-fact guard). Proposal: close the older edge at the newer fact's valid_at.
        let (older, newer) = if a.valid_at <= b.valid_at { (a, b) } else { (b, a) };
        let payload = json!({ "older_id": older.id, "newer_id": newer.id, "close_at": newer.valid_at });
        let target = format!("{}>{}", older.id, newer.id);
        let inserted = conn
            .execute(
                "INSERT OR IGNORE INTO dream_proposals(id, kind, target, payload, status, created_at)
                 VALUES(?1, 'graph_contradiction', ?2, ?3, 'pending', ?4)",
                params![new_id("dp"), target, payload.to_string(), now()],
            )
            .map_err(|e| e.to_string())?;
        resolved += inserted as u32;
    }
    Ok(resolved)
}

/// Detect duplicate memory notes (deterministic; reports only — never deletes owner data).
pub fn detect_duplicate_memories(conn: &Connection) -> Result<u32, String> {
    let mut stmt = conn
        .prepare("SELECT id, text FROM memories ORDER BY created_at ASC")
        .map_err(|e| e.to_string())?;
    let rows = stmt
        .query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))
        .map_err(|e| e.to_string())?;
    let mut seen: HashMap<String, String> = HashMap::new();
    let mut dupes = 0u32;
    for row in rows.flatten() {
        let norm = row.1.to_lowercase().split_whitespace().collect::<Vec<_>>().join(" ");
        if let Some(orig) = seen.get(&norm) {
            let _ = orig;
            dupes += 1;
        } else {
            seen.insert(norm, row.0);
        }
    }
    Ok(dupes)
}

/// One deterministic dreaming pass: propose graph fixes, report memory dupes. Proposals wait for a
/// human decision (`decide_dream_proposal`); nothing is applied here.
pub fn consolidate_memory(state: &Arc<AppState>) -> Result<Value, String> {
    let conn = state.store.lock();
    ensure_schema(&conn)?;
    let proposed = propose_graph_contradictions(&conn)?;
    let dupes = detect_duplicate_memories(&conn)?;
    let pending: i64 = conn
        .query_row("SELECT COUNT(*) FROM dream_proposals WHERE status='pending'", [], |r| r.get(0))
        .unwrap_or(0);
    let report = json!({
        "proposed_new": proposed,
        "pending_proposals": pending,
        "duplicate_memories": dupes,
        "at": now(),
        "note": "contradictions are PROPOSED for human review, never applied; duplicates are reported, never removed",
    });
    drop(conn);
    // Forge: memory contradictions become reviewable issues (deduplicated, best-effort).
    if proposed > 0 || dupes > 0 {
        let _ = crate::forge::open_issue_for_memory_conflict(state, proposed, dupes);
    }
    let conn = state.store.lock();
    log_activity(
        &conn,
        "night.consolidate",
        "engine",
        "Dreaming pass completed",
        &report.to_string(),
        "low",
        "ok",
        None,
    );
    Ok(report)
}

/// Pending or decided dream proposals, newest first.
pub fn list_dream_proposals(conn: &Connection, status: &str, limit: usize) -> Result<Vec<Value>, String> {
    let mut stmt = conn
        .prepare("SELECT id, kind, target, payload, status, created_at, decided_at FROM dream_proposals WHERE status=?1 ORDER BY created_at DESC LIMIT ?2")
        .map_err(|e| e.to_string())?;
    let rows = stmt
        .query_map(params![status, limit as i64], |r| {
            let payload: String = r.get(3)?;
            Ok(json!({
                "id": r.get::<_, String>(0)?,
                "kind": r.get::<_, String>(1)?,
                "target": r.get::<_, String>(2)?,
                "payload": serde_json::from_str::<Value>(&payload).unwrap_or(Value::Null),
                "status": r.get::<_, String>(4)?,
                "created_at": r.get::<_, i64>(5)?,
                "decided_at": r.get::<_, Option<i64>>(6)?,
            }))
        })
        .map_err(|e| e.to_string())?;
    Ok(rows.flatten().collect())
}

/// The ONLY path from a dream proposal to a change in graph state: an explicit human decision.
/// A proposal is decided once; approving applies it, rejecting leaves the graph untouched.
pub fn decide_dream_proposal(conn: &Connection, id: &str, approve: bool) -> Result<Value, String> {
    let (kind, payload, status): (String, String, String) = conn
        .query_row(
            "SELECT kind, payload, status FROM dream_proposals WHERE id=?1",
            [id],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
        )
        .map_err(|_| format!("proposal not found: {id}"))?;
    if status != "pending" {
        return Err(format!("proposal already {status}"));
    }
    let mut applied = 0usize;
    if approve && kind == "graph_contradiction" {
        let p: Value = serde_json::from_str(&payload).map_err(|e| e.to_string())?;
        let older = p["older_id"].as_str().ok_or("bad payload: older_id")?;
        let close_at = p["close_at"].as_i64().ok_or("bad payload: close_at")?;
        applied = conn
            .execute(
                "UPDATE graph_relations SET invalid_at=?1 WHERE id=?2 AND invalid_at IS NULL",
                params![close_at, older],
            )
            .map_err(|e| e.to_string())?;
    }
    let new_status = if approve { "approved" } else { "rejected" };
    conn.execute(
        "UPDATE dream_proposals SET status=?1, decided_at=?2 WHERE id=?3 AND status='pending'",
        params![new_status, now(), id],
    )
    .map_err(|e| e.to_string())?;
    let result = json!({ "id": id, "status": new_status, "edges_closed": applied });
    log_activity(
        conn,
        "dream.decide",
        "owner",
        &format!("Dream proposal {new_status}"),
        &result.to_string(),
        if approve { "medium" } else { "low" },
        "ok",
        None,
    );
    Ok(result)
}

#[tauri::command]
pub fn night_proposals(state: tauri::State<'_, Arc<AppState>>, status: Option<String>) -> Result<Vec<Value>, String> {
    let conn = state.store.lock();
    ensure_schema(&conn)?;
    list_dream_proposals(&conn, status.as_deref().unwrap_or("pending"), 200)
}

#[tauri::command]
pub fn night_proposal_decide(state: tauri::State<'_, Arc<AppState>>, id: String, approve: bool) -> Result<Value, String> {
    let conn = state.store.lock();
    ensure_schema(&conn)?;
    decide_dream_proposal(&conn, &id, approve)
}

// ─────────────────────────────────────────────────────────────────────────────
// The orchestrator cycle
// ─────────────────────────────────────────────────────────────────────────────

async fn decide(
    state: &Arc<AppState>,
    model: &dyn Model,
    job: &Job,
    primary: &str,
    critic: Option<&str>,
    disagreement: bool,
) -> Decision {
    if needs_critique(&job.kind) {
        if let Some(c) = critic {
            if let Ok((text, pv, usage)) = model
                .ask(
                    Role::Orchestrator,
                    &decision_prompt(primary, c, &job.objective),
                    &[],
                )
                .await
            {
                record_usage(state, &job.id, &pv, "orchestrator", &usage);
                return apply_evidence_rule(parse_decision(&text, Some(!disagreement)));
            }
        }
    }
    apply_evidence_rule(parse_decision(primary, if critic.is_some() { Some(!disagreement) } else { None }))
}

#[allow(clippy::too_many_arguments)]
pub async fn run_cycle(
    state: &Arc<AppState>,
    model: &dyn Model,
    verifier: &dyn Verifier,
) -> Result<Cycle, String> {
    let started = now();
    let mut cycle = Cycle {
        id: new_id("cyc"),
        started_at: started,
        ..Default::default()
    };

    // 1) Recover interrupted work, then atomically claim the next job (durable resume;
    //    pool-safe — two workers can never claim the same row).
    let claimed = {
        let conn = state.store.lock();
        ensure_schema(&conn)?;
        recover(&conn)?;
        claim_next_job(&conn)?
    };
    let claimed = claimed.or_else(|| {
        let _ = seed_self_analysis(state, &cycle.id);
        let conn = state.store.lock();
        claim_next_job(&conn).ok().flatten()
    });
    let claimed = claimed.or_else(|| {
        let _ = enqueue_next_exploration(state, &cycle.id);
        let conn = state.store.lock();
        claim_next_job(&conn).ok().flatten()
    });
    let Some(mut job) = claimed else {
        let conn = state.store.lock();
        let counts = count_by_status(&conn);
        let counts_s: Vec<String> = counts.iter().map(|(k, v)| format!("{k}={v}")).collect();
        cycle.summary = format!("queue empty; nothing claimed ({})", counts_s.join(", ")).into();
        cycle.ended_at = now();
        let _ = insert_cycle(&conn, &cycle);
        return Ok(cycle);
    };
    job.status = "running".into();

    // 2) Checkpoint the entry stage, then release the lock before any await.
    {
        let conn = state.store.lock();
        set_checkpoint(&conn, &job.id, "claimed");
    }

    {
        let budget: i64 = state
            .setting("night_engine.job_token_budget")
            .and_then(|v| v.parse().ok())
            .unwrap_or(0);
        if budget > 0 && token_budget_exceeded(&job.id, state, budget) {
            let conn = state.store.lock();
            let result = json!({"stage": "token_budget", "budget": budget});
            let _ = set_status_full(&conn, &job.id, "failed", &result, None, "token-budget", job.attempts);
            cycle.summary = format!("Job '{}' stopped: cumulative token budget ({budget}) exhausted", job.title);
            cycle.ended_at = now();
            let _ = insert_cycle(&conn, &cycle);
            log_activity(&conn, "night.token_budget", "engine", &format!("Job '{}' token budget exhausted", job.title), &result.to_string(), "medium", "warn", Some(&job.id));
            return Ok(cycle);
        }
    }

    // 3) Primary work via the role's provider.
    let role = primary_role_of(&job.kind);
    let ctx = context_brief(state, &job.kind, &job.objective);
    let prompt = prompt_for(&job.kind, &job.objective, &ctx, &failure_hint(&job));
    let primary_result: Result<(String, String, crate::providers::ProviderUsage), String> = if job.kind == "team_run" {
        match crate::teamlab::run_team_text(state, &job.objective, "night-crew").await {
            Ok(out) => Ok((out.final_text, format!("team:{}", out.preset), crate::providers::ProviderUsage::default())),
            Err(e) => Err(e),
        }
    } else {
        model.ask(role, &prompt, &[]).await
    };
    let (primary, primary_provider, primary_usage) = match primary_result {
        Ok(v) => v,
        Err(e) => {
            // Provider failure must not poison-loop the same job forever: count the attempt,
            // requeue while budget remains (quota cooldown will route elsewhere), else fail it
            // terminally and open an investigation. The cycle itself still completes & records.
            let attempts = job.attempts + 1;
            let fsig = failure_signature("model-error", &e);
            let (floophit, fcount) = failure_outcome(&job, &fsig);
            let new_status = if floophit || attempts >= job.max_attempts { "failed" } else { "queued" };
            {
                let conn = state.store.lock();
                let result = json!({
                    "stage": "primary",
                    "error": e.clone(),
                    "role": format!("{:?}", role),
                });
                let _ = set_status_full(&conn, &job.id, new_status, &result, None, "model-error", attempts);
                record_failure_sig(&conn, &job.id, &fsig, fcount);
                if new_status == "failed" {
                    let _ = enqueue(
                        &conn,
                        &format!("Investigate failure of: {}", job.title),
                        "find_bug",
                        &format!("The job '{}' repeatedly failed at the model stage ({}). Find why and propose a fix.", job.title, e),
                        5,
                        Some(job.id.as_str()),
                    );
                }
                cycle.summary = format!("Job '{}' failed at model stage ({}) -> {} (attempt {}/{})", job.title, e, new_status, attempts, job.max_attempts);
                cycle.ended_at = now();
                let _ = insert_cycle(&conn, &cycle);
                log_activity(
                    &conn,
                    "night.cycle",
                    "engine",
                    &format!("Cycle on '{}' -> {}", job.title, new_status),
                    &result.to_string(),
                    "medium",
                    "warn",
                    Some(&job.id),
                );
            }
            return Ok(cycle);
        }
    };
    record_usage(state, &job.id, &primary_provider, role.name(), &primary_usage);

    {
        let conn = state.store.lock();
        set_checkpoint(&conn, &job.id, "primary_done");
        if cancel_requested(&conn, &job.id) {
            let result = json!({"stage": "primary_done", "cancelled": true});
            let _ = set_status_full(&conn, &job.id, "cancelled", &result, None, "cancelled", job.attempts);
            cycle.summary = format!("Job '{}' cancelled by owner after the primary stage", job.title);
            cycle.ended_at = now();
            let _ = insert_cycle(&conn, &cycle);
            log_activity(&conn, "night.cancel", "engine", &format!("Job '{}' cancelled", job.title), "cancel requested between stages", "medium", "warn", Some(&job.id));
            return Ok(cycle);
        }
    }

    // 4b) EARLY COMPILE GATE (patch-producing kinds only): prove the primary's diff
    // NOW, before burning critic + decider calls on output that cannot possibly
    // validate. A diff that fails to apply/compile stops the cycle in seconds
    // (warm shared cargo target) with the exact terminal handling of the late
    // gate; a passing verdict is reused at step 6 — verification runs ONCE total.
    let mut early_verification: Option<Verification> = None;
    if needs_critique(&job.kind) && crate::verifier::looks_like_diff(&primary) {
        let max_diff: usize = state
            .setting("night_engine.max_diff_bytes")
            .and_then(|v| v.parse().ok())
            .unwrap_or(200_000);
        let early = if patch_touches_assertions(&primary) {
            Verification {
                passed: false,
                method: "held-out".into(),
                log: "patch edits assertions inside test files — held-out guard (a patch must not judge its own homework)".into(),
            }
        } else if patch_too_large(&primary, max_diff) {
            Verification {
                passed: false,
                method: "oversized-diff".into(),
                log: format!("patch of {} bytes exceeds the {}-byte budget — split the change", primary.len(), max_diff),
            }
        } else {
            verifier.verify(&job, &primary).await.unwrap_or(Verification {
                passed: false,
                method: "error".into(),
                log: "verifier failed".into(),
            })
        };
        if !early.passed {
            let decision = Decision {
                why: "early compile gate: primary patch failed verification before critique".into(),
                problem_solved: false,
                better_architecture: None,
                new_bugs_risk: "unknown".into(),
                tests_cover: false,
                models_agree: None,
                perf_note: String::new(),
            };
            let attempts = job.attempts + 1;
            let fsig = failure_signature(&early.method, &early.log);
            let (floophit, fcount) = failure_outcome(&job, &fsig);
            let new_status = if floophit || attempts >= job.max_attempts { "failed" } else { "queued" };
            {
                let conn = state.store.lock();
                set_checkpoint(&conn, &job.id, "early_verify_done");
                let result = json!({
                    "stage": "early_verify",
                    "primary_provider": primary_provider.clone(),
                    "critic_provider": null,
                    "critic": null,
                    "disagreement": false,
                    "decision": decision.clone(),
                    "verification": early.clone(),
                });
                let _ = set_status_full(&conn, &job.id, new_status, &result, Some(&primary), &early.method, attempts);
                record_failure_sig(&conn, &job.id, &fsig, fcount);
                let _ = conn.execute(
                    "UPDATE night_queue SET provider_used=?1 WHERE id=?2",
                    params![primary_provider, job.id],
                );
                let _ = insert_decision(&conn, &job.id, &decision);
                if new_status == "failed" {
                    let _ = enqueue(
                        &conn,
                        &format!("Investigate failure of: {}", job.title),
                        "find_bug",
                        &format!("The job '{}' failed the early compile gate ({}). Find why and propose a fix.", job.title, early.method),
                        5,
                        Some(job.id.as_str()),
                    );
                }
                log_activity(
                    &conn,
                    "night.early_gate",
                    "engine",
                    &format!("Early gate rejected '{}' -> {}", job.title, new_status),
                    &early.log,
                    "medium",
                    "warn",
                    Some(&job.id),
                );
                cycle.jobs_done = 1;
                if job.kind == "find_bug" || job.kind == "security" {
                    cycle.bugs_found = 1;
                }
                if matches!(job.kind.as_str(), "improve_code" | "refactor" | "write_tests" | "quality" | "performance") {
                    cycle.improvements = 1;
                }
                cycle.remaining = queued_count(&conn);
                cycle.ended_at = now();
                cycle.summary = format!(
                    "Early gate REJECTED '{}' ({}) before critique -> {} (attempt {}/{})",
                    job.title, early.method, new_status, attempts, job.max_attempts
                );
                let _ = insert_cycle(&conn, &cycle);
            }
            if new_status == "failed" {
                let _ = crate::forge::open_issue_for_failure(state, &job, &early.method);
            }
            let _ = enqueue_next_exploration(state, &cycle.id);
            return Ok(cycle);
        }
        early_verification = Some(early);
    }

    // 4) Independent cross-critique on a DIFFERENT provider.
    let (critic, critic_provider, disagreement) = if needs_critique(&job.kind) {
        let cprompt = critic_prompt(&primary, &job.objective);
        let cres = model
            .ask(Role::Critic, &cprompt, &[primary_provider.clone()])
            .await
            .unwrap_or_default();
        if cres.0.trim().is_empty() {
            (None, None, false) // critic unreachable: no verdict, not a disagreement
        } else {
            record_usage(state, &job.id, &cres.1, "critic", &cres.2);
            let dis = detect_disagreement(&primary, &cres.0);
            (Some(cres.0), Some(cres.1), dis)
        }
    } else {
        (None, None, false)
    };

    // 5) Arbitration / self-criticism (the 7-question loop).
    let decision = decide(state, model, &job, &primary, critic.as_deref(), disagreement).await;

    {
        let conn = state.store.lock();
        set_checkpoint(&conn, &job.id, "decide_done");
        if cancel_requested(&conn, &job.id) {
            let result = json!({"stage": "decide_done", "cancelled": true});
            let _ = set_status_full(&conn, &job.id, "cancelled", &result, None, "cancelled", job.attempts);
            cycle.summary = format!("Job '{}' cancelled by owner before verification", job.title);
            cycle.ended_at = now();
            let _ = insert_cycle(&conn, &cycle);
            log_activity(&conn, "night.cancel", "engine", &format!("Job '{}' cancelled", job.title), "cancel requested before verify", "medium", "warn", Some(&job.id));
            return Ok(cycle);
        }
    }

    // Read-only mode (#44): research stays active (primary + critic + decision
    // already ran) but nothing is written — no worktree verification, no Forge
    // PR, no skill. The proposal waits for the owner exactly as produced.
    if state.setting("night_engine.readonly").as_deref() == Some("on") {
        let conn = state.store.lock();
        set_checkpoint(&conn, &job.id, "readonly_done");
        let result = json!({
            "stage": "readonly",
            "primary_provider": primary_provider.clone(),
            "critic_provider": critic_provider,
            "critic": critic,
            "disagreement": disagreement,
            "decision": decision.clone(),
            "verification": null,
        });
        let _ = set_status_full(&conn, &job.id, "validated_awaiting_approval", &result, Some(&primary), "readonly-skip", job.attempts);
        let _ = insert_decision(&conn, &job.id, &decision);
        cycle.summary = format!("Job '{}' recorded read-only (no verification, no PR)", job.title);
        cycle.ended_at = now();
        let _ = insert_cycle(&conn, &cycle);
        log_activity(&conn, "night.readonly", "engine", &format!("Job '{}' recorded in read-only mode", job.title), "verification and Forge skipped", "low", "ok", Some(&job.id));
        return Ok(cycle);
    }

    // 6) Verification gate (isolated; never auto-merges). A passing early-gate
    // verdict on this exact primary output stands — no second cargo run.
    let verification = match early_verification {
        Some(v) => v,
        None => verifier
            .verify(&job, &primary)
            .await
            .unwrap_or(Verification {
                passed: false,
                method: "error".into(),
                log: "verifier failed".into(),
            }),
    };

    // 7) Transition + never-stop logic.
    let attempts = job.attempts + 1;
    let mut failure_sig_info: Option<(String, u32)> = None;
    let new_status: &str;
    if verification.passed {
        new_status = "validated_awaiting_approval";
        maybe_write_skill(state, &job, &primary);
    } else {
        let sig = failure_signature(&verification.method, &verification.log);
        let (loop_hit, sig_count) = failure_outcome(&job, &sig);
        failure_sig_info = Some((sig, sig_count));
        if !loop_hit && attempts < job.max_attempts {
            new_status = "queued"; // retry (likely a different provider via quota cooldown)
        } else {
            new_status = "failed";
            // Open a follow-up investigation rather than stopping.
            let conn = state.store.lock();
            let _ = enqueue(
                &conn,
                &format!("Investigate failure of: {}", job.title),
                "find_bug",
                &format!("The job '{}' failed verification ({}). Find why and propose a fix.", job.title, verification.method),
                5,
                Some(job.id.as_str()),
            );
        }
    }

    // Persist everything.
    {
        let conn = state.store.lock();
        let result = json!({
            "primary_provider": primary_provider.clone(),
            "critic_provider": critic_provider.clone(),
            "critic": critic.as_deref(),
            "disagreement": disagreement,
            "decision": decision.clone(),
            "verification": verification.clone(),
        });
        set_status_full(&conn, &job.id, new_status, &result, Some(&primary), &verification.method, attempts)?;
        if let Some((sig, count)) = &failure_sig_info {
            record_failure_sig(&conn, &job.id, sig, *count);
        }
        // Record which providers actually did the work (critic is a DIFFERENT provider by design).
        let _ = conn.execute(
            "UPDATE night_queue SET provider_used=?1, critic_provider=?2 WHERE id=?3",
            params![primary_provider, critic_provider.as_deref(), job.id],
        );
        insert_decision(&conn, &job.id, &decision)?;
        log_activity(
            &conn,
            "night.cycle",
            "engine",
            &format!("Cycle on '{}' -> {}", job.title, new_status),
            &result.to_string(),
            if verification.passed { "low" } else { "medium" },
            if verification.passed { "ok" } else { "warn" },
            Some(&job.id),
        );
    }

    // Forge: validated work becomes a reviewable PR; terminal failure becomes an issue.
    // Best-effort by design: the night cycle must never die because the forge hiccuped.
    if verification.passed {
        // Audit 2026-12-29: explore/research/team_run outputs are analysis or report
        // text, not diffs — a PR per validated job flooded Forge with 751 junk PRs in
        // one night. Only code-shaped kinds become PRs; the rest stay queue proposals
        // until the owner integrates them deliberately.
        if !matches!(job.kind.as_str(), "explore" | "research" | "team_run") {
            let _ = crate::forge::open_pr_for_job(state, &job, &primary, &primary_provider, critic_provider.as_deref());
        }
    } else if new_status == "failed" {
        let _ = crate::forge::open_issue_for_failure(state, &job, &verification.method);
    }

    // 8) Keep the engine alive: ensure there is always more to do.
    let _ = enqueue_next_exploration(state, &cycle.id);

    // 9) Build the cycle summary.
    cycle.jobs_done = 1;
    if job.kind == "find_bug" || job.kind == "security" {
        cycle.bugs_found = 1;
    }
    if matches!(job.kind.as_str(), "improve_code" | "refactor" | "write_tests" | "quality" | "performance") {
        cycle.improvements = 1;
    }
    if disagreement {
        cycle.disagreements = 1;
    }
    {
        let conn = state.store.lock();
        cycle.remaining = queued_count(&conn);
    }
    cycle.summary = format!(
        "Ran '{}' as {} via {}; critic={}; disagreement={}; verification={} ({}) -> {}",
        job.title,
        job.kind,
        primary_provider,
        critic_provider.unwrap_or_else(|| "none".into()),
        disagreement,
        verification.method,
        if verification.passed { "passed" } else { "failed" },
        new_status
    );
    cycle.ended_at = now();
    {
        let conn = state.store.lock();
        let _ = insert_cycle(&conn, &cycle);
    }
    Ok(cycle)
}

// ─────────────────────────────────────────────────────────────────────────────
// Reporting & control
// ─────────────────────────────────────────────────────────────────────────────

pub fn report(state: &Arc<AppState>) -> Result<Value, String> {
    let conn = state.store.lock();
    ensure_schema(&conn)?;
    let counts = count_by_status(&conn);
    let last = last_cycle(&conn);
    let validated: Vec<Value> = list_queue(&conn, 200)?
        .into_iter()
        .filter(|j| j.status == "validated_awaiting_approval")
        .map(|j| j.to_json())
        .collect();
    let remaining: Vec<Value> = list_queue(&conn, 200)?
        .into_iter()
        .filter(|j| j.status == "queued" || j.status == "running")
        .map(|j| j.to_json())
        .collect();
    Ok(json!({
        "counts_by_status": counts,
        "validated_awaiting_approval": validated,
        "remaining_work": remaining,
        "last_cycle": last,
        "at": now(),
    }))
}

pub fn roles_info() -> Value {
    let mut roles = serde_json::Map::new();
    for r in [
        Role::Architect,
        Role::Researcher,
        Role::Critic,
        Role::Implementer,
        Role::Verifier,
        Role::Orchestrator,
    ] {
        roles.insert(r.name().to_string(), json!(role_candidates(r)));
    }
    json!({
        "roles": roles,
        "note": "the critic role always excludes the implementer's provider, forcing a genuinely different model to disagree",
        "protected": PROTECTED,
    })
}

pub fn status_json(state: &Arc<AppState>) -> Value {
    // Read settings BEFORE locking the store: `setting()` locks it internally (non-reentrant).
    let enabled = state.setting("night_engine.enabled").as_deref() == Some("on");
    let readonly = state.setting("night_engine.readonly").as_deref() == Some("on");
    let running = state
        .runs
        .lock()
        .map(|r| r.get("night_engine").map(|t| !t.is_cancelled()).unwrap_or(false))
        .unwrap_or(false);
    let workers = worker_count(state);
    let conn = state.store.lock();
    let _ = ensure_schema(&conn);
    let counts = count_by_status(&conn);
    let (yield_validated, yield_terminal) = recent_yield(&conn);
    let db_errors_24h: i64 = conn
        .query_row("SELECT COUNT(*) FROM activity WHERE kind='db.error' AND created_at > ?1", params![now() - 86_400_000], |r| r.get(0))
        .unwrap_or(0);
    json!({
        "enabled": enabled,
        "yield_validated": yield_validated,
        "yield_terminal20": yield_terminal,
        "yield_breaker_tripped": yield_terminal >= 20 && yield_validated == 0,
        "running": running,
        "counts_by_status": counts,
        "prompt_version": PROMPT_VERSION,
        "readonly": readonly,
        "db_errors_24h": db_errors_24h,
        "workers": workers,
        "last_cycle": last_cycle(&conn),
        "at": now(),
    })
}

/// Owner approves & records integration. The engine NEVER writes to stable source itself; this only
/// flips the status and returns the recorded patch / worktree so the owner can apply it deliberately.
pub fn integrate(state: &Arc<AppState>, id: &str) -> Result<Value, String> {
    let conn = state.store.lock();
    ensure_schema(&conn)?;
    let job = get_job(&conn, id)?;
    if job.status != "validated_awaiting_approval" {
        return Err(format!("job {} is not awaiting approval (status: {})", id, job.status));
    }
    conn.execute(
        "UPDATE night_queue SET status='integrated', updated_at=?1 WHERE id=?2",
        params![now(), id],
    )
    .map_err(|e| e.to_string())?;
    log_activity(
        &conn,
        "night.integrate",
        "owner",
        &format!("Integrated improvement: {}", job.title),
        &job.result.to_string(),
        "high",
        "ok",
        Some(id),
    );
    Ok(json!({
        "ok": true,
        "id": id,
        "proposed_patch": job.proposed_patch,
        "note": "apply the recorded proposed_patch / merge the night/<id> worktree, then rebuild",
    }))
}

/// Delete a night job from the queue (owner action). Refuses to delete a job that is
/// currently running — stop the engine or let the cycle finish first. Decisions stay in
/// the journal (they are the audit trail); only the queue row is removed.
pub fn delete_job(state: &Arc<AppState>, id: &str) -> Result<Value, String> {
    let conn = state.store.lock();
    ensure_schema(&conn)?;
    let job = get_job(&conn, id)?;
    if job.status == "running" {
        return Err("job is currently running; stop the engine or wait for the cycle to finish".into());
    }
    conn.execute("DELETE FROM night_queue WHERE id=?1", params![id])
        .map_err(|e| e.to_string())?;
    log_activity(
        &conn,
        "night.delete",
        "owner",
        &format!("Deleted night job: {}", job.title),
        &job.result.to_string(),
        "low",
        "ok",
        Some(id),
    );
    Ok(json!({ "ok": true, "deleted": id, "title": job.title, "status_was": job.status }))
}

/// Full provider pool snapshot for the UI: every registered preset (all of them, not just
/// the ones the router currently prefers) with its model, keyless flag, today's quota use,
/// cooldown and the roles that may route to it. This is what makes the pool visible at a glance.
pub fn provider_pool(state: &Arc<AppState>) -> Result<Value, String> {
    // provider_key() locks the store internally — call it before taking our own guard.
    let has_key = state.provider_key().is_some();
    let conn = state.store.lock();
    ensure_schema(&conn)?;
    let quotas = load_quotas(&conn);
    let now_ms = now();
    let all_roles = [
        Role::Architect, Role::Researcher, Role::Critic,
        Role::Implementer, Role::Verifier, Role::Orchestrator,
    ];
    let mut providers = Vec::new();
    for preset in crate::providers::PRESETS.iter() {
        let q = quotas.get(preset.id);
        let used = q.map(|x| x.used_today).unwrap_or(0);
        let cooldown_until = q.map(|x| x.cooldown_until_ms).unwrap_or(0);
        let roles: Vec<&str> = all_roles
            .iter()
            .filter(|r| role_candidates(**r).contains(&preset.id))
            .map(|r| r.name())
            .collect();
        providers.push(json!({
            "id": preset.id,
            "name": preset.name,
            "model": preset.model,
            "keyless": preset.keyless,
            "kind": preset.kind,
            "needs_key": !preset.keyless && !has_key,
            "used_today": used,
            "daily_limit": daily_limit(preset.id),
            "cooldown_remaining_ms": (cooldown_until - now_ms).max(0),
            "last_status": q.map(|x| x.last_status.clone()).unwrap_or_else(|| "ready".into()),
            "roles": roles,
        }));
    }
    Ok(json!({
        "providers": providers,
        "has_api_key": has_key,
        "total": providers.len(),
        "at": now_ms,
    }))
}

// ─────────────────────────────────────────────────────────────────────────────
// Always-on loop (durable, resumable, cancellable)
// ─────────────────────────────────────────────────────────────────────────────

/// Spawn the background loop exactly once. Safe to call repeatedly (check-and-insert is atomic
/// under the runs lock, so a restart + a manual start cannot spawn two loops).
pub fn ensure_running(state: Arc<AppState>) {
    // Only spawn when enabled (checked here so the startup hook in `run()` stays a harmless
    // no-op while the owner has left the engine off; `night_engine_start` sets the flag first).
    if state.setting("night_engine.enabled").as_deref() != Some("on") {
        return;
    }
    let token = CancellationToken::new();
    let mut spawned = false;
    if let Ok(mut r) = state.runs.lock() {
        let alive = r.get("night_engine").map(|t| !t.is_cancelled()).unwrap_or(false);
        if !alive {
            r.insert("night_engine".to_string(), token.clone());
            spawned = true;
        }
    }
    if spawned {
        async_runtime::spawn(engine_loop(state, token));
    }
}

pub async fn engine_loop(state: Arc<AppState>, token: CancellationToken) {
    // A pool of workers, not a single heartbeat: each worker claims its own jobs (atomic
    // claim), so the engine scales from cautious (1) to parallel (up to 6) by setting.
    let workers = worker_count(&state);
    let mut handles = Vec::new();
    for index in 0..workers {
        let st = state.clone();
        let tok = token.clone();
        handles.push(async_runtime::spawn(async move {
            worker_loop(st, tok, index).await;
        }));
    }
    for handle in handles {
        let _ = handle.await;
    }
}

/// Daily-success budget (#83): once today's validations reach the configured
/// budget, workers idle like an exhausted quota instead of burning tokens for
/// more of the same. 0 (default) disables the brake.
fn daily_budget_ok(state: &Arc<AppState>) -> bool {
    let budget: i64 = state
        .setting("night_engine.daily_success_budget")
        .and_then(|v| v.parse().ok())
        .unwrap_or(0);
    if budget <= 0 {
        return true;
    }
    let conn = state.store.lock();
    let _ = ensure_schema(&conn);
    let day_start = now() - now().rem_euclid(86_400_000);
    let n: i64 = conn
        .query_row(
            "SELECT COUNT(*) FROM night_queue WHERE status IN ('validated_awaiting_approval','integrated') AND updated_at >= ?1",
            params![day_start],
            |r| r.get(0),
        )
        .unwrap_or(0);
    n < budget
}

async fn worker_loop(state: Arc<AppState>, token: CancellationToken, _index: usize) {
    let model = LiveModel { state: state.clone() };
    let verifier = RealVerifier { state: state.clone() };
    loop {
        if token.is_cancelled() {
            break;
        }
        let enabled = state.setting("night_engine.enabled").as_deref() == Some("on");
        if enabled && quotas_available(&state) && daily_budget_ok(&state) {
            let cycle_timeout = state
                .setting("night_engine.cycle_timeout_s")
                .and_then(|v| v.parse::<u64>().ok())
                .unwrap_or(900)
                .clamp(60, 3900);
            let _ = tokio::time::timeout(Duration::from_secs(cycle_timeout), run_cycle(&state, &model, &verifier)).await;
        }
        // When every provider is minute/day-exhausted, workers idle instead of claiming
        // jobs they cannot possibly run (quota backpressure).
        tokio::select! {
            _ = token.cancelled() => break,
            _ = tokio::time::sleep(Duration::from_secs(CYCLE_INTERVAL)) => {}
        }
    }
}

/// Parallel workers, 1 (cautious default) to 6. Read fresh at every engine start;
/// `night_set_workers` bounces the loop so a change applies immediately.
pub fn worker_count(state: &Arc<AppState>) -> usize {
    state
        .setting("night_workers")
        .and_then(|v| v.parse::<usize>().ok())
        .unwrap_or(1)
        .clamp(1, 6)
}

fn quotas_available(state: &Arc<AppState>) -> bool {
    let conn = state.store.lock();
    let quotas = load_quotas(&conn);
    let now_ms = crate::store::now();
    let current_minute = now_ms / 60_000;
    const ALL_PRESETS: &[&str] = &[
        "groq", "vireonix", "apisfreellm", "blockrun", "kilo", "aihorde", "grexlabs", "ovh",
        "vexa", "gcf", "llm7", "pollinations-text", "ollama",
    ];
    ALL_PRESETS.iter().any(|preset| match quotas.get(*preset) {
        None => true, // never used today: fresh quota, exactly like pick_provider assumes
        Some(q) => {
            let used_this_minute = if q.minute_window == current_minute {
                q.used_this_minute
            } else {
                0
            };
            q.cooldown_until_ms <= now_ms
                && q.used_today < daily_limit(preset)
                && used_this_minute < minute_limit(preset)
        }
    })
}

// ─────────────────────────────────────────────────────────────────────────────
// Tauri command surface
// ─────────────────────────────────────────────────────────────────────────────

#[tauri::command]
pub fn night_engine_status(state: tauri::State<'_, Arc<AppState>>) -> Result<Value, String> {
    Ok(status_json(state.inner()))
}

#[tauri::command]
pub async fn night_engine_start(state: tauri::State<'_, Arc<AppState>>) -> Result<Value, String> {
    state.set_setting("night_engine.enabled", "on")?;
    ensure_running(state.inner().clone());
    Ok(status_json(state.inner()))
}

#[tauri::command]
pub async fn night_engine_stop(state: tauri::State<'_, Arc<AppState>>) -> Result<Value, String> {
    state.set_setting("night_engine.enabled", "off")?;
    state.cancel_run("night_engine");
    Ok(status_json(state.inner()))
}

/// Set the worker pool size (1–6) and bounce the loop so it applies without a restart.
#[tauri::command]
pub async fn night_set_workers(
    state: tauri::State<'_, Arc<AppState>>,
    workers: i64,
) -> Result<Value, String> {
    let n = workers.clamp(1, 6) as usize;
    state.set_setting("night_workers", &n.to_string())?;
    state.cancel_run("night_engine");
    tokio::time::sleep(Duration::from_millis(300)).await;
    ensure_running(state.inner().clone());
    Ok(json!({"workers": n, "applied": true}))
}

/// Cancel a job: queued jobs die immediately; a running job is flagged and stops at the
/// next stage checkpoint (primary_done / decide_done) instead of being yanked mid-call.
#[tauri::command]
pub fn night_cancel_job(state: tauri::State<'_, Arc<AppState>>, id: String) -> Result<Value, String> {
    let conn = state.store.lock();
    ensure_schema(&conn)?;
    let job = get_job(&conn, &id)?;
    let (status, changed) = match job.status.as_str() {
        "queued" => {
            conn.execute(
                "UPDATE night_queue SET status='cancelled', cancel_requested=1, updated_at=?1 WHERE id=?2",
                params![now(), id],
            )
            .map_err(|e| e.to_string())?;
            ("cancelled".to_string(), true)
        }
        "running" => {
            conn.execute(
                "UPDATE night_queue SET cancel_requested=1, updated_at=?1 WHERE id=?2",
                params![now(), id],
            )
            .map_err(|e| e.to_string())?;
            ("running".to_string(), true)
        }
        other => (other.to_string(), false),
    };
    log_activity(
        &conn,
        "night.cancel",
        "owner",
        &format!("Job '{}' : annulation ({})", job.title, status),
        "",
        "medium",
        "warn",
        Some(&id),
    );
    Ok(json!({"id": id, "status": status, "changed": changed}))
}

/// Hierarchical decomposition: spawn child jobs under a parent. Children inherit a
/// priority just below the parent unless they carry their own.
#[tauri::command]
pub fn night_spawn_children(
    state: tauri::State<'_, Arc<AppState>>,
    parent_id: String,
    children: Value,
) -> Result<Value, String> {
    let items = children
        .as_array()
        .ok_or_else(|| "children doit être une liste".to_string())?;
    if items.is_empty() || items.len() > 12 {
        return Err("1 à 12 enfants par décomposition".to_string());
    }
    let conn = state.store.lock();
    ensure_schema(&conn)?;
    let parent = get_job(&conn, &parent_id)?;
    let mut ids = Vec::new();
    for item in items {
        let title = item.get("title").and_then(Value::as_str).unwrap_or("").trim().to_string();
        let kind = item.get("kind").and_then(Value::as_str).unwrap_or("explore").trim().to_string();
        let objective = item.get("objective").and_then(Value::as_str).unwrap_or("").trim().to_string();
        if title.is_empty() || objective.is_empty() {
            return Err("chaque enfant exige title et objective".to_string());
        }
        if !KINDS.contains(&kind.as_str()) {
            return Err(format!("kind inconnu : {kind}"));
        }
        let priority = item
            .get("priority")
            .and_then(Value::as_i64)
            .map(|p| p.clamp(0, 100) as i32)
            .unwrap_or((parent.priority - 1).max(0));
        let child = enqueue(&conn, &title, &kind, &objective, priority, Some(&parent_id))?;
        ids.push(child.id);
    }
    log_activity(
        &conn,
        "night.spawn_children",
        "owner",
        &format!("{} enfants sous '{}'", ids.len(), parent.title),
        "",
        "low",
        "ok",
        Some(&parent_id),
    );
    Ok(json!({"spawned": ids.len(), "ids": ids, "parentId": parent_id}))
}

#[tauri::command]
pub fn night_queue(state: tauri::State<'_, Arc<AppState>>, limit: Option<usize>) -> Result<Vec<Value>, String> {
    let conn = state.store.lock();
    let jobs = list_queue(&conn, limit.unwrap_or(100))?;
    Ok(jobs.into_iter().map(|j| j.to_json()).collect())
}

#[tauri::command]
pub fn night_enqueue_v2(
    state: tauri::State<'_, Arc<AppState>>,
    title: String,
    kind: String,
    objective: String,
    priority: Option<i32>,
) -> Result<Value, String> {
    if !KINDS.contains(&kind.as_str()) {
        return Err(format!("unknown job kind: {kind}"));
    }
    let conn = state.store.lock();
    let job = enqueue(&conn, &title, &kind, &objective, priority.unwrap_or(3), None)?;
    Ok(job.to_json())
}

#[tauri::command]
pub async fn night_cycle(state: tauri::State<'_, Arc<AppState>>) -> Result<Value, String> {
    let model = LiveModel {
        state: state.inner().clone(),
    };
    let verifier = RealVerifier {
        state: state.inner().clone(),
    };
    let cycle = run_cycle(state.inner(), &model, &verifier).await?;
    Ok(serde_json::to_value(&cycle).unwrap_or(Value::Null))
}

#[tauri::command]
pub fn night_decisions(state: tauri::State<'_, Arc<AppState>>, limit: Option<usize>) -> Result<Vec<Value>, String> {
    let conn = state.store.lock();
    list_decisions(&conn, limit.unwrap_or(50))
}

#[tauri::command]
pub fn night_report(state: tauri::State<'_, Arc<AppState>>) -> Result<Value, String> {
    report(state.inner())
}

#[tauri::command]
pub fn night_seed(state: tauri::State<'_, Arc<AppState>>) -> Result<Value, String> {
    let n = seed_self_analysis(state.inner(), "")?;
    Ok(json!({ "jobs_added": n }))
}

#[tauri::command]
pub fn night_roles(state: tauri::State<'_, Arc<AppState>>) -> Result<Value, String> {
    let _ = state;
    Ok(roles_info())
}

#[tauri::command]
pub fn night_recover(state: tauri::State<'_, Arc<AppState>>) -> Result<Value, String> {
    let conn = state.store.lock();
    let n = recover(&conn)?;
    Ok(json!({ "recovered": n }))
}

#[tauri::command]
pub fn night_integrate(state: tauri::State<'_, Arc<AppState>>, id: String) -> Result<Value, String> {
    integrate(state.inner(), &id)
}

#[tauri::command]
pub fn night_consolidate(state: tauri::State<'_, Arc<AppState>>) -> Result<Value, String> {
    consolidate_memory(state.inner())
}

#[tauri::command]
pub fn night_skillscan(state: tauri::State<'_, Arc<AppState>>, threshold: Option<u32>) -> Result<Value, String> {
    let cands = scan_skill_candidates(state.inner(), threshold.unwrap_or(3))?;
    Ok(json!({ "candidates": cands, "gated": true }))
}

#[tauri::command]
pub fn night_delete_job(state: tauri::State<'_, Arc<AppState>>, id: String) -> Result<Value, String> {
    delete_job(state.inner(), &id)
}

#[tauri::command]
pub fn night_provider_pool(state: tauri::State<'_, Arc<AppState>>) -> Result<Value, String> {
    provider_pool(state.inner())
}

// ─────────────────────────────────────────────────────────────────────────────
// Tests
// ─────────────────────────────────────────────────────────────────────────────

#[cfg(test)]
mod tests {
    use super::*;

    fn test_state() -> Arc<AppState> {
        let home = std::env::temp_dir().join(format!("jarvis-ne-{}-{}", std::process::id(), new_id("h")));
        AppState::new(home, Arc::new(|_, _| {})).unwrap()  // AppState::new already returns Arc<AppState>
    }

    #[test]
    fn tier_and_error_classification() {
        assert_eq!(classify_tier("Write Rust unit tests for edge cases"), Tier::Light);
        assert_eq!(classify_tier("Find a security weakness"), Tier::Flagship);
        assert_eq!(classify_tier("Implement the objective as a code change"), Tier::Mid);
        assert_eq!(classify_error("HTTP 429 rate limit exceeded"), "rate_limit");
        assert_eq!(classify_error("401 invalid_api_key"), "auth");
        assert_eq!(classify_error("request timed out after 300s"), "timeout");
        assert_eq!(classify_error("provider returned no text"), "empty");
        assert_eq!(classify_error("connection refused"), "network");
    }

    #[test]
    fn protected_policy_reads_diff_paths() {
        let bad = "--- a/crates/jarvis/src/lib.rs\n+++ b/crates/jarvis/src/lib.rs\n@@\n-x\n+y\n";
        assert!(touches_protected(bad));
        let secret_line = "--- a/src/memory.rs\n+++ b/src/memory.rs\n@@\n+let k = protect_secret(v);\n";
        assert!(touches_protected(secret_line));
        let clean = "--- a/src/memory.rs\n+++ b/src/memory.rs\n@@\n+let x = 1;\n";
        assert!(!touches_protected(clean));
        assert!(touches_protected("we should call protect_secret here")); // legacy prose rule
        assert!(patch_touches_assertions("+++ b/tests/it.rs\n@@\n+assert_eq!(x, 2);\n"));
        assert!(!patch_touches_assertions("+++ b/src/main.rs\n@@\n+assert!(ready);\n"));
    }

    #[test]
    fn objective_fingerprint_normalises_case_and_space() {
        let a = objective_fingerprint("Fix  the   LOGIN bug!");
        let b = objective_fingerprint("fix the login bug");
        assert_eq!(a, b);
        assert_ne!(a, objective_fingerprint("fix the logout bug"));
    }

    #[test]
    fn usage_is_recorded_and_priced() {
        let state = test_state();
        state.set_setting("night_engine.pricing", "{\"groq\":[0.1,0.3]}").unwrap();
        let u = crate::providers::ProviderUsage { prompt_tokens: 1000, completion_tokens: 500, total_tokens: 1500, estimated: false };
        record_usage(&state, "jobX", "groq", "implementer", &u);
        record_usage(&state, "jobX", "groq", "critic", &u);
        let s = usage_summary(&state);
        assert_eq!(s.get("tokens_today").and_then(|v| v.as_i64()).unwrap(), 3000);
        assert_eq!(s.get("calls_today").and_then(|v| v.as_i64()).unwrap(), 2);
        let cost = s.get("cost_usd_today").and_then(|v| v.as_f64()).unwrap();
        assert!(cost > 0.0, "priced cost should be computed, got {cost}");
        assert_eq!(s.get("cost_per_validation").and_then(|v| v.as_f64()), None);
    }

    #[test]
    fn recover_stamps_orphaned_claims() {
        let state = test_state();
        let conn = state.store.lock();
        ensure_schema(&conn).unwrap();
        let old = now() - 1_200_000;
        conn.execute("INSERT INTO night_queue(id,title,kind,objective,role,status,priority,attempts,max_attempts,created_at,updated_at,checkpoint_json,result_json) VALUES('xorph','t','explore','o','orchestrator','running',1,0,6,?,?,'{\"stage\":\"claimed\"}','null')", params![old, old]).unwrap();
        let _ = recover(&conn).unwrap();
        let job = get_job(&conn, "xorph").unwrap();
        assert!(job.checkpoint.to_string().contains("orphaned_recovered"), "checkpoint={}", job.checkpoint);
    }

    #[test]
    fn token_budget_and_diff_size_guards() {
        assert!(patch_too_large(&"x".repeat(300), 200));
        assert!(!patch_too_large(&"x".repeat(50), 200));
        assert!(!patch_too_large(&"x".repeat(1_000_000), 0), "0 disables the cap");
        let state = test_state();
        assert!(!token_budget_exceeded("jobZ", &state, 0));
        record_usage(&state, "jobZ", "groq", "implementer", &crate::providers::ProviderUsage { prompt_tokens: 100, completion_tokens: 50, total_tokens: 150, estimated: false });
        assert!(token_budget_exceeded("jobZ", &state, 100));
        assert!(!token_budget_exceeded("jobZ", &state, 200));
        assert!(daily_budget_ok(&state), "budget 0 (default) never brakes");
    }

    #[test]
    fn evidence_rule_downgrades_thin_verdicts() {
        let base = Decision { why: "x".into(), problem_solved: true, better_architecture: None, new_bugs_risk: "low".into(), tests_cover: false, models_agree: None, perf_note: String::new() };
        let d = apply_evidence_rule(base.clone());
        assert!(!d.problem_solved, "one-word why cannot claim problem_solved");
        let mut ok = base;
        ok.why = "corrige la course critique entre claim et update".into();
        assert!(apply_evidence_rule(ok).problem_solved);
    }

    #[test]
    fn response_cache_roundtrip_and_ttl() {
        let state = test_state();
        let key = response_cache_key(Role::Critic, "le meme prompt", &["groq".into()]);
        assert_eq!(key, response_cache_key(Role::Critic, "le meme prompt", &["groq".into()]));
        assert_ne!(key, response_cache_key(Role::Critic, "autre prompt", &[]));
        assert!(cache_lookup(&state, &key, 3600).is_none());
        cache_store(&state, &key, "kilo", "reponse cachee");
        let hit = cache_lookup(&state, &key, 3600).expect("fresh hit");
        assert_eq!(hit.0, "reponse cachee");
        assert_eq!(hit.1, "kilo");
        assert!(cache_lookup(&state, &key, -100).is_none(), "expired entry is a miss");
    }

    #[test]
    fn recover_fails_poison_orphans() {
        let state = test_state();
        let conn = state.store.lock();
        ensure_schema(&conn).unwrap();
        conn.execute("INSERT INTO night_queue(id,title,kind,objective,role,status,priority,attempts,max_attempts,created_at,updated_at,checkpoint_json,result_json) VALUES('xpois','t','explore','o','orchestrator','running',1,0,6,1,1,'{\"stage\":\"orphaned_recovered\"}','null')", []).unwrap();
        let _ = recover(&conn).unwrap();
        assert_eq!(get_job(&conn, "xpois").unwrap().status, "failed", "second orphaning = systematic timeout = terminal");
    }

    #[test]
    fn claim_expected_value_bonus_beats_raw_priority() {
        let state = test_state();
        let conn = state.store.lock();
        ensure_schema(&conn).unwrap();
        for i in 0..10 {
            let st = if i < 9 { "integrated" } else { "failed" };
            conn.execute("INSERT INTO night_queue(id,title,kind,objective,role,status,priority,attempts,max_attempts,created_at,updated_at,checkpoint_json,result_json) VALUES(?1,'t','winner','o','orchestrator',?2,1,0,6,1,1,'null','null')", params![format!("w{i}"), st]).unwrap();
        }
        enqueue(&conn, "winner job", "winner", "do winner things", 4, None).unwrap();
        enqueue(&conn, "loser job", "loser", "do loser things", 6, None).unwrap();
        let claimed = claim_next_job(&conn).unwrap().expect("a job is claimed");
        assert_eq!(claimed.title, "winner job", "proven kind (prio 4 + bonus 3) beats unproven prio 6");
    }

    #[test]
    fn routing_respects_exclude_and_key() {
        let state = test_state();
        // No key configured -> groq must be skipped.
        let p = pick_provider(&state, Role::Implementer, &[]).unwrap();
        assert_ne!(p, "groq");
        // Excluding every candidate must error.
        let all: Vec<String> = role_candidates(Role::Implementer).iter().map(|s| s.to_string()).collect();
        assert!(pick_provider(&state, Role::Implementer, &all).is_err());
    }

    #[test]
    fn provider_backoff_escalates_and_resets_on_success() {
        let state = test_state();
        {
            let conn = state.store.lock();
            ensure_schema(&conn).unwrap();
        }
        let read = |state: &Arc<AppState>| -> (u32, i64, i64) {
            let conn = state.store.lock();
            let q = load_quotas(&conn).get("kilo").cloned().expect("kilo quota");
            (q.consecutive_failures, q.cooldown_until_ms, q.last_success_ms)
        };
        bump_quota(&state, "kilo", false, None, "implementer");
        let (n1, cd1, _) = read(&state);
        assert_eq!(n1, 1);
        assert!(cd1 > now() + 550_000, "1er cooldown ~10 min, got {cd1}");
        bump_quota(&state, "kilo", false, None, "implementer");
        let (n2, cd2, _) = read(&state);
        assert_eq!(n2, 2);
        assert!(cd2 > cd1 + 550_000, "2e cooldown ~20 min (escalade persistée), got {cd2} vs {cd1}");
        bump_quota(&state, "kilo", true, None, "implementer");
        let (n3, cd3, ls3) = read(&state);
        assert_eq!(n3, 0, "succès = compteur d'échecs réinitialisé");
        assert_eq!(cd3, 0);
        assert!(ls3 > 0, "date du dernier succès mémorisée");
    }

    #[test]
    fn dead_provider_is_skipped_by_pick_provider() {
        let state = test_state();
        {
            let conn = state.store.lock();
            ensure_schema(&conn).unwrap();
            save_quota(
                &conn,
                &ProviderQuota {
                    preset: "vireonix".into(),
                    used_today: 0,
                    used_this_minute: 0,
                    minute_window: 0,
                    cooldown_until_ms: 0,
                    last_status: "error".into(),
                    consecutive_failures: 12,
                    last_success_ms: 0,
                    ok_total: 0,
                    fail_total: 0,
                },
            )
            .unwrap();
        }
        let p = pick_provider(&state, Role::Critic, &[]).unwrap();
        assert_ne!(p, "vireonix", "12 échecs sans jamais réussir = provider mort, on le saute");
    }

    #[test]
    fn quota_exhaustion_is_skipped() {
        let state = test_state();
        {
            let conn = state.store.lock();
            ensure_schema(&conn).unwrap();
            let q = ProviderQuota {
                preset: "ovh".into(),
                used_today: daily_limit("ovh"),
                used_this_minute: 0,
                minute_window: 0,
                cooldown_until_ms: 0,
                last_status: "ok".into(), consecutive_failures: 0, last_success_ms: 0,
                ok_total: 0, fail_total: 0,
            };
            save_quota(&conn, &q).unwrap();
        }
        // ovh is first in Architect candidates; it is exhausted, so we must get another.
        let p = pick_provider(&state, Role::Architect, &[]).unwrap();
        assert_ne!(p, "ovh");
    }

    #[test]
    fn minute_quota_is_checked_before_the_call() {
        let state = test_state();
        {
            let conn = state.store.lock();
            ensure_schema(&conn).unwrap();
            save_quota(
                &conn,
                &ProviderQuota {
                    preset: "vireonix".into(),
                    used_today: 0,
                    used_this_minute: minute_limit("vireonix"),
                    minute_window: now() / 60_000,
                    cooldown_until_ms: 0,
                    last_status: "ok".into(), consecutive_failures: 0, last_success_ms: 0,
                    ok_total: 0, fail_total: 0,
                },
            )
            .unwrap();
        }
        // vireonix is the Critic's first candidate: its minute budget is spent,
        // so pick_provider must move on WITHOUT calling it.
        let p = pick_provider(&state, Role::Critic, &[]).unwrap();
        assert_ne!(p, "vireonix");
    }

    #[test]
    fn stale_minute_window_does_not_block_after_rollover() {
        let state = test_state();
        {
            let conn = state.store.lock();
            ensure_schema(&conn).unwrap();
            save_quota(
                &conn,
                &ProviderQuota {
                    preset: "vireonix".into(),
                    used_today: 0,
                    used_this_minute: minute_limit("vireonix"),
                    minute_window: now() / 60_000 - 1,
                    cooldown_until_ms: 0,
                    last_status: "ok".into(), consecutive_failures: 0, last_success_ms: 0,
                    ok_total: 0, fail_total: 0,
                },
            )
            .unwrap();
        }
        let p = pick_provider(&state, Role::Critic, &[]).unwrap();
        assert_eq!(p, "vireonix", "la fenêtre minute précédente ne bloque plus");
    }

    #[test]
    fn bump_quota_counts_attempts_in_the_minute_window() {
        let state = test_state();
        {
            let conn = state.store.lock();
            ensure_schema(&conn).unwrap();
        }
        bump_quota(&state, "kilo", true, None, "implementer");
        bump_quota(&state, "kilo", false, None, "implementer"); // failed attempts count toward RPM too
        let q = {
            let conn = state.store.lock();
            load_quotas(&conn).get("kilo").cloned()
        }
        .expect("quota kilo");
        assert_eq!(q.used_this_minute, 2);
        assert_eq!(q.minute_window, now() / 60_000);
    }

    #[test]
    fn disagreement_detection_works() {
        assert!(detect_disagreement("impl: add bounds check", "REJECT: missing test for overflow"));
        assert!(!detect_disagreement(
            "use std::collections::HashMap for the cache",
            "the cache should use std::collections::HashMap for clarity"
        ));
    }

    #[tokio::test]
    async fn offline_cycle_validates_and_records() {
        let state = test_state();
        {
            let conn = state.store.lock();
            enqueue(&conn, "Harden parser", "improve_code", "add bounds check to parse()", 5, None).unwrap();
        }
        let model = FakeModel {
            answers: HashMap::from([
                ("implementer".into(), "```rust\nfn parse(s:&str)->u32{s.parse().unwrap_or(0)}\n```".into()),
                ("critic".into(), "ACCEPT: minimal and correct.".into()),
                (
                    "orchestrator".into(),
                    r#"{"why":"bounds","problem_solved":true,"better_architecture":null,"new_bugs_risk":"low","tests_cover":true,"models_agree":true,"perf_note":"ok"}"#.into(),
                ),
            ]),
            provider: "fake".into(),
        };
        let verifier = FakeVerifier { passed: true, method: "fake".into() };
        let cycle = run_cycle(&state, &model, &verifier).await.unwrap();
        assert_eq!(cycle.jobs_done, 1);
        let conn = state.store.lock();
        let jobs = list_queue(&conn, 10).unwrap();
        assert!(jobs.iter().any(|j| j.status == "validated_awaiting_approval"));
        let decs = list_decisions(&conn, 10).unwrap();
        assert_eq!(decs.len(), 1);
    }

    #[tokio::test]
    async fn offline_cycle_retries_then_fails_and_spawns_investigation() {
        let state = test_state();
        {
            let conn = state.store.lock();
            // max_attempts=1 so a failed verification leads straight to failure.
            let mut job = enqueue(&conn, "Fix flaky test", "write_tests", "stabilise retry logic", 5, None).unwrap();
            conn.execute("UPDATE night_queue SET max_attempts=1 WHERE id=?1", params![job.id]).unwrap();
            job.max_attempts = 1;
            let _ = job;
        }
        let model = FakeModel {
            answers: HashMap::from([("implementer".into(), "add retry".into()), ("critic".into(), "ACCEPT".into())]),
            provider: "fake".into(),
        };
        let verifier = FakeVerifier { passed: false, method: "fake".into() };
        let cycle = run_cycle(&state, &model, &verifier).await.unwrap();
        assert_eq!(cycle.jobs_done, 1);
        let conn = state.store.lock();
        let jobs = list_queue(&conn, 20).unwrap();
        assert!(jobs.iter().any(|j| j.status == "failed"));
        assert!(jobs.iter().any(|j| j.kind == "find_bug" && j.title.contains("Investigate failure")));
    }

    #[tokio::test]
    async fn never_stops_when_queue_empty() {
        let state = test_state();
        let model = FakeModel {
            answers: HashMap::from([("orchestrator".into(), "explored".into())]),
            provider: "fake".into(),
        };
        let verifier = FakeVerifier { passed: true, method: "fake".into() };
        let cycle = run_cycle(&state, &model, &verifier).await.unwrap();
        // Seed + explore must have produced work.
        assert!(cycle.remaining > 0, "engine should have enqueued follow-up work");
    }

    #[test]
    fn recover_marks_interrupted_queued() {
        let state = test_state();
        let conn = state.store.lock();
        ensure_schema(&conn).unwrap();
        conn.execute("INSERT INTO night_queue(id,title,kind,objective,role,status,priority,attempts,max_attempts,created_at,updated_at,checkpoint_json,result_json) VALUES('x1','t','explore','o','orchestrator','running',1,0,2,1,1,'null','null')", []).unwrap();
        let n = recover(&conn).unwrap();
        assert_eq!(n, 1);
        let job = get_job(&conn, "x1").unwrap();
        assert_eq!(job.status, "queued");
    }

    #[test]
    fn recover_caps_attempts_at_max() {
        // Audit 2026-12-29: a cycle dropped by the 300s loop timeout never reaches the
        // failure branch that checks max_attempts; recover() must enforce the cap or
        // the job retries forever (observed: 38 attempts for max_attempts=6).
        let state = test_state();
        let conn = state.store.lock();
        ensure_schema(&conn).unwrap();
        conn.execute("INSERT INTO night_queue(id,title,kind,objective,role,status,priority,attempts,max_attempts,created_at,updated_at,checkpoint_json,result_json) VALUES('xcap','t','explore','o','orchestrator','running',1,5,6,1,1,'null','null')", []).unwrap();
        conn.execute("INSERT INTO night_queue(id,title,kind,objective,role,status,priority,attempts,max_attempts,created_at,updated_at,checkpoint_json,result_json) VALUES('xok','t','explore','o','orchestrator','running',1,2,6,1,1,'null','null')", []).unwrap();
        let _ = recover(&conn).unwrap();
        assert_eq!(get_job(&conn, "xcap").unwrap().status, "failed");
        assert_eq!(get_job(&conn, "xok").unwrap().status, "queued");
    }

    #[test]
    fn graph_contradiction_closes_old_edge_not_delete() {
        let state = test_state();
        let conn = state.store.lock();
        ensure_schema(&conn).unwrap();
        conn.execute_batch("CREATE TABLE IF NOT EXISTS graph_relations(id TEXT PRIMARY KEY, from_id TEXT NOT NULL, to_id TEXT NOT NULL, relation TEXT NOT NULL, valid_at INTEGER NOT NULL, invalid_at INTEGER, source TEXT NOT NULL DEFAULT 'user');").unwrap();
        // Two relations: same relation, shared entity (rename/port) -> contradiction.
        conn.execute("INSERT INTO graph_relations(id,from_id,to_id,relation,valid_at,invalid_at,source) VALUES('r1','a','b','USES',100,NULL,'user')", []).unwrap();
        conn.execute("INSERT INTO graph_relations(id,from_id,to_id,relation,valid_at,invalid_at,source) VALUES('r2','a','c','USES',200,NULL,'user')", []).unwrap();
        // Unrelated fact must NOT be touched.
        conn.execute("INSERT INTO graph_relations(id,from_id,to_id,relation,valid_at,invalid_at,source) VALUES('r3','x','y','LIKES',150,NULL,'user')", []).unwrap();
        assert_eq!(propose_graph_contradictions(&conn).unwrap(), 1);
        let r1 = conn.query_row("SELECT invalid_at FROM graph_relations WHERE id='r1'", [], |r| r.get::<_, Option<i64>>(0)).unwrap();
        assert_eq!(r1, None, "proposing must not touch the graph");
        let pid: String = conn.query_row("SELECT id FROM dream_proposals WHERE status='pending'", [], |r| r.get(0)).unwrap();
        decide_dream_proposal(&conn, &pid, true).unwrap();
        let r1 = conn.query_row("SELECT invalid_at FROM graph_relations WHERE id='r1'", [], |r| r.get::<_, Option<i64>>(0)).unwrap();
        assert_eq!(r1, Some(200)); // closed at the newer fact's valid_at, only after approval
        let r3 = conn.query_row("SELECT invalid_at FROM graph_relations WHERE id='r3'", [], |r| r.get::<_, Option<i64>>(0)).unwrap();
        assert_eq!(r3, None); // unrelated fact untouched
    }

    #[test]
    fn dream_proposal_rejection_never_touches_graph() {
        let state = test_state();
        let conn = state.store.lock();
        ensure_schema(&conn).unwrap();
        conn.execute_batch("CREATE TABLE IF NOT EXISTS graph_relations(id TEXT PRIMARY KEY, from_id TEXT NOT NULL, to_id TEXT NOT NULL, relation TEXT NOT NULL, valid_at INTEGER NOT NULL, invalid_at INTEGER, source TEXT NOT NULL DEFAULT 'user');").unwrap();
        conn.execute("INSERT INTO graph_relations(id,from_id,to_id,relation,valid_at,invalid_at,source) VALUES('r1','a','b','USES',100,NULL,'user')", []).unwrap();
        conn.execute("INSERT INTO graph_relations(id,from_id,to_id,relation,valid_at,invalid_at,source) VALUES('r2','a','c','USES',200,NULL,'user')", []).unwrap();
        propose_graph_contradictions(&conn).unwrap();
        let pid: String = conn.query_row("SELECT id FROM dream_proposals", [], |r| r.get(0)).unwrap();
        decide_dream_proposal(&conn, &pid, false).unwrap();
        let active: i64 = conn.query_row("SELECT COUNT(*) FROM graph_relations WHERE invalid_at IS NULL", [], |r| r.get(0)).unwrap();
        assert_eq!(active, 2, "rejected proposal must leave both edges active");
        assert_eq!(list_dream_proposals(&conn, "rejected", 10).unwrap().len(), 1);
        // Re-proposing a rejected pair is deduplicated, so a rejection is not re-nagged.
        assert_eq!(propose_graph_contradictions(&conn).unwrap(), 0);
    }

    #[test]
    fn skill_scan_detects_repeated_patterns() {
        let state = test_state();
        for _ in 0..3 {
            record_trace(&state, "s1", &["read_file".into(), "grep".into(), "edit_file".into(), "run_cmd".into()]).unwrap();
        }
        let cands = scan_skill_candidates(&state, 3).unwrap();
        assert_eq!(cands.len(), 1);
        assert_eq!(cands[0].get("repetitions").and_then(|v| v.as_i64()).unwrap(), 3);
        assert_eq!(cands[0].get("gated").and_then(|v| v.as_bool()).unwrap(), true);
    }

    struct FailingModel;
    impl Model for FailingModel {
        fn ask(&self, _role: Role, _prompt: &str, _exclude: &[String]) -> BoxFuture<'_, Result<(String, String, crate::providers::ProviderUsage), String>> {
            Box::pin(async { Err("boom-provider-down".to_string()) })
        }
    }

    #[tokio::test]
    async fn model_failure_counts_attempt_and_spawns_investigation() {
        let state = test_state();
        {
            let conn = state.store.lock();
            let job = enqueue(&conn, "Fragile probe", "quality", "check error handling", 5, None).unwrap();
            conn.execute("UPDATE night_queue SET max_attempts=1 WHERE id=?1", params![job.id]).unwrap();
        }
        let verifier = FakeVerifier { passed: true, method: "fake".into() };
        let cycle = run_cycle(&state, &FailingModel, &verifier).await.unwrap();
        assert_eq!(cycle.jobs_done, 0);
        assert!(cycle.summary.contains("failed at model stage"), "summary: {}", cycle.summary);
        let conn = state.store.lock();
        let jobs = list_queue(&conn, 20).unwrap();
        let orig = jobs.iter().find(|j| j.title == "Fragile probe").unwrap();
        assert_eq!(orig.status, "failed");
        assert_eq!(orig.attempts, 1);
        assert!(jobs.iter().any(|j| j.kind == "find_bug" && j.title.contains("Investigate failure")));
    }

    #[tokio::test]
    async fn provider_columns_are_persisted() {
        let state = test_state();
        {
            let conn = state.store.lock();
            enqueue(&conn, "Provider trace", "improve_code", "add a guard", 5, None).unwrap();
        }
        let model = FakeModel {
            answers: HashMap::from([
                ("implementer".into(), "patch idea".into()),
                ("critic".into(), "ACCEPT: fine".into()),
                ("orchestrator".into(), "{}".into()),
            ]),
            provider: "fakeprov".into(),
        };
        let verifier = FakeVerifier { passed: true, method: "fake".into() };
        run_cycle(&state, &model, &verifier).await.unwrap();
        let conn = state.store.lock();
        let jobs = list_queue(&conn, 10).unwrap();
        let done = jobs.iter().find(|j| j.status == "validated_awaiting_approval").expect("validated job");
        assert_eq!(done.provider_used.as_deref(), Some("fakeprov"));
        assert_eq!(done.critic_provider.as_deref(), Some("fakeprov"));
        assert_eq!(done.proposed_patch.as_deref(), Some("patch idea"));
    }

    #[test]
    fn delete_job_removes_queued_and_refuses_running() {
        let state = test_state();
        let job = {
            let conn = state.store.lock();
            enqueue(&conn, "To delete", "explore", "x", 1, None).unwrap()
        };
        let r = delete_job(&state, &job.id).unwrap();
        assert_eq!(r.get("deleted").and_then(|v| v.as_str()), Some(job.id.as_str()));
        {
            let conn = state.store.lock();
            assert!(get_job(&conn, &job.id).is_err());
        }
        // Running jobs are protected.
        let job2 = {
            let conn = state.store.lock();
            let j = enqueue(&conn, "Running one", "explore", "x", 1, None).unwrap();
            conn.execute("UPDATE night_queue SET status='running' WHERE id=?1", params![j.id]).unwrap();
            j
        };
        assert!(delete_job(&state, &job2.id).is_err());
    }

    #[test]
    fn provider_pool_lists_every_preset() {
        let state = test_state();
        let pool = provider_pool(&state).unwrap();
        let arr = pool.get("providers").and_then(|v| v.as_array()).unwrap();
        assert!(arr.len() >= 10, "expected the full preset table, got {}", arr.len());
        let groq = arr.iter().find(|p| p.get("id").and_then(|v| v.as_str()) == Some("groq")).expect("groq present");
        // Temp home has no key configured: groq must be flagged needs_key.
        assert_eq!(groq.get("needs_key").and_then(|v| v.as_bool()), Some(true));
        let kilo = arr.iter().find(|p| p.get("id").and_then(|v| v.as_str()) == Some("kilo")).expect("kilo present");
        assert_eq!(kilo.get("keyless").and_then(|v| v.as_bool()), Some(true));
        assert!(kilo.get("roles").and_then(|v| v.as_array()).map(|a| !a.is_empty()).unwrap_or(false));
    }

    #[test]
    fn decision_parse_handles_json_and_fallback() {
        let d = parse_decision(r#"blah {"why":"x","problem_solved":true,"new_bugs_risk":"low","tests_cover":true,"models_agree":false,"perf_note":"ok"}"#, Some(false));
        assert_eq!(d.why, "x");
        assert!(d.problem_solved);
        assert_eq!(d.models_agree, Some(false));
        let f = parse_decision("no json here", None);
        assert!(!f.problem_solved);
    }

    #[test]
    fn claim_is_ordered_and_never_twice() {
        let state = test_state();
        let conn = state.store.lock();
        ensure_schema(&conn).unwrap();
        let low = enqueue(&conn, "low", "research", "o", 1, None).unwrap();
        let high = enqueue(&conn, "high", "research", "o", 9, None).unwrap();
        let first = claim_next_job(&conn).unwrap().expect("first claim");
        assert_eq!(first.id, high.id, "priority first");
        assert_eq!(first.status, "running");
        let second = claim_next_job(&conn).unwrap().expect("second claim");
        assert_eq!(second.id, low.id);
        assert!(claim_next_job(&conn).unwrap().is_none(), "third claim finds nothing");
    }

    #[test]
    fn cancelled_queued_jobs_are_buried_not_claimed() {
        let state = test_state();
        let conn = state.store.lock();
        ensure_schema(&conn).unwrap();
        let job = enqueue(&conn, "doomed", "research", "o", 5, None).unwrap();
        conn.execute("UPDATE night_queue SET cancel_requested=1 WHERE id=?1", params![job.id]).unwrap();
        assert!(claim_next_job(&conn).unwrap().is_none());
        let status: String = conn
            .query_row("SELECT status FROM night_queue WHERE id=?1", params![job.id], |r| r.get(0))
            .unwrap();
        assert_eq!(status, "cancelled");
    }

    #[test]
    fn cancel_flag_reads_and_team_kind_is_routed() {
        let state = test_state();
        let conn = state.store.lock();
        ensure_schema(&conn).unwrap();
        enqueue(&conn, "flagged", "team_run", "objective", 5, None).unwrap();
        let claimed = claim_next_job(&conn).unwrap().expect("claim");
        assert!(!cancel_requested(&conn, &claimed.id));
        conn.execute("UPDATE night_queue SET cancel_requested=1 WHERE id=?1", params![claimed.id]).unwrap();
        assert!(cancel_requested(&conn, &claimed.id));
        assert!(KINDS.contains(&"team_run"));
        assert_eq!(primary_role_of("team_run"), Role::Orchestrator);
        assert!(!needs_critique("team_run"), "the team already contains its own critic");
    }

    #[tokio::test]
    async fn soak_two_hundred_cycles_on_fake_model() {
        let state = test_state();
        {
            let conn = state.store.lock();
            ensure_schema(&conn).unwrap();
            for i in 0..200 {
                enqueue(&conn, &format!("Soak job {i}"), "research", &format!("synthetic soak objective {i}"), 5, None).unwrap();
            }
        }
        let model = FakeModel {
            answers: HashMap::from([
                ("default".into(), "soak answer".into()),
                (
                    "orchestrator".into(),
                    r#"{"why":"soak","problem_solved":true,"better_architecture":null,"new_bugs_risk":"low","tests_cover":true,"models_agree":true,"perf_note":"ok"}"#.into(),
                ),
            ]),
            provider: "fake".into(),
        };
        let verifier = FakeVerifier { passed: true, method: "fake".into() };
        for _ in 0..200 {
            let cycle = run_cycle(&state, &model, &verifier).await.unwrap();
            assert_eq!(cycle.jobs_done, 1);
        }
        let conn = state.store.lock();
        let validated: i64 = conn
            .query_row("SELECT COUNT(*) FROM night_queue WHERE status='validated_awaiting_approval' AND title LIKE 'Soak job %'", [], |r| r.get(0))
            .unwrap();
        assert_eq!(validated, 200, "every soak job validated");
        // The engine seeds its own exploration jobs as the queue drains (never-stop
        // logic), so a handful of queued Explore jobs at the end is correct behaviour.
        let queued: i64 = conn
            .query_row("SELECT COUNT(*) FROM night_queue WHERE status='queued'", [], |r| r.get(0))
            .unwrap();
        assert!(queued <= 3, "only self-seeded explorations may remain, got {queued}");
        let cycles: i64 = conn
            .query_row("SELECT COUNT(*) FROM night_cycles", [], |r| r.get(0))
            .unwrap();
        assert!(cycles >= 200, "every soak cycle recorded, got {cycles}");
    }

    struct CountingModel {
        answers: HashMap<String, String>,
        calls: std::sync::Mutex<HashMap<String, usize>>,
    }

    impl CountingModel {
        fn calls(&self, role: &str) -> usize {
            self.calls.lock().unwrap().get(role).copied().unwrap_or(0)
        }
    }

    impl Model for CountingModel {
        fn ask(&self, role: Role, _prompt: &str, _exclude: &[String]) -> BoxFuture<'_, Result<(String, String, crate::providers::ProviderUsage), String>> {
            let key = role.name().to_string();
            {
                let mut m = self.calls.lock().unwrap();
                *m.entry(key.clone()).or_default() += 1;
            }
            let a = self
                .answers
                .get(&key)
                .cloned()
                .or_else(|| self.answers.get("default").cloned())
                .unwrap_or_default();
            Box::pin(async move { Ok((a, "fake".to_string(), crate::providers::ProviderUsage::default())) })
        }
    }

    struct CountingVerifier {
        passed: bool,
        method: String,
        calls: std::sync::Arc<std::sync::atomic::AtomicUsize>,
    }

    impl Verifier for CountingVerifier {
        fn verify(&self, _job: &Job, _output: &str) -> BoxFuture<'_, Result<Verification, String>> {
            self.calls.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
            let v = Verification {
                passed: self.passed,
                method: self.method.clone(),
                log: "counting".into(),
            };
            Box::pin(async move { Ok(v) })
        }
    }

    const DIFF_LINE: &str = "diff --git a/src/lib.rs b/src/lib.rs\n--- a/src/lib.rs\n+++ b/src/lib.rs\n@@ -1 +1 @@\n-old\n+new\n";

    #[tokio::test]
    async fn early_gate_rejects_bad_patch_before_critic_and_decide() {
        let state = test_state();
        let job_id = {
            let conn = state.store.lock();
            let j = enqueue(&conn, "Bad patch job", "improve_code", "change lib", 5, None).unwrap();
            conn.execute("UPDATE night_queue SET max_attempts=1 WHERE id=?1", params![j.id]).unwrap();
            j.id
        };
        let model = CountingModel {
            answers: HashMap::from([
                ("implementer".into(), DIFF_LINE.to_string()),
                ("critic".into(), "ACCEPT".into()),
                ("orchestrator".into(), "{}".into()),
            ]),
            calls: std::sync::Mutex::new(HashMap::new()),
        };
        let calls = std::sync::Arc::new(std::sync::atomic::AtomicUsize::new(0));
        let verifier = CountingVerifier { passed: false, method: "earlyfake".into(), calls: calls.clone() };
        let cycle = run_cycle(&state, &model, &verifier).await.unwrap();
        assert!(cycle.summary.contains("Early gate REJECTED"), "summary: {}", cycle.summary);
        assert_eq!(model.calls("implementer"), 1);
        assert_eq!(model.calls("critic"), 0, "critic must NOT be called on a patch that cannot compile");
        assert_eq!(model.calls("orchestrator"), 0, "decider must NOT be called either");
        assert_eq!(calls.load(std::sync::atomic::Ordering::SeqCst), 1, "verified exactly once, early");
        let conn = state.store.lock();
        let job = get_job(&conn, &job_id).unwrap();
        assert_eq!(job.status, "failed");
        let validation: Option<String> = conn.query_row("SELECT validation FROM night_queue WHERE id=?1", params![job_id], |r| r.get(0)).unwrap();
        assert_eq!(validation.as_deref(), Some("earlyfake"));
        assert_eq!(list_decisions(&conn, 10).unwrap().len(), 1, "the early rejection is still recorded as a decision");
        let jobs = list_queue(&conn, 20).unwrap();
        assert!(jobs.iter().any(|j| j.kind == "find_bug" && j.title.contains("Investigate failure")), "investigation spawned");
    }

    #[tokio::test]
    async fn early_gate_pass_is_reused_not_reverified() {
        let state = test_state();
        {
            let conn = state.store.lock();
            enqueue(&conn, "Good patch job", "improve_code", "change lib", 5, None).unwrap();
        }
        let model = CountingModel {
            answers: HashMap::from([
                ("implementer".into(), DIFF_LINE.to_string()),
                ("critic".into(), "ACCEPT: fine".into()),
                ("orchestrator".into(), "{}".into()),
            ]),
            calls: std::sync::Mutex::new(HashMap::new()),
        };
        let calls = std::sync::Arc::new(std::sync::atomic::AtomicUsize::new(0));
        let verifier = CountingVerifier { passed: true, method: "earlyfake".into(), calls: calls.clone() };
        let cycle = run_cycle(&state, &model, &verifier).await.unwrap();
        assert_eq!(cycle.jobs_done, 1);
        assert_eq!(calls.load(std::sync::atomic::Ordering::SeqCst), 1, "passing patch verified ONCE (early), not twice");
        assert_eq!(model.calls("critic"), 1, "critic still runs on a compilable patch");
        assert_eq!(model.calls("orchestrator"), 1, "decider still runs");
        let conn = state.store.lock();
        let jobs = list_queue(&conn, 10).unwrap();
        assert!(jobs.iter().any(|j| j.status == "validated_awaiting_approval"), "validated");
    }

    #[tokio::test]
    async fn loop_guard_stops_job_after_second_identical_failure() {
        let state = test_state();
        let job_id = {
            let conn = state.store.lock();
            ensure_schema(&conn).unwrap();
            let j = enqueue(&conn, "Stubborn job", "improve_code", "fix the thing", 5, None).unwrap();
            conn.execute("UPDATE night_queue SET max_attempts=5 WHERE id=?1", params![j.id]).unwrap();
            j.id
        };
        let model = CountingModel {
            answers: HashMap::from([
                ("implementer".into(), "a plain-text proposal, no diff here".to_string()),
                ("critic".into(), "ACCEPT: plausible".into()),
                ("orchestrator".into(), "{}".into()),
            ]),
            calls: std::sync::Mutex::new(HashMap::new()),
        };
        let calls = std::sync::Arc::new(std::sync::atomic::AtomicUsize::new(0));
        let verifier = CountingVerifier { passed: false, method: "compile".into(), calls: calls.clone() };
        run_cycle(&state, &model, &verifier).await.unwrap();
        {
            let conn = state.store.lock();
            let j = get_job(&conn, &job_id).unwrap();
            assert_eq!(j.status, "queued", "first identical failure still retries within budget");
            assert_eq!(j.failure_sig_count, 1);
        }
        run_cycle(&state, &model, &verifier).await.unwrap();
        let conn = state.store.lock();
        let j = get_job(&conn, &job_id).unwrap();
        assert_eq!(j.status, "failed", "second identical failure trips the loop guard despite remaining budget");
        assert_eq!(j.attempts, 2);
        assert_eq!(calls.load(std::sync::atomic::Ordering::SeqCst), 2, "verifier ran once per attempt, no more");
    }

    #[test]
    fn claim_aging_is_bounded_and_prevents_starvation() {
        let state = test_state();
        let conn = state.store.lock();
        ensure_schema(&conn).unwrap();
        let fresh10 = enqueue(&conn, "Urgent fresh", "improve_code", "u", 10, None).unwrap();
        let fresh30 = enqueue(&conn, "Very urgent fresh", "improve_code", "vu", 30, None).unwrap();
        let old = enqueue(&conn, "Old low", "improve_code", "o", 1, None).unwrap();
        conn.execute("UPDATE night_queue SET created_at=?1 WHERE id=?2", params![now() - 30 * 3_600_000, old.id]).unwrap();
        let first = claim_next_job(&conn).unwrap().unwrap();
        assert_eq!(first.id, fresh30.id, "aging is BOUNDED (+24 max): priority 30 fresh still wins");
        let second = claim_next_job(&conn).unwrap().unwrap();
        assert_eq!(second.id, old.id, "30h of aging lifts priority 1 past fresh priority 10 — no starvation");
        let third = claim_next_job(&conn).unwrap().unwrap();
        assert_eq!(third.id, fresh10.id);
    }

    #[test]
    fn yield_breaker_blocks_seeding_after_twenty_zero_validation_terminals() {
        let state = test_state();
        {
            let conn = state.store.lock();
            ensure_schema(&conn).unwrap();
            for i in 0..20 {
                let j = enqueue(&conn, &format!("dead {i}"), "explore", "x", 1, None).unwrap();
                conn.execute("UPDATE night_queue SET status='failed', updated_at=?1 WHERE id=?2", params![now(), j.id]).unwrap();
            }
            let (v, t) = recent_yield(&conn);
            assert_eq!((v, t), (0, 20));
        }
        assert_eq!(enqueue_next_exploration(&state, "").unwrap(), 0, "breaker stops seeding new work");
    }

    #[test]
    fn contradictions_resolve_bulk_disjoint_and_star_graphs() {
        let state = test_state();
        let conn = state.store.lock();
        ensure_schema(&conn).unwrap();
        conn.execute_batch("CREATE TABLE IF NOT EXISTS graph_relations(id TEXT PRIMARY KEY, from_id TEXT NOT NULL, to_id TEXT NOT NULL, relation TEXT NOT NULL, valid_at INTEGER NOT NULL, invalid_at INTEGER, source TEXT NOT NULL DEFAULT 'user');").unwrap();
        // 4000 disjoint edges, same relation: no shared endpoint -> nothing closes.
        // (The old O(n^2) loop examined ~8M pairs here; grouped hashing examines none.)
        for i in 0..4000 {
            conn.execute(
                "INSERT INTO graph_relations(id,from_id,to_id,relation,valid_at,invalid_at,source) VALUES(?1,?2,?3,'USES',100,NULL,'bulk')",
                params![format!("b{i}"), format!("e{i}a"), format!("e{i}b")],
            )
            .unwrap();
        }
        assert_eq!(propose_graph_contradictions(&conn).unwrap(), 0, "disjoint bulk: nothing contradicted");
        // Star: 60 edges sharing 'hub', same relation, increasing valid_at.
        // Every pair closes the older -> 60*59/2 closures counted, only the newest stays active.
        for i in 0..60 {
            conn.execute(
                "INSERT INTO graph_relations(id,from_id,to_id,relation,valid_at,invalid_at,source) VALUES(?1,'hub',?2,'USES',?3,NULL,'star')",
                params![format!("s{i}"), format!("leaf{i}"), 1000 + i],
            )
            .unwrap();
        }
        let proposed = propose_graph_contradictions(&conn).unwrap();
        assert_eq!(proposed, 60 * 59 / 2, "star proposals identical to the pairwise loop");
        // Re-running the pass must not duplicate proposals (dedup by target).
        assert_eq!(propose_graph_contradictions(&conn).unwrap(), 0);
        let active_star: i64 = conn
            .query_row("SELECT COUNT(*) FROM graph_relations WHERE id LIKE 's%' AND invalid_at IS NULL", [], |r| r.get(0))
            .unwrap();
        assert_eq!(active_star, 60, "no edge closed before a human decision");
        let pending = list_dream_proposals(&conn, "pending", 10_000).unwrap();
        for p in &pending {
            decide_dream_proposal(&conn, p["id"].as_str().unwrap(), true).unwrap();
        }
        let active_star: i64 = conn
            .query_row("SELECT COUNT(*) FROM graph_relations WHERE id LIKE 's%' AND invalid_at IS NULL", [], |r| r.get(0))
            .unwrap();
        assert_eq!(active_star, 1, "only the newest star edge survives after approval");
        assert!(decide_dream_proposal(&conn, pending[0]["id"].as_str().unwrap(), false).is_err(), "decided once");
    }

    #[test]
    fn pick_provider_spreads_load_before_preferred_wall() {
        let state = test_state();
        {
            let conn = state.store.lock();
            ensure_schema(&conn).unwrap();
            // kilo (Implementer #2 after keyless groq) is at 299/300 daily: first-fit
            // would still pick it and hit the wall on the next call; load-aware
            // pressure must prefer the fresh vireonix.
            conn.execute("INSERT INTO night_quota(preset, used_today) VALUES('kilo', 299)", []).unwrap();
        }
        let picked = pick_provider(&state, Role::Implementer, &[]).unwrap();
        assert_eq!(picked, "vireonix", "fresh provider beats the nearly-exhausted favourite");
    }

    #[test]
    fn ensure_schema_adds_claim_and_history_indexes() {
        let conn = Connection::open_in_memory().unwrap();
        ensure_schema(&conn).unwrap();
        for name in ["night_queue_status", "night_decisions_job", "night_cycles_ended"] {
            let cnt: i64 = conn
                .query_row(
                    "SELECT COUNT(*) FROM sqlite_master WHERE type='index' AND name=?1",
                    params![name],
                    |r| r.get(0),
                )
                .unwrap_or(0);
            assert_eq!(cnt, 1, "index {name}");
        }
    }

    #[test]
    fn context_brief_includes_objective_memory() {
        let state = test_state();
        {
            let conn = state.store.lock();
            crate::memory::remember(&conn, "fact", "vcvars64 pour MSVC", "toujours appeler vcvars64.bat avant cargo", &["rust".into()], 9).unwrap();
        }
        let brief = context_brief(&state, "improve_code", "compiler le crate Rust avec MSVC");
        assert!(brief.contains("vcvars64"), "objective recall wired into night context: {brief}");
        assert!(brief.contains("fait éprouvé"), "proven-facts block present: {brief}");
    }
}
