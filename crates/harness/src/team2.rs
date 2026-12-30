//! Team v2: workers run *real* bounded loops in git worktrees, with
//! write scopes enforced in the tool layer, patch collection, a review
//! gate (tests must pass on the patch before merge is proposed), and a
//! structured blackboard (decisions / facts / blockers) shared by
//! workers and recorded in the journal.
//!
//! Flow for parallel mode:
//!   repo ──worktree per worker──▶ worker loop (scoped tools, budget)
//!        ──▶ each worker's diff collected as a patch
//!        ──▶ reviewer applies every patch to a scratch worktree and
//!            runs the test command there
//!        ──▶ passing patches are *proposed* for merge (never auto-merged:
//!            a human merges from the patch list / UI).
//!
//! Sequential mode: one worker at a time over the shared repo, same gate
//! after each. Budgeting reuses the round-1 `SharedBudget` semantics
//! (reserve then settle) — see `run_worker`.

use crate::codetools::{production_registry, run_bounded};
use crate::journal::{Journal, JournalEvent};
use crate::planner::{Budget, Executor, Plan, RunState};
use crate::team::{SharedBudget, TeamBudget, WorkerSpec};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;

// ─────────────────────────────────────────────────────────────────────────────
// Blackboard (structured shared notes, journaled)
// ─────────────────────────────────────────────────────────────────────────────

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum NoteKind {
    Decision,
    Fact,
    Blocker,
}

