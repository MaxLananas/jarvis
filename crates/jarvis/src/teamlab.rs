//! PowerLab — la vraie équipe d'agents.
//!
//! Un objectif arrive, l'Orchestrateur le découpe en sous-tâches de rôles spécialisés
//! (Chercheur, Développeur, Scientifique, Rédacteur), les sous-agents les exécutent **en
//! parallèle** sur un tableau noir partagé (mémoire du magasin, relue entre phases), le
//! Scientifique expérimente sur ce qui existe déjà, le Critique relit adversarialement,
//! l'Orchestrateur fusionne, le Vérificateur contrôle la synthèse. Chaque appel est tracé,
//! budgété (total + par rôle) et annulable ; chaque run est persisté et inspectable.
//! Le modèle est injectable (`TeamModel`) : la production route par les quotas du moteur
//! de nuit, les tests tournent hors-ligne avec un faux modèle déterministe.

use crate::nightengine::{bump_quota, pick_provider, Role as NightRole};
use crate::providers::{complete_once_with_target, ProviderTarget};
use crate::store::{log_activity, new_id, now, Store};
use crate::AppState;
use rusqlite::{params, Connection};
use serde_json::{json, Value};
use std::collections::HashMap;
use std::future::Future;
use std::pin::Pin;
use std::sync::Arc;
use std::time::{Duration, Instant};
use tokio_util::sync::CancellationToken;

pub type BoxFuture<'a, T> = Pin<Box<dyn Future<Output = T> + Send + 'a>>;

// ─────────────────────────────────────────────────────────────────────────────
// Roster
// ─────────────────────────────────────────────────────────────────────────────

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Role {
    Orchestrator,
    Researcher,
    Developer,
    Scientist,
    Critic,
    Verifier,
    Writer,
}

impl Role {
    pub fn all() -> [Role; 7] {
        [
            Role::Orchestrator,
            Role::Researcher,
            Role::Developer,
            Role::Scientist,
            Role::Critic,
            Role::Verifier,
            Role::Writer,
        ]
    }

    pub fn id(self) -> &'static str {
        match self {
            Role::Orchestrator => "orchestrator",
            Role::Researcher => "researcher",
            Role::Developer => "developer",
            Role::Scientist => "scientist",
            Role::Critic => "critic",
            Role::Verifier => "verifier",
            Role::Writer => "writer",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Role::Orchestrator => "Orchestrateur",
            Role::Researcher => "Chercheur",
            Role::Developer => "Développeur",
            Role::Scientist => "Scientifique",
            Role::Critic => "Critique",
            Role::Verifier => "Vérificateur",
            Role::Writer => "Rédacteur",
        }
    }

    pub fn from_id(raw: &str) -> Option<Role> {
        match raw.trim().to_lowercase().as_str() {
            "orchestrator" | "orchestrateur" => Some(Role::Orchestrator),
            "researcher" | "chercheur" | "librarian" => Some(Role::Researcher),
            "developer" | "développeur" | "developpeur" | "dev" | "implementer" => {
                Some(Role::Developer)
            }
            "scientist" | "scientifique" | "experimenter" => Some(Role::Scientist),
            "critic" | "critique" | "reviewer" => Some(Role::Critic),
            "verifier" | "vérificateur" | "verificateur" => Some(Role::Verifier),
            "writer" | "rédacteur" | "redacteur" => Some(Role::Writer),
            _ => None,
        }
    }

    pub fn night_role(self) -> NightRole {
        match self {
            Role::Orchestrator => NightRole::Orchestrator,
            Role::Researcher => NightRole::Researcher,
            Role::Developer | Role::Writer => NightRole::Implementer,
            Role::Scientist => NightRole::Architect,
            Role::Critic => NightRole::Critic,
            Role::Verifier => NightRole::Verifier,
        }
    }

    pub fn system(self) -> &'static str {
        match self {
            Role::Orchestrator => "Tu es l'orchestrateur de l'équipe PowerLab de Jarvis. Tu découpes, tu arbitres, tu fusionnes. Tes décisions sont concrètes, brèves et justifiées en une phrase. Tu réponds dans la langue de l'objectif.",
            Role::Researcher => "Tu es le chercheur de l'équipe PowerLab. Tu investigues, compares les approches, cites tes sources et tes incertitudes. Jamais d'invention : ce que tu ne sais pas, tu le dis.",
            Role::Developer => "Tu es le développeur de l'équipe PowerLab, sur une machine Windows. Tu produis du code ou un patch concret et minimal, avec les tests qui le prouvent. Pas de plans à la place du livrable.",
            Role::Scientist => "Tu es le scientifique-expérimentateur de l'équipe PowerLab. Hypothèse falsifiable, protocole minimal, mesure, verdict. Tu distingues ce qui est prouvé de ce qui est plausible.",
            Role::Critic => "Tu es le critique adversarial de l'équipe PowerLab — un autre modèle que l'auteur, exprès. Tu cherches les failles, les preuves manquantes et les angles morts. Si tu rejettes, écris « rejet ». Si tu approuves, écris « accept ».",
            Role::Verifier => "Tu es le vérificateur de l'équipe PowerLab. Tu contrôles chaque affirmation vérifiable d'une synthèse : preuve présente ou non, cohérence, chiffres. Sortie : liste de points vérifiés et de points risqués.",
            Role::Writer => "Tu es le rédacteur de l'équipe PowerLab. Tu transformes la matière brute des collègues en un texte clair, structuré, dans la langue demandée — sans ajouter de faits.",
        }
    }
}

// ─────────────────────────────────────────────────────────────────────────────
// Presets & budgets
// ─────────────────────────────────────────────────────────────────────────────

#[derive(Clone, Debug)]
pub struct Preset {
    pub id: &'static str,
    pub label: &'static str,
    pub roles: &'static [&'static str],
}

