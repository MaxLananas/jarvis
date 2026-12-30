//! Offline evals: benchmark tasks driven by scripted fake providers.
//!
//! An eval task is data: a plan, the canned model replies to play back, and
//! expectations (files that must exist containing text, outputs that must
//! contain text). Time comes from a `FakeClock` advanced by the fake
//! provider, so token/time-per-task numbers are exact and reproducible —
//! the same suite run twice gives the same report, which is what makes a
//! regression gate meaningful. `Gate::check` fails (in CI terms: blocks)
//! when pass rate or budgets move the wrong way; `regressions_vs` compares
//! a candidate report against a stored baseline report.

use crate::clock::{Clock, FakeClock};
use crate::journal::Journal;
use crate::planner::{Budget, Executor, Plan, Step};
use crate::provider::{CompletionResponse, CostLedger, FakeProvider, LlmProvider, ModelRouter};
use crate::tools::Registry;
use serde::{Deserialize, Serialize};
use std::path::PathBuf;
use std::sync::Arc;

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct EvalTask {
    pub id: String,
    pub description: String,
    /// The plan under test (steps may use tools and/or a model prompt).
    pub plan: Plan,
    /// Canned model replies, consumed in order by prompt steps.
    #[serde(default)]
    pub script: Vec<String>,
    /// Fake milliseconds advanced per provider call (eval timing).
    #[serde(default = "default_script_ms")]
    pub script_ms_per_call: i64,
    /// (relative path, required substring) expectations after the run.
    #[serde(default)]
    pub expect_files: Vec<(String, String)>,
    /// Substrings that must appear in some step output or model reply.
    #[serde(default)]
    pub expect_output_contains: Vec<String>,
}