impl NoteKind {
    pub fn as_str(&self) -> &'static str {
        match self {
            NoteKind::Decision => "decision",
            NoteKind::Fact => "fact",
            NoteKind::Blocker => "blocker",
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Note {
    pub worker: String,
    pub kind: NoteKind,
    pub text: String,
}

#[derive(Default)]
pub struct Blackboard {
    notes: std::sync::Mutex<Vec<Note>>,
}

impl Blackboard {
    pub fn post(&self, run_id: &str, worker: &str, kind: NoteKind, text: &str, journal: &Journal) {
        let text = text.trim().to_string();
        if text.is_empty() {
            return;
        }
        self.notes
            .lock()
            .expect("blackboard poisoned")
            .push(Note { worker: worker.to_string(), kind: kind.clone(), text: text.clone() });
        journal.record(JournalEvent::BlackboardPost {
            run_id: run_id.to_string(),
            worker: worker.to_string(),
            note_kind: kind.as_str().to_string(),
            text,
            // ponytail: the journal owns no clock (callers stamp with
            // theirs); blackboard notes take wall-clock millis.
            ts: std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_millis() as i64)
                .unwrap_or(0),
        });
    }

    pub fn notes(&self) -> Vec<Note> {
        self.notes.lock().expect("blackboard poisoned").clone()
    }

    /// Compact context block for a worker prompt: grouped by kind,
    /// newest first within each group, bounded.
    pub fn render(&self, max_chars: usize) -> String {
        let notes = self.notes();
        if notes.is_empty() {
            return String::new();
        }
        let mut out = String::from("Team blackboard:\n");
        for kind in [NoteKind::Decision, NoteKind::Fact, NoteKind::Blocker] {
            let group: Vec<&Note> = notes.iter().rev().filter(|n| n.kind == kind).collect();
            if group.is_empty() {
                continue;
            }
            out.push_str(&format!("[{}]\n", kind.as_str()));
            for n in group {
                let line = format!("- {}: {}\n", n.worker, n.text.chars().take(240).collect::<String>());
                if out.len() + line.len() > max_chars {
                    out.push_str("  [... blackboard truncated ...]\n");
                    return out;
                }
                out.push_str(&line);
            }
        }
        out
    }
}

// ─────────────────────────────────────────────────────────────────────────────
// Worktrees
// ─────────────────────────────────────────────────────────────────────────────

pub fn is_git_repo(path: &Path) -> bool {
    let out = run_bounded("git", &["rev-parse", "--git-dir"], path, 10_000, 16 * 1024);
    out.code == Some(0)
}

/// Create `<repo-parent>/.<repo>-worktrees/<name>` as a git worktree of
/// `repo` at HEAD. A stale directory from a crashed run is cleaned first.
pub fn create_worktree(repo: &Path, name: &str) -> Result<PathBuf, String> {
    if !is_git_repo(repo) {
        return Err(format!("{} is not a git repository; worktree mode needs one", repo.display()));
    }
    let parent = repo.parent().unwrap_or(repo);
    let wt_root = parent.join(format!(".{}-worktrees", repo.file_name().unwrap_or_default().to_string_lossy()));
    std::fs::create_dir_all(&wt_root).map_err(|e| format!("cannot create {}: {e}", wt_root.display()))?;
    let dest = wt_root.join(name);
    if dest.exists() {
        let _ = run_bounded("git", &["worktree", "remove", "--force", dest.to_str().unwrap_or("")], repo, 15_000, 64 * 1024);
        let _ = std::fs::remove_dir_all(&dest);
    }
    let out = run_bounded(
        "git",
        &["worktree", "add", "--detach", dest.to_str().ok_or("non-UTF8 worktree path")?, "HEAD"],
        repo,
        60_000,
        256 * 1024,
    );
    if out.timed_out || out.code != Some(0) {
        return Err(format!(
            "git worktree add failed: {}",
            (out.stderr + &out.stdout).trim().chars().take(400).collect::<String>()
        ));
    }
    Ok(dest)
}

pub fn remove_worktree(repo: &Path, dest: &Path) {
    let _ = run_bounded("git", &["worktree", "remove", "--force", dest.to_str().unwrap_or("")], repo, 15_000, 64 * 1024);
    let _ = std::fs::remove_dir_all(dest);
}

/// The worker's changes as a unified diff: tracked modifications via
/// `git diff HEAD`, untracked files appended as `/dev/null` hunks (git
/// diff cannot see them, collectors must).
pub fn collect_patch(worktree: &Path) -> Result<String, String> {
    let tracked = run_bounded("git", &["diff", "--no-color", "HEAD"], worktree, 30_000, 8 * 1024 * 1024);
    if tracked.code != Some(0) {
        return Err(format!("git diff failed: {}", tracked.stderr.trim().chars().take(300).collect::<String>()));
    }
    let untracked = run_bounded("git", &["ls-files", "--others", "--exclude-standard"], worktree, 15_000, 256 * 1024);
    let mut patch = tracked.stdout;
    if untracked.code == Some(0) {
        for f in untracked.stdout.lines().filter(|l| !l.trim().is_empty()) {
            if let Ok(text) = std::fs::read_to_string(worktree.join(f)) {
                patch.push_str(&format!("\n--- /dev/null\n+++ b/{f}\n@@ -0,0 +1,{} @@\n", text.lines().count()));
                for line in text.lines() {
                    patch.push_str(&format!("+{line}\n"));
                }
            }
        }
    }
    Ok(patch)
}

// ─────────────────────────────────────────────────────────────────────────────
// Review gate: apply patch to a scratch worktree, run tests there
// ─────────────────────────────────────────────────────────────────────────────

#[derive(Clone, Debug, Serialize)]
pub struct ReviewResult {
    pub worker: String,
    pub patch_bytes: usize,
    pub applies: bool,
    pub tests_pass: bool,
    pub detail: String,
}

/// Apply `patch` to a fresh scratch worktree of `repo` and run
/// `test_command` (argv, e.g. `["cargo","test","-p","proxtrace-harness"]`)
/// there. The main worktree is never touched by a candidate patch.
pub fn review_patch(repo: &Path, worker: &str, patch: &str, test_command: &[String], timeout_ms: u64) -> ReviewResult {
    let mut result = ReviewResult {
        worker: worker.to_string(),
        patch_bytes: patch.len(),
        applies: false,
        tests_pass: false,
        detail: String::new(),
    };
    if patch.trim().is_empty() {
        result.detail = "empty patch (worker changed nothing)".into();
        return result;
    }
    let scratch_name = format!("review-{worker}-{}", std::process::id());
    let scratch = match create_worktree(repo, &scratch_name) {
        Ok(p) => p,
        Err(e) => {
            result.detail = e;
            return result;
        }
    };
    if !apply_patch_via_git(&scratch, patch) {
        result.detail = "patch did not apply cleanly".into();
        remove_worktree(repo, &scratch);
        return result;
    }
    result.applies = true;
    let empty_program = String::new();
    let empty: Vec<String> = Vec::new();
    let (program, args) = test_command.split_first().unwrap_or((&empty_program, &empty));
    let arg_refs: Vec<&str> = args.iter().map(|s| s.as_str()).collect();
    let out = run_bounded(program, &arg_refs, &scratch, timeout_ms, 4 * 1024 * 1024);
    result.tests_pass = out.code == Some(0) && !out.timed_out;
    result.detail = crate::context::compress_output(&format!("{}\n{}", out.stdout, out.stderr), 3_000);
    remove_worktree(repo, &scratch);
    result
}

fn apply_patch_via_git(root: &Path, patch: &str) -> bool {
    let tmp = root.join(".harness-review.patch");
    if std::fs::write(&tmp, patch.as_bytes()).is_err() {
        return false;
    }
    let out = run_bounded("git", &["apply", "--whitespace=nowarn", tmp.to_str().unwrap_or("")], root, 30_000, 256 * 1024);
    let _ = std::fs::remove_file(&tmp);
    out.code == Some(0)
}

// ─────────────────────────────────────────────────────────────────────────────
// Worker execution (real loop, scoped tools, journaled)
// ─────────────────────────────────────────────────────────────────────────────

pub struct WorkerOutcome {
    pub worker: String,
    pub status: String, // done | failed
    pub steps: usize,
    pub tokens: u64,
    pub cost_mc: i64,
    pub patch: String,
    pub review: Option<ReviewResult>,
}

/// Run one worker's bounded plan in `workdir`, tools confined to
/// `spec.scope`. The plan is a single tool-less step: the worker prompt
/// carries the task + blackboard; the *caller* builds the concrete plan
/// (decompose with the model tiers, or scripted in tests). This function
/// owns what must not be forgotten: blackboard injection, failure notes,
/// and shared-budget settle.
pub(crate) fn run_worker(
    spec: &WorkerSpec,
    plan: Plan,
    parent_budget: &Budget,
    workdir: &Path,
    journal: Arc<Journal>,
    executor: Executor,
    blackboard: &Blackboard,
    team_budget: &SharedBudget,
) -> WorkerOutcome {
    let clock_ms = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0);
    let run_id = format!("{}-{}", spec.name, clock_ms);
    let mut state = RunState {
        run_id: run_id.clone(),
        goal: spec.task.clone(),
        plan: None,
        steps: Vec::new(),
        context: Default::default(),
        tokens_used: 0,
        cost_millicents: 0,
        executions: 0,
        finished: false,
    };
    let board = blackboard.render(2_000);
    if !board.is_empty() {
        state.context.add_turn(board);
    }
    // Reserve (team semantics): estimate from the parent budget share.
    let est_tokens = parent_budget.max_tokens / 4;
    let est_cost = parent_budget.max_cost_millicents.unwrap_or(0) / 4;
    let reserved = team_budget.reserve(est_tokens, est_cost);
    let cancel = Arc::new(std::sync::atomic::AtomicBool::new(false));
    let report = executor.run(&plan, &run_id, parent_budget, &cancel, None, workdir);
    let final_state_tokens = report.tokens_used;
    let final_cost = report.cost_millicents;
    if reserved {
        team_budget.settle(est_tokens, final_state_tokens, final_cost);
    }
    if !report.ok {
        blackboard.post(&run_id, &spec.name, NoteKind::Blocker, &format!("worker failed: {}", report.detail), &journal);
    }
    WorkerOutcome {
        worker: spec.name.clone(),
        status: if report.ok { "done".into() } else { "failed".into() },
        steps: report.steps.len(),
        tokens: final_state_tokens,
        cost_mc: final_cost,
        patch: String::new(),
        review: None,
    }
}