pub const PRESETS: &[Preset] = &[
    Preset {
        id: "dev-squad",
        label: "Équipe dev",
        roles: &["orchestrator", "researcher", "developer", "critic", "verifier"],
    },
    Preset {
        id: "lab",
        label: "Lab scientifique",
        roles: &["orchestrator", "scientist", "developer", "critic"],
    },
    Preset {
        id: "night-crew",
        label: "Équipage de nuit",
        roles: &["orchestrator", "researcher", "developer", "writer", "critic", "verifier"],
    },
    Preset {
        id: "audit",
        label: "Audit croisé",
        roles: &["orchestrator", "researcher", "critic", "verifier"],
    },
    Preset {
        id: "solo",
        label: "Solo",
        roles: &["orchestrator"],
    },
];

pub fn preset_by_id(id: &str) -> Option<&'static Preset> {
    PRESETS.iter().find(|p| p.id == id)
}

pub fn presets_json() -> Value {
    json!({
        "presets": PRESETS.iter().map(|p| json!({
            "id": p.id,
            "label": p.label,
            "roles": p.roles.iter().filter_map(|r| Role::from_id(r)).map(|r| json!({"id": r.id(), "label": r.label()})).collect::<Vec<_>>(),
        })).collect::<Vec<_>>(),
        "roles": Role::all().iter().map(|r| json!({"id": r.id(), "label": r.label()})).collect::<Vec<_>>(),
    })
}

#[derive(Clone, Debug)]
pub struct Budget {
    pub max_calls: usize,
    pub max_calls_per_role: usize,
    pub max_answer_chars: usize,
    /// Hard wall-clock bound for the whole run (0 = unlimited). A slow or dead
    /// provider must never stretch a run past its caller's timeout again.
    pub deadline_seconds: u64,
}

impl Default for Budget {
    fn default() -> Self {
        Budget {
            max_calls: 24,
            max_calls_per_role: 6,
            max_answer_chars: 12_000,
            deadline_seconds: 0,
        }
    }
}

// ─────────────────────────────────────────────────────────────────────────────
// Model seam (live = quota-routed providers; tests = deterministic fake)
// ─────────────────────────────────────────────────────────────────────────────

pub trait TeamModel: Send + Sync {
    fn ask(&self, role: Role, prompt: &str) -> BoxFuture<'_, Result<String, String>>;

    /// Parallel batch. Contract: results aligned with the input order,
    /// each `(answer, error, ms)`.
    fn ask_many<'a>(
        &'a self,
        specs: Vec<(Role, String)>,
    ) -> BoxFuture<'a, Vec<(String, Option<String>, u64)>> {
        Box::pin(async move {
            let mut out = Vec::with_capacity(specs.len());
            for (role, prompt) in specs {
                let started = Instant::now();
                match self.ask(role, &prompt).await {
                    Ok(text) => out.push((text, None, started.elapsed().as_millis() as u64)),
                    Err(e) => out.push((String::new(), Some(e), started.elapsed().as_millis() as u64)),
                }
            }
            out
        })
    }
}

pub struct LiveTeamModel {
    pub state: Arc<AppState>,
}

impl TeamModel for LiveTeamModel {
    fn ask(&self, role: Role, prompt: &str) -> BoxFuture<'_, Result<String, String>> {
        let state = self.state.clone();
        let prompt = prompt.to_string();
        Box::pin(async move {
            // Audit 2026-12-29: one dead provider used to eat a full 180 s timeout and
            // fail the call (37 mission attempts died exactly like this). Fail over to
            // the next eligible provider instead, max 3 tries, 120 s each; quota
            // cooldowns (bump_quota) make pick_provider skip freshly-failed presets.
            let mut tried: Vec<String> = Vec::new();
            let mut last_err = String::new();
            for _ in 0..3 {
                let provider = match pick_provider(&state, role.night_role(), &tried) {
                    Ok(p) => p,
                    Err(e) => return Err(if last_err.is_empty() { e } else { last_err }),
                };
                tried.push(provider.clone());
                let target = match ProviderTarget::from_preset(&state, &provider, None) {
                    Ok(t) => t,
                    Err(e) => {
                        last_err = format!("{provider}: {e}");
                        continue;
                    }
                };
                let res = tokio::time::timeout(
                    Duration::from_secs(120),
                    complete_once_with_target(&state, &target, &prompt, Some(role.system()), None),
                )
                .await;
                match res {
                    Ok(Ok(text)) if !text.trim().is_empty() => {
                        bump_quota(&state, &provider, true, None, "team");
                        return Ok(text);
                    }
                    Ok(Ok(_)) => {
                        bump_quota(&state, &provider, false, None, "team");
                        last_err = format!("provider {provider} returned empty output");
                    }
                    Ok(Err(e)) => {
                        bump_quota(&state, &provider, false, None, "team");
                        last_err = format!("{provider}: {e}");
                    }
                    Err(_) => {
                        bump_quota(&state, &provider, false, None, "team");
                        last_err = format!("provider {provider} timed out (120 s)");
                    }
                }
            }
            Err(last_err)
        })
    }

    fn ask_many<'a>(
        &'a self,
        specs: Vec<(Role, String)>,
    ) -> BoxFuture<'a, Vec<(String, Option<String>, u64)>> {
        let state = self.state.clone();
        Box::pin(async move {
            // Parallelism comes from the sub-agents runner (semaphore-bounded); each spec
            // still gets a quota-routed preset and its role system prompt. Names carry the
            // input index so arrival order can be mapped back to spec order.
            let mut sub_specs = Vec::with_capacity(specs.len());
            for (index, (role, prompt)) in specs.iter().enumerate() {
                let preset = pick_provider(&state, role.night_role(), &[]).ok();
                sub_specs.push(crate::subagents::Spec {
                    name: format!("{}#{index}", role.id()),
                    task: prompt.clone(),
                    model: None,
                    preset,
                    max_seconds: 120, // audit 2026-12-29: align sub-agent budget with failover tries (was 180s on one dead provider)
                    system: Some(role.system().to_string()),
                });
            }
            let outcomes = crate::subagents::run_many(&state, sub_specs).await;
            let mut by_index: HashMap<usize, (String, Option<String>, u64)> = HashMap::new();
            for outcome in outcomes {
                if let Some(p) = outcome.name.rsplit('#').next() {
                    if let Ok(index) = p.parse::<usize>() {
                        if !outcome.preset.is_empty() {
                            bump_quota(&state, &outcome.preset, outcome.error.is_none(), None, "team");
                        }
                        by_index.insert(index, (outcome.answer, outcome.error, outcome.ms));
                    }
                }
            }
            (0..specs.len())
                .map(|index| {
                    by_index
                        .remove(&index)
                        .unwrap_or_else(|| (String::new(), Some("lost outcome".to_string()), 0))
                })
                .collect()
        })
    }
}

