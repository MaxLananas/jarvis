//! Tiered shell: read-only commands run freely; everything else needs an
//! approval (wired by the desktop bridge to the app's AskDesk flow —
//! `AppState::ask_approval` + the existing approval UI). A refusal is a
//! typed error the agent can read and adapt to, never a silent no-op.
//!
//! Tiers:
//! - **read**: inspection commands (git status/log/diff, ls/dir, cat/type,
//!   rg/grep, echo) — execution is local and non-mutating by convention;
//! - **write/exec/network**: anything else requires `explain` (one honest
//!   sentence, shown to the approver, journaled with the call) AND an
//!   approver verdict; no approver configured = refusal.

use crate::codetools::run_bounded;
use crate::context::compress_output;
use crate::tools::{obj_schema, Risk, Tool, ToolCtx};
use serde_json::{json, Value};

const READ_ONLY_PREFIXES: &[&str] = &[
    "git status", "git log", "git diff", "git branch", "git show",
    "ls", "dir", "cat ", "type ", "rg ", "grep ", "echo ", "pwd", "whoami",
];

fn is_read_only(command: &str) -> bool {
    let c = command.trim().to_lowercase();
    READ_ONLY_PREFIXES.iter().any(|p| {
        let p = p.trim_end();
        c == *p || c.starts_with(&format!("{p} "))
    })
}

struct ShellExec;
impl Tool for ShellExec {
    fn name(&self) -> &str { "shell_exec" }
    fn description(&self) -> &str {
        "Run a shell command in the workspace. Read-only inspection commands run freely; anything else needs an explanation and the owner's approval."
    }
    fn parameters(&self) -> Value {
        obj_schema(
            json!({
                "command": {"type": "string"},
                "explain": {"type": "string", "description": "One sentence: what this command does and why. Required for anything beyond read-only inspection."},
                "timeout_ms": {"type": "integer", "minimum": 100, "maximum": 600_000}
            }),
            &["command"], // explain is enforced by the tool (typed APPROVAL_REQUIRED), not the schema
        )
    }
    fn risk(&self) -> Risk { Risk::High }
    fn run(&self, args: &Value, ctx: &ToolCtx) -> Result<Value, String> {
        let command = args["command"].as_str().ok_or("missing command")?.trim();
        if command.is_empty() {
            return Err("empty command".into());
        }
        let explain = args["explain"].as_str().unwrap_or("").trim();
        if explain.is_empty() {
            return Err("APPROVAL_REQUIRED: shell_exec needs a one-sentence explain before anything runs".into());
        }
        let read_only = is_read_only(command);
        if !read_only {
            match &ctx.approver {
                Some(approve) => {
                    if !approve(command, explain) {
                        return Err(format!("APPROVAL_DENIED: the owner refused: {command} ({explain})"));
                    }
                }
                None => {
                    return Err(format!(
                        "APPROVAL_DENIED: no approver is connected for this run; refusing: {command} ({explain})"
                    ));
                }
            }
        }
        let timeout = args.get("timeout_ms").and_then(Value::as_u64).unwrap_or(60_000);
        let (program, argv): (&str, Vec<String>) = if cfg!(windows) {
            ("cmd", vec!["/C".into(), command.to_string()])
        } else {
            ("sh", vec!["-c".into(), command.to_string()])
        };
        let refs: Vec<&str> = argv.iter().map(|s| s.as_str()).collect();
        let out = run_bounded(program, &refs, &ctx.root, timeout, 1024 * 1024);
        let combined = format!("{}\\n{}", out.stdout, out.stderr);
        Ok(json!({
            "command": command,
            "read_only_tier": read_only,
            "exit_code": out.code,
            "timed_out": out.timed_out,
            "output": compress_output(&combined, 16_000),
        }))
    }
}

pub fn register_shell_tool(registry: &mut crate::tools::Registry) -> Result<(), String> {
    registry.register(std::sync::Arc::new(ShellExec))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::clock::FakeClock;
    use crate::journal::Journal;
    use crate::tools::{builtin_registry, Registry};
    use std::path::PathBuf;
    use std::sync::atomic::AtomicBool;
    use std::sync::Arc;

    fn setup(approver: Option<crate::tools::ToolApprover>) -> (PathBuf, Registry) {
        let dir = std::env::temp_dir().join(format!(
            "harness-shell-{}-{}",
            std::process::id(),
            std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos()
        ));
        std::fs::create_dir_all(&dir).unwrap();
        let mut reg = builtin_registry(&dir).unwrap().with_journal(Arc::new(Journal::in_memory())).with_clock(Arc::new(FakeClock::new(0)));
        register_shell_tool(&mut reg).unwrap();
        if let Some(a) = approver {
            reg = reg.with_approver(a);
        }
        (dir, reg)
    }

    fn call(reg: &Registry, dir: &std::path::Path, name: &str, args: Value) -> crate::tools::ToolOutcome {
        let cancel = Arc::new(AtomicBool::new(false));
        reg.call(&crate::tools::ToolCall { id: "1".into(), name: name.into(), args }, dir, "r", None, &cancel)
    }

    #[test]
    fn read_only_classification() {
        assert!(is_read_only("git status --porcelain"));
        assert!(is_read_only("ls -la"));
        assert!(is_read_only("cat Cargo.toml"));
        assert!(!is_read_only("cargo build"));
        assert!(!is_read_only("rm -rf x"));
        assert!(!is_read_only("curl https://example.com"));
    }

    #[test]
    fn explain_is_required_even_for_read_only() {
        let (dir, reg) = setup(None);
        let out = call(&reg, &dir, "shell_exec", json!({"command": "ls"}));
        assert!(!out.ok);
        assert!(out.error.unwrap().contains("APPROVAL_REQUIRED"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn exec_without_approver_is_refused() {
        let (dir, reg) = setup(None);
        let out = call(&reg, &dir, "shell_exec", json!({"command": "cargo build", "explain": "compile the workspace"}));
        assert!(!out.ok);
        assert!(out.error.unwrap().contains("APPROVAL_DENIED"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn exec_with_denying_approver_is_refused_and_with_allowing_runs() {
        let (dir, reg) = setup(Some(Arc::new(|_, _| false)));
        let denied = call(&reg, &dir, "shell_exec", json!({"command": "echo hi", "explain": "print hi"}));
        // echo is read-tier: runs even without approval.
        assert!(denied.ok, "{}", denied.error.clone().unwrap_or_default());
        let denied2 = call(&reg, &dir, "shell_exec", json!({"command": "touch marker.txt", "explain": "create marker"}));
        assert!(!denied2.ok && denied2.error.unwrap().contains("APPROVAL_DENIED"));

        let (dir2, reg2) = setup(Some(Arc::new(|_, _| true)));
        let allowed = call(&reg2, &dir2, "shell_exec", json!({"command": "echo marked", "explain": "print a marker"}));
        assert!(allowed.ok, "{}", allowed.error.clone().unwrap_or_default());
        assert!(allowed.output["output"].as_str().unwrap_or("").contains("marked"));
        let _ = std::fs::remove_dir_all(&dir);
        let _ = std::fs::remove_dir_all(&dir2);
    }
}