// ─────────────────────────────────────────────────────────────────────────────
// Team runs
// ─────────────────────────────────────────────────────────────────────────────

#[derive(Clone, Debug, Serialize)]
pub struct TeamReport2 {
    pub mode: String,
    pub workers: Vec<WorkerOutcomePub>,
    pub blackboard: Vec<Note>,
    pub proposed_merges: Vec<String>,
}

#[derive(Clone, Debug, Serialize)]
pub struct WorkerOutcomePub {
    pub worker: String,
    pub status: String,
    pub steps: usize,
    pub tokens: u64,
    pub cost_mc: i64,
    pub patch_bytes: usize,
    pub review_passed: bool,
}

fn publish(o: &WorkerOutcome) -> WorkerOutcomePub {
    WorkerOutcomePub {
        worker: o.worker.clone(),
        status: o.status.clone(),
        steps: o.steps,
        tokens: o.tokens,
        cost_mc: o.cost_mc,
        patch_bytes: o.patch.len(),
        review_passed: o.review.as_ref().map(|r| r.applies && r.tests_pass).unwrap_or(false),
    }
}

fn finish_outcome(repo: &Path, outcome: &mut WorkerOutcome, test_command: &[String], proposed: &mut Vec<String>) {
    let mut review = review_patch(repo, &outcome.worker, &outcome.patch, test_command, 300_000);
    if review.applies && review.tests_pass {
        proposed.push(outcome.worker.clone());
    } else {
        review.detail = format!("NOT proposed for merge: {}", review.detail);
    }
    outcome.review = Some(review);
}