/// Deterministic test double: canned answer per role id (or "default"), optional forced failures.
pub struct FakeTeamModel {
    pub answers: HashMap<String, String>,
    pub fail: Vec<String>,
}

impl TeamModel for FakeTeamModel {
    fn ask(&self, role: Role, _prompt: &str) -> BoxFuture<'_, Result<String, String>> {
        let id = role.id().to_string();
        let fail = self.fail.contains(&id);
        let answer = self
            .answers
            .get(&id)
            .or_else(|| self.answers.get("default"))
            .cloned()
            .unwrap_or_else(|| format!("ok-{id}"));
        Box::pin(async move {
            if fail {
                Err("fake failure".to_string())
            } else {
                Ok(answer)
            }
        })
    }
}

// ─────────────────────────────────────────────────────────────────────────────
// Trace & outcome
// ─────────────────────────────────────────────────────────────────────────────

#[derive(Clone, Debug)]
pub struct CallTrace {
    pub role: String,
    pub phase: String,
    pub ok: bool,
    pub ms: u64,
    pub chars: usize,
}

impl CallTrace {
    fn to_json(&self) -> Value {
        json!({"role": self.role, "phase": self.phase, "ok": self.ok, "ms": self.ms, "chars": self.chars})
    }
}

#[derive(Clone, Debug)]
pub struct SubResult {
    pub role: String,
    pub task: String,
    pub answer: String,
    pub error: Option<String>,
    pub ms: u64,
}

#[derive(Clone, Debug)]
pub struct TeamOutcome {
    pub run_id: String,
    pub preset: String,
    pub goal: String,
    pub final_text: String,
    pub subs: Vec<SubResult>,
    pub critic: Option<String>,
    pub critic_disagrees: bool,
    pub verifier_note: Option<String>,
    pub trace: Vec<CallTrace>,
    pub calls_used: usize,
    pub cancelled: bool,
}

fn clip(text: &str, max_chars: usize) -> String {
    if text.chars().count() <= max_chars {
        text.to_string()
    } else {
        let cut: String = text.chars().take(max_chars).collect();
        format!("{cut}…[tronqué]")
    }
}

/// Parse the orchestrator's plan ("- role: tâche" lines). Anything unparsable falls back
/// to one spec per execution role of the preset — the team never plans itself into a wall.
pub fn parse_plan(text: &str, preset: &Preset, goal: &str) -> Vec<(Role, String)> {
    let mut out: Vec<(Role, String)> = Vec::new();
    for line in text.lines() {
        let line = line.trim().trim_start_matches('-').trim();
        let Some((head, tail)) = line.split_once(':') else {
            continue;
        };
        let Some(role) = Role::from_id(head) else {
            continue;
        };
        if role == Role::Orchestrator {
            continue;
        }
        let task = tail.trim().to_string();
        if task.is_empty() {
            continue;
        }
        out.push((role, task));
        if out.len() >= 8 {
            break;
        }
    }
    if out.is_empty() {
        for role_id in preset.roles {
            if let Some(role) = Role::from_id(role_id) {
                if role != Role::Orchestrator {
                    out.push((role, goal.to_string()));
                }
            }
        }
    }
    if out.is_empty() {
        out.push((Role::Developer, goal.to_string()));
    }
    out
}

fn board_snapshot(subs: &[SubResult], per_sub_cap: usize) -> String {
    let mut board = String::new();
    for sub in subs.iter().filter(|s| s.error.is_none()) {
        board.push_str(&format!(
            "- [{}] {}\n{}\n\n",
            sub.role,
            sub.task,
            clip(&sub.answer, per_sub_cap)
        ));
    }
    if board.trim().is_empty() {
        "(vide pour le moment)".to_string()
    } else {
        board
    }
}

struct Exec<'a> {
    model: &'a dyn TeamModel,
    budget: &'a Budget,
    cancel: &'a CancellationToken,
    deadline: Option<Instant>,
    calls: usize,
    role_calls: HashMap<String, usize>,
    trace: Vec<CallTrace>,
}

impl<'a> Exec<'a> {
    fn may_call(&self, role: Role) -> bool {
        if self.cancel.is_cancelled() || self.calls >= self.budget.max_calls {
            return false;
        }
        if let Some(d) = self.deadline {
            if Instant::now() >= d {
                return false;
            }
        }
        self.role_calls.get(role.id()).copied().unwrap_or(0) < self.budget.max_calls_per_role
    }

    fn charge(&mut self, trace: CallTrace) {
        self.calls += 1;
        *self.role_calls.entry(trace.role.clone()).or_insert(0) += 1;
        self.trace.push(trace);
    }

    async fn ask(&mut self, role: Role, phase: &str, prompt: &str) -> Option<String> {
        if !self.may_call(role) {
            return None;
        }
        let started = Instant::now();
        // Deadline globale du run : un appel lent ne peut pas dépasser le budget
        // restant (avant, un run pouvait dépasser le timeout de cycle et laisser
        // des lignes team_runs zombies).
        let result = match self.deadline {
            Some(d) => {
                let remaining = d.saturating_duration_since(Instant::now());
                match tokio::time::timeout(remaining, self.model.ask(role, prompt)).await {
                    Ok(r) => r,
                    Err(_) => Err("team deadline exceeded".to_string()),
                }
            }
            None => self.model.ask(role, prompt).await,
        };
        let ms = started.elapsed().as_millis() as u64;
        match result {
            Ok(text) if !text.trim().is_empty() => {
                // Audit 2026-12-29: the 12k cap clipped orchestrator syntheses mid-section
                // (a whole business report lost its final sections). Merge/orchestrator
                // answers get a 4x budget; ordinary sub answers stay clipped.
                let cap = if phase == "merge" || matches!(role, Role::Orchestrator) {
                    self.budget.max_answer_chars * 4
                } else {
                    self.budget.max_answer_chars
                };
                let answer = clip(&text, cap);
                self.charge(CallTrace {
                    role: role.id().to_string(),
                    phase: phase.to_string(),
                    ok: true,
                    ms,
                    chars: answer.chars().count(),
                });
                Some(answer)
            }
            Ok(_) => {
                self.charge(CallTrace {
                    role: role.id().to_string(),
                    phase: phase.to_string(),
                    ok: false,
                    ms,
                    chars: 0,
                });
                None
            }
            Err(_) => {
                self.charge(CallTrace {
                    role: role.id().to_string(),
                    phase: phase.to_string(),
                    ok: false,
                    ms,
                    chars: 0,
                });
                None
            }
        }
    }

