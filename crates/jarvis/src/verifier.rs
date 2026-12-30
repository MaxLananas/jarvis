//! Verifier Lab — proof by execution.
//!
//! The legacy night verifier only ran `cargo check` on a pristine worktree and never
//! applied the proposed patch. This lab closes that gap: it creates an isolated
//! `night/<job>` git worktree, applies the proposed unified diff when there is one,
//! then runs real steps (cargo check, full lib tests, frontend build when the patch
//! touches `desktop/`), archiving the complete logs under `worktrees/verifier-<job>.log`.
//! The stable tree is never written; a red verdict keeps the job out of the owner's
//! approval queue, exactly like before — only now the proof is real.

use serde_json::{json, Value};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

#[derive(Clone, Debug)]
pub struct StepSpec {
    pub name: String,
    pub program: String,
    pub args: Vec<String>,
    pub cwd_rel: String,
    pub timeout_s: u64,
    pub envs: Vec<(String, String)>,
}

/// A step actually drives cargo (directly, or through a `cmd /c "… && cargo …"` shell line).
fn is_cargo_step(s: &StepSpec) -> bool {
    s.program == "cargo" || s.args.iter().any(|a| a.contains("cargo "))
}

/// Point every cargo step at ONE shared, warm target directory. Previously each worktree
/// built cold (its own `target/`), so verifying a one-line patch paid a full dependency
/// compile — minutes inside the night cycle's 300 s budget. Deps stay warm across jobs;
/// only the patched crate recompiles. CARGO_TARGET_DIR (env, not a flag) works through
/// the cmd.exe shell wrapper too.
fn with_shared_target(steps: &[StepSpec], target: &Path) -> Vec<StepSpec> {
    steps
        .iter()
        .map(|s| {
            let mut s = s.clone();
            if is_cargo_step(&s) && !s.envs.iter().any(|(k, _)| k == "CARGO_TARGET_DIR") {
                s.envs
                    .push(("CARGO_TARGET_DIR".to_string(), target.to_string_lossy().into_owned()));
            }
            s
        })
        .collect()
}

/// One cargo build at a time across the whole process: several night workers (or the
/// owner's manual lab run) sharing the warm target directory would otherwise pile up on
/// cargo's file lock and burn their step timeouts waiting. LLM phases stay parallel;
/// only the compile serializes.
fn cargo_gate() -> &'static tokio::sync::Mutex<()> {
    static GATE: std::sync::OnceLock<tokio::sync::Mutex<()>> = std::sync::OnceLock::new();
    GATE.get_or_init(|| tokio::sync::Mutex::new(()))
}

#[derive(Clone, Debug)]
pub struct StepResult {
    pub name: String,
    pub ok: bool,
    pub ms: u64,
    pub tail: String,
    pub full: String,
}

impl StepResult {
    fn to_json(&self) -> Value {
        json!({"name": self.name, "ok": self.ok, "ms": self.ms, "tail": self.tail})
    }
}

#[derive(Clone, Debug)]
pub struct Verdict {
    pub job_id: String,
    pub passed: bool,
    pub patch_applied: bool,
    pub steps: Vec<StepResult>,
    pub worktree: String,
    pub log_path: String,
}

impl Verdict {
    pub fn summary(&self) -> String {
        let mut line = format!(
            "verifier-lab job={} passed={} patch_applied={} log={}",
            self.job_id, self.passed, self.patch_applied, self.log_path
        );
        for step in &self.steps {
            line.push_str(&format!(
                "; {}: {} ({} ms)",
                step.name,
                if step.ok { "ok" } else { "FAIL" },
                step.ms
            ));
        }
        line
    }

    pub fn to_json(&self) -> Value {
        json!({
            "jobId": self.job_id,
            "passed": self.passed,
            "patchApplied": self.patch_applied,
            "worktree": self.worktree,
            "logPath": self.log_path,
            "steps": self.steps.iter().map(|s| s.to_json()).collect::<Vec<_>>(),
        })
    }
}

pub fn looks_like_diff(patch: &str) -> bool {
    patch
        .lines()
        .any(|l| l.starts_with("diff --git ") || l.starts_with("--- a/"))
}

fn tail_of(text: &str, max_chars: usize) -> String {
    let count = text.chars().count();
    if count <= max_chars {
        text.to_string()
    } else {
        text.chars().skip(count - max_chars).collect()
    }
}