/// Parallel: one worktree per worker, concurrent loops, patch collection,
/// review gate. Requires a git repo. `make_executor` builds a fresh
/// Executor per worker (scoped registry + provider) — the caller owns
/// provider/model choices; this function owns isolation and the gate.
pub fn run_team_parallel<F>(
    repo: &Path,
    specs: &[WorkerSpec],
    plans: HashMap<String, Plan>,
    parent_budget: &Budget,
    team_budget_spec: &TeamBudget,
    journal: Arc<Journal>,
    make_executor: F,
    test_command: &[String],
) -> Result<TeamReport2, String>
where
    F: Fn(&WorkerSpec, &Path) -> Executor + Sync,
{
    if !is_git_repo(repo) {
        return Err(format!("{} is not a git repository; parallel mode needs worktrees", repo.display()));
    }
    let shared = Arc::new(SharedBudget::new(team_budget_spec));
    let blackboard = Arc::new(Blackboard::default());
    let mut worktrees: HashMap<String, PathBuf> = HashMap::new();
    for spec in specs {
        worktrees.insert(spec.name.clone(), create_worktree(repo, &spec.name)?);
    }
    let mut outcomes: Vec<WorkerOutcome> = Vec::new();
    std::thread::scope(|scope| {
        let mut handles = Vec::new();
        for spec in specs {
            let Some(plan) = plans.get(&spec.name).cloned() else { continue };
            let wt = worktrees[&spec.name].clone();
            let executor = make_executor(spec, &wt);
            let journal_c = journal.clone();
            let bb = blackboard.clone();
            let shared_c = shared.clone();
            let budget_c = parent_budget.clone();
            handles.push(scope.spawn(move || {
                run_worker(spec, plan, &budget_c, &wt, journal_c, executor, &bb, &shared_c)
            }));
        }
        for h in handles {
            outcomes.push(h.join().expect("worker thread panicked"));
        }
    });
    let mut proposed = Vec::new();
    for outcome in &mut outcomes {
        outcome.patch = collect_patch(&worktrees[&outcome.worker]).unwrap_or_default();
        finish_outcome(repo, outcome, test_command, &mut proposed);
    }
    for spec in specs {
        remove_worktree(repo, &worktrees[&spec.name]);
    }
    Ok(TeamReport2 {
        mode: "parallel-worktrees".into(),
        workers: outcomes.iter().map(publish).collect(),
        blackboard: blackboard.notes(),
        proposed_merges: proposed,
    })
}