    async fn ask_many(&mut self, phase: &str, specs: Vec<(Role, String)>) -> Vec<(String, Option<String>, u64)> {
        let mut taken: Vec<(Role, String)> = Vec::new();
        let mut skipped = 0usize;
        for spec in specs {
            if self.may_call(spec.0) && taken.len() + skipped < self.budget.max_calls.saturating_sub(self.calls) {
                taken.push(spec);
            } else {
                skipped += 1;
            }
        }
        if taken.is_empty() {
            return Vec::new();
        }
        let results = match self.deadline {
            Some(d) => {
                let remaining = d.saturating_duration_since(Instant::now());
                match tokio::time::timeout(remaining, self.model.ask_many(taken.clone())).await {
                    Ok(r) => r,
                    Err(_) => taken
                        .iter()
                        .map(|_| (String::new(), Some("team deadline exceeded".to_string()), 0))
                        .collect(),
                }
            }
            None => self.model.ask_many(taken.clone()).await,
        };
        let mut out = Vec::with_capacity(taken.len());
        for ((role, _), (answer, error, ms)) in taken.iter().zip(results.into_iter()) {
            let ok = error.is_none() && !answer.trim().is_empty();
            let answer = if ok {
                let cap = if matches!(role, Role::Orchestrator) { self.budget.max_answer_chars * 4 } else { self.budget.max_answer_chars };
                clip(&answer, cap)
            } else { String::new() };
            self.charge(CallTrace {
                role: role.id().to_string(),
                phase: phase.to_string(),
                ok,
                ms,
                chars: answer.chars().count(),
            });
            out.push((
                answer,
                if ok { None } else { error.or_else(|| Some("empty answer".to_string())) },
                ms,
            ));
        }
        out
    }
}

// ─────────────────────────────────────────────────────────────────────────────
// Persistence (team_runs)
// ─────────────────────────────────────────────────────────────────────────────

pub fn ensure_schema(conn: &Connection) -> Result<(), String> {
    conn.execute_batch(
        "CREATE TABLE IF NOT EXISTS team_runs(
            id TEXT PRIMARY KEY,
            preset TEXT NOT NULL,
            goal TEXT NOT NULL,
            status TEXT NOT NULL DEFAULT 'running',
            started_at INTEGER NOT NULL,
            ended_at INTEGER,
            calls INTEGER NOT NULL DEFAULT 0,
            result_json TEXT NOT NULL DEFAULT 'null',
            trace_json TEXT NOT NULL DEFAULT 'null',
            meta_json TEXT NOT NULL DEFAULT '{}'
        );
        CREATE INDEX IF NOT EXISTS team_runs_time ON team_runs(ended_at DESC);",
    )
    .map_err(|e| e.to_string())
}

fn start_row(store: &Store, run_id: &str, preset_id: &str, goal: &str, meta: &Value) {
    {
        let conn = store.lock();
        let _ = ensure_schema(&conn);
        let _ = conn.execute(
            "INSERT INTO team_runs(id, preset, goal, status, started_at, result_json, trace_json, meta_json)
             VALUES(?1,?2,?3,'running',?4,'null','null',?5)
             ON CONFLICT(id) DO UPDATE SET status='running', meta_json=?5",
            params![
                run_id,
                preset_id,
                clip(goal, 2_000),
                now(),
                serde_json::to_string(meta).unwrap_or_else(|_| "{}".into())
            ],
        );
    }
}

fn finish_row(store: &Store, outcome: &TeamOutcome) {
    let conn = store.lock();
    let _ = ensure_schema(&conn);
    // A run may finish without start_row ever having run (core-only callers, recovery
    // paths): create the row first so the UPDATE below always has something to land on.
    let _ = conn.execute(
        "INSERT OR IGNORE INTO team_runs(id, preset, goal, status, started_at) VALUES(?1,?2,?3,'running',?4)",
        params![outcome.run_id, outcome.preset, clip(&outcome.goal, 2_000), now()],
    );
    let result = json!({
        "final": outcome.final_text,
        "criticDisagrees": outcome.critic_disagrees,
        "critic": outcome.critic,
        "verifierNote": outcome.verifier_note,
        "subs": outcome.subs.iter().map(|s| json!({
            "role": s.role, "task": s.task, "answer": s.answer, "error": s.error, "ms": s.ms,
        })).collect::<Vec<_>>(),
    });
    let trace: Vec<Value> = outcome.trace.iter().map(|t| t.to_json()).collect();
    let _ = conn.execute(
        "UPDATE team_runs SET status=?1, ended_at=?2, calls=?3, result_json=?4, trace_json=?5 WHERE id=?6",
        params![
            if outcome.cancelled { "cancelled" } else { "done" },
            now(),
            outcome.calls_used as i64,
            serde_json::to_string(&result).unwrap_or_else(|_| "null".into()),
            serde_json::to_string(&trace).unwrap_or_else(|_| "null".into()),
            outcome.run_id,
        ],
    );
}

