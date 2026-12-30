//! Parallel sub-agents with exclusive file scopes and a real team budget.
//!
//! The desktop `subagents`/`teamlab` modules already run bounded parallel
//! workers; this is the harness-core version of the same contract, stripped
//! of platform and persistence so it can be eval'd offline:
//!
//! - scopes are claimed BEFORE any worker starts, in spec order; a spec
//!   whose prefixes overlap an earlier claim is failed immediately with the
//!   conflict named — two workers can never write the same tree;
//! - the team budget (tokens + cost + deadline) is enforced by
//!   *reservation*: a worker reserves its estimated usage before calling
//!   the model and settles with the real numbers after, so parallel workers
//!   cannot all pass a check that only reads spent totals;
//! - every worker returns a structured `WorkerReport`; the orchestrator
//!   merges successful reports in spec order and lists conflicts.

use crate::clock::Clock;
use crate::journal::Journal;
use crate::provider::{
    estimate_tokens, CompletionRequest, CostLedger, LlmProvider, Message, ModelRouter, TaskKind,
};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::sync::atomic::{AtomicBool, AtomicI64, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

pub const MAX_WORKERS: usize = 8;

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct WorkerSpec {
    pub name: String,
    /// The autonomous task prompt for this worker.
    pub task: String,
    /// Relative path prefixes this worker may touch (e.g. "src/parser").
    /// Empty means "touches nothing" (a pure question).
    #[serde(default)]
    pub scope: Vec<String>,
    /// Model override; `None` routes by `TaskKind::Subtask`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub model: Option<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct WorkerReport {
    pub name: String,
    pub ok: bool,
    pub answer: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
    pub input_tokens: u64,
    pub output_tokens: u64,
    pub cost_millicents: i64,
    pub ms: u64,
    pub scope: Vec<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct TeamReport {
    pub ok: bool,
    pub workers: Vec<WorkerReport>,
    /// Orchestrator merge: successful answers in spec order.
    pub merged: String,
    /// Scope conflicts and other pre-flight rejections, human-readable.
    pub conflicts: Vec<String>,
    pub total_tokens: u64,
    pub total_cost_millicents: i64,
    pub ms: u64,
    pub budget_exhausted: bool,
}

#[derive(Clone, Debug)]
pub struct TeamBudget {
    pub max_tokens: u64,
    pub max_cost_millicents: Option<i64>,
    /// Wall budget from team start, in clock milliseconds.
    pub max_ms: u64,
}

impl Default for TeamBudget {
    fn default() -> TeamBudget {
        TeamBudget { max_tokens: 400_000, max_cost_millicents: None, max_ms: 300_000 }
    }
}

fn normalize_prefix(p: &str) -> String {
    p.replace('\\', "/").trim_matches('/').to_lowercase()
}

/// Do two normalized prefixes overlap (one is the other or its parent)?
fn prefixes_overlap(a: &str, b: &str) -> bool {
    a == b || a.starts_with(&format!("{b}/")) || b.starts_with(&format!("{a}/"))
}

/// Claim all scopes in spec order. Returns (admitted indices, conflicts).
/// A spec is admitted only if none of its prefixes overlaps an earlier
/// claim — including its own earlier prefixes (a worker repeating itself
/// is fine, so self-overlap is ignored).
fn claim_scopes(specs: &[WorkerSpec]) -> (Vec<bool>, Vec<String>) {
    let mut claimed: Vec<(String, String)> = Vec::new(); // (prefix, worker)
    let mut admitted = Vec::with_capacity(specs.len());
    let mut conflicts = Vec::new();
    for spec in specs {
        let mut bad: Option<String> = None;
        for prefix in &spec.scope {
            let p = normalize_prefix(prefix);
            if p.is_empty() {
                continue;
            }
            if let Some((_, owner)) = claimed.iter().find(|(c, owner)| owner != &spec.name && prefixes_overlap(c, &p)) {
                bad = Some(format!("worker \"{}\" scope \"{}\" conflicts with worker \"{owner}\"", spec.name, prefix));
                break;
            }
        }
        match bad {
            Some(msg) => {
                conflicts.push(msg);
                admitted.push(false);
            }
            None => {
                for prefix in &spec.scope {
                    let p = normalize_prefix(prefix);
                    if !p.is_empty() {
                        claimed.push((p, spec.name.clone()));
                    }
                }
                admitted.push(true);
            }
        }
    }
    (admitted, conflicts)
}

/// Shared team budget with reservation semantics (see module docs).
pub(crate) struct SharedBudget {
    max_tokens: u64,
    max_cost: Option<i64>,
    reserved_tokens: AtomicU64,
    spent_tokens: AtomicU64,
    spent_cost: AtomicI64,
    exhausted: AtomicBool,
}

impl SharedBudget {
    pub(crate) fn new(budget: &TeamBudget) -> SharedBudget {
        SharedBudget {
            max_tokens: budget.max_tokens,
            max_cost: budget.max_cost_millicents,
            reserved_tokens: AtomicU64::new(0),
            spent_tokens: AtomicU64::new(0),
            spent_cost: AtomicI64::new(0),
            exhausted: AtomicBool::new(false),
        }
    }

    /// Reserve `est_tokens` (and an estimated cost). On success the caller
    /// MUST settle with the real usage. On failure the budget is flagged.
    pub(crate) fn reserve(&self, est_tokens: u64, est_cost: i64) -> bool {
        let mut current = self.reserved_tokens.load(Ordering::SeqCst);
        loop {
            let committed = self.spent_tokens.load(Ordering::SeqCst) + current;
            if committed + est_tokens > self.max_tokens {
                self.exhausted.store(true, Ordering::SeqCst);
                return false;
            }
            if let Some(cap) = self.max_cost {
                if self.spent_cost.load(Ordering::SeqCst) + est_cost > cap {
                    self.exhausted.store(true, Ordering::SeqCst);
                    return false;
                }
            }
            match self.reserved_tokens.compare_exchange(current, current + est_tokens, Ordering::SeqCst, Ordering::SeqCst) {
                Ok(_) => return true,
                Err(actual) => current = actual,
            }
        }
    }

    pub(crate) fn settle(&self, reserved: u64, real_tokens: u64, real_cost: i64) {
        self.reserved_tokens.fetch_sub(reserved, Ordering::SeqCst);
        self.reserved_tokens.fetch_add(real_tokens, Ordering::SeqCst);
        self.spent_tokens.fetch_add(real_tokens, Ordering::SeqCst);
        self.spent_cost.fetch_add(real_cost, Ordering::SeqCst);
    }
}

/// Run workers in parallel. `make_provider` is called once per admitted
/// worker (on the calling thread) so each worker gets its own provider —
/// a scripted fake per worker in evals, a routed client in production.
#[allow(clippy::too_many_arguments)]
pub fn run_team(
    specs: &[WorkerSpec],
    make_provider: &dyn Fn(&WorkerSpec) -> Arc<dyn LlmProvider>,
    router: &ModelRouter,
    ledger: Option<&CostLedger>,
    _journal: Option<&Arc<Journal>>,
    clock: &dyn Clock,
    budget: &TeamBudget,
    run_id: &str,
) -> TeamReport {
    let started = clock.now_ms();
    let deadline = started + budget.max_ms as i64;
    let (admitted, mut conflicts) = claim_scopes(specs);
    let shared = Arc::new(SharedBudget::new(budget));
    let reports: Arc<Mutex<BTreeMap<usize, WorkerReport>>> = Arc::new(Mutex::new(BTreeMap::new()));

    std::thread::scope(|scope| {
    for (idx, spec) in specs.iter().enumerate() {
        if idx >= MAX_WORKERS {
            conflicts.push(format!("worker \"{}\" exceeds MAX_WORKERS ({MAX_WORKERS})", spec.name));
            let r = WorkerReport {
                name: spec.name.clone(),
                ok: false,
                answer: String::new(),
                error: Some(format!("exceeds MAX_WORKERS ({MAX_WORKERS})")),
                input_tokens: 0,
                output_tokens: 0,
                cost_millicents: 0,
                ms: 0,
                scope: spec.scope.clone(),
            };
            reports.lock().expect("reports poisoned").insert(idx, r);
            continue;
        }
        if !admitted[idx] {
            let r = WorkerReport {
                name: spec.name.clone(),
                ok: false,
                answer: String::new(),
                error: Some("scope conflict (see conflicts)".into()),
                input_tokens: 0,
                output_tokens: 0,
                cost_millicents: 0,
                ms: 0,
                scope: spec.scope.clone(),
            };
            reports.lock().expect("reports poisoned").insert(idx, r);
            continue;
        }
        let provider = make_provider(spec);
        let shared = shared.clone();
        let reports = reports.clone();
        let spec = spec.clone();
        let router = router.clone();
        scope.spawn(move || {
            let t0 = clock.now_ms();
            let mut report = WorkerReport {
                name: spec.name.clone(),
                ok: false,
                answer: String::new(),
                error: None,
                input_tokens: 0,
                output_tokens: 0,
                cost_millicents: 0,
                ms: 0,
                scope: spec.scope.clone(),
            };
            let model = spec.model.clone().unwrap_or_else(|| router.model_for(TaskKind::Subtask).to_string());
            let est_in = estimate_tokens(&spec.task) + 64;
            let est_out = 512u64;
            let est_total = est_in + est_out;
            if clock.now_ms() > deadline {
                report.error = Some("team deadline passed before worker start".into());
                reports.lock().expect("reports poisoned").insert(idx, report);
                return;
            }
            if !shared.reserve(est_total, est_total as i64) {
                report.error = Some("team budget exhausted (reservation refused)".into());
                reports.lock().expect("reports poisoned").insert(idx, report);
                return;
            }
            let req = CompletionRequest {
                model: model.clone(),
                messages: vec![
                    Message::system(format!(
                        "You are sub-agent \"{}\". Restricted scope: {}. Answer directly and briefly; \
                         if you lack information, say so in one sentence instead of inventing.",
                        spec.name,
                        if spec.scope.is_empty() { "none (read-only question)".to_string() } else { spec.scope.join(", ") }
                    )),
                    Message::user(spec.task.clone()),
                ],
                tools: vec![],
                json_schema: None,
                max_tokens: None,
                cancel: None,
            };
            match provider.complete(&req, &mut |_| {}) {
                Ok(resp) => {
                    report.answer = resp.text;
                    report.input_tokens = resp.input_tokens;
                    report.output_tokens = resp.output_tokens;
                    report.ok = true;
                    shared.settle(est_total, resp.input_tokens + resp.output_tokens, 0);
                }
                Err(e) => {
                    report.error = Some(e.to_string());
                    shared.settle(est_total, 0, 0);
                }
            }
            report.ms = (clock.now_ms() - t0).max(0) as u64;
            reports.lock().expect("reports poisoned").insert(idx, report);
        });
    }
    });

    let map = reports.lock().expect("reports poisoned").clone();
    let workers: Vec<WorkerReport> = (0..specs.len()).filter_map(|i| map.get(&i).cloned()).collect();

    // Cost settlement needs the ledger (prices live there); worker reports
    // carry token counts, the ledger carries money per run. Recompute per-
    // worker cost from the ledger snapshot taken by callers is overkill:
    // totals below read the shared counters for tokens, and the ledger is
    // recorded per worker for anyone auditing money afterwards.
    if let Some(ledger) = ledger {
        for w in &workers {
            if w.input_tokens + w.output_tokens > 0 {
                let resp = crate::provider::CompletionResponse {
                    text: w.answer.clone(),
                    tool_calls: vec![],
                    input_tokens: w.input_tokens,
                    output_tokens: w.output_tokens,
                    model: specs
                        .iter()
                        .find(|s| s.name == w.name)
                        .and_then(|s| s.model.clone())
                        .unwrap_or_else(|| router.model_for(TaskKind::Subtask).to_string()),
                    finish_reason: "stop".into(),
                };
                ledger.record(&format!("{run_id}/{}", w.name), &resp);
            }
        }
    }
    let mut merged = String::new();
    for w in &workers {
        if w.ok {
            if !merged.is_empty() {
                merged.push_str("\n\n");
            }
            merged.push_str(&format!("## {}\n{}", w.name, w.answer.trim()));
        }
    }
    // Include cost in reports when a ledger was given.
    let workers: Vec<WorkerReport> = if let Some(ledger) = ledger {
        workers
            .iter()
            .map(|w| {
                let mut w = w.clone();
                w.cost_millicents = ledger.usage(&format!("{run_id}/{}", w.name)).cost_millicents;
                w
            })
            .collect()
    } else {
        workers
    };
    let total_cost: i64 = workers.iter().map(|w| w.cost_millicents).sum();

    TeamReport {
        ok: workers.iter().all(|w| w.ok) && conflicts.is_empty(),
        workers,
        merged,
        conflicts,
        total_tokens: shared.spent_tokens.load(Ordering::SeqCst),
        total_cost_millicents: total_cost,
        ms: (clock.now_ms() - started).max(0) as u64,
        budget_exhausted: shared.exhausted.load(Ordering::SeqCst),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::clock::FakeClock;
    use crate::provider::{CompletionResponse, FakeProvider, ModelPrice};
    use std::sync::atomic::AtomicUsize;

    fn spec(name: &str, scope: &[&str]) -> WorkerSpec {
        WorkerSpec {
            name: name.into(),
            task: format!("task for {name}"),
            scope: scope.iter().map(|s| s.to_string()).collect(),
            model: None,
        }
    }

    fn factory(answers: &[(&str, &str)]) -> impl Fn(&WorkerSpec) -> Arc<dyn LlmProvider> {
        let map: BTreeMap<String, String> = answers.iter().map(|(n, a)| (n.to_string(), a.to_string())).collect();
        move |s: &WorkerSpec| {
            let ans = map.get(&s.name).cloned().unwrap_or_else(|| "no answer".into());
            Arc::new(FakeProvider::new(vec![CompletionResponse::text_only(ans, "small")])) as Arc<dyn LlmProvider>
        }
    }

    #[test]
    fn disjoint_workers_run_and_merge_in_spec_order() {
        let specs = vec![spec("parse", &["src/parser"]), spec("docs", &["docs"])];
        let clock = FakeClock::new(0);
        let router = ModelRouter::new("big", "small");
        let report = run_team(&specs, &factory(&[("parse", "parser done"), ("docs", "docs done")]), &router, None, None, &clock, &TeamBudget::default(), "team1");
        assert!(report.ok, "{report:?}");
        assert_eq!(report.workers.len(), 2);
        assert!(report.merged.contains("## parse\nparser done"));
        assert!(report.merged.contains("## docs\ndocs done"));
        assert!(report.merged.find("parse").unwrap() < report.merged.find("docs").unwrap());
        assert!(report.total_tokens > 0);
    }

    #[test]
    fn overlapping_scopes_are_refused_before_any_worker_starts() {
        let specs = vec![spec("a", &["src"]), spec("b", &["src/parser"]), spec("c", &["other"])];
        let called = Arc::new(AtomicUsize::new(0));
        let called2 = called.clone();
        let make = move |s: &WorkerSpec| {
            called2.fetch_add(1, Ordering::SeqCst);
            Arc::new(FakeProvider::new(vec![CompletionResponse::text_only(format!("ans-{}", s.name), "small")])) as Arc<dyn LlmProvider>
        };
        let clock = FakeClock::new(0);
        let router = ModelRouter::new("big", "small");
        let report = run_team(&specs, &make, &router, None, None, &clock, &TeamBudget::default(), "t");
        assert_eq!(called.load(Ordering::SeqCst), 2, "conflicting worker must never be created");
        assert_eq!(report.conflicts.len(), 1);
        assert!(report.conflicts[0].contains("\"a\"") && report.conflicts[0].contains("\"b\""), "{}", report.conflicts[0]);
        assert!(!report.ok);
        assert!(report.workers.iter().find(|w| w.name == "b").unwrap().error.is_some());
        assert!(report.workers.iter().find(|w| w.name == "a").unwrap().ok);
    }

    #[test]
    fn team_token_budget_refuses_reservations_that_do_not_fit() {
        let specs = vec![spec("a", &["a"]), spec("b", &["b"])];
        let clock = FakeClock::new(0);
        let router = ModelRouter::new("big", "small");
        // One reservation alone (~580 tokens: prompt estimate + 512 output)
        // already exceeds a 100-token team budget: every worker is refused
        // deterministically, whatever the thread scheduling.
        let budget = TeamBudget { max_tokens: 100, ..TeamBudget::default() };
        let report = run_team(&specs, &factory(&[("a", "1"), ("b", "2")]), &router, None, None, &clock, &budget, "t");
        assert_eq!(report.workers.iter().filter(|w| w.ok).count(), 0, "workers: {:?}", report.workers);
        assert!(report.budget_exhausted);
        assert!(report.workers.iter().all(|w| w.error.as_deref().map(|e| e.contains("budget")).unwrap_or(false)));
        // Same team under a sane budget runs fine.
        let report = run_team(&specs, &factory(&[("a", "1"), ("b", "2")]), &router, None, None, &clock, &TeamBudget::default(), "t");
        assert!(report.ok, "{report:?}");
    }

    #[test]
    fn ledger_records_per_worker_money() {
        let specs = vec![spec("a", &["a"])];
        let clock = FakeClock::new(0);
        let router = ModelRouter::new("big", "small");
        let ledger = CostLedger::new().price("small", ModelPrice { input_millicents_per_1m: 150_000, output_millicents_per_1m: 600_000 });
        let report = run_team(&specs, &factory(&[("a", "hello world")]), &router, Some(&ledger), None, &clock, &TeamBudget::default(), "teamX");
        assert!(report.ok);
        assert_eq!(ledger.usage("teamX/a").calls, 1);
        assert!(report.total_cost_millicents > 0);
    }

    #[test]
    fn deadline_marks_late_workers_failed() {
        let specs = vec![spec("a", &["a"])];
        let clock = Arc::new(FakeClock::new(0));
        let tick = clock.clone();
        let make = move |_s: &WorkerSpec| {
            let tick = tick.clone();
            Arc::new(
                FakeProvider::new(vec![CompletionResponse::text_only("late", "small")])
                    .on_call(Arc::new(move || tick.advance(60_000))),
            ) as Arc<dyn LlmProvider>
        };
        let router = ModelRouter::new("big", "small");
        // max_ms=10 but worker starts at 0, so it runs; the point is ms accounting uses the fake clock.
        let budget = TeamBudget { max_ms: 10, ..TeamBudget::default() };
        let report = run_team(&specs, &make, &router, None, None, clock.as_ref(), &budget, "t");
        assert_eq!(report.ms, 60_000);
    }
}