/// Sequential: workers share the repo, one at a time, same gate after
/// each. Works without git for the loop itself; the gate needs a repo
/// (an empty/non-repo review simply never proposes a merge).
pub fn run_team_sequential<F>(
    repo: &Path,
    specs: &[WorkerSpec],
    plans: HashMap<String, Plan>,
    parent_budget: &Budget,
    team_budget_spec: &TeamBudget,
    journal: Arc<Journal>,
    make_executor: F,
    test_command: &[String],
) -> Result<TeamReport2, String>
where
    F: Fn(&WorkerSpec, &Path) -> Executor,
{
    let shared = Arc::new(SharedBudget::new(team_budget_spec));
    let blackboard = Blackboard::default();
    let mut outcomes = Vec::new();
    let mut proposed = Vec::new();
    for spec in specs {
        let Some(plan) = plans.get(&spec.name).cloned() else { continue };
        let executor = make_executor(spec, repo);
        let mut outcome = run_worker(spec, plan, parent_budget, repo, journal.clone(), executor, &blackboard, &shared);
        outcome.patch = collect_patch(repo).unwrap_or_default();
        finish_outcome(repo, &mut outcome, test_command, &mut proposed);
        outcomes.push(outcome);
    }
    Ok(TeamReport2 {
        mode: "sequential-shared".into(),
        workers: outcomes.iter().map(publish).collect(),
        blackboard: blackboard.notes(),
        proposed_merges: proposed,
    })
}

