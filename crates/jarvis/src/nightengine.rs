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
}

// ─────────────────────────────────────────────────────────────────────────────
// Constants
// ─────────────────────────────────────────────────────────────────────────────

/// Seconds between autonomous cycles when the engine is enabled.
const CYCLE_INTERVAL: u64 = 20;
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
        Role::Architect => &["groq", "kilo", "vireonix", "vexa", "blockrun", "ovh", "apisfreellm", "llm7", "pollinations-text", "gcf"],
        Role::Researcher => &["kilo", "vireonix", "apisfreellm", "vexa", "blockrun", "ovh", "aihorde", "llm7", "pollinations-text", "gcf"],
        Role::Implementer => &["groq", "kilo", "vireonix", "blockrun", "vexa", "ovh", "apisfreellm", "llm7", "pollinations-text", "gcf"],
        Role::Critic => &["vireonix", "apisfreellm", "vexa", "kilo", "aihorde", "llm7", "pollinations-text", "gcf"],
        Role::Orchestrator => &["kilo", "vireonix", "ovh", "groq", "vexa", "blockrun", "llm7", "pollinations-text", "gcf"],
        Role::Verifier => &["vireonix", "kilo", "apisfreellm"],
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

pub fn ensure_schema(conn: &Connection) -> Result<(), String> {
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
            critic_provider TEXT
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
        CREATE TABLE IF NOT EXISTS night_quota(
            preset TEXT PRIMARY KEY,
            used_today INTEGER NOT NULL DEFAULT 0,
            used_this_minute INTEGER NOT NULL DEFAULT 0,
            minute_window INTEGER NOT NULL DEFAULT 0,
            cooldown_until_ms INTEGER NOT NULL DEFAULT 0,
            last_status TEXT NOT NULL DEFAULT 'ready'
        );
        CREATE TABLE IF NOT EXISTS night_skill_traces(
            id TEXT PRIMARY KEY,
            session_id TEXT NOT NULL,
            fingerprint TEXT NOT NULL,
            tool_count INTEGER NOT NULL DEFAULT 0,
            at INTEGER NOT NULL
        );
        CREATE INDEX IF NOT EXISTS night_trace_fp ON night_skill_traces(fingerprint);",
    )
    .map_err(|e| e.to_string())
}

/// Mark interrupted/running jobs as queued again so the engine can resume them. This is what makes
/// a crash look identical to a normal continuation: the durable history (DB) is the source of truth.
pub fn recover(conn: &Connection) -> Result<u32, String> {
    ensure_schema(conn)?;
    // An interrupted attempt still counts: a job that crashes the engine every time must
    // eventually exhaust its budget instead of looping forever (bounded retries).
    let n = conn
        .execute(
            "UPDATE night_queue SET status='queued', attempts=attempts+1, updated_at=?1 WHERE status IN ('running','interrupted')",
            params![now()],
        )
        .map_err(|e| e.to_string())?;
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
}