fn run_cmd_blocking(program: &str, args: &[String], cwd: &Path, timeout_s: u64, envs: &[(String, String)]) -> (bool, u64, String) {
    let started = Instant::now();
    let mut command = Command::new(program);
    command.args(args).current_dir(cwd).stdout(Stdio::piped()).stderr(Stdio::piped());
    for (k, val) in envs {
        command.env(k, val);
    }
    let child = command.spawn();
    let mut child = match child {
        Ok(c) => c,
        Err(e) => return (false, 0, format!("spawn failed: {e}")),
    };
    let mut out_pipe = child.stdout.take();
    let mut err_pipe = child.stderr.take();
    let out_thread = std::thread::spawn(move || {
        use std::io::Read;
        let mut buf = String::new();
        if let Some(pipe) = out_pipe.as_mut() {
            let _ = pipe.read_to_string(&mut buf);
        }
        buf
    });
    let err_thread = std::thread::spawn(move || {
        use std::io::Read;
        let mut buf = String::new();
        if let Some(pipe) = err_pipe.as_mut() {
            let _ = pipe.read_to_string(&mut buf);
        }
        buf
    });
    let deadline = Duration::from_secs(timeout_s.max(1));
    let mut timed_out = false;
    let status = loop {
        match child.try_wait() {
            Ok(Some(status)) => break Ok(status),
            Ok(None) => {
                if started.elapsed() > deadline {
                    timed_out = true;
                    let _ = child.kill();
                    break child.wait();
                }
                std::thread::sleep(Duration::from_millis(50));
            }
            Err(e) => break Err(e),
        }
    };
    let stdout = out_thread.join().unwrap_or_default();
    let stderr = err_thread.join().unwrap_or_default();
    let combined = format!("{stdout}\n{stderr}");
    let ok = !timed_out && status.map(|s| s.success()).unwrap_or(false);
    (ok, started.elapsed().as_millis() as u64, combined)
}

async fn run_cmd(program: &str, args: &[String], cwd: &Path, timeout_s: u64, envs: Vec<(String, String)>) -> (bool, u64, String) {
    let program = program.to_string();
    let args = args.to_vec();
    let cwd = cwd.to_path_buf();
    tokio::task::spawn_blocking(move || run_cmd_blocking(&program, &args, &cwd, timeout_s, &envs))
        .await
        .unwrap_or_else(|_| (false, 0, "blocking task panicked".to_string()))
}

fn blank_step(name: &str, ok: bool, tail: String) -> StepResult {
    StepResult {
        name: name.to_string(),
        ok,
        ms: 0,
        tail: tail.clone(),
        full: tail,
    }
}