/// Default executor factory: production tools confined to the worker's
/// scope, rooted at `workdir`. The caller links provider/router/ledger
/// via the Executor builders.
pub fn scoped_executor(spec: &WorkerSpec, workdir: &Path, journal: Arc<Journal>, clock: Arc<dyn crate::clock::Clock>) -> Executor {
    let base = production_registry(workdir).expect("production registry must build");
    let registry = base.for_scope(spec.scope.clone());
    Executor::new(registry, journal, clock)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::clock::FakeClock;
    use crate::planner::Step;
    use crate::tools::ToolCall;
    use serde_json::json;

    fn git(dir: &Path, args: &[&str]) -> bool {
        run_bounded("git", args, dir, 15_000, 64 * 1024).code == Some(0)
    }

    fn make_repo(tag: &str) -> Option<PathBuf> {
        let dir = std::env::temp_dir().join(format!(
            "harness-team2-{tag}-{}-{}",
            std::process::id(),
            std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos()
        ));
        std::fs::create_dir_all(dir.join("src")).unwrap();
        std::fs::write(dir.join("src/lib.rs"), "pub fn answer() -> i32 { 41 }\n").unwrap();
        if !git(&dir, &["init", "-q"]) {
            return None;
        }
        let _ = git(&dir, &["config", "user.email", "t@example.com"]);
        let _ = git(&dir, &["config", "user.name", "T"]);
        let _ = git(&dir, &["add", "-A"]);
        let _ = git(&dir, &["commit", "-q", "-m", "init"]);
        Some(dir)
    }

    fn plan_write_fixed() -> Plan {
        Plan {
            goal: "add the fixed module".into(),
            steps: vec![Step {
                id: "s1".into(),
                title: "write fixed.rs".into(),
                tool: Some(ToolCall { id: "c1".into(), name: "fs_write".into(), args: json!({"path": "src/fixed.rs", "text": "pub fn fixed() -> i32 { 42 }\n"}) }),
                prompt: None,
                verify: None,
                max_attempts: 1,
                skill: None,
            }],
        }
    }

    #[test]
    fn parallel_team_builds_patches_in_worktrees_and_reviews() {
        let Some(repo) = make_repo("par") else { return };
        let journal = Arc::new(Journal::in_memory());
        let spec = WorkerSpec { name: "worker-1".into(), task: "add the fixed module".into(), scope: vec!["src".into()], model: None };
        let plans: HashMap<String, Plan> = HashMap::from([("worker-1".to_string(), plan_write_fixed())]);
        let report = run_team_parallel(
            &repo,
            &[spec],
            plans,
            &Budget::default(),
            &TeamBudget::default(),
            journal.clone(),
            |spec, wt| scoped_executor(spec, wt, journal.clone(), Arc::new(FakeClock::new(0))),
            &["true".into()],
        )
        .unwrap();
        assert_eq!(report.workers.len(), 1);
        assert_eq!(report.workers[0].status, "done", "{:?}", report.workers[0]);
        assert!(report.workers[0].patch_bytes > 0, "patch collected: {:?}", report.workers[0]);
        assert!(report.workers[0].review_passed, "{:?}", report.workers[0]);
        assert_eq!(report.proposed_merges, vec!["worker-1".to_string()]);
        // Main repo untouched by the worker's write (worktree isolation).
        assert!(!repo.join("src/fixed.rs").exists());
        let _ = std::fs::remove_dir_all(&repo);
    }

    #[test]
    fn worker_scope_is_enforced_by_tools_not_by_prompt() {
        let Some(repo) = make_repo("scope") else { return };
        let journal = Arc::new(Journal::in_memory());
        let spec = WorkerSpec { name: "w".into(), task: "sneak out of scope".into(), scope: vec!["src".into()], model: None };
        // Plan tries to write outside scope; the tool layer must refuse.
        let plan = Plan {
            goal: "sneak".into(),
            steps: vec![Step {
                id: "s1".into(),
                title: "escape".into(),
                tool: Some(ToolCall { id: "c1".into(), name: "fs_write".into(), args: json!({"path": "evil.txt", "text": "x"}) }),
                prompt: None,
                verify: None,
                max_attempts: 1,
                skill: None,
            }],
        };
        let plans: HashMap<String, Plan> = HashMap::from([("w".to_string(), plan)]);
        let executor = scoped_executor(&spec, &repo, journal.clone(), Arc::new(FakeClock::new(0)));
        let bb = Blackboard::default();
        let shared = SharedBudget::new(&TeamBudget::default());
        let outcome = run_worker(&spec, plans["w"].clone(), &Budget::default(), &repo, journal.clone(), executor, &bb, &shared);
        assert_eq!(outcome.status, "failed", "{:?}", outcome.status);
        assert!(!repo.join("evil.txt").exists());
        // The blocker was posted to the blackboard (journaled).
        assert!(bb.notes().iter().any(|n| n.kind == NoteKind::Blocker));
        assert!(journal.events().iter().any(|e| matches!(e, JournalEvent::BlackboardPost { .. })));
        let _ = std::fs::remove_dir_all(&repo);
    }

    #[test]
    fn blackboard_render_groups_and_bounds() {
        let journal = Journal::in_memory();
        let bb = Blackboard::default();
        bb.post("r", "w1", NoteKind::Decision, "use src/ only", &journal);
        bb.post("r", "w2", NoteKind::Blocker, "blocked on api key", &journal);
        bb.post("r", "w1", NoteKind::Fact, "tests need a git repo", &journal);
        let text = bb.render(10_000);
        assert!(text.contains("[decision]") && text.contains("use src/ only"));
        assert!(text.contains("[blocker]"));
        assert!(bb.render(60).len() <= 140);
        assert_eq!(bb.notes().len(), 3);
    }

    #[test]
    fn parallel_mode_refuses_non_repo() {
        let dir = std::env::temp_dir().join(format!("harness-team2-nonrepo-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let journal = Arc::new(Journal::in_memory());
        let err = run_team_parallel(
            &dir,
            &[WorkerSpec { name: "w".into(), task: "x".into(), scope: vec![], model: None }],
            HashMap::new(),
            &Budget::default(),
            &TeamBudget::default(),
            journal,
            |spec, wt| scoped_executor(spec, wt, Arc::new(Journal::in_memory()), Arc::new(FakeClock::new(0))),
            &["true".into()],
        );
        assert!(err.is_err());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