fn default_script_ms() -> i64 {
    10
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct TaskResult {
    pub id: String,
    pub ok: bool,
    pub detail: String,
    pub tokens: u64,
    pub cost_millicents: i64,
    pub ms: u64,
    pub steps_executed: usize,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct EvalReport {
    pub suite: String,
    pub tasks: Vec<TaskResult>,
    pub passed: usize,
    pub total: usize,
    pub total_tokens: u64,
    pub total_cost_millicents: i64,
    pub total_ms: u64,
}

impl EvalReport {
    pub fn pass_rate(&self) -> f64 {
        if self.total == 0 {
            return 1.0;
        }
        self.passed as f64 / self.total as f64
    }

    pub fn avg_tokens(&self) -> f64 {
        if self.total == 0 {
            0.0
        } else {
            self.total_tokens as f64 / self.total as f64
        }
    }

    pub fn avg_ms(&self) -> f64 {
        if self.total == 0 {
            0.0
        } else {
            self.total_ms as f64 / self.total as f64
        }
    }

    /// One-line human summary, suitable for a PR body or CI log:
    /// `eval suite "x": 4/5 passed (80%) · 1234 tokens/task · 42 ms/task`.
    pub fn summary(&self) -> String {
        format!(
            "eval suite \"{}\": {}/{} passed ({:.0}%) · {:.0} tokens/task · {:.0} ms/task · {} millicents total",
            self.suite,
            self.passed,
            self.total,
            self.pass_rate() * 100.0,
            self.avg_tokens(),
            self.avg_ms(),
            self.total_cost_millicents
        )
    }
}

/// Blocking thresholds. `check` returns every violation, not just the
/// first, so a failing gate shows the whole picture in one run.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Gate {
    pub min_pass_rate: f64,
    pub max_avg_tokens: f64,
    pub max_avg_ms: f64,
}

impl Gate {
    pub fn check(&self, report: &EvalReport) -> Result<(), Vec<String>> {
        let mut violations = Vec::new();
        if report.pass_rate() < self.min_pass_rate {
            violations.push(format!(
                "pass rate {:.0}% below gate {:.0}%",
                report.pass_rate() * 100.0,
                self.min_pass_rate * 100.0
            ));
        }
        if report.avg_tokens() > self.max_avg_tokens {
            violations.push(format!(
                "avg tokens/task {:.0} above gate {:.0}",
                report.avg_tokens(),
                self.max_avg_tokens
            ));
        }
        if report.avg_ms() > self.max_avg_ms {
            violations.push(format!("avg ms/task {:.0} above gate {:.0}", report.avg_ms(), self.max_avg_ms));
        }
        if violations.is_empty() {
            Ok(())
        } else {
            Err(violations)
        }
    }
}

/// Compare a candidate report with a baseline (same suite, earlier run).
/// Tolerances are fractions: pass_rate may drop at most `pass_rate_tol`,
/// avg tokens/ms may grow by at most `growth_tol` relative.
pub fn regressions_vs(baseline: &EvalReport, current: &EvalReport, pass_rate_tol: f64, growth_tol: f64) -> Vec<String> {
    let mut out = Vec::new();
    let drop = baseline.pass_rate() - current.pass_rate();
    if drop > pass_rate_tol {
        out.push(format!("pass rate dropped {:.0} pts ({:.0}% -> {:.0}%)", drop * 100.0, baseline.pass_rate() * 100.0, current.pass_rate() * 100.0));
    }
    let token_growth = if baseline.avg_tokens() > 0.0 {
        (current.avg_tokens() - baseline.avg_tokens()) / baseline.avg_tokens()
    } else {
        0.0
    };
    if token_growth > growth_tol {
        out.push(format!("avg tokens/task grew {:.0}% ({:.0} -> {:.0})", token_growth * 100.0, baseline.avg_tokens(), current.avg_tokens()));
    }
    let ms_growth = if baseline.avg_ms() > 0.0 {
        (current.avg_ms() - baseline.avg_ms()) / baseline.avg_ms()
    } else {
        0.0
    };
    if ms_growth > growth_tol {
        out.push(format!("avg ms/task grew {:.0}% ({:.0} -> {:.0})", ms_growth * 100.0, baseline.avg_ms(), current.avg_ms()));
    }
    // A task that used to pass and now fails is a regression even when the
    // aggregate rate is inside tolerance (small suites!).
    for b in &baseline.tasks {
        if b.ok {
            if let Some(c) = current.tasks.iter().find(|t| t.id == b.id) {
                if !c.ok {
                    out.push(format!("task \"{}\" regressed: pass -> fail ({})", b.id, c.detail));
                }
            }
        }
    }
    out
}

/// Run every task in its own fresh temp workspace with a scripted provider
/// and a fake clock. `make_registry` builds the tool registry for the
/// workspace root (usually `tools::builtin_registry`).
pub fn run_evals(
    suite: &str,
    tasks: &[EvalTask],
    make_registry: &dyn Fn(&std::path::Path) -> Result<Registry, String>,
    budget: &Budget,
) -> Result<EvalReport, String> {
    let mut results = Vec::with_capacity(tasks.len());
    for (i, task) in tasks.iter().enumerate() {
        let root = std::env::temp_dir().join(format!(
            "harness-eval-{}-{i}-{}",
            std::process::id(),
            std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos()
        ));
        std::fs::create_dir_all(&root).map_err(|e| format!("eval {}: cannot create workspace: {e}", task.id))?;
        let result = run_one(task, &root, make_registry, budget);
        results.push(result);
        let _ = std::fs::remove_dir_all(&root);
    }
    let passed = results.iter().filter(|r| r.ok).count();
    Ok(EvalReport {
        suite: suite.to_string(),
        total_tokens: results.iter().map(|r| r.tokens).sum(),
        total_cost_millicents: results.iter().map(|r| r.cost_millicents).sum(),
        total_ms: results.iter().map(|r| r.ms).sum(),
        passed,
        total: results.len(),
        tasks: results,
    })
}

fn run_one(
    task: &EvalTask,
    root: &std::path::Path,
    make_registry: &dyn Fn(&std::path::Path) -> Result<Registry, String>,
    budget: &Budget,
) -> TaskResult {
    let clock = Arc::new(FakeClock::new(0));
    let journal = Arc::new(Journal::in_memory());
    let tick = clock.clone();
    let per_call = task.script_ms_per_call;
    let needs_model = task.plan.steps.iter().any(|s| s.prompt.is_some());
    let provider: Arc<dyn LlmProvider> = Arc::new(
        FakeProvider::new(
            task.script
                .iter()
                .map(|s| CompletionResponse::text_only(s.clone(), "eval-model"))
                .collect(),
        )
        .on_call(Arc::new(move || tick.advance(per_call))),
    );
    let ledger = Arc::new(CostLedger::new());
    let registry = match make_registry(root) {
        Ok(r) => r,
        Err(e) => return failed(task, format!("registry: {e}"), clock.as_ref()),
    };
    let mut executor = Executor::new(registry, journal, clock.clone());
    if needs_model {
        executor = executor.with_model(provider, ModelRouter::new("eval-model", "eval-model"), ledger.clone());
    }
    let cancel = Arc::new(std::sync::atomic::AtomicBool::new(false));
    let report = executor.run(&task.plan, &format!("eval-{}", task.id), budget, &cancel, None, root);
    let usage = ledger.usage(&format!("eval-{}", task.id));

    let mut ok = report.ok;
    let mut detail = report.detail.clone();
    for (path, needle) in &task.expect_files {
        let full = root.join(path.replace('\\', "/"));
        match std::fs::read_to_string(&full) {
            Ok(text) if text.contains(needle.as_str()) => {}
            Ok(_) => {
                ok = false;
                detail = format!("file {path} does not contain \"{needle}\"");
            }
            Err(e) => {
                ok = false;
                detail = format!("file {path} unreadable after run: {e}");
            }
        }
    }
    if ok && !task.expect_output_contains.is_empty() {
        let mut haystack = String::new();
        for s in &report.steps {
            if let Some(out) = &s.output {
                haystack.push_str(&out.to_string());
                haystack.push('\n');
            }
        }
        for needle in &task.expect_output_contains {
            if !haystack.contains(needle.as_str()) {
                ok = false;
                detail = format!("no step output contains \"{needle}\"");
                break;
            }
        }
    }
    TaskResult {
        id: task.id.clone(),
        ok,
        detail,
        tokens: report.tokens_used,
        cost_millicents: usage.cost_millicents,
        ms: report.ms,
        steps_executed: report.steps.iter().filter(|s| s.attempts > 0).map(|s| s.attempts).sum(),
    }
}

fn failed(task: &EvalTask, detail: String, _clock: &dyn Clock) -> TaskResult {
    TaskResult { id: task.id.clone(), ok: false, detail, tokens: 0, cost_millicents: 0, ms: 0, steps_executed: 0 }
}

/// A starter suite used by the example binary and the integration test:
/// file work, a verified write, and a model reply that needs one
/// self-correction. Same tasks, run with attempts=1 (fragile) vs the
/// harness default attempts=3, produce the before/after numbers in the PR.
pub fn starter_suite(max_attempts: usize) -> Vec<EvalTask> {
    vec![
        EvalTask {
            id: "write-hello".into(),
            description: "Write a file and verify its contents".into(),
            plan: Plan {
                goal: "write hello".into(),
                steps: vec![Step {
                    id: "w".into(),
                    title: "write".into(),
                    tool: Some(crate::tools::ToolCall {
                        id: "c1".into(),
                        name: "fs_write".into(),
                        args: serde_json::json!({"path": "hello.txt", "text": "hello eval"}),
                    }),
                    prompt: None,
                    verify: Some(crate::planner::VerifySpec::FileContains {
                        path: "hello.txt".into(),
                        needle: "hello eval".into(),
                    }),
                    max_attempts: 1,
                    skill: None,
                }],
            },
            script: vec![],
            script_ms_per_call: 10,
            expect_files: vec![("hello.txt".into(), "hello eval".into())],
            expect_output_contains: vec![],
        },
        EvalTask {
            id: "draft-final".into(),
            description: "Model draft must be corrected once before verification passes".into(),
            plan: Plan {
                goal: "produce final wording".into(),
                steps: vec![Step {
                    id: "d".into(),
                    title: "draft".into(),
                    tool: None,
                    prompt: Some("Write the final line.".into()),
                    verify: Some(crate::planner::VerifySpec::OutputContains { needle: "final".into() }),
                    max_attempts,
                    skill: None,
                }],
            },
            script: vec!["first draft".into(), "final wording".into()],
            script_ms_per_call: 25,
            expect_files: vec![],
            expect_output_contains: vec!["final".into()],
        },
    ]
}

pub fn shipped_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tools::builtin_registry;

    #[test]
    fn starter_suite_passes_with_correction_and_fails_without() {
        let fragile = starter_suite(1);
        let before = run_evals("before", &fragile, &|root| builtin_registry(root), &Budget::default()).unwrap();
        assert_eq!(before.passed, 1, "{}", before.summary());

        let fixed = starter_suite(3);
        let after = run_evals("after", &fixed, &|root| builtin_registry(root), &Budget::default()).unwrap();
        assert_eq!(after.passed, 2, "{}", after.summary());
        assert_eq!(after.pass_rate(), 1.0);
        // Deterministic timing: only the model task calls the provider
        // (twice, at 25ms of fake time each) — no wall-clock dependence.
        let draft = after.tasks.iter().find(|t| t.id == "draft-final").unwrap();
        assert_eq!(draft.ms, 50);
        assert!(draft.tokens > 0);

        let regressions = regressions_vs(&before, &after, 0.0, 10.0);
        let task_regression = regressions.iter().any(|r| r.contains("draft-final"));
        assert!(!task_regression, "after must not regress vs before: {regressions:?}");
    }

    #[test]
    fn gate_blocks_on_pass_rate_and_budgets() {
        let tasks = starter_suite(1);
        let report = run_evals("gated", &tasks, &|root| builtin_registry(root), &Budget::default()).unwrap();
        let strict = Gate { min_pass_rate: 1.0, max_avg_tokens: 1_000_000.0, max_avg_ms: 1_000_000.0 };
        let violations = strict.check(&report).unwrap_err();
        assert!(violations.iter().any(|v| v.contains("pass rate")), "{violations:?}");
        let lax = Gate { min_pass_rate: 0.0, max_avg_tokens: 1_000_000.0, max_avg_ms: 1_000_000.0 };
        assert!(lax.check(&report).is_ok());
    }

    #[test]
    fn regression_detects_a_task_that_used_to_pass() {
        let mk = |ok_tasks: &[(&str, bool)]| EvalReport {
            suite: "s".into(),
            tasks: ok_tasks
                .iter()
                .map(|(id, ok)| TaskResult {
                    id: id.to_string(),
                    ok: *ok,
                    detail: String::new(),
                    tokens: 100,
                    cost_millicents: 0,
                    ms: 10,
                    steps_executed: 1,
                })
                .collect(),
            passed: ok_tasks.iter().filter(|(_, ok)| *ok).count(),
            total: ok_tasks.len(),
            total_tokens: 100 * ok_tasks.len() as u64,
            total_cost_millicents: 0,
            total_ms: 10 * ok_tasks.len() as u64,
        };
        let baseline = mk(&[("a", true), ("b", true)]);
        let current = mk(&[("a", true), ("b", false)]);
        let regs = regressions_vs(&baseline, &current, 1.0, 10.0);
        assert!(regs.iter().any(|r| r.contains("\"b\" regressed")), "{regs:?}");
    }
}