pub fn get_run(store: &Store, run_id: &str) -> Option<Value> {
    let conn = store.lock();
    let _ = ensure_schema(&conn);
    conn.query_row(
        "SELECT preset, goal, status, started_at, ended_at, calls, result_json, trace_json, meta_json FROM team_runs WHERE id=?1",
        params![run_id],
        |row| {
            let result: String = row.get(6)?;
            let trace: String = row.get(7)?;
            let meta: String = row.get(8)?;
            Ok(json!({
                "id": run_id,
                "preset": row.get::<_, String>(0)?,
                "goal": row.get::<_, String>(1)?,
                "status": row.get::<_, String>(2)?,
                "startedAt": row.get::<_, i64>(3)?,
                "endedAt": row.get::<_, Option<i64>>(4)?,
                "calls": row.get::<_, i64>(5)?,
                "result": serde_json::from_str::<Value>(&result).unwrap_or(Value::Null),
                "trace": serde_json::from_str::<Value>(&trace).unwrap_or(Value::Null),
                "meta": serde_json::from_str::<Value>(&meta).unwrap_or(Value::Null),
            }))
        },
    )
    .ok()
}

pub fn list_runs(store: &Store, limit: usize) -> Vec<Value> {
    let conn = store.lock();
    let _ = ensure_schema(&conn);
    let Ok(mut stmt) = conn.prepare(
        "SELECT id, preset, goal, status, started_at, ended_at, calls, result_json FROM team_runs ORDER BY started_at DESC LIMIT ?1",
    ) else {
        return Vec::new();
    };
    let rows = stmt.query_map(params![limit.min(100) as i64], |row| {
        let result_raw: String = row.get(7)?;
        let result: Value = serde_json::from_str(&result_raw).unwrap_or(Value::Null);
        let preview = result
            .get("final")
            .and_then(Value::as_str)
            .map(|f| clip(f, 160))
            .unwrap_or_default();
        Ok(json!({
            "id": row.get::<_, String>(0)?,
            "preset": row.get::<_, String>(1)?,
            "goal": row.get::<_, String>(2)?,
            "status": row.get::<_, String>(3)?,
            "startedAt": row.get::<_, i64>(4)?,
            "endedAt": row.get::<_, Option<i64>>(5)?,
            "calls": row.get::<_, i64>(6)?,
            "preview": preview,
            "criticDisagrees": result.get("criticDisagrees").and_then(Value::as_bool).unwrap_or(false),
        }))
    });
    rows.map(|r| r.flatten().collect()).unwrap_or_default()
}

// ─────────────────────────────────────────────────────────────────────────────
// The run itself
// ─────────────────────────────────────────────────────────────────────────────