/// Run the full lab pipeline in an isolated worktree. Never writes the stable tree.
pub async fn run_pipeline(
    repo: &Path,
    patch: Option<&str>,
    job_id: &str,
    steps: &[StepSpec],
    scratch: &Path,
    keep_worktree: bool,
) -> Verdict {
    let _ = std::fs::create_dir_all(scratch);
    let log_path = scratch.join(format!("verifier-{job_id}.log"));
    let branch = format!(
        "night/{}",
        job_id.chars().filter(|c| c.is_alphanumeric()).take(8).collect::<String>()
    );
    let wt: PathBuf = scratch.join(job_id);
    let mut results: Vec<StepResult> = Vec::new();
    let mut patch_applied = false;
    let mut failed = false;

    match crate::worktrees::add_worktree(repo, &wt, &branch) {
        Ok(()) => {}
        Err(e) => {
            let verdict = Verdict {
                job_id: job_id.to_string(),
                passed: false,
                patch_applied: false,
                steps: vec![blank_step("worktree", false, format!("worktree error: {e}"))],
                worktree: wt.display().to_string(),
                log_path: log_path.display().to_string(),
            };
            write_log(&log_path, &verdict);
            return verdict;
        }
    }

    if let Some(patch_text) = patch.filter(|p| !p.trim().is_empty()) {
        let patch_file = wt.join("PROPOSED.patch");
        let _ = crate::robust::atomic_write(&patch_file, patch_text.as_bytes());
        if looks_like_diff(patch_text) {
            let (ok, ms, output) = run_cmd(
                "git",
                &["apply".to_string(), "--whitespace=nowarn".to_string(), "PROPOSED.patch".to_string()],
                &wt,
                120,
                Vec::new(),
            )
            .await;
            patch_applied = ok;
            results.push(StepResult {
                name: "apply patch".to_string(),
                ok,
                ms,
                tail: tail_of(&output, 2_000),
                full: output,
            });
            if !ok {
                failed = true;
            }
        }
    }

    // Warm shared cargo target + one compile at a time (see with_shared_target/cargo_gate).
    let target_dir = scratch.join("target-night");
    let steps_owned = with_shared_target(steps, &target_dir);
    let needs_cargo = steps_owned.iter().any(is_cargo_step);
    let _gate = if needs_cargo {
        Some(cargo_gate().lock().await)
    } else {
        None
    };

    if !failed {
        for step in &steps_owned {
            let cwd = if step.cwd_rel.is_empty() {
                wt.clone()
            } else {
                wt.join(&step.cwd_rel)
            };
            if !cwd.exists() {
                results.push(blank_step(&step.name, false, format!("cwd missing: {}", cwd.display())));
                failed = true;
                break;
            }
            let (ok, ms, output) = run_cmd(&step.program, &step.args, &cwd, step.timeout_s, step.envs.clone()).await;
            let (ok, ms, output) = if !ok {
                // One retry (#30): infrastructure flakiness (lock contention, resource
                // spikes) must not condemn a correct patch. Pass-on-retry is recorded
                // as such, never silently green; fail-twice is a real failure.
                let (ok2, ms2, out2) = run_cmd(&step.program, &step.args, &cwd, step.timeout_s, step.envs.clone()).await;
                if ok2 {
                    (true, ms + ms2, format!("{output}\n--- retry after transient failure passed ---\n{out2}"))
                } else {
                    (false, ms + ms2, format!("{output}\n--- retry also failed ---\n{out2}"))
                }
            } else {
                (ok, ms, output)
            };
            results.push(StepResult {
                name: step.name.clone(),
                ok,
                ms,
                tail: tail_of(&output, 2_000),
                full: output,
            });
            if !ok {
                failed = true;
                break;
            }
        }
    }

    if !keep_worktree {
        let _ = crate::worktrees::remove_worktree(repo, &wt);
    }
    let verdict = Verdict {
        job_id: job_id.to_string(),
        passed: !failed,
        patch_applied,
        steps: results,
        worktree: wt.display().to_string(),
        log_path: log_path.display().to_string(),
    };
    write_log(&log_path, &verdict);
    verdict
}

fn write_log(log_path: &Path, verdict: &Verdict) {
    let mut text = format!(
        "Verifier Lab — job {} — passed={} patch_applied={}\nworktree: {}\n",
        verdict.job_id, verdict.passed, verdict.patch_applied, verdict.worktree
    );
    for step in &verdict.steps {
        text.push_str(&format!(
            "\n===== {} : {} ({} ms) =====\n{}\n",
            step.name,
            if step.ok { "OK" } else { "FAIL" },
            step.ms,
            tail_of(&step.full, 200_000)
        ));
    }
    let _ = crate::robust::atomic_write(log_path, text.as_bytes());
}

const VCVARS: &str = "C:\\Program Files\\Microsoft Visual Studio\\2022\\Community\\VC\\Auxiliary\\Build\\vcvars64.bat";

fn cargo_step(name: &str, cargo_args: &[&str], timeout_s: u64) -> StepSpec {
    if cfg!(windows) && Path::new(VCVARS).exists() {
        StepSpec {
            name: name.to_string(),
            program: "cmd".to_string(),
            args: vec![
                "/c".to_string(),
                format!("call \"{VCVARS}\" >nul 2>&1 && cargo {}", cargo_args.join(" ")),
            ],
            cwd_rel: String::new(),
            timeout_s,
            envs: vec![],
        }
    } else {
        StepSpec {
            name: name.to_string(),
            program: "cargo".to_string(),
            args: cargo_args.iter().map(|s| s.to_string()).collect(),
            cwd_rel: String::new(),
            timeout_s,
            envs: vec![],
        }
    }
}