fn load_quotas(conn: &Connection) -> HashMap<String, ProviderQuota> {
    ensure_quota_columns(conn);
    let mut map = HashMap::new();
    if let Ok(mut stmt) = conn.prepare("SELECT preset, used_today, cooldown_until_ms, last_status, used_this_minute, minute_window FROM night_quota") {
        if let Ok(rows) = stmt.query_map([], |r| {
            Ok(ProviderQuota {
                preset: r.get(0)?,
                used_today: r.get::<_, i64>(1)? as u32,
                cooldown_until_ms: r.get(2)?,
                last_status: r.get(3)?,
                used_this_minute: r.get::<_, i64>(4)? as u32,
                minute_window: r.get(5)?,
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
        "INSERT INTO night_quota(preset, used_today, cooldown_until_ms, last_status, used_this_minute, minute_window)
         VALUES(?1,?2,?3,?4,?5,?6)
         ON CONFLICT(preset) DO UPDATE SET used_today=?2, cooldown_until_ms=?3, last_status=?4, used_this_minute=?5, minute_window=?6",
        params![q.preset, q.used_today as i64, q.cooldown_until_ms, q.last_status, q.used_this_minute as i64, q.minute_window],
    )
    .map(|_| ())
    .map_err(|e| e.to_string())
}

/// Update a provider's quota after a call: success resets cooldown & counts; failure cools it down.
pub fn bump_quota(state: &Arc<AppState>, preset: &str, success: bool) {
    let conn = state.store.lock();
    let mut quotas = load_quotas(&conn);
    let mut q = quotas.remove(preset).unwrap_or(ProviderQuota {
        preset: preset.to_string(),
        used_today: 0,
        used_this_minute: 0,
        minute_window: 0,
        cooldown_until_ms: 0,
        last_status: "ready".into(),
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
        q.last_status = "ok".into();
    } else {
        q.cooldown_until_ms = now().saturating_add(60_000);
        q.last_status = "error".into();
    }
    let _ = save_quota(&conn, &q);
}

/// Choose the best eligible provider for a role, excluding ones already used (so the critic is a
/// genuinely different model). Skips keyed providers without a key, cooled-down, and exhausted ones.
pub fn pick_provider(state: &Arc<AppState>, role: Role, exclude: &[String]) -> Result<String, String> {
    let candidates = role_candidates(role);
    // NOTE: `provider_key()` locks the store internally, so the quota snapshot must be taken in a
    // scoped block and the guard dropped first — std Mutex is not reentrant (deadlock otherwise).
    let quotas = {
        let conn = state.store.lock();
        load_quotas(&conn)
    };
    let has_key = state.provider_key().is_some();
    let now_ms = now();
    for c in candidates {
        if exclude.iter().any(|x| x == c) {
            continue;
        }
        if *c == "groq" && !has_key {
            continue;
        }
        let q = quotas.get(*c);
        let used = q.map(|x| x.used_today).unwrap_or(0);
        let cooldown = q.map(|x| x.cooldown_until_ms).unwrap_or(0);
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
        return Ok((*c).to_string());
    }
    Err(format!("no eligible provider for role {:?}", role))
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
    ) -> BoxFuture<'_, Result<(String, String), String>>;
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
    ) -> BoxFuture<'_, Result<(String, String), String>> {
        let st = self.state.clone();
        let prompt = prompt.to_string();
        let excl = exclude.to_vec();
        Box::pin(async move {
            // Walk the role's whole candidate list until a provider actually answers:
            // a dead local bridge, a 429 or an empty reply must never abort a night cycle.
            // `exclude` (the critic's forced different-provider rule) is honoured on every try.
            // NOTE: no store guard is held across these awaits (pick/bump lock internally, briefly).
            let max_tries = role_candidates(role).len();
            let mut tried: Vec<String> = excl.clone();
            let mut last_err = "no provider tried".to_string();
            for _ in 0..max_tries {
                let provider = match pick_provider(&st, role, &tried) {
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
                        bump_quota(&st, &provider, false);
                        last_err = format!("{provider}: {e}");
                        continue;
                    }
                };
                match crate::providers::complete_once_with_target(
                    &st,
                    &target,
                    &prompt,
                    Some(&system_for(role)),
                    None,
                )
                .await
                {
                    Ok(t) if !t.trim().is_empty() => {
                        bump_quota(&st, &provider, true);
                        return Ok((t, provider));
                    }
                    Ok(_) => {
                        bump_quota(&st, &provider, false);
                        last_err = format!("provider {provider} returned empty output");
                        continue;
                    }
                    Err(e) => {
                        bump_quota(&st, &provider, false);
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
    ) -> BoxFuture<'_, Result<(String, String), String>> {
        let key = role.name().to_string();
        let a = self
            .answers
            .get(&key)
            .cloned()
            .or_else(|| self.answers.get("default").cloned())
            .unwrap_or_default();
        let p = self.provider.clone();
        Box::pin(async move { Ok((a, p)) })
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

fn touches_protected(output: &str) -> bool {
    let low = output.to_lowercase();
    PROTECTED.iter().any(|p| low.contains(&p.to_lowercase()))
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
            match st.setting("proxtrace.repo") {
                Some(repo) => {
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
                                    c.args(["/c", &format!("call \"{vcvars}\" >nul 2>&1 && cargo check -p proxtrace-jarvis")]);
                                    c
                                } else {
                                    let mut c = std::process::Command::new("cargo");
                                    c.args(["check", "-p", "proxtrace-jarvis"]);
                                    c
                                }
                            } else {
                                let mut c = std::process::Command::new("cargo");
                                c.args(["check", "-p", "proxtrace-jarvis"]);
                                c
                            };
                            let status = cmd.current_dir(&wt).output();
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

fn prompt_for(kind: &str, objective: &str, ctx: &str) -> String {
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
    format!(
        "OBJECTIVE: {objective}\nTASK: {task}\nCONTEXT (recent activity/tasks/memory):\n{ctx}\n\nReturn the result directly."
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

fn context_brief(state: &Arc<AppState>, _kind: &str) -> String {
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
    })
}

fn next_job(conn: &Connection) -> Result<Option<Job>, String> {
    ensure_schema(conn)?;
    let mut stmt = conn
        .prepare(
            "SELECT id,parent_id,title,kind,objective,role,status,priority,attempts,max_attempts,created_at,updated_at,checkpoint_json,result_json,validation,proposed_patch,provider_used,critic_provider
             FROM night_queue WHERE status='queued' ORDER BY priority DESC, created_at ASC LIMIT 1",
        )
        .map_err(|e| e.to_string())?;
    let mut rows = stmt.query_map([], |r| Job::from_row(r)).map_err(|e| e.to_string())?;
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
            "SELECT id,parent_id,title,kind,objective,role,status,priority,attempts,max_attempts,created_at,updated_at,checkpoint_json,result_json,validation,proposed_patch,provider_used,critic_provider
             FROM night_queue WHERE id=?1",
        )
        .map_err(|e| e.to_string())?;
    let mut rows = stmt.query_map(params![id], |r| Job::from_row(r)).map_err(|e| e.to_string())?;
    rows.next().transpose().map_err(|e| e.to_string())?.ok_or_else(|| "job not found".into())
}

pub fn list_queue(conn: &Connection, limit: usize) -> Result<Vec<Job>, String> {
    ensure_schema(conn)?;
    let mut stmt = conn
        .prepare(
            "SELECT id,parent_id,title,kind,objective,role,status,priority,attempts,max_attempts,created_at,updated_at,checkpoint_json,result_json,validation,proposed_patch,provider_used,critic_provider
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
pub fn seed_self_analysis(state: &Arc<AppState>) -> Result<u32, String> {
    let conn = state.store.lock();
    ensure_schema(&conn)?;
    let mut added = 0u32;
    // Failures recorded in the activity log -> find the bug.
    if let Ok(mut stmt) = conn.prepare(
        "SELECT title FROM activity WHERE status='error' OR kind LIKE '%.error' OR title LIKE '%failed%' ORDER BY created_at DESC LIMIT 10",
    ) {
        if let Ok(rows) = stmt.query_map([], |r| r.get::<_, String>(0)) {
            for t in rows.flatten() {
                let _ = enqueue(
                    &conn,
                    &format!("Investigate failure: {t}"),
                    "find_bug",
                    &format!("A failure was recorded: '{t}'. Reproduce the cause and propose a fix."),
                    6,
                    None,
                );
                added += 1;
            }
        }
    }
    // No recent dreaming -> consolidate memory.
    let dreamed = conn
        .prepare("SELECT COUNT(*) FROM night_cycles")
        .ok()
        .and_then(|mut s| s.query_row([], |r| r.get::<_, i64>(0)).ok())
        .unwrap_or(0);
    if dreamed == 0 {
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
    // Always keep at least one research frontier open.
    let _ = enqueue(
        &conn,
        "Research an emerging agent architecture",
        "research",
        "Survey one recent (2025-2026) autonomous-agent architecture (e.g. Temporal durable execution, Graphiti temporal KG, Hermes procedural learning) and extract one reusable idea for Jarvis.",
        3,
        None,
    );
    added += 1;
    Ok(added)
}

/// When the queue runs low, keep momentum by exploring a new dimension (never stops).
fn enqueue_next_exploration(state: &Arc<AppState>) -> Result<u32, String> {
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
    if queued_count(&conn) >= 3 {
        return Ok(0);
    }
    let _ = enqueue(
        &conn,
        &format!("Explore: {dim}"),
        "explore",
        &format!("Examine the {dim} dimension of the Jarvis crate and propose one concrete, safe improvement with a rationale."),
        2,
        None,
    );
    Ok(1)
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
fn could_replace(a: &Rel, b: &Rel) -> bool {
    let unordered_same = (a.from_id == b.from_id && a.to_id == b.to_id)
        || (a.from_id == b.to_id && a.to_id == b.from_id);
    let shared = a.from_id == b.from_id || a.from_id == b.to_id || a.to_id == b.from_id || a.to_id == b.to_id;
    unordered_same || shared
}

/// Close (never delete) the older of two contradictory, overlapping, replaceable edges.
pub fn resolve_graph_contradictions(conn: &Connection) -> Result<u32, String> {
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
    let mut resolved = 0u32;
    for i in 0..rels.len() {
        let a = &rels[i];
        for j in (i + 1)..rels.len() {
            let b = &rels[j];
            if a.relation != b.relation || a.id == b.id {
                continue;
            }
            let unordered_same = (a.from_id == b.from_id && a.to_id == b.to_id)
                || (a.from_id == b.to_id && a.to_id == b.from_id);
            if unordered_same {
                continue; // exact duplicate, not a contradiction
            }
            if !could_replace(a, b) {
                continue; // unrelated fact: must not be retired (#1728)
            }
            let (older_id, newer_valid) = if a.valid_at <= b.valid_at {
                (a.id.clone(), b.valid_at)
            } else {
                (b.id.clone(), a.valid_at)
            };
            if conn
                .execute(
                    "UPDATE graph_relations SET invalid_at=?1 WHERE id=?2",
                    params![newer_valid, older_id],
                )
                .is_ok()
            {
                resolved += 1;
            }
        }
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

/// One deterministic dreaming pass: fix the graph, report memory dupes. Returns a short report.
pub fn consolidate_memory(state: &Arc<AppState>) -> Result<Value, String> {
    let conn = state.store.lock();
    ensure_schema(&conn)?;
    let closed = resolve_graph_contradictions(&conn)?;
    let dupes = detect_duplicate_memories(&conn)?;
    let report = json!({
        "edges_closed": closed,
        "duplicate_memories": dupes,
        "at": now(),
        "note": "contradictory facts are closed (invalid_at), never deleted; duplicates are reported, never removed",
    });
    drop(conn);
    // Forge: memory contradictions become reviewable issues (deduplicated, best-effort).
    if closed > 0 || dupes > 0 {
        let _ = crate::forge::open_issue_for_memory_conflict(state, closed, dupes);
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

// ─────────────────────────────────────────────────────────────────────────────
// The orchestrator cycle
// ─────────────────────────────────────────────────────────────────────────────

async fn decide(
    _state: &Arc<AppState>,
    model: &dyn Model,
    job: &Job,
    primary: &str,
    critic: Option<&str>,
    disagreement: bool,
) -> Decision {
    if needs_critique(&job.kind) {
        if let Some(c) = critic {
            if let Ok((text, _)) = model
                .ask(
                    Role::Orchestrator,
                    &decision_prompt(primary, c, &job.objective),
                    &[],
                )
                .await
            {
                return parse_decision(&text, Some(!disagreement));
            }
        }
    }
    parse_decision(primary, if critic.is_some() { Some(!disagreement) } else { None })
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

    // 1) Recover interrupted work, then pick the next job (durable resume).
    let job = {
        let conn = state.store.lock();
        ensure_schema(&conn)?;
        recover(&conn)?;
        match next_job(&conn)? {
            Some(j) => j,
            None => {
                drop(conn);
                let _ = seed_self_analysis(state);
                let c2 = state.store.lock();
                match next_job(&c2)? {
                    Some(j) => j,
                    None => {
                        drop(c2);
                        let _ = enqueue_next_exploration(state);
                        let c3 = state.store.lock();
                        match next_job(&c3)? {
                            Some(j) => j,
                            None => {
                                cycle.summary = "queue empty; nothing to do".into();
                                cycle.ended_at = now();
                                let _ = insert_cycle(&c3, &cycle);
                                return Ok(cycle);
                            }
                        }
                    }
                }
            }
        }
    };

    // 2) Mark running + checkpoint (loop position), then release the lock before any await.
    {
        let conn = state.store.lock();
        let cp = json!({"stage": "primary", "at": now()});
        conn.execute(
            "UPDATE night_queue SET status='running', checkpoint_json=?1, updated_at=?2 WHERE id=?3",
            params![serde_json::to_string(&cp).unwrap_or_else(|_| "null".into()), now(), job.id],
        )
        .map_err(|e| e.to_string())?;
    }
    let mut job = job;
    job.status = "running".into();

    // 3) Primary work via the role's provider.
    let role = primary_role_of(&job.kind);
    let ctx = context_brief(state, &job.kind);
    let prompt = prompt_for(&job.kind, &job.objective, &ctx);
    let (primary, primary_provider) = match model.ask(role, &prompt, &[]).await {
        Ok(v) => v,
        Err(e) => {
            // Provider failure must not poison-loop the same job forever: count the attempt,
            // requeue while budget remains (quota cooldown will route elsewhere), else fail it
            // terminally and open an investigation. The cycle itself still completes & records.
            let attempts = job.attempts + 1;
            let new_status = if attempts < job.max_attempts { "queued" } else { "failed" };
            {
                let conn = state.store.lock();
                let result = json!({
                    "stage": "primary",
                    "error": e.clone(),
                    "role": format!("{:?}", role),
                });
                let _ = set_status_full(&conn, &job.id, new_status, &result, None, "model-error", attempts);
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
            let dis = detect_disagreement(&primary, &cres.0);
            (Some(cres.0), Some(cres.1), dis)
        }
    } else {
        (None, None, false)
    };

    // 5) Arbitration / self-criticism (the 7-question loop).
    let decision = decide(state, model, &job, &primary, critic.as_deref(), disagreement).await;

    // 6) Verification gate (isolated; never auto-merges).
    let verification = verifier
        .verify(&job, &primary)
        .await
        .unwrap_or(Verification {
            passed: false,
            method: "error".into(),
            log: "verifier failed".into(),
        });

    // 7) Transition + never-stop logic.
    let attempts = job.attempts + 1;
    let new_status: &str;
    if verification.passed {
        new_status = "validated_awaiting_approval";
        maybe_write_skill(state, &job, &primary);
    } else {
        if attempts < job.max_attempts {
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
        let _ = crate::forge::open_pr_for_job(state, &job, &primary, &primary_provider, critic_provider.as_deref());
    } else if new_status == "failed" {
        let _ = crate::forge::open_issue_for_failure(state, &job, &verification.method);
    }

    // 8) Keep the engine alive: ensure there is always more to do.
    let _ = enqueue_next_exploration(state);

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
    let running = state
        .runs
        .lock()
        .map(|r| r.get("night_engine").map(|t| !t.is_cancelled()).unwrap_or(false))
        .unwrap_or(false);
    let conn = state.store.lock();
    let _ = ensure_schema(&conn);
    let counts = count_by_status(&conn);
    json!({
        "enabled": enabled,
        "running": running,
        "counts_by_status": counts,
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
    loop {
        if token.is_cancelled() {
            break;
        }
        let enabled = state.setting("night_engine.enabled").as_deref() == Some("on");
        if enabled {
            let model = LiveModel {
                state: state.clone(),
            };
            let verifier = RealVerifier {
                state: state.clone(),
            };
            let _ = tokio::time::timeout(Duration::from_secs(300), run_cycle(&state, &model, &verifier)).await;
        }
        tokio::select! {
            _ = token.cancelled() => break,
            _ = tokio::time::sleep(Duration::from_secs(CYCLE_INTERVAL)) => {}
        }
    }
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
    let n = seed_self_analysis(state.inner())?;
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
                last_status: "ok".into(),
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
                    last_status: "ok".into(),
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
                    last_status: "ok".into(),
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
        bump_quota(&state, "kilo", true);
        bump_quota(&state, "kilo", false); // failed attempts count toward RPM too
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
        let closed = resolve_graph_contradictions(&conn).unwrap();
        assert_eq!(closed, 1);
        let r1 = conn.query_row("SELECT invalid_at FROM graph_relations WHERE id='r1'", [], |r| r.get::<_, Option<i64>>(0)).unwrap();
        assert_eq!(r1, Some(200)); // closed at the newer fact's valid_at
        let r3 = conn.query_row("SELECT invalid_at FROM graph_relations WHERE id='r3'", [], |r| r.get::<_, Option<i64>>(0)).unwrap();
        assert_eq!(r3, None); // unrelated fact untouched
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
        fn ask(&self, _role: Role, _prompt: &str, _exclude: &[String]) -> BoxFuture<'_, Result<(String, String), String>> {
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
}