pub async fn run_team_core(
    store: &Store,
    model: &dyn TeamModel,
    run_id: &str,
    goal: &str,
    preset: &'static Preset,
    budget: &Budget,
    cancel: &CancellationToken,
) -> TeamOutcome {
    let deadline = if budget.deadline_seconds > 0 {
        Some(Instant::now() + Duration::from_secs(budget.deadline_seconds))
    } else {
        None
    };
    let mut exec = Exec {
        model,
        budget,
        cancel,
        deadline,
        calls: 0,
        role_calls: HashMap::new(),
        trace: Vec::new(),
    };

    // 1) Plan: the orchestrator decomposes the goal into role tasks.
    let max_specs = preset.roles.len().saturating_mul(2).max(2).min(8);
    let plan_prompt = format!(
        "Objectif : {goal}\n\nDécoupe cet objectif en sous-tâches spécialisées. Une par ligne, format exact : '- <rôle>: <tâche concrète et autonome>'. Rôles permis : researcher, developer, scientist, writer, critic, verifier. {max_specs} lignes maximum, aucun texte hors de la liste."
    );
    let planned = exec
        .ask(Role::Orchestrator, "plan", &plan_prompt)
        .await
        .map(|text| parse_plan(&text, preset, goal))
        .unwrap_or_else(|| parse_plan("", preset, goal));

    // 2) Execute: sub-agents in parallel over the shared blackboard (still empty here;
    //    later phases read what this phase leaves behind).
    let exec_specs: Vec<(Role, String)> = planned
        .iter()
        .map(|(role, task)| {
            (
                *role,
                format!(
                    "Objectif global : {goal}\n\nTa tâche : {task}\n\nTableau noir partagé de l'équipe :\n{}\n\nProduis directement le résultat concret, pas un plan pour l'obtenir.",
                    board_snapshot(&[], 1_500)
                ),
            )
        })
        .collect();
    let exec_results = exec.ask_many("execute", exec_specs).await;
    let mut subs: Vec<SubResult> = planned
        .iter()
        .zip(exec_results.into_iter())
        .map(|((role, task), (answer, error, ms))| SubResult {
            role: role.id().to_string(),
            task: task.clone(),
            answer,
            error,
            ms,
        })
        .collect();

    // Blackboard: every successful contribution becomes a working memory the team (and
    // the night drain, and tomorrow's chat) can recall by content.
    {
        let conn = store.lock();
        for sub in subs.iter().filter(|s| s.error.is_none()) {
            let role = Role::from_id(&sub.role).unwrap_or(Role::Developer);
            let _ = crate::memory::remember(
                &conn,
                "working",
                &format!("[team:{run_id}] {}", role.label()),
                &sub.answer,
                &["team".to_string(), preset.id.to_string()],
                5,
            );
        }
    }

    // 3) Scientist: experiment over what the board already contains.
    if preset.roles.contains(&"scientist") && !cancel.is_cancelled() {
        let prompt = format!(
            "Objectif : {goal}\n\nTableau noir actuel :\n{}\n\nFormule une hypothèse falsifiable, le protocole minimal pour la trancher (mesure ou mini-expérience), ce que les résultats actuels prouvent déjà — et ton verdict.",
            board_snapshot(&subs, 3_000)
        );
        if let Some(text) = exec.ask(Role::Scientist, "experiment", &prompt).await {
            subs.push(SubResult {
                role: "scientist".to_string(),
                task: "Expérimentation sur le tableau noir".to_string(),
                answer: text,
                error: None,
                ms: 0,
            });
        }
    }

    // 4) Critic: adversarial read by a different model.
    let mut critic: Option<String> = None;
    let mut critic_disagrees = false;
    if preset.roles.contains(&"critic") && !cancel.is_cancelled() {
        let primary: String = subs
            .iter()
            .filter(|s| s.error.is_none())
            .map(|s| s.answer.clone())
            .collect::<Vec<_>>()
            .join("\n\n");
        let prompt = format!(
            "Objectif : {goal}\n\nContributions de l'équipe :\n{}\n\nRelis adversarialement : failles, preuves manquantes, affirmations gratuites. Si tu rejettes l'ensemble, écris « rejet » et pourquoi. Si c'est solide, écris « accept ».",
            board_snapshot(&subs, 4_000)
        );
        if let Some(text) = exec.ask(Role::Critic, "critique", &prompt).await {
            critic_disagrees = crate::nightengine::detect_disagreement(&primary, &text);
            critic = Some(text);
        }
    }

    // 5) Merge: the orchestrator fuses everything into the final answer.
    let merge_prompt = format!(
        "Objectif : {goal}\n\nTableau noir final :\n{}\n\nCritique adverse :\n{}\n\nFusionne en une réponse finale unique, structurée, dans la langue de l'objectif. Garde les faits vérifiables, tranche les désaccords en les signalant, n'invente rien.",
        board_snapshot(&subs, 8_000),
        critic.as_deref().unwrap_or("(aucune critique produite)")
    );
    let merged = exec.ask(Role::Orchestrator, "merge", &merge_prompt).await;

    let mut final_text = match merged {
        Some(text) => text,
        None => {
            // Deterministic fallback: the team always hands back its raw work.
            let mut out = format!("# {goal}\n");
            for sub in subs.iter().filter(|s| s.error.is_none()) {
                let role = Role::from_id(&sub.role).unwrap_or(Role::Developer);
                out.push_str(&format!("\n## {} — {}\n{}\n", role.label(), sub.task, sub.answer));
            }
            if let Some(c) = &critic {
                out.push_str(&format!("\n## Critique\n{c}\n"));
            }
            out
        }
    };

    // Completeness guard (audit 2026-12-29): if the merge answer hit the length cap, the
    // raw sub contributions still hold the cut-off sections — append them as an annex so
    // a budget clip can never silently amputate the deliverable again.
    if final_text.contains("…[tronqué]") {
        let mut annex = String::from("\n\n## Annexe — contributions brutes (synthèse tronquée par le budget)\n");
        for sub in subs.iter().filter(|s| s.error.is_none()) {
            let role = Role::from_id(&sub.role).unwrap_or(Role::Developer);
            annex.push_str(&format!("\n### {} — {}\n{}\n", role.label(), sub.task, sub.answer));
            if annex.chars().count() > 60_000 {
                break;
            }
        }
        final_text.push_str(&annex);
    }

    // 6) Verifier: line-by-line control of the synthesis (informational;
    //    the night verification gate remains the execution proof).
    let mut verifier_note: Option<String> = None;
    if preset.roles.contains(&"verifier") && !cancel.is_cancelled() {
        let prompt = format!(
            "Synthèse à vérifier :\n\n{}\n\nContrôle chaque affirmation vérifiable : preuve présente dans le tableau noir ou non, cohérence interne, chiffres suspects. Sortie : points vérifiés, points risqués, verdict en une ligne.",
            clip(&final_text, 6_000)
        );
        if let Some(text) = exec.ask(Role::Verifier, "verify", &prompt).await {
            if text.trim() == final_text.trim() {
                // Audit 2026-12-29: verifier-role outputs once echoed the synthesis back
                // verbatim (12k chars) instead of verifying it. Never paste an echo.
                verifier_note = Some("verifier echo detected: output identical to synthesis, discarded".into());
            } else {
                final_text.push_str(&format!("\n\n## Vérification de l'équipe\n{text}"));
                verifier_note = Some(text);
            }
        }
    }

    TeamOutcome {
        run_id: run_id.to_string(),
        preset: preset.id.to_string(),
        goal: goal.to_string(),
        final_text,
        subs,
        critic,
        critic_disagrees,
        verifier_note,
        trace: exec.trace.clone(),
        calls_used: exec.calls,
        cancelled: cancel.is_cancelled(),
    }
}

/// Night-engine entry point: one full team run, persisted, with quota routing.
pub async fn run_team_text(
    state: &Arc<AppState>,
    goal: &str,
    preset_id: &str,
) -> Result<TeamOutcome, String> {
    let preset = preset_by_id(preset_id).unwrap_or(&PRESETS[0]);
    let run_id = new_id("team");
    start_row(&state.store, &run_id, preset.id, goal, &json!({ "source": "night" }));
    let model = LiveTeamModel { state: state.clone() };
    let cancel = CancellationToken::new();
    let outcome = run_team_core(
        &state.store,
        &model,
        &run_id,
        goal,
        preset,
        &Budget {
            deadline_seconds: state
                .setting("night_engine.team_deadline_s")
                .and_then(|v| v.parse().ok())
                .unwrap_or(280)
                .clamp(60, 3600),
            ..Budget::default()
        },
        &cancel,
    )
    .await;
    finish_row(&state.store, &outcome);
    Ok(outcome)
}

// ─────────────────────────────────────────────────────────────────────────────
// Tauri commands
// ─────────────────────────────────────────────────────────────────────────────

#[tauri::command]
pub fn team_presets() -> Value {
    presets_json()
}

