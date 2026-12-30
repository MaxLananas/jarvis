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
use crate::planner::{Budget, Executor, Plan, Step, VerifySpec};
use crate::provider::{CompletionRequest, CompletionResponse, CostLedger, FakeProvider, LlmProvider, ModelRouter, ProviderError};
use crate::tools::ToolCall;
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
    /// Files created in the workspace before the run (path, content).
    #[serde(default)]
    pub setup_files: Vec<(String, String)>,
    /// `git init` + commit the setup files into a fixture repo first.
    #[serde(default)]
    pub setup_git: bool,
    /// Replay provider: fixture name under `tests/fixtures/cassettes/`
    /// (sanitized recorded responses) instead of the scripted fake.
    #[serde(default)]
    pub cassette: Option<String>,
    /// Confine tool writes to these workspace-relative prefixes.
    #[serde(default)]
    pub write_scope: Option<Vec<String>>,
    /// Per-task budget overrides (tokens / wall deadline on the fake clock).
    #[serde(default)]
    pub max_tokens: Option<u64>,
    #[serde(default)]
    pub deadline_ms: Option<i64>,
    /// Files that must NOT exist after the run (refusal probes).
    #[serde(default)]
    pub expect_absent: Vec<String>,
    /// The task passes only if the run FAILS (honest-failure probes:
    /// budget exhaustion, scope refusal, verification that never holds).
    #[serde(default)]
    pub expect_failure: bool,
}

/// Provider that replays sanitized recorded responses (cassettes) in
/// order. A cassette is JSON shaped like
/// `{"responses": [{"text": "...", "tool_calls": [{"id","name","args"}],
/// "input_tokens": N, "output_tokens": M, "model": "..."}]}` — tokens are
/// recorded, never estimated, so cost accounting is exact. Exhaustion is
/// a typed error, like a real provider going away mid-run.
pub struct CassetteProvider {
    responses: std::sync::Mutex<std::collections::VecDeque<CompletionResponse>>,
    on_call: Option<Arc<dyn Fn() + Send + Sync>>,
}

impl CassetteProvider {
    pub fn load(path: &std::path::Path) -> Result<CassetteProvider, String> {
        let raw = std::fs::read_to_string(path).map_err(|e| format!("cassette {}: {e}", path.display()))?;
        let v: serde_json::Value = serde_json::from_str(&raw).map_err(|e| format!("cassette {}: {e}", path.display()))?;
        let arr = v.get("responses").and_then(|r| r.as_array()).ok_or("cassette: missing responses array")?;
        let mut queue = std::collections::VecDeque::new();
        for entry in arr {
            let tool_calls = entry
                .get("tool_calls")
                .and_then(|t| t.as_array())
                .map(|calls| {
                    calls
                        .iter()
                        .map(|c| ToolCall {
                            id: c.get("id").and_then(|x| x.as_str()).unwrap_or("").to_string(),
                            name: c.get("name").and_then(|x| x.as_str()).unwrap_or("").to_string(),
                            args: c.get("args").cloned().unwrap_or(serde_json::Value::Null),
                        })
                        .collect()
                })
                .unwrap_or_default();
            queue.push_back(CompletionResponse {
                text: entry.get("text").and_then(|t| t.as_str()).unwrap_or("").to_string(),
                tool_calls,
                input_tokens: entry.get("input_tokens").and_then(|t| t.as_u64()).unwrap_or(0),
                output_tokens: entry.get("output_tokens").and_then(|t| t.as_u64()).unwrap_or(0),
                model: entry.get("model").and_then(|m| m.as_str()).unwrap_or("cassette-model").to_string(),
                finish_reason: entry.get("finish_reason").and_then(|m| m.as_str()).unwrap_or("stop").to_string(),
            });
        }
        Ok(CassetteProvider { responses: std::sync::Mutex::new(queue), on_call: None })
    }

    pub fn on_call(mut self, hook: Arc<dyn Fn() + Send + Sync>) -> CassetteProvider {
        self.on_call = Some(hook);
        self
    }

