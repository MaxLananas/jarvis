//! Planner-executor loop: decomposition, step budget, verification gates,
//! bounded self-correction, context compaction, crash resume.
//!
//! A `Plan` is data (JSON in, JSON out) so it can be produced by a model
//! (`decompose`, structured output at the Plan routing tier), by a human, or
//! by code — the executor does not care. What the executor owns is the
//! discipline around execution:
//!
//! - every step runs under a budget (steps, tokens, cost, wall deadline);
//! - every step with a `verify` spec is checked after it runs; a failed
//!   check feeds the detail back and retries, bounded by the step's
//!   `max_attempts` — self-correction with a ceiling, never a spin loop;
//! - run state is persisted after every attempt, so a crash mid-plan
//!   resumes at the first unfinished step instead of restarting the goal;
//! - context compaction summarizes old turns but pins decisions: the
//!   summary may forget wording, never a decision.

use crate::clock::Clock;
use crate::journal::{Journal, JournalEvent};
use crate::provider::{
    complete_json, elapsed_ms, CompletionRequest, CostLedger, LlmProvider, Message,
    ModelRouter, TaskKind,
};
use crate::context::SharedHook;
use crate::store::{idempotency_key, RunStore};
use std::sync::atomic::AtomicU64;
use crate::tools::{Registry, ToolCall};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

// ─────────────────────────────────────────────────────────────────────────────
// Plan data
// ─────────────────────────────────────────────────────────────────────────────

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Step {
    pub id: String,
    pub title: String,
    /// A tool invocation to perform (its id is assigned by the executor).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tool: Option<ToolCall>,
    /// A prompt for the routed model before the tool call; the reply text
    /// becomes the step output when there is no tool.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub prompt: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub verify: Option<VerifySpec>,
    /// Total attempts including the first. Bounded self-correction lives here.
    #[serde(default = "default_attempts")]
    pub max_attempts: usize,
    /// Skill to invoke (and journal) before this step runs.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub skill: Option<String>,
}