#[tauri::command]
pub async fn team_run_start(
    state: tauri::State<'_, Arc<AppState>>,
    goal: String,
    preset: Option<String>,
    max_calls: Option<usize>,
    session_id: Option<String>,
) -> Result<Value, String> {
    let goal = goal.trim().to_string();
    if goal.is_empty() {
        return Err("objectif vide".to_string());
    }
    if goal.chars().count() > 8_000 {
        return Err("objectif trop long (8 000 caractères max)".to_string());
    }
    let preset_id = preset.unwrap_or_else(|| "dev-squad".to_string());
    let preset = preset_by_id(&preset_id)
        .ok_or_else(|| format!("preset inconnu : {preset_id}"))?;
    let run_id = new_id("team");
    let meta = json!({ "source": "powerlab", "sessionId": session_id.clone().unwrap_or_default() });
    start_row(&state.store, &run_id, preset.id, &goal, &meta);

    let token = CancellationToken::new();
    {
        let mut runs = state.runs.lock().unwrap_or_else(|p| p.into_inner());
        runs.insert(format!("team:{run_id}"), token.clone());
    }
    let run_id_out = run_id.clone();
    let st = state.inner().clone();
    let budget = Budget {
        max_calls: max_calls.unwrap_or(24).clamp(1, 40),
        ..Budget::default()
    };
    tauri::async_runtime::spawn(async move {
        let model = LiveTeamModel { state: st.clone() };
        let outcome = run_team_core(&st.store, &model, &run_id, &goal, preset, &budget, &token).await;
        finish_row(&st.store, &outcome);
        if let Some(session) = &session_id {
            if !session.is_empty() && !outcome.final_text.trim().is_empty() {
                let conn = st.store.lock();
                let mut content = outcome.final_text.clone();
                if outcome.critic_disagrees {
                    content.push_str("\n\n⚠️ Le critique de l'équipe est en désaccord avec les contributions — voir le run PowerLab.");
                }
                let _ = conn.execute(
                    "INSERT INTO messages(id, session_id, role, content, created_at) VALUES(?1,?2,'assistant',?3,?4)",
                    params![new_id("msg"), session, clip(&content, 60_000), now()],
                );
            }
        }
        let conn = st.store.lock();
        log_activity(
            &conn,
            "team.run",
            "powerlab",
            &format!("Run {} ({}) terminé : {} appels", preset.label, preset.id, outcome.calls_used),
            &clip(&goal, 200),
            "medium",
            if outcome.cancelled { "warn" } else { "ok" },
            Some(&run_id),
        );
        st.finish_run(&format!("team:{run_id}"));
    });
    Ok(json!({ "runId": run_id_out, "preset": preset.id, "status": "running" }))
}

#[tauri::command]
pub fn team_run_status(
    state: tauri::State<'_, Arc<AppState>>,
    run_id: String,
) -> Result<Value, String> {
    get_run(&state.store, &run_id).ok_or_else(|| format!("run inconnu : {run_id}"))
}

#[tauri::command]
pub fn team_runs_list(
    state: tauri::State<'_, Arc<AppState>>,
    limit: Option<usize>,
) -> Vec<Value> {
    list_runs(&state.store, limit.unwrap_or(20))
}