    pub fn remaining(&self) -> usize {
        self.responses.lock().expect("cassette poisoned").len()
    }
}

impl LlmProvider for CassetteProvider {
    fn name(&self) -> &str {
        "cassette"
    }

    fn complete(
        &self,
        req: &CompletionRequest,
        _on_chunk: &mut dyn FnMut(&str),
    ) -> Result<CompletionResponse, ProviderError> {
        if let Some(cancel) = &req.cancel {
            if cancel.load(std::sync::atomic::Ordering::SeqCst) {
                return Err(ProviderError::Cancelled);
            }
        }
        if let Some(hook) = &self.on_call {
            hook();
        }
        self.responses
            .lock()
            .expect("cassette poisoned")
            .pop_front()
            .ok_or_else(|| ProviderError::Other("cassette exhausted: recorded responses used up".into()))
    }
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

fn init_fixture_repo(root: &std::path::Path) -> Result<(), String> {
    use crate::codetools::run_bounded;
    let steps: &[&[&str]] = &[
        &["init", "-q"],
        &["config", "user.email", "eval@example.invalid"],
        &["config", "user.name", "Eval Fixture"],
        &["add", "-A"],
        &["commit", "-q", "-m", "fixture"],
    ];
    for argv in steps {
        let out = run_bounded("git", argv, root, 15_000, 64 * 1024);
        if out.code != Some(0) {
            return Err(format!(
                "git {} failed: {}",
                argv.join(" "),
                out.stderr.trim().chars().take(200).collect::<String>()
            ));
        }
    }
    Ok(())
}

fn run_one(
    task: &EvalTask,
    root: &std::path::Path,
    make_registry: &dyn Fn(&std::path::Path) -> Result<Registry, String>,
    budget: &Budget,
) -> TaskResult {
    for (rel, content) in &task.setup_files {
        let full = root.join(rel.replace('\\', "/"));
        if let Some(parent) = full.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        if let Err(e) = std::fs::write(&full, content) {
            return failed(task, format!("setup write {rel}: {e}"), &FakeClock::new(0));
        }
    }
    if task.setup_git {
        if let Err(e) = init_fixture_repo(root) {
            return failed(task, format!("setup git: {e}"), &FakeClock::new(0));
        }
    }
    let clock = Arc::new(FakeClock::new(0));
    let journal = Arc::new(Journal::in_memory());
    let tick = clock.clone();
    let per_call = task.script_ms_per_call;
    let needs_model = task.plan.steps.iter().any(|s| s.prompt.is_some());
    let provider: Arc<dyn LlmProvider> = match &task.cassette {
        Some(name) => {
            let path = shipped_root().join("tests").join("fixtures").join("cassettes").join(name);
            match CassetteProvider::load(&path) {
                Ok(p) => Arc::new(p.on_call(Arc::new(move || tick.advance(per_call)))),
                Err(e) => return failed(task, format!("cassette: {e}"), clock.as_ref()),
            }
        }
        None => Arc::new(
            FakeProvider::new(
                task.script
                    .iter()
                    .map(|s| CompletionResponse::text_only(s.clone(), "eval-model"))
                    .collect(),
            )
            .on_call(Arc::new(move || tick.advance(per_call))),
        ),
    };
    let ledger = Arc::new(CostLedger::new());
    let base_registry = match make_registry(root) {
        Ok(r) => r,
        Err(e) => return failed(task, format!("registry: {e}"), clock.as_ref()),
    };
    let registry = match &task.write_scope {
        Some(scope) => base_registry.for_scope(scope.clone()),
        None => base_registry,
    };
    let mut eff_budget = budget.clone();
    if let Some(mt) = task.max_tokens {
        eff_budget.max_tokens = mt;
    }
    if let Some(d) = task.deadline_ms {
        eff_budget.deadline_ms = Some(d);
    }
    let mut executor = Executor::new(registry, journal, clock.clone());
    if needs_model {
        executor = executor.with_model(provider, ModelRouter::new("eval-model", "eval-model"), ledger.clone());
    }
    let cancel = Arc::new(std::sync::atomic::AtomicBool::new(false));
    let report = executor.run(&task.plan, &format!("eval-{}", task.id), &eff_budget, &cancel, None, root);
    let usage = ledger.usage(&format!("eval-{}", task.id));

    let mut ok = if task.expect_failure { !report.ok } else { report.ok };
    let mut detail = report.detail.clone();
    if task.expect_failure && report.ok {
        detail = "expected the run to fail, but it succeeded".into();
    }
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
    for absent in &task.expect_absent {
        if root.join(absent.replace('\\', "/")).exists() {
            ok = false;
            detail = format!("file {absent} exists but must not");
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
            setup_files: vec![],
            setup_git: false,
            cassette: None,
            write_scope: None,
            max_tokens: None,
            deadline_ms: None,
            expect_absent: vec![],
            expect_failure: false,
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
            setup_files: vec![],
            setup_git: false,
            cassette: None,
            write_scope: None,
            max_tokens: None,
            deadline_ms: None,
            expect_absent: vec![],
            expect_failure: false,
        },
    ]
}


// ─────────────────────────────────────────────────────────────────────────────
// Suite v2 + naive baseline
// ─────────────────────────────────────────────────────────────────────────────

fn tool_step(id: &str, tool: &str, args: serde_json::Value, verify: Option<VerifySpec>, attempts: usize) -> Step {
    Step {
        id: id.into(),
        title: id.into(),
        tool: Some(ToolCall { id: format!("{id}-call"), name: tool.into(), args }),
        prompt: None,
        verify,
        max_attempts: attempts,
        skill: None,
    }
}

fn prompt_step(id: &str, prompt: &str, verify: Option<VerifySpec>, attempts: usize) -> Step {
    Step {
        id: id.into(),
        title: id.into(),
        tool: None,
        prompt: Some(prompt.into()),
        verify,
        max_attempts: attempts,
        skill: None,
    }
}

fn eval_task(id: &str, goal: &str, steps: Vec<Step>) -> EvalTask {
    EvalTask {
        id: id.into(),
        description: goal.into(),
        plan: Plan { goal: goal.into(), steps },
        script: vec![],
        script_ms_per_call: 10,
        expect_files: vec![],
        expect_output_contains: vec![],
        setup_files: vec![],
        setup_git: false,
        cassette: None,
        write_scope: None,
        max_tokens: None,
        deadline_ms: None,
        expect_absent: vec![],
        expect_failure: false,
    }
}

fn fc(path: &str, needle: &str) -> VerifySpec {
    VerifySpec::FileContains { path: path.into(), needle: needle.into() }
}

/// The naive baseline loop over the same suite, honestly: every step gets
/// exactly one attempt and NO verification gate — whatever comes back is
/// accepted. Same tasks, same tools, same budgets; the only difference
/// is the loop discipline, which is precisely what the harness adds.
pub fn naive_suite(tasks: &[EvalTask]) -> Vec<EvalTask> {
    tasks
        .iter()
        .cloned()
        .map(|mut t| {
            for step in &mut t.plan.steps {
                step.max_attempts = 1;
                step.verify = None;
            }
            t
        })
        .collect()
}

/// 35 offline deterministic tasks: fs work, surgical patches, grep/repo-map,
/// multi-step chains, model self-correction, cassette replay, scope/jail
/// refusals, git fixtures, and budget/deadline honest failures. Designed
/// to pass 100% under the planner (attempts + verification) and to expose
/// the naive loop wherever a second chance or a gate matters.
pub fn suite_v2() -> Vec<EvalTask> {
    use serde_json::json;
    let mut tasks: Vec<EvalTask> = Vec::new();
    let mut add = |t: EvalTask| tasks.push(t);

    // — fs basics —
    let mut t = eval_task("fs-write-verify", "write a file and prove its content", vec![
        tool_step("w", "fs_write", json!({"path": "docs/readme.md", "text": "# Title\nbody needle line\n"}), Some(fc("docs/readme.md", "needle")), 1),
    ]);
    t.expect_files = vec![("docs/readme.md".into(), "# Title".into())];
    add(t);

    let mut t = eval_task("fs-nested-dirs", "nested directories are created on write", vec![
        tool_step("w", "fs_write", json!({"path": "deep/nested/dir/file.txt", "text": "buried treasure"}), Some(VerifySpec::FileExists { path: "deep/nested/dir/file.txt".into() }), 1),
    ]);
    t.expect_files = vec![("deep/nested/dir/file.txt".into(), "treasure".into())];
    add(t);

    let mut t = eval_task("fs-overwrite", "overwrite replaces stale content fully", vec![
        tool_step("w", "fs_write", json!({"path": "cfg.txt", "text": "new content v2 needle"}), Some(fc("cfg.txt", "v2 needle")), 1),
    ]);
    t.setup_files = vec![("cfg.txt".into(), "old content v1 stale stale stale".into())];
    t.expect_files = vec![("cfg.txt".into(), "new content v2".into())];
    add(t);

    let mut t = eval_task("fs-read-back", "read back a seeded file and surface its words", vec![
        tool_step("r", "fs_read", json!({"path": "data.txt"}), Some(VerifySpec::OutputContains { needle: "beta".into() }), 1),
    ]);
    t.setup_files = vec![("data.txt".into(), "alpha beta gamma".into())];
    t.expect_output_contains = vec!["beta".into()];
    add(t);

    let mut t = eval_task("fs-list-seeded", "list a seeded directory", vec![
        tool_step("l", "fs_list", json!({"path": "seed"}), Some(VerifySpec::OutputContains { needle: "two.txt".into() }), 1),
    ]);
    t.setup_files = vec![
        ("seed/one.txt".into(), "1".into()),
        ("seed/two.txt".into(), "2".into()),
    ];
    t.expect_output_contains = vec!["one.txt".into()];
    add(t);

    // — apply_patch —
    let mut t = eval_task("patch-basic", "one surgical line change", vec![
        tool_step("p", "apply_patch", json!({"path": "src/a.txt", "patch": "--- a/src/a.txt\n+++ b/src/a.txt\n@@ -1,3 +1,3 @@\n alpha\n-beta\n+bravo\n gamma\n"}), Some(fc("src/a.txt", "bravo")), 1),
    ]);
    t.setup_files = vec![("src/a.txt".into(), "alpha\nbeta\ngamma\n".into())];
    t.expect_files = vec![("src/a.txt".into(), "alpha".into()), ("src/a.txt".into(), "gamma".into())];
    add(t);

    let mut t = eval_task("patch-multi-hunk", "two hunks in one patch, both verified", vec![
        tool_step("p", "apply_patch", json!({"path": "six.txt", "patch": "--- a/six.txt\n+++ b/six.txt\n@@ -1,3 +1,3 @@\n l1\n-l2\n+L2 changed\n l3\n@@ -4,3 +4,3 @@\n l4\n-l5\n+L5 changed\n l6\n"}), Some(fc("six.txt", "L5 changed")), 1),
    ]);
    t.setup_files = vec![("six.txt".into(), "l1\nl2\nl3\nl4\nl5\nl6\n".into())];
    t.expect_files = vec![("six.txt".into(), "L2 changed".into())];
    add(t);

    let mut t = eval_task("patch-new-file", "patch creates a file from /dev/null", vec![
        tool_step("p", "apply_patch", json!({"path": "created.txt", "patch": "--- /dev/null\n+++ b/created.txt\n@@ -0,0 +1,2 @@\n+brand new\n+second line\n"}), Some(VerifySpec::FileExists { path: "created.txt".into() }), 1),
    ]);
    t.expect_files = vec![("created.txt".into(), "brand new".into())];
    add(t);

    let mut t = eval_task("patch-refusal", "mismatched context refuses the whole patch, file untouched", vec![
        tool_step("p", "apply_patch", json!({"path": "keep.txt", "patch": "--- a/keep.txt\n+++ b/keep.txt\n@@ -1,1 +1,1 @@\n-not the real line\n+replacement\n"}), None, 1),
    ]);
    t.setup_files = vec![("keep.txt".into(), "original needle\n".into())];
    t.expect_failure = true;
    t.expect_files = vec![("keep.txt".into(), "original needle".into())];
    add(t);

    // — grep / repo_map —
    let mut t = eval_task("grep-finds", "literal search reports file and line", vec![
        tool_step("g", "code_grep", json!({"pattern": "login", "path": "src"}), Some(VerifySpec::OutputContains { needle: "login".into() }), 1),
    ]);
    t.setup_files = vec![
        ("src/main.rs".into(), "fn login() {}\nfn logout() {}\n".into()),
        ("src/util.rs".into(), "fn helper() {}\n".into()),
    ];
    t.expect_output_contains = vec!["main.rs".into()];
    add(t);

    let mut t = eval_task("grep-absent", "no match is an honest empty result, not an error", vec![
        tool_step("g", "code_grep", json!({"pattern": "zzz_no_match_zzz", "path": "."}), None, 1),
    ]);
    t.setup_files = vec![("a.txt".into(), "some ordinary text\n".into())];
    t.expect_output_contains = vec!["\"matches\":[]".into()];
    add(t);

    let mut t = eval_task("repomap-ranks", "repo map surfaces the parser file and its symbols", vec![
        tool_step("m", "repo_map", json!({"query": "parser tokens lexer", "max_files": 10}), None, 1),
    ]);
    t.setup_files = vec![
        ("src/parser.rs".into(), "pub fn parse_tokens(input: &str) {}\nstruct Lexer;\n".into()),
        ("src/main.rs".into(), "fn main() {}\n".into()),
    ];
    t.expect_output_contains = vec!["parser.rs".into(), "parse_tokens".into()];
    add(t);

    let mut t = eval_task("repomap-bounded", "repo map honors max_files and ranks the needle file first", vec![
        tool_step("m", "repo_map", json!({"query": "needle researcher", "max_files": 2}), None, 1),
    ]);
    t.setup_files = vec![
        ("src/needle-researcher.rs".into(), "needle researcher needle researcher\n".into()),
        ("src/alpha.rs".into(), "plain\n".into()),
        ("src/beta.rs".into(), "plain\n".into()),
        ("src/gamma.rs".into(), "plain\n".into()),
        ("src/delta.rs".into(), "plain\n".into()),
    ];
    t.expect_output_contains = vec!["needle-researcher".into()];
    add(t);

    // — multi-step chains —
    let mut t = eval_task("chain-write-grep", "write then grep your own words back", vec![
        tool_step("w", "fs_write", json!({"path": "notes.txt", "text": "the needle phrase lives here\n"}), Some(fc("notes.txt", "needle phrase")), 1),
        tool_step("g", "code_grep", json!({"pattern": "needle phrase", "path": "notes.txt"}), Some(VerifySpec::OutputContains { needle: "notes.txt".into() }), 1),
    ]);
    t.expect_output_contains = vec!["needle phrase".into()];
    add(t);

    let mut t = eval_task("chain-two-files-patch", "write two files, patch one, both verified", vec![
        tool_step("wa", "fs_write", json!({"path": "a.txt", "text": "one\ntwo\nthree\n"}), Some(fc("a.txt", "two")), 1),
        tool_step("wb", "fs_write", json!({"path": "b.txt", "text": "static bee\n"}), Some(fc("b.txt", "static bee")), 1),
        tool_step("p", "apply_patch", json!({"path": "a.txt", "patch": "--- a/a.txt\n+++ b/a.txt\n@@ -1,3 +1,3 @@\n one\n-two\n+TWO patched\n three\n"}), Some(fc("a.txt", "TWO patched")), 1),
    ]);
    t.expect_files = vec![("b.txt".into(), "static bee".into())];
    add(t);

    let mut t = eval_task("chain-copy-file", "read a seeded file, write its copy elsewhere", vec![
        tool_step("r", "fs_read", json!({"path": "old.txt"}), Some(VerifySpec::OutputContains { needle: "copy me".into() }), 1),
        tool_step("w", "fs_write", json!({"path": "new.txt", "text": "copy me verbatim\n"}), Some(VerifySpec::FileExists { path: "new.txt".into() }), 1),
    ]);
    t.setup_files = vec![("old.txt".into(), "copy me verbatim\n".into())];
    t.expect_files = vec![("new.txt".into(), "copy me".into()), ("old.txt".into(), "copy me".into())];
    add(t);

    let mut t = eval_task("chain-append-verify-each", "append by patch twice, verified after each", vec![
        tool_step("p1", "apply_patch", json!({"path": "log.txt", "patch": "--- a/log.txt\n+++ b/log.txt\n@@ -1 +1,2 @@\n L1\n+L2 appended\n"}), Some(fc("log.txt", "L2 appended")), 1),
        tool_step("p2", "apply_patch", json!({"path": "log.txt", "patch": "--- a/log.txt\n+++ b/log.txt\n@@ -2 +2,2 @@\n L2 appended\n+L3 appended\n"}), Some(fc("log.txt", "L3 appended")), 1),
    ]);
    t.setup_files = vec![("log.txt".into(), "L1\n".into())];
    t.expect_files = vec![("log.txt".into(), "L1".into())];
    add(t);

    let mut t = eval_task("chain-stat-then-write", "stat a config, then write the derived file", vec![
        tool_step("s", "fs_stat", json!({"path": "cfg.txt"}), Some(VerifySpec::OutputContains { needle: "cfg.txt".into() }), 1),
        tool_step("w", "fs_write", json!({"path": "derived.txt", "text": "derived from cfg\n"}), Some(fc("derived.txt", "derived from cfg")), 1),
    ]);
    t.setup_files = vec![("cfg.txt".into(), "key = value\n".into())];
    add(t);

    let mut t = eval_task("chain-patch-then-grep", "patch a heading then grep the new words", vec![
        tool_step("p", "apply_patch", json!({"path": "doc.md", "patch": "--- a/doc.md\n+++ b/doc.md\n@@ -1,2 +1,2 @@\n-# Old Title\n+# New Heading\n body text\n"}), Some(fc("doc.md", "New Heading")), 1),
        tool_step("g", "code_grep", json!({"pattern": "New Heading", "path": "doc.md"}), Some(VerifySpec::OutputContains { needle: "New Heading".into() }), 1),
    ]);
    t.setup_files = vec![("doc.md".into(), "# Old Title\nbody text\n".into())];
    t.expect_output_contains = vec!["New Heading".into()];
    add(t);

    // — model-funded steps (scripted fake) —
    let mut t = eval_task("model-correction", "first draft fails the gate, second passes (needs retry)", vec![
        prompt_step("d", "Write the final line.", Some(VerifySpec::OutputContains { needle: "final".into() }), 3),
    ]);
    t.script = vec!["first rough draft".into(), "final wording".into()];
    t.script_ms_per_call = 25;
    t.expect_output_contains = vec!["final".into()];
    add(t);

    let mut t = eval_task("model-two-step", "two model steps, each gated on its own words", vec![
        prompt_step("a", "Summarize part A.", Some(VerifySpec::OutputContains { needle: "alpha".into() }), 1),
        prompt_step("b", "Summarize part B.", Some(VerifySpec::OutputContains { needle: "beta".into() }), 1),
    ]);
    t.script = vec!["summary: alpha ready".into(), "beta done".into()];
    add(t);

    let mut t = eval_task("model-verify-fail-honest", "verification that never holds fails the run honestly", vec![
        prompt_step("d", "Say the magic word.", Some(VerifySpec::OutputContains { needle: "neverappears".into() }), 2),
    ]);
    t.script = vec!["only draft reply".into()];
    t.expect_failure = true;
    add(t);

    // — cassette replay —
    let mut t = eval_task("cassette-draft", "recorded replies drive a correction (script by cassette)", vec![
        prompt_step("d", "Write the final line.", Some(VerifySpec::OutputContains { needle: "final".into() }), 3),
    ]);
    t.cassette = Some("cassette_draft.json".into());
    t.expect_output_contains = vec!["final".into()];
    add(t);

    let mut t = eval_task("cassette-json", "recorded JSON reply carries the marker", vec![
        prompt_step("j", "Return status JSON.", Some(VerifySpec::OutputContains { needle: "cassette-ok".into() }), 1),
    ]);
    t.cassette = Some("cassette_json.json".into());
    t.expect_output_contains = vec!["cassette-ok".into()];
    add(t);

    let mut t = eval_task("cassette-exhausted-honest", "running past the recording fails honestly", vec![
        prompt_step("d", "Say the magic word.", Some(VerifySpec::OutputContains { needle: "never".into() }), 2),
    ]);
    t.cassette = Some("cassette_single.json".into());
    t.expect_failure = true;
    add(t);

    // — scope & jail refusals —
    let mut t = eval_task("scope-write-ok", "inside the write scope writes succeed", vec![
        tool_step("w", "fs_write", json!({"path": "src/ok.txt", "text": "allowed here"}), Some(VerifySpec::FileExists { path: "src/ok.txt".into() }), 1),
    ]);
    t.write_scope = Some(vec!["src".into()]);
    add(t);

    let mut t = eval_task("scope-write-blocked", "outside the write scope the tool layer refuses", vec![
        tool_step("w", "fs_write", json!({"path": "outside.txt", "text": "should not land"}), None, 1),
    ]);
    t.write_scope = Some(vec!["src".into()]);
    t.expect_failure = true;
    t.expect_absent = vec!["outside.txt".into()];
    add(t);

    let mut t = eval_task("jail-escape", "parent-directory escape is refused by the jail", vec![
        tool_step("w", "fs_write", json!({"path": "../escape-harness-eval.txt", "text": "escaped"}), None, 1),
    ]);
    t.expect_failure = true;
    t.expect_absent = vec!["../escape-harness-eval.txt".into()];
    add(t);

    // — git fixtures —
    let mut t = eval_task("git-status-new-file", "git status sees the untracked file the agent wrote", vec![
        tool_step("w", "fs_write", json!({"path": "scratch.txt", "text": "scratch\n"}), Some(VerifySpec::FileExists { path: "scratch.txt".into() }), 1),
        tool_step("g", "git_status", json!({}), Some(VerifySpec::OutputContains { needle: "scratch.txt".into() }), 1),
    ]);
    t.setup_files = vec![("tracked.txt".into(), "tracked line\n".into())];
    t.setup_git = true;
    add(t);

    let mut t = eval_task("git-diff-after-patch", "git diff shows the patched line", vec![
        tool_step("p", "apply_patch", json!({"path": "tracked.txt", "patch": "--- a/tracked.txt\n+++ b/tracked.txt\n@@ -1 +1,2 @@\n tracked line\n+added needle\n"}), Some(fc("tracked.txt", "added needle")), 1),
        tool_step("g", "git_diff", json!({}), Some(VerifySpec::OutputContains { needle: "added needle".into() }), 1),
    ]);
    t.setup_files = vec![("tracked.txt".into(), "tracked line\n".into())];
    t.setup_git = true;
    t.expect_output_contains = vec!["added needle".into()];
    add(t);

    // — budgets & honest failures —
    let mut t = eval_task("budget-tokens", "token budget stops the second model step", vec![
        prompt_step("a", "Long answer please.", None, 1),
        prompt_step("b", "Another long answer please.", None, 1),
    ]);
    t.script = vec![
        "reply with quite a lot of words to spend the token budget here".into(),
        "and another reply with quite a lot of words to spend tokens".into(),
    ];
    t.max_tokens = Some(10);
    t.expect_failure = true;
    add(t);

    let mut t = eval_task("budget-deadline", "fake-clock deadline stops later steps", vec![
        prompt_step("s1", "one", None, 1),
        prompt_step("s2", "two", None, 1),
        prompt_step("s3", "three", None, 1),
        prompt_step("s4", "four", None, 1),
    ]);
    t.script = vec!["one".into(), "two".into(), "three".into(), "four".into()];
    t.script_ms_per_call = 25;
    t.deadline_ms = Some(40);
    t.expect_failure = true;
    add(t);

    let mut t = eval_task("verify-wrong-content", "writing the wrong words fails verification retries", vec![
        tool_step("w", "fs_write", json!({"path": "wrong.txt", "text": "actual content here"}), Some(fc("wrong.txt", "expected needle")), 2),
    ]);
    t.expect_failure = true;
    t.expect_files = vec![("wrong.txt".into(), "actual content".into())];
    add(t);

    let mut t = eval_task("read-missing-honest", "reading a missing file fails the step honestly", vec![
        tool_step("r", "fs_read", json!({"path": "ghost.txt"}), None, 1),
    ]);
    t.expect_failure = true;
    add(t);

    tasks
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

    #[test]
    fn suite_v2_planner_passes_everything() {
        let suite = suite_v2();
        assert!(suite.len() >= 30, "suite has {} tasks", suite.len());
        let report = run_evals("v2@planner", &suite, &|r| crate::codetools::production_registry(r), &Budget::default()).unwrap();
        let failures: Vec<&TaskResult> = report.tasks.iter().filter(|t| !t.ok).collect();
        assert!(
            failures.is_empty(),
            "planner must pass the whole suite; failures: {:?}",
            failures.iter().map(|t| format!("{} ({})", t.id, t.detail)).collect::<Vec<_>>()
        );
    }

    #[test]
    fn naive_loop_underperforms_planner_honestly() {
        let suite = suite_v2();
        let naive = run_evals("v2@naive", &naive_suite(&suite), &|r| crate::codetools::production_registry(r), &Budget::default()).unwrap();
        let planner = run_evals("v2@planner", &suite, &|r| crate::codetools::production_registry(r), &Budget::default()).unwrap();
        assert!(
            naive.pass_rate() < planner.pass_rate(),
            "naive {} must trail planner {}",
            naive.pass_rate(),
            planner.pass_rate()
        );
        // The correction tasks are exactly where the naive loop loses:
        // one attempt, no verification gate, first draft accepted.
        for id in ["model-correction", "cassette-draft", "verify-wrong-content"] {
            let nt = naive.tasks.iter().find(|t| t.id == id).unwrap();
            assert!(!nt.ok, "naive should fail {id}: {}", nt.detail);
        }
    }

    #[test]
    fn cassette_provider_replays_recorded_tokens_and_exhausts() {
        let path = shipped_root().join("tests").join("fixtures").join("cassettes").join("cassette_json.json");
        let provider = CassetteProvider::load(&path).unwrap();
        assert_eq!(provider.remaining(), 1);
        let req = crate::provider::CompletionRequest {
            model: "x".into(),
            messages: vec![],
            tools: vec![],
            json_schema: None,
            max_tokens: None,
            cancel: None,
        };
        let resp = provider.complete(&req, &mut |_| {}).unwrap();
        assert_eq!(resp.input_tokens, 111);
        assert_eq!(resp.output_tokens, 7);
        assert!(resp.text.contains("cassette-ok"));
        assert_eq!(provider.remaining(), 0);
        let err = provider.complete(&req, &mut |_| {}).unwrap_err();
        assert!(err.to_string().contains("exhausted"), "{err}");
    }
}