fn default_attempts() -> usize {
    1
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum VerifySpec {
    FileExists { path: String },
    FileContains { path: String, needle: String },
    /// The step's own output (tool result or model text) contains `needle`.
    OutputContains { needle: String },
    /// A verifier registered with the executor under this name.
    Named { name: String },
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Plan {
    pub goal: String,
    pub steps: Vec<Step>,
}

pub fn plan_schema() -> Value {
    json!({
        "type": "object",
        "properties": {
            "goal": {"type": "string"},
            "steps": {"type": "array", "minItems": 1, "items": {
                "type": "object",
                "properties": {
                    "id": {"type": "string"},
                    "title": {"type": "string"},
                    "tool": {"type": "object", "properties": {
                        "name": {"type": "string"},
                        "args": {"type": "object"}
                    }, "required": ["name", "args"]},
                    "prompt": {"type": "string"},
                    "verify": {"type": "object"},
                    "max_attempts": {"type": "integer", "minimum": 1, "maximum": 8}
                },
                "required": ["id", "title"]
            }}
        },
        "required": ["goal", "steps"],
        "additionalProperties": false
    })
}

/// Decompose a goal into a plan with the model at the Plan tier, validated
/// against `plan_schema` with bounded repair (see `complete_json`).
/// Tool calls in the reply get executor-assigned ids at run time; missing
/// ids in the JSON are filled from the step id here.
pub fn decompose(
    provider: &dyn LlmProvider,
    router: &ModelRouter,
    goal: &str,
    tools_schema: &[Value],
) -> Result<Plan, String> {
    let mut req = CompletionRequest {
        model: String::new(),
        messages: vec![
            Message::system(
                "You decompose goals into small verified steps. Reply with ONLY JSON: \
                 {\"goal\": ..., \"steps\": [{\"id\", \"title\", \"tool\": {\"name\", \"args\"}?, \
                 \"prompt\"?, \"verify\"?, \"max_attempts\"?}]}. \
                 Give each step a verification (file_exists / file_contains / output_contains / named).",
            ),
            Message::user(format!(
                "Goal: {goal}\nAvailable tools (name + parameters): {}",
                serde_json::to_string(tools_schema).unwrap_or_default()
            )),
        ],
        tools: vec![],
        json_schema: None,
        max_tokens: None,
        cancel: None,
    };
    router.apply(&mut req, TaskKind::Plan);
    let value = complete_json(provider, &mut req, &plan_schema(), 2).map_err(|e| e.to_string())?;
    let mut plan: Plan = serde_json::from_value(value).map_err(|e| format!("plan shape: {e}"))?;
    if plan.goal.is_empty() {
        plan.goal = goal.to_string();
    }
    for step in &mut plan.steps {
        if let Some(tool) = &mut step.tool {
            if tool.id.is_empty() {
                tool.id = format!("{}-call", step.id);
            }
        }
        if step.max_attempts == 0 {
            step.max_attempts = 1;
        }
    }
    Ok(plan)
}

// ─────────────────────────────────────────────────────────────────────────────
// Context with compaction (decisions pinned, turns summarized)
// ─────────────────────────────────────────────────────────────────────────────

#[derive(Clone, Debug, Serialize, Deserialize, Default, PartialEq)]
pub struct Context {
    /// Conversation/work turns, oldest first. Compactible.
    pub turns: Vec<String>,
    /// Decisions, in order. Never summarized away: a decision is the kind
    /// of thing a later step gets wrong when it is missing.
    pub decisions: Vec<String>,
}

impl Context {
    pub fn add_turn(&mut self, turn: impl Into<String>) {
        self.turns.push(turn.into());
    }

    pub fn add_decision(&mut self, decision: impl Into<String>) {
        self.decisions.push(decision.into());
    }

    pub fn chars(&self) -> usize {
        self.turns.iter().map(|t| t.len()).sum()
    }

    /// Summarize the oldest turns into one leading summary turn when the
    /// context exceeds `keep_last` turns or `max_chars`. Returns true when
    /// compaction happened. Decisions are untouched.
    pub fn compact(&mut self, summarize: &dyn Fn(&[String]) -> String, keep_last: usize, max_chars: usize) -> bool {
        let over_count = self.turns.len() > keep_last;
        let over_chars = self.chars() > max_chars;
        if !over_count && !over_chars {
            return false;
        }
        if self.turns.len() <= 1 {
            return false;
        }
        let cut = (self.turns.len() - keep_last.max(1)).min(self.turns.len() - 1);
        let (old, recent) = self.turns.split_at(cut);
        let mut next = vec![format!("[summary of {} earlier turns] {}", old.len(), summarize(old))];
        next.extend(recent.iter().cloned());
        self.turns = next;
        true
    }

    /// Everything the next model call should see: pinned decisions first,
    /// then (possibly summarized) turns.
    pub fn render(&self) -> String {
        let mut out = String::new();
        if !self.decisions.is_empty() {
            out.push_str("Decisions:\n");
            for d in &self.decisions {
                out.push_str(&format!("- {d}\n"));
            }
        }
        if !self.turns.is_empty() {
            out.push_str("History:\n");
            for t in &self.turns {
                out.push_str(&format!("- {t}\n"));
            }
        }
        out
    }
}

/// Deterministic summarizer: no model needed, keeps the head and tail of
/// the joined turns. ponytail: model-based summarization trades tokens for
/// elegance; the contract (old turns -> one shorter turn) is what matters.
pub fn truncate_summarize(turns: &[String]) -> String {
    let joined = turns.join(" ");
    let flat: String = joined.chars().map(|c| if c == '\n' { ' ' } else { c }).collect();
    if flat.len() <= 400 {
        return flat;
    }
    let head: String = flat.chars().take(220).collect();
    let tail: String = flat.chars().rev().take(160).collect::<String>().chars().rev().collect();
    format!("{head} … {tail}")
}

// ─────────────────────────────────────────────────────────────────────────────
// Executor
// ─────────────────────────────────────────────────────────────────────────────

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "snake_case")]
pub enum StepStatus {
    Pending,
    Running,
    Done,
    Failed,
    /// Budget ran out before this step; resumable.
    Interrupted,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct StepState {
    pub id: String,
    pub title: String,
    pub status: StepStatus,
    pub attempts: usize,
    pub last_detail: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub output: Option<Value>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct RunState {
    pub run_id: String,
    pub goal: String,
    /// The plan being executed, persisted with the state so a resumed
    /// process can re-execute pending steps faithfully (StepState alone
    /// carries no tool/prompt/verify). None only for states written
    /// before this field existed; the executor backfills it from the
    /// plan it was handed.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub plan: Option<Plan>,
    pub steps: Vec<StepState>,
    pub context: Context,
    pub tokens_used: u64,
    pub cost_millicents: i64,
    pub executions: usize,
    pub finished: bool,
}

#[derive(Clone, Debug)]
pub struct Budget {
    /// Total step executions (including retries) allowed.
    pub max_steps: usize,
    pub max_tokens: u64,
    pub max_cost_millicents: Option<i64>,
    /// Absolute deadline in clock milliseconds.
    pub deadline_ms: Option<i64>,
    /// Context compaction thresholds.
    pub compact_keep_last: usize,
    pub compact_max_chars: usize,
}

impl Default for Budget {
    fn default() -> Budget {
        Budget {
            max_steps: 50,
            max_tokens: 200_000,
            max_cost_millicents: None,
            deadline_ms: None,
            compact_keep_last: 8,
            compact_max_chars: 24_000,
        }
    }
}

/// What a named verifier sees.
pub struct VerifyCtx {
    pub root: PathBuf,
    pub last_output: Option<Value>,
    pub last_text: Option<String>,
    pub step: Step,
}

pub type NamedVerifier = Arc<dyn Fn(&VerifyCtx) -> Result<bool, String> + Send + Sync>;

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct RunReport {
    pub run_id: String,
    pub ok: bool,
    pub detail: String,
    pub steps: Vec<StepState>,
    pub tokens_used: u64,
    pub cost_millicents: i64,
    pub ms: u64,
}

pub struct Executor {
    pub registry: Registry,
    pub provider: Option<Arc<dyn LlmProvider>>,
    pub router: Option<ModelRouter>,
    pub ledger: Option<Arc<CostLedger>>,
    pub journal: Arc<Journal>,
    pub clock: Arc<dyn Clock>,
    verifiers: BTreeMap<String, NamedVerifier>,
    state_path: Option<PathBuf>,
    /// Durable store (crash resume, leases, idempotent tool calls).
    pub store: Option<Arc<dyn RunStore>>,
    lease_ms: i64,
    lease_takeover: bool,
    owner: String,
    /// External memory (app-owned, later): decisions are recalled into
    /// the run context at start and episode summaries go through the
    /// hook during compaction. The harness never owns this state.
    pub memory_hook: Option<SharedHook>,
    /// Named checkpoints for diagnostics/tests (e.g. crash simulation).
    checkpoint: Option<Arc<dyn Fn(&str) + Send + Sync>>,
}

static EXECUTOR_SEQ: AtomicU64 = AtomicU64::new(0);

impl Executor {
    pub fn new(registry: Registry, journal: Arc<Journal>, clock: Arc<dyn Clock>) -> Executor {
        let seq = EXECUTOR_SEQ.fetch_add(1, Ordering::SeqCst);
        Executor {
            registry,
            provider: None,
            router: None,
            ledger: None,
            journal,
            clock,
            verifiers: BTreeMap::new(),
            state_path: None,
            store: None,
            lease_ms: 120_000,
            lease_takeover: false,
            owner: format!("exec-{}-{seq}", std::process::id()),
            memory_hook: None,
            checkpoint: None,
        }
    }

    pub fn with_store(mut self, store: Arc<dyn RunStore>) -> Executor {
        self.store = Some(store);
        self
    }

    /// Step lease duration; `takeover` allows resuming steps whose lease
    /// is still fresh (the UI resume action — the previous owner is gone).
    pub fn with_lease(mut self, lease_ms: i64, takeover: bool) -> Executor {
        self.lease_ms = lease_ms.max(1);
        self.lease_takeover = takeover;
        self
    }

    /// Observe named checkpoints (`after_tool_result`, `step_finished`).
    /// Production uses: metrics. Tests use it to kill the run mid-step.
    pub fn with_memory_hook(mut self, hook: SharedHook) -> Executor {
        self.memory_hook = Some(hook);
        self
    }

    pub fn with_checkpoint(mut self, hook: Arc<dyn Fn(&str) + Send + Sync>) -> Executor {
        self.checkpoint = Some(hook);
        self
    }

    fn fire_checkpoint(&self, name: &str) {
        if let Some(h) = &self.checkpoint {
            h(name);
        }
    }

    fn heartbeat(&self, run_id: &str, step_id: &str) {
        if let Some(store) = &self.store {
            let now = self.clock.now_ms();
            let _ = store.heartbeat(run_id, step_id, &self.owner, now + self.lease_ms, now);
        }
    }

    fn store_finish_step(&self, run_id: &str, step: &StepState) {
        if let Some(store) = &self.store {
            let status = match step.status {
                StepStatus::Done => "done",
                StepStatus::Failed => "failed",
                StepStatus::Interrupted => "interrupted",
                StepStatus::Pending => "pending",
                StepStatus::Running => "running",
            };
            let _ = store.finish_step(run_id, &step.id, status, &step.last_detail, step.output.as_ref(), self.clock.now_ms());
        }
    }

    pub fn with_model(mut self, provider: Arc<dyn LlmProvider>, router: ModelRouter, ledger: Arc<CostLedger>) -> Executor {
        self.provider = Some(provider);
        self.router = Some(router);
        self.ledger = Some(ledger);
        self
    }

    pub fn with_state_path(mut self, path: PathBuf) -> Executor {
        self.state_path = Some(path);
        self
    }

    pub fn verifier(mut self, name: &str, v: NamedVerifier) -> Executor {
        self.verifiers.insert(name.to_string(), v);
        self
    }

    /// Execute a tool call, honoring the store's completed results:
    /// a call whose idempotency key already completed (previous process,
    /// crashed after the side effect) returns the recorded output and
    /// the tool does NOT run again.
    fn execute_tool_deduped(
        &self,
        call: &ToolCall,
        step: &Step,
        attempt: usize,
        root: &Path,
        run_id: &str,
        cancel: &Arc<AtomicBool>,
    ) -> crate::tools::ToolOutcome {
        use crate::tools::ToolOutcome;
        let idem = idempotency_key(run_id, &step.id, attempt, &call.name, &call.args);
        if let Some(store) = &self.store {
            if let Ok(Some(recorded)) = store.completed_tool_result(&idem) {
                self.journal.record(JournalEvent::ToolCall {
                    run_id: run_id.to_string(),
                    call_id: call.id.clone(),
                    tool: call.name.clone(),
                    args: call.args.clone(),
                    ts: self.clock.now_ms(),
                });
                self.journal.record(JournalEvent::ToolResult {
                    run_id: run_id.to_string(),
                    call_id: call.id.clone(),
                    tool: call.name.clone(),
                    ok: true,
                    output: recorded.clone(),
                    ms: 0,
                    ts: self.clock.now_ms(),
                });
                return ToolOutcome {
                    call_id: call.id.clone(),
                    tool: call.name.clone(),
                    ok: true,
                    output: recorded,
                    error: None,
                    ms: 0,
                };
            }
            let _ = store.record_tool_started(&idem, run_id, &call.id, &step.id, &call.name, &call.args, self.clock.now_ms());
        }
        // Journal the call ourselves unless the registry already
        // journals into this very journal — otherwise a run driven by a
        // journal-less registry (the desktop wiring) would leave no
        // tool_call/tool_result trace at all.
        let registry_journals = self.registry.journal_is(&self.journal);
        if !registry_journals {
            self.journal.record(JournalEvent::ToolCall {
                run_id: run_id.to_string(),
                call_id: call.id.clone(),
                tool: call.name.clone(),
                args: call.args.clone(),
                ts: self.clock.now_ms(),
            });
        }
        let outcome = self.registry.call(call, root, run_id, None, cancel);
        if !registry_journals {
            self.journal.record(JournalEvent::ToolResult {
                run_id: run_id.to_string(),
                call_id: call.id.clone(),
                tool: call.name.clone(),
                ok: outcome.ok,
                output: outcome.output.clone(),
                ms: outcome.ms,
                ts: self.clock.now_ms(),
            });
        }
        if let Some(store) = &self.store {
            let _ = store.record_tool_finished(
                &idem,
                outcome.ok,
                Some(&outcome.output),
                outcome.error.as_deref(),
                outcome.ms,
                self.clock.now_ms(),
            );
        }
        self.fire_checkpoint("after_tool_result");
        outcome
    }

    fn save_state(&self, state: &RunState) {
        if let Some(store) = &self.store {
            let _ = store.save_state(state, self.clock.now_ms());
        }
        let Some(path) = &self.state_path else { return };
        let Ok(text) = serde_json::to_string_pretty(state) else { return };
        let tmp = path.with_extension("tmp");
        if std::fs::write(&tmp, text).is_ok() {
            let _ = std::fs::rename(&tmp, path);
        }
    }

    pub fn load_state(path: &Path) -> Result<RunState, String> {
        let text = std::fs::read_to_string(path).map_err(|e| format!("{} unreadable: {e}", path.display()))?;
        serde_json::from_str(&text).map_err(|e| format!("state {} corrupt: {e}", path.display()))
    }

    fn budget_block(&self, state: &RunState, budget: &Budget) -> Option<String> {
        if state.executions >= budget.max_steps {
            return Some(format!("step budget exhausted ({} executions)", state.executions));
        }
        if state.tokens_used >= budget.max_tokens {
            return Some(format!("token budget exhausted ({} tokens)", state.tokens_used));
        }
        if let Some(cap) = budget.max_cost_millicents {
            if state.cost_millicents >= cap {
                return Some(format!("cost budget exhausted ({} millicents)", state.cost_millicents));
            }
        }
        if let Some(deadline) = budget.deadline_ms {
            if self.clock.now_ms() > deadline {
                return Some("deadline passed".into());
            }
        }
        None
    }

    fn verify(&self, spec: &VerifySpec, vctx: &VerifyCtx) -> Result<bool, String> {
        match spec {
            VerifySpec::FileExists { path } => {
                let p = vctx.root.join(path.replace('\\', "/"));
                Ok(p.is_file())
            }
            VerifySpec::FileContains { path, needle } => {
                let p = vctx.root.join(path.replace('\\', "/"));
                match std::fs::read_to_string(&p) {
                    Ok(text) => Ok(text.contains(needle.as_str())),
                    Err(e) => Err(format!("cannot read {} for verification: {e}", p.display())),
                }
            }
            VerifySpec::OutputContains { needle } => {
                if let Some(text) = &vctx.last_text {
                    Ok(text.contains(needle.as_str()))
                } else if let Some(out) = &vctx.last_output {
                    Ok(out.to_string().contains(needle.as_str()))
                } else {
                    Ok(false)
                }
            }
            VerifySpec::Named { name } => match self.verifiers.get(name) {
                Some(v) => v(vctx),
                None => Err(format!("no verifier registered as \"{name}\"")),
            },
        }
    }

    /// Execute (or resume) a plan. `resume_state`, when given, must be a
    /// state previously saved by this executor for the same goal; finished
    /// steps are skipped, in-flight steps are re-run (their journal trail
    /// shows both attempts — honesty over cleverness).
    pub fn run(
        &self,
        plan: &Plan,
        run_id: &str,
        budget: &Budget,
        cancel: &Arc<AtomicBool>,
        resume_state: Option<RunState>,
        root: &Path,
    ) -> RunReport {
        let started = self.clock.now_ms();
        if let Some(store) = &self.store {
            let _ = store.init_run(run_id, &plan.goal, started);
        }
        if let Some(store) = &self.store {
            // Mirror every (already secret-scrubbed) journal event into
            // the durable store, so UI/replay can read the run from
            // SQLite alone. Once per journal (see chain_hook_once).
            let store = store.clone();
            let clock = self.clock.clone();
            self.journal.chain_hook_once(
                "run-store-events",
                Arc::new(move |event| {
                    if let Ok(payload) = serde_json::to_value(event) {
                        let kind = payload.get("kind").and_then(|k| k.as_str()).unwrap_or("event");
                        let _ = store.append_event(event.run_id(), kind, &payload, clock.now_ms());
                    }
                }),
            );
        }
        let resumed_from_store = resume_state.is_none()
            && self.store.as_ref().map(|st| st.load_state(run_id).ok().flatten()).unwrap_or(None).is_some();
        let resume_state = match resume_state {
            Some(s) => Some(s),
            None => self
                .store
                .as_ref()
                .and_then(|st| st.load_state(run_id).ok().flatten()),
        };
        let was_fresh = resume_state.is_none();
        let mut state = match resume_state {
            Some(s) => s,
            None => RunState {
                run_id: run_id.to_string(),
                goal: plan.goal.clone(),
                plan: Some(plan.clone()),
                steps: plan
                    .steps
                    .iter()
                    .map(|s| StepState {
                        id: s.id.clone(),
                        title: s.title.clone(),
                        status: StepStatus::Pending,
                        attempts: 0,
                        last_detail: String::new(),
                        output: None,
                    })
                    .collect(),
                context: Context::default(),
                tokens_used: 0,
                cost_millicents: 0,
                executions: 0,
                finished: false,
            },
        };
        if state.context.turns.is_empty() && !state.goal.is_empty() {
            state.context.add_turn(format!("Goal: {}", state.goal));
        }
        if state.plan.is_none() {
            state.plan = Some(plan.clone());
        }
        if let Some(hook) = &self.memory_hook {
            if was_fresh {
                for decision in hook.recall(&state.goal, 8) {
                    if !state.context.decisions.contains(&decision) {
                        state.context.add_decision(decision);
                    }
                }
            }
        }
        // Lease gate + interrupted-attempt normalization (store resumes):
        // a step left RUNNING by a dead process is re-run as the SAME
        // attempt number (its tool calls dedupe by idempotency key); a
        // step leased fresh by another live owner is never stolen unless
        // this executor was built with takeover (explicit UI resume).
        if resumed_from_store {
            if let Some(store) = &self.store {
                for step_state in &state.steps {
                    if step_state.status == StepStatus::Running {
                        if let Ok(Some((owner, until))) = store.step_lease(run_id, &step_state.id) {
                            if owner != self.owner && until > self.clock.now_ms() && !self.lease_takeover {
                                self.journal.record(JournalEvent::RunFinished {
                                    run_id: run_id.to_string(),
                                    ok: false,
                                    detail: format!("step {} is leased by {owner} until {until}", step_state.id),
                                    ts: self.clock.now_ms(),
                                });
                                return RunReport {
                                    run_id: run_id.to_string(),
                                    ok: false,
                                    detail: format!("step {} leased by another runtime ({owner})", step_state.id),
                                    steps: state.steps.clone(),
                                    tokens_used: state.tokens_used,
                                    cost_millicents: state.cost_millicents,
                                    ms: elapsed_ms(self.clock.as_ref(), started),
                                };
                            }
                        }
                    }
                }
            }
            for step_state in &mut state.steps {
                if step_state.status == StepStatus::Running {
                    if step_state.attempts > 0 {
                        step_state.attempts -= 1;
                    }
                    step_state.status = StepStatus::Pending;
                }
            }
        }
        self.journal.record(JournalEvent::RunStarted {
            run_id: run_id.to_string(),
            goal: plan.goal.clone(),
            ts: self.clock.now_ms(),
        });
        self.save_state(&state);

        let mut detail = "plan complete".to_string();
        let mut ok = true;

        'steps: for (idx, step) in plan.steps.iter().enumerate() {
            if state.steps[idx].status == StepStatus::Done {
                continue;
            }
            let max_attempts = step.max_attempts.max(1);
            while state.steps[idx].attempts < max_attempts {
                if cancel.load(Ordering::Relaxed) {
                    state.steps[idx].status = StepStatus::Interrupted;
                    detail = "cancelled".into();
                    ok = false;
                    break 'steps;
                }
                if let Some(block) = self.budget_block(&state, budget) {
                    state.steps[idx].status = StepStatus::Interrupted;
                    detail = block;
                    ok = false;
                    break 'steps;
                }

                state.steps[idx].status = StepStatus::Running;
                state.steps[idx].attempts += 1;
                state.executions += 1;
                if let Some(store) = &self.store {
                    let now = self.clock.now_ms();
                    let _ = store.begin_step(run_id, &step.id, idx, &step.title, state.steps[idx].attempts, &self.owner, now + self.lease_ms, now);
                }
                self.save_state(&state);

                if let Some(skill) = &step.skill {
                    self.journal.record(JournalEvent::SkillInvoked {
                        run_id: run_id.to_string(),
                        skill: skill.clone(),
                        ts: self.clock.now_ms(),
                    });
                }

                // Model turn (optional): prompt steps, and correction
                // feedback after a failed verification.
                let mut last_text: Option<String> = None;
                let mut last_output: Option<Value> = None;
                let mut step_error: Option<String> = None;

                if let (Some(prompt), Some(provider)) = (&step.prompt, &self.provider) {
                    let mut req = CompletionRequest {
                        model: String::new(),
                        messages: vec![
                            Message::system(state.context.render()),
                            Message::user(prompt.clone()),
                        ],
                        tools: vec![],
                        json_schema: None,
                        max_tokens: None,
                        cancel: Some(cancel.clone()),
                    };
                    if state.steps[idx].attempts > 1 && !state.steps[idx].last_detail.is_empty() {
                        req.messages.push(Message::user(format!(
                            "Previous attempt failed verification: {}. Correct it.",
                            state.steps[idx].last_detail
                        )));
                    }
                    if let Some(router) = &self.router {
                        router.apply(&mut req, TaskKind::Main);
                    }
                    self.heartbeat(run_id, &step.id);
                    match provider.complete(&req, &mut |_| {}) {
                        Ok(resp) => {
                            state.tokens_used += resp.input_tokens + resp.output_tokens;
                            if let Some(ledger) = &self.ledger {
                                ledger.record(run_id, &resp);
                                state.cost_millicents = ledger.usage(run_id).cost_millicents;
                                if let Some(store) = &self.store {
                                    let (cost, estimated) = ledger.estimate_cost(&resp.model, resp.input_tokens, resp.output_tokens);
                                    let _ = store.record_usage(run_id, &resp.model, resp.input_tokens, resp.output_tokens, cost, estimated, self.clock.now_ms());
                                }
                            }
                            last_text = Some(resp.text.clone());
                            state.steps[idx].output = Some(json!({"text": resp.text}));
                            state.context.add_turn(format!("{}: {}", step.id, resp.text));
                            last_output = state.steps[idx].output.clone();
                        }
                        Err(e) => step_error = Some(format!("provider: {e}")),
                    }
                }

                if step_error.is_none() {
                    if let Some(call) = &step.tool {
                        let mut call = call.clone();
                        if call.id.is_empty() {
                            call.id = format!("{}-{}", step.id, state.steps[idx].attempts);
                        }
                        self.heartbeat(run_id, &step.id);
                        let outcome = self.execute_tool_deduped(&call, step, state.steps[idx].attempts, root, run_id, cancel);
                        if outcome.ok {
                            last_output = Some(outcome.output.clone());
                            state.steps[idx].output = Some(outcome.output.clone());
                            state.context.add_turn(format!("{} -> {}", step.id, outcome.output));
                        } else {
                            step_error = Some(outcome.error.clone().unwrap_or_else(|| "tool failed".into()));
                        }
                    }
                }

                // Verification gate.
                let mut verified_ok = true;
                let mut verify_detail = String::new();
                if step_error.is_none() {
                    if let Some(spec) = &step.verify {
                        let vctx = VerifyCtx {
                            root: root.to_path_buf(),
                            last_output: last_output.clone(),
                            last_text: last_text.clone(),
                            step: step.clone(),
                        };
                        match self.verify(spec, &vctx) {
                            Ok(v) => {
                                verified_ok = v;
                                if !v {
                                    verify_detail = format!("verification failed for step {}", step.id);
                                }
                            }
                            Err(e) => {
                                verified_ok = false;
                                verify_detail = e;
                            }
                        }
                        self.journal.record(JournalEvent::StepVerified {
                            run_id: run_id.to_string(),
                            step_id: step.id.clone(),
                            ok: verified_ok,
                            detail: verify_detail.clone(),
                            ts: self.clock.now_ms(),
                        });
                    }
                }

                if let Some(err) = &step_error {
                    state.steps[idx].last_detail = err.clone();
                    if state.steps[idx].attempts >= max_attempts {
                        state.steps[idx].status = StepStatus::Failed;
                        detail = format!("step {} failed: {err}", step.id);
                        ok = false;
                        self.store_finish_step(run_id, &state.steps[idx].clone());
                        self.save_state(&state);
                        break 'steps;
                    }
                } else if verified_ok {
                    state.steps[idx].status = StepStatus::Done;
                    state.steps[idx].last_detail = "verified".into();
                    self.fire_checkpoint("step_finished");
                    self.store_finish_step(run_id, &state.steps[idx].clone());
                    self.save_state(&state);
                    break;
                } else {
                    state.steps[idx].last_detail = verify_detail;
                    if state.steps[idx].attempts >= max_attempts {
                        state.steps[idx].status = StepStatus::Failed;
                        detail = format!("step {} could not be verified after {} attempt(s)", step.id, max_attempts);
                        ok = false;
                        self.store_finish_step(run_id, &state.steps[idx].clone());
                        self.save_state(&state);
                        break 'steps;
                    }
                    // otherwise: bounded self-correction — loop with the
                    // failure detail visible to the next attempt.
                }

                match &self.memory_hook {
                    Some(hook) => {
                        state.context.compact(&|turns| hook.summarize_episode(turns), budget.compact_keep_last, budget.compact_max_chars);
                    }
                    None => {
                        state.context.compact(&truncate_summarize, budget.compact_keep_last, budget.compact_max_chars);
                    }
                }
                self.save_state(&state);
            }
            if state.steps[idx].status != StepStatus::Done && ok {
                // attempts exhausted without 'steps break (defensive).
                state.steps[idx].status = StepStatus::Failed;
                ok = false;
                detail = format!("step {} exhausted attempts", step.id);
                break;
            }
        }

        if ok {
            state.finished = true;
        }
        if let Some(store) = &self.store {
            let _ = store.set_run_status(run_id, if ok { "done" } else { "failed" }, &detail, self.clock.now_ms());
        }
        self.save_state(&state);
        self.journal.record(JournalEvent::RunFinished {
            run_id: run_id.to_string(),
            ok,
            detail: detail.clone(),
            ts: self.clock.now_ms(),
        });
        RunReport {
            run_id: run_id.to_string(),
            ok,
            detail,
            steps: state.steps,
            tokens_used: state.tokens_used,
            cost_millicents: state.cost_millicents,
            ms: elapsed_ms(self.clock.as_ref(), started),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::clock::FakeClock;
    use crate::provider::{estimate_tokens, CompletionResponse, FakeProvider};
    use crate::tools::{builtin_registry, Tool, ToolCtx};
    use std::sync::atomic::AtomicUsize;

    struct Counter {
        n: Arc<AtomicUsize>,
    }
    impl Tool for Counter {
        fn name(&self) -> &str { "count" }
        fn description(&self) -> &str { "Count invocations." }
        fn parameters(&self) -> Value {
            json!({"type": "object", "properties": {}, "required": [], "additionalProperties": false})
        }
        fn risk(&self) -> crate::tools::Risk { crate::tools::Risk::Low }
        fn run(&self, _a: &Value, _c: &ToolCtx) -> Result<Value, String> {
            let v = self.n.fetch_add(1, Ordering::SeqCst) + 1;
            Ok(json!({"n": v}))
        }
    }

    fn setup() -> (std::path::PathBuf, Arc<Journal>) {
        let dir = std::env::temp_dir().join(format!(
            "harness-planner-{}-{}",
            std::process::id(),
            std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos()
        ));
        std::fs::create_dir_all(&dir).unwrap();
        (dir, Arc::new(Journal::in_memory()))
    }

    fn executor(dir: &Path, journal: Arc<Journal>) -> Executor {
        Executor::new(builtin_registry(dir).unwrap(), journal, Arc::new(FakeClock::new(0)))
    }

    #[test]
    fn verified_plan_writes_files_and_checks_them() {
        let (dir, journal) = setup();
        let ex = executor(&dir, journal);
        let plan = Plan {
            goal: "create greeting".into(),
            steps: vec![
                Step {
                    id: "s1".into(),
                    title: "write".into(),
                    tool: Some(ToolCall { id: "c1".into(), name: "fs_write".into(), args: json!({"path": "g.txt", "text": "hello"}) }),
                    prompt: None,
                    verify: Some(VerifySpec::FileContains { path: "g.txt".into(), needle: "hello".into() }),
                    max_attempts: 1,
                    skill: None,
                },
                Step {
                    id: "s2".into(),
                    title: "exists".into(),
                    tool: Some(ToolCall { id: "c2".into(), name: "fs_stat".into(), args: json!({"path": "g.txt"}) }),
                    prompt: None,
                    verify: Some(VerifySpec::FileExists { path: "g.txt".into() }),
                    max_attempts: 1,
                    skill: None,
                },
            ],
        };
        let cancel = Arc::new(AtomicBool::new(false));
        let report = ex.run(&plan, "r1", &Budget::default(), &cancel, None, &dir);
        assert!(report.ok, "{:?}", report.steps);
        assert_eq!(std::fs::read_to_string(dir.join("g.txt")).unwrap(), "hello");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn self_correction_retries_until_verification_passes() {
        let (dir, journal) = setup();
        let fake = Arc::new(FakeProvider::new(vec![
            CompletionResponse::text_only("draft one", "m"),
            CompletionResponse::text_only("draft two final", "m"),
        ]));
        let ex = executor(&dir, journal).with_model(
            fake,
            ModelRouter::new("m", "m"),
            Arc::new(CostLedger::new()),
        );
        let plan = Plan {
            goal: "g".into(),
            steps: vec![Step {
                id: "s1".into(),
                title: "say final".into(),
                tool: None,
                prompt: Some("Say the final word.".into()),
                verify: Some(VerifySpec::OutputContains { needle: "final".into() }),
                max_attempts: 3,
                skill: None,
            }],
        };
        let cancel = Arc::new(AtomicBool::new(false));
        let report = ex.run(&plan, "r1", &Budget::default(), &cancel, None, &dir);
        assert!(report.ok, "{}", report.detail);
        assert_eq!(report.steps[0].attempts, 2);
        assert!(report.tokens_used > 0);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn correction_is_bounded_and_fails_closed() {
        let (dir, journal) = setup();
        let ex = executor(&dir, journal);
        let plan = Plan {
            goal: "g".into(),
            steps: vec![Step {
                id: "s1".into(),
                title: "impossible".into(),
                tool: Some(ToolCall { id: "c1".into(), name: "fs_write".into(), args: json!({"path": "a.txt", "text": "nope"}) }),
                prompt: None,
                verify: Some(VerifySpec::FileContains { path: "a.txt".into(), needle: "absent".into() }),
                max_attempts: 2,
                skill: None,
            }],
        };
        let cancel = Arc::new(AtomicBool::new(false));
        let report = ex.run(&plan, "r1", &Budget::default(), &cancel, None, &dir);
        assert!(!report.ok);
        assert_eq!(report.steps[0].status, StepStatus::Failed);
        assert_eq!(report.steps[0].attempts, 2);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn resume_skips_finished_steps_after_interruption() {
        let (dir, journal) = setup();
        let counter = Arc::new(AtomicUsize::new(0));
        let mut reg = builtin_registry(&dir).unwrap();
        reg.register(Arc::new(Counter { n: counter.clone() })).unwrap();
        let state_path = dir.join("state.json");
        let ex = Executor::new(reg, journal.clone(), Arc::new(FakeClock::new(0))).with_state_path(state_path.clone());
        let plan = Plan {
            goal: "count twice".into(),
            steps: vec![
                Step { id: "s1".into(), title: "one".into(), tool: Some(ToolCall { id: "c1".into(), name: "count".into(), args: json!({}) }), prompt: None, verify: None, max_attempts: 1, skill: None },
                Step { id: "s2".into(), title: "two".into(), tool: Some(ToolCall { id: "c2".into(), name: "count".into(), args: json!({}) }), prompt: None, verify: None, max_attempts: 1, skill: None },
            ],
        };
        let cancel = Arc::new(AtomicBool::new(false));
        let tight = Budget { max_steps: 1, ..Budget::default() };
        let first = ex.run(&plan, "r1", &tight, &cancel, None, &dir);
        assert!(!first.ok);
        assert_eq!(counter.load(Ordering::SeqCst), 1);

        let saved = Executor::load_state(&state_path).unwrap();
        let second = ex.run(&plan, "r1", &Budget::default(), &cancel, Some(saved), &dir);
        assert!(second.ok, "{}", second.detail);
        // Step 1 was NOT re-executed: the counter only moved for step 2.
        assert_eq!(counter.load(Ordering::SeqCst), 2);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn token_budget_blocks_before_overspend() {
        let (dir, journal) = setup();
        let big = CompletionResponse { text: "x".repeat(40), tool_calls: vec![], input_tokens: 900, output_tokens: 100, model: "m".into(), finish_reason: "stop".into() };
        let ex = executor(&dir, journal).with_model(
            Arc::new(FakeProvider::new(vec![big.clone(), big])),
            ModelRouter::new("m", "m"),
            Arc::new(CostLedger::new()),
        );
        let mk = |id: &str| Step { id: id.into(), title: id.into(), tool: None, prompt: Some("go".into()), verify: None, max_attempts: 1, skill: None };
        let plan = Plan { goal: "g".into(), steps: vec![mk("s1"), mk("s2")] };
        let budget = Budget { max_tokens: 500, ..Budget::default() };
        let cancel = Arc::new(AtomicBool::new(false));
        let report = ex.run(&plan, "r1", &budget, &cancel, None, &dir);
        assert!(!report.ok);
        assert!(report.detail.contains("token budget"), "{}", report.detail);
        // First step ran (900+100 > 500 only blocks the NEXT step).
        assert_eq!(report.steps[0].status, StepStatus::Done);
        assert_eq!(report.steps[1].status, StepStatus::Interrupted);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn compaction_summarizes_turns_but_never_decisions() {
        let mut ctx = Context::default();
        ctx.add_decision("use the jailed root");
        for i in 0..20 {
            ctx.add_turn(format!("turn {i} with some content"));
        }
        let did = ctx.compact(&truncate_summarize, 4, 10_000);
        assert!(did);
        assert_eq!(ctx.decisions, vec!["use the jailed root".to_string()]);
        assert!(ctx.turns[0].starts_with("[summary of 16 earlier turns]"), "{}", ctx.turns[0]);
        assert_eq!(ctx.turns.len(), 5);
        let rendered = ctx.render();
        assert!(rendered.contains("use the jailed root"));
        // Estimate helper stays honest on empty text.
        assert_eq!(estimate_tokens(""), 0);
    }

    #[test]
    fn decompose_parses_a_model_plan_and_fills_call_ids() {
        let reply = r#"{"goal":"g","steps":[{"id":"a","title":"write","tool":{"name":"fs_write","args":{"path":"x","text":"y"}},"verify":{"kind":"file_exists","path":"x"},"max_attempts":2}]}"#;
        let p = FakeProvider::new(vec![CompletionResponse::text_only(reply, "big")]);
        let router = ModelRouter::new("big", "small");
        let plan = decompose(&p, &router, "g", &[]).unwrap();
        assert_eq!(plan.steps.len(), 1);
        assert_eq!(plan.steps[0].tool.as_ref().unwrap().id, "a-call");
        assert_eq!(plan.steps[0].max_attempts, 2);
        assert_eq!(p.requests()[0].model, "big");
    }

    #[test]
    fn store_events_are_mirrored_and_secrets_scrubbed_end_to_end() {
        use crate::store::{RunStore, SqliteRunStore};
        let (dir, journal) = setup();
        let store = Arc::new(SqliteRunStore::open_in_memory().unwrap());
        let secret = "sk-aaaaaaaaaaaaaaaaaaaaaaaa";
        let plan = Plan {
            goal: "write a token note".into(),
            steps: vec![Step {
                id: "s1".into(),
                title: "write".into(),
                tool: Some(ToolCall {
                    id: "c1".into(),
                    name: "fs_write".into(),
                    args: json!({"path": "note.txt", "text": format!("token {secret} end")}),
                }),
                prompt: None,
                verify: Some(VerifySpec::FileContains { path: "note.txt".into(), needle: "token".into() }),
                max_attempts: 1,
                skill: None,
            }],
        };
        let ex = executor(&dir, journal.clone()).with_store(store.clone());
        let cancel = Arc::new(std::sync::atomic::AtomicBool::new(false));
        let report = ex.run(&plan, "run-redact", &Budget::default(), &cancel, None, &dir);
        assert!(report.ok, "{}", report.detail);
        // Mirrored: the durable store carries the run's journal events.
        let events = store.events_for("run-redact", 0, 100).unwrap();
        assert!(events.len() >= 3, "expected mirrored events, got {events:?}");
        let kinds: Vec<&str> = events.iter().map(|(_, k, _, _)| k.as_str()).collect();
        assert!(kinds.contains(&"tool_call"), "{kinds:?}");
        // Scrubbed everywhere: store payloads AND the in-memory journal
        // must not contain the secret (the written FILE legitimately does
        // — it is the user's own workspace content, not a trace).
        let payloads = serde_json::to_string(&events.iter().map(|(_, _, p, _)| p.clone()).collect::<Vec<_>>()).unwrap();
        assert!(!payloads.contains(secret), "secret leaked into store events: {payloads}");
        let journal_dump = serde_json::to_string(&journal.events()).unwrap();
        assert!(!journal_dump.contains(secret), "secret leaked into journal: {journal_dump}");
        // Mirroring is once-per-journal: a second executor on the same
        // journal must not duplicate the stream.
        let ex2 = executor(&dir, journal.clone()).with_store(store.clone());
        let _ = ex2.run(&plan, "run-redact-2", &Budget::default(), &cancel, None, &dir);
        let journal_count = journal.events().iter().filter(|e| e.run_id() == "run-redact-2").count();
        let stored_count = store.events_for("run-redact-2", 0, 1000).unwrap().len();
        assert_eq!(journal_count, stored_count, "second executor duplicated mirrored events");
        assert!(stored_count > 0);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn crash_mid_step_resumes_without_duplicating_side_effects() {
        use crate::store::SqliteRunStore;

        struct AppendLine;
        impl Tool for AppendLine {
            fn name(&self) -> &str { "append_line" }
            fn description(&self) -> &str { "Append one line to a file in the workspace." }
            fn parameters(&self) -> Value {
                json!({"type": "object", "properties": {"path": {"type": "string"}, "text": {"type": "string"}}, "required": ["path", "text"], "additionalProperties": false})
            }
            fn risk(&self) -> crate::tools::Risk { crate::tools::Risk::Medium }
            fn run(&self, args: &Value, ctx: &ToolCtx) -> Result<Value, String> {
                let path = ctx.root.join(args["path"].as_str().ok_or("path?")?);
                let prev = std::fs::read_to_string(&path).unwrap_or_default();
                let next = format!("{prev}{}\n", args["text"].as_str().ok_or("text?")?);
                std::fs::write(&path, &next).map_err(|e| e.to_string())?;
                Ok(json!({"lines": next.lines().count()}))
            }
        }

        let (dir, journal) = setup();
        let db_path = dir.join("harness.sqlite");
        let plan = Plan {
            goal: "append once".into(),
            steps: vec![Step {
                id: "s1".into(),
                title: "append".into(),
                tool: Some(ToolCall { id: "c1".into(), name: "append_line".into(), args: json!({"path": "log.txt", "text": "effect"}) }),
                prompt: None,
                verify: Some(VerifySpec::FileContains { path: "log.txt".into(), needle: "effect".into() }),
                max_attempts: 2,
                skill: None,
            }],
        };
        let make_executor = |takeover: bool, crash: bool| {
            let mut reg = builtin_registry(&dir).unwrap();
            reg.register(Arc::new(AppendLine)).unwrap();
            let store = Arc::new(SqliteRunStore::open(&db_path).unwrap());
            let mut ex = Executor::new(reg, journal.clone(), Arc::new(FakeClock::new(1_000)))
                .with_store(store)
                .with_lease(60_000, takeover);
            if crash {
                let armed = Arc::new(AtomicBool::new(true));
                ex = ex.with_checkpoint(Arc::new(move |point: &str| {
                    if point == "after_tool_result" && armed.swap(false, Ordering::SeqCst) {
                        panic!("simulated process death after tool side effect");
                    }
                }));
            }
            ex
        };

        // First process: dies right after the tool's side effect landed.
        let ex1 = make_executor(false, true);
        let plan1 = plan.clone();
        let dir1 = dir.clone();
        let handle = std::thread::spawn(move || {
            let cancel = Arc::new(AtomicBool::new(false));
            ex1.run(&plan1, "crash-run", &Budget::default(), &cancel, None, &dir1)
        });
        assert!(handle.join().is_err(), "the runtime thread must die at the crash point");
        assert_eq!(std::fs::read_to_string(dir.join("log.txt")).unwrap().lines().count(), 1);

        // Second process: fresh executor, same DB, explicit takeover.
        // The completed tool call must replay from the store, NOT re-run.
        let ex2 = make_executor(true, false);
        let cancel = Arc::new(AtomicBool::new(false));
        let report = ex2.run(&plan, "crash-run", &Budget::default(), &cancel, None, &dir);
        assert!(report.ok, "{}", report.detail);
        let content = std::fs::read_to_string(dir.join("log.txt")).unwrap();
        assert_eq!(content.lines().count(), 1, "side effect duplicated after resume: {content:?}");
        assert_eq!(report.steps[0].status, StepStatus::Done);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