/// The lab's default proof ladder: compile always; the full lib suite when `full`;
/// the frontend build only when the patch actually touches the desktop app.
/// Default (not full): a PREDICTIVE step — when the patch maps to jarvis modules
/// (same mapping as Forge's predictive CI), one targeted `cargo test --lib -- <filters>`
/// both compiles and runs exactly the touched modules' tests, replacing the plain
/// check-only step with stronger, faster proof. Patches that map nowhere (docs,
/// lib.rs-only wiring) keep the plain `cargo check`.
pub fn default_steps(_repo: &Path, patch: Option<&str>, full: bool) -> Vec<StepSpec> {
    let mut steps: Vec<StepSpec> = Vec::new();
    let filters: Vec<String> = patch.map(crate::forge::ci_filters_for_patch).unwrap_or_default();
    // Core-wiring patches (#47) always get the full ladder: predictive filters
    // cannot prove lib.rs/main.rs changes safe for untouched modules.
    let core = patch.map(crate::forge::patch_touches_core).unwrap_or(false);
    if full || core {
        steps.push(cargo_step("cargo check", &["check", "-p", "proxtrace-jarvis"], 900));
        steps.push(cargo_step(
            "cargo test --lib",
            &["test", "-p", "proxtrace-jarvis", "--lib"],
            900,
        ));
    } else if !filters.is_empty() {
        let mut args: Vec<&str> = vec!["test", "-p", "proxtrace-jarvis", "--lib", "--"];
        args.extend(filters.iter().map(|f| f.as_str()));
        steps.push(cargo_step("cargo test (predictive)", &args, 900));
    } else {
        steps.push(cargo_step("cargo check", &["check", "-p", "proxtrace-jarvis"], 900));
    }
    let touches_frontend = patch.map(|p| p.contains("desktop/")).unwrap_or(false);
    if touches_frontend {
        if cfg!(windows) {
            steps.push(StepSpec {
                name: "frontend build".to_string(),
                program: "cmd".to_string(),
                args: vec!["/c".to_string(), "npm run build".to_string()],
                cwd_rel: "desktop".to_string(),
                timeout_s: 600,
                envs: vec![],
            });
        } else {
            steps.push(StepSpec {
                name: "frontend build".to_string(),
                program: "npm".to_string(),
                args: vec!["run".to_string(), "build".to_string()],
                cwd_rel: "desktop".to_string(),
                timeout_s: 600,
                envs: vec![],
            });
        }
    }
    steps
}