#[tauri::command]
pub fn team_cancel(state: tauri::State<'_, Arc<AppState>>, run_id: String) -> bool {
    state.cancel_run(&format!("team:{run_id}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tmp_store(tag: &str) -> (Store, std::path::PathBuf) {
        let mut path = std::env::temp_dir();
        path.push(format!("jarvis-team-{tag}-{}.sqlite", &new_id("t")[2..]));
        let _ = std::fs::remove_file(&path);
        (Store::open(&path).expect("open temp store"), path)
    }

    fn fake(answers: Vec<(&str, &str)>, fail: Vec<&str>) -> FakeTeamModel {
        FakeTeamModel {
            answers: answers.into_iter().map(|(k, v)| (k.to_string(), v.to_string())).collect(),
            fail: fail.into_iter().map(|s| s.to_string()).collect(),
        }
    }

    #[test]
    fn presets_cover_the_roster() {
        let dev = preset_by_id("dev-squad").expect("dev-squad");
        assert!(dev.roles.contains(&"developer") && dev.roles.contains(&"critic"));
        assert!(preset_by_id("inexistant").is_none());
        let json = presets_json();
        assert!(json["presets"].as_array().map(|a| a.len()).unwrap_or(0) >= 4);
        assert_eq!(json["roles"].as_array().map(|a| a.len()).unwrap_or(0), 7);
    }

    #[test]
    fn plan_parsing_roles_and_fallback() {
        let preset = preset_by_id("dev-squad").unwrap();
        let text = "- researcher: fouille les prix\n- developer: écris le module\ntexte libre\n- orchestrateur: ignore-moi";
        let plan = parse_plan(text, preset, "objectif");
        assert_eq!(plan.len(), 2);
        assert_eq!(plan[0].0, Role::Researcher);
        assert_eq!(plan[1].0, Role::Developer);
        let fallback = parse_plan("rien de parsable", preset, "but");
        assert!(fallback.iter().any(|(r, _)| *r == Role::Researcher));
        assert!(fallback.iter().all(|(r, _)| *r != Role::Orchestrator));
    }

    #[tokio::test]
    async fn full_run_with_fake_model() {
        let (store, path) = tmp_store("full");
        let model = fake(
            vec![
                ("orchestrator", "- researcher: cherche\n- developer: code"),
                ("researcher", "RESEARCH-OK"),
                ("developer", "CODE-OK"),
                ("critic", "accept : solide"),
                ("verifier", "vérifié"),
            ],
            vec![],
        );
        // Orchestrator answers the same canned text for plan AND merge: the plan parses,
        // and the merge "synthesis" is that same text — fine for pipeline assertions.
        let out = run_team_core(
            &store,
            &model,
            "team-test1",
            "Faire le truc",
            preset_by_id("dev-squad").unwrap(),
            &Budget::default(),
            &CancellationToken::new(),
        )
        .await;
        assert!(out.subs.iter().any(|s| s.answer.contains("RESEARCH-OK")));
        assert!(out.subs.iter().any(|s| s.answer.contains("CODE-OK")));
        assert!(out.trace.iter().any(|t| t.phase == "plan"));
        assert!(out.trace.iter().any(|t| t.phase == "execute"));
        assert!(out.trace.iter().any(|t| t.phase == "merge"));
        assert!(!out.final_text.is_empty() && !out.cancelled);
        let _ = std::fs::remove_file(&path);
    }

    struct SlowTeamModel {
        delay_ms: u64,
    }

    impl TeamModel for SlowTeamModel {
        fn ask(&self, _role: Role, _prompt: &str) -> BoxFuture<'_, Result<String, String>> {
            let delay = self.delay_ms;
            Box::pin(async move {
                tokio::time::sleep(Duration::from_millis(delay)).await;
                Ok("réponse lente".to_string())
            })
        }
    }

    #[tokio::test]
    async fn team_deadline_bounds_slow_model() {
        let (store, path) = tmp_store("deadline");
        let model = SlowTeamModel { delay_ms: 30_000 };
        let budget = Budget { max_calls: 24, max_calls_per_role: 6, max_answer_chars: 1_000, deadline_seconds: 1 };
        let started = Instant::now();
        let out = run_team_core(
            &store,
            &model,
            "team-test-deadline",
            "But lent",
            preset_by_id("night-crew").unwrap(),
            &budget,
            &CancellationToken::new(),
        )
        .await;
        let elapsed = started.elapsed();
        assert!(
            elapsed < Duration::from_secs(20),
            "le run doit être borné par la deadline (1 s), pas par le modèle lent (30 s/appel) : {elapsed:?}"
        );
        assert!(!out.final_text.is_empty(), "synthèse de repli même sous deadline");
        let _ = std::fs::remove_file(&path);
    }

    #[tokio::test]
    async fn budget_and_role_caps_hold() {
        let (store, path) = tmp_store("budget");
        let model = fake(vec![("default", "x")], vec![]);
        let budget = Budget { max_calls: 2, max_calls_per_role: 6, max_answer_chars: 100, deadline_seconds: 0 };
        let out = run_team_core(
            &store,
            &model,
            "team-test2",
            "But",
            preset_by_id("night-crew").unwrap(),
            &budget,
            &CancellationToken::new(),
        )
        .await;
        assert!(out.calls_used <= 2, "never above budget, got {}", out.calls_used);
        assert!(!out.final_text.is_empty(), "fallback synthesis still delivered");
        let _ = std::fs::remove_file(&path);
    }

    #[tokio::test]
    async fn merge_answer_keeps_large_synthesis() {
        // Audit 2026-12-29: every answer was clipped to 12_000 chars, so a structured
        // report lost its final sections mid-word. The merge/orchestrator synthesis
        // now gets a 4x budget (48_000) while ordinary sub answers stay clipped.
        let (store, path) = tmp_store("mergecap");
        let long = "x".repeat(20_000);
        let model = fake(vec![("default", &long)], vec![]);
        let out = run_team_core(
            &store,
            &model,
            "team-test-merge-cap",
            "But",
            preset_by_id("night-crew").unwrap(),
            &Budget::default(),
            &CancellationToken::new(),
        )
        .await;
        assert!(
            out.final_text.chars().count() > 12_000,
            "merge synthesis must survive past the 12k sub-answer clip, got {}",
            out.final_text.chars().count()
        );
        let _ = std::fs::remove_file(&path);
    }

    #[tokio::test]
    async fn orchestrator_failure_falls_back_to_concatenation() {
        let (store, path) = tmp_store("fallback");
        let model = fake(
            vec![("developer", "CODE42"), ("researcher", "DOC42")],
            vec!["orchestrator"],
        );
        let out = run_team_core(
            &store,
            &model,
            "team-test3",
            "But",
            preset_by_id("dev-squad").unwrap(),
            &Budget::default(),
            &CancellationToken::new(),
        )
        .await;
        assert!(out.final_text.contains("CODE42"), "raw developer work survives a dead orchestrator");
        assert!(out.final_text.contains("DOC42"));
        let _ = std::fs::remove_file(&path);
    }

    #[tokio::test]
    async fn blackboard_reaches_memory_and_row_persists() {
        let (store, path) = tmp_store("board");
        let model = fake(
            vec![
                ("orchestrator", "- developer: code"),
                ("developer", "BLACKBOARD-TOKEN-7"),
            ],
            vec![],
        );
        let out = run_team_core(
            &store,
            &model,
            "team-test4",
            "But",
            preset_by_id("dev-squad").unwrap(),
            &Budget::default(),
            &CancellationToken::new(),
        )
        .await;
        finish_row(&store, &out);
        {
            let conn = store.lock();
            let hits = crate::memory::recall(&conn, "BLACKBOARD-TOKEN-7", None, 5).unwrap();
            assert!(!hits.is_empty(), "the blackboard note must be recallable");
        }
        let row = get_run(&store, "team-test4").expect("persisted row");
        assert_eq!(row["status"], "done");
        assert!(row["result"]["final"].as_str().map(|s| !s.is_empty()).unwrap_or(false));
        let _ = std::fs::remove_file(&path);
    }

    #[tokio::test]
    async fn precancelled_run_spends_nothing() {
        let (store, path) = tmp_store("cancel");
        let model = fake(vec![("default", "x")], vec![]);
        let token = CancellationToken::new();
        token.cancel();
        let out = run_team_core(
            &store,
            &model,
            "team-test5",
            "But",
            preset_by_id("dev-squad").unwrap(),
            &Budget::default(),
            &token,
        )
        .await;
        assert_eq!(out.calls_used, 0);
        assert!(out.cancelled);
        let _ = std::fs::remove_file(&path);
    }

    #[tokio::test]
    async fn critic_rejection_is_flagged_and_answers_are_clipped() {
        let (store, path) = tmp_store("critic");
        let long = "y".repeat(5_000);
        let model = fake(
            vec![
                ("orchestrator", "- developer: code"),
                ("developer", long.as_str()),
                ("critic", "rejet : preuves manquantes partout"),
            ],
            vec![],
        );
        let budget = Budget { max_calls: 24, max_calls_per_role: 6, max_answer_chars: 100, deadline_seconds: 0 };
        let out = run_team_core(
            &store,
            &model,
            "team-test6",
            "But",
            preset_by_id("dev-squad").unwrap(),
            &budget,
            &CancellationToken::new(),
        )
        .await;
        assert!(out.critic_disagrees, "« rejet » must read as disagreement");
        let dev = out.subs.iter().find(|s| s.role == "developer").expect("dev sub");
        assert!(dev.answer.chars().count() <= 112, "answers clipped to budget (+marker)");
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn role_aliases_and_night_mapping() {
        assert_eq!(Role::from_id("chercheur"), Some(Role::Researcher));
        assert_eq!(Role::from_id("Développeur"), Some(Role::Developer));
        assert_eq!(Role::Developer.night_role(), NightRole::Implementer);
        assert_eq!(Role::Scientist.night_role(), NightRole::Architect);
        assert_eq!(Role::Verifier.night_role(), NightRole::Verifier);
    }
}