#[tauri::command]
pub async fn verifier_run(
    state: tauri::State<'_, std::sync::Arc<crate::AppState>>,
    patch: String,
    full: Option<bool>,
) -> Result<Value, String> {
    let repo = state
        .setting("proxtrace.repo")
        .ok_or_else(|| "repo non configuré (setting proxtrace.repo)".to_string())?;
    let job_id = crate::store::new_id("vrfy");
    let steps = default_steps(Path::new(&repo), Some(&patch), full.unwrap_or(false));
    let verdict = run_pipeline(
        Path::new(&repo),
        Some(&patch),
        &job_id,
        &steps,
        &state.home.join("worktrees"),
        false,
    )
    .await;
    {
        let conn = state.store.lock();
        crate::store::log_activity(
            &conn,
            "verifier.run",
            "owner",
            &format!("Verifier Lab : {}", if verdict.passed { "PASS" } else { "FAIL" }),
            &verdict.summary(),
            "medium",
            if verdict.passed { "ok" } else { "warn" },
            Some(&job_id),
        );
    }
    Ok(verdict.to_json())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn git_ok() -> bool {
        Command::new("git")
            .args(["--version"])
            .output()
            .map(|o| o.status.success())
            .unwrap_or(false)
    }

    fn make_repo(tag: &str) -> (PathBuf, PathBuf) {
        let mut base = std::env::temp_dir();
        base.push(format!("jarvis-vlab-{tag}-{}", &crate::store::new_id("t")[2..]));
        let repo = base.join("repo");
        let scratch = base.join("wt");
        std::fs::create_dir_all(&repo).expect("repo dir");
        let run = |args: &[&str]| {
            let out = Command::new("git")
                .args(args)
                .current_dir(&repo)
                .output()
                .expect("git spawn");
            assert!(out.status.success(), "git {:?}: {}", args, String::from_utf8_lossy(&out.stderr));
        };
        run(&["init", "-q"]);
        run(&["config", "user.email", "lab@test.local"]);
        run(&["config", "user.name", "Verifier Lab Test"]);
        std::fs::write(repo.join("a.txt"), "hello\n").expect("seed file");
        run(&["add", "."]);
        run(&["commit", "-qm", "init"]);
        (repo, scratch)
    }

    fn head_step() -> StepSpec {
        StepSpec {
            name: "git head".to_string(),
            program: "git".to_string(),
            args: vec!["rev-parse".to_string(), "HEAD".to_string()],
            cwd_rel: String::new(),
            timeout_s: 30,
            envs: vec![],
        }
    }

    #[test]
    fn predictive_steps_target_touched_modules() {
        let patch = "diff --git a/crates/jarvis/src/forge.rs b/crates/jarvis/src/forge.rs\n--- a/crates/jarvis/src/forge.rs\n+++ b/crates/jarvis/src/forge.rs\n@@ -1 +1 @@\n-x\n+y\n";
        let steps = default_steps(Path::new("."), Some(patch), false);
        assert_eq!(steps.len(), 1, "predictive only: {:?}", steps.iter().map(|s| &s.name).collect::<Vec<_>>());
        assert_eq!(steps[0].name, "cargo test (predictive)");
        assert!(steps[0].args.iter().any(|a| a.contains("forge::")), "filter in args (cmd-wrapped on Windows): {:?}", steps[0].args);
        assert!(!steps.iter().any(|s| s.name == "cargo check"), "no plain check when predictive applies");
    }

    #[test]
    fn shared_target_env_only_on_cargo_steps() {
        let steps = vec![
            StepSpec {
                name: "cargo".into(),
                program: "cmd".into(),
                args: vec!["/c".into(), "call x && cargo check".into()],
                cwd_rel: String::new(),
                timeout_s: 60,
                envs: vec![],
            },
            head_step(),
        ];
        let out = with_shared_target(&steps, Path::new("C:/scratch/target-night"));
        assert!(out[0].envs.iter().any(|(k, val)| k == "CARGO_TARGET_DIR" && val.ends_with("target-night")), "cargo step gets the shared target: {:?}", out[0].envs);
        assert!(out[1].envs.is_empty(), "git step untouched");
        assert!(steps[0].envs.is_empty(), "input steps not mutated");
    }

    #[tokio::test]
    async fn good_patch_applies_and_steps_pass() {
        if !git_ok() {
            return;
        }
        let (repo, scratch) = make_repo("good");
        let patch = "diff --git a/b.txt b/b.txt\nnew file mode 100644\nindex 0000000..e69de29\n--- /dev/null\n+++ b/b.txt\n@@ -0,0 +1 @@\n+contenu b\n";
        let verdict = run_pipeline(&repo, Some(patch), "jobgood1", &[head_step()], &scratch, true).await;
        assert!(verdict.patch_applied, "the diff must apply cleanly: {:?}", verdict.steps);
        assert!(verdict.passed, "all steps green: {}", verdict.summary());
        let applied = Path::new(&verdict.worktree).join("b.txt");
        assert!(applied.exists(), "b.txt exists inside the isolated worktree");
        assert!(Path::new(&verdict.log_path).exists(), "the lab archives its log");
        let _ = crate::worktrees::remove_worktree(&repo, Path::new(&verdict.worktree));
    }

    #[tokio::test]
    async fn bad_patch_fails_the_lab() {
        if !git_ok() {
            return;
        }
        let (repo, scratch) = make_repo("bad");
        let patch = "diff --git a/a.txt b/a.txt\n--- a/a.txt\n+++ b/a.txt\n@@ -1 +1 @@\n-ceci n'existe pas dans le fichier\n+remplacement\n";
        let verdict = run_pipeline(&repo, Some(patch), "jobbad01", &[head_step()], &scratch, false).await;
        assert!(!verdict.passed, "a patch that does not apply must fail the lab");
        assert!(!verdict.patch_applied);
    }

    #[test]
    fn default_steps_react_to_frontend_and_full() {
        let repo = Path::new(".");
        let plain = default_steps(repo, Some("diff --git a/x.rs b/x.rs"), false);
        assert_eq!(plain.len(), 1, "check only");
        let full = default_steps(repo, Some("diff --git a/desktop/src/App.tsx b/desktop/src/App.tsx"), true);
        assert_eq!(full.len(), 3, "check + tests + frontend build");
        assert!(full.iter().any(|s| s.name == "frontend build"));
        assert!(looks_like_diff("diff --git a/x b/x\n"));
        assert!(!looks_like_diff("juste du texte\n"));
    }
}
