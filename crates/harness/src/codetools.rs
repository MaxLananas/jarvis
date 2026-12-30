//! Production code tools: grep with line numbers, ranked repo-map,
//! surgical unified-diff patch application, git status/diff, and a
//! bounded test runner. All are jailed to the run root, journaled by
//! the registry, and output-bounded through `context::compress_output`.
//!
//! Subprocesses (git/cargo/npm/shell) run with a hard timeout: the child
//! is spawned, waited on a thread with a deadline, and killed on expiry
//! (a child process, unlike a thread, CAN be killed safely).

use crate::context::{compress_output, repo_map_entries};
use crate::tools::{enforce_write_scope, jailed_path, obj_schema, Risk, Tool, ToolCtx};
use serde_json::{json, Value};
use std::path::Path;
use std::process::{Command, Stdio};
use std::time::Duration;

// ─────────────────────────────────────────────────────────────────────────────
// Bounded subprocess helper (shared with shelltool)
// ─────────────────────────────────────────────────────────────────────────────

pub struct CmdOutput {
    pub code: Option<i32>,
    pub stdout: String,
    pub stderr: String,
    pub timed_out: bool,
}

/// Run `program args` in `cwd` with a deadline; kill on expiry. Output is
/// captured whole (callers compress) but capped at `max_bytes` per stream
/// to bound memory.
pub fn run_bounded(program: &str, args: &[&str], cwd: &Path, timeout_ms: u64, max_bytes: usize) -> CmdOutput {
    use std::io::Read;
    let spawned = Command::new(program)
        .args(args)
        .current_dir(cwd)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn();
    let mut child = match spawned {
        Ok(c) => c,
        Err(e) => {
            return CmdOutput { code: None, stdout: String::new(), stderr: format!("spawn {program} failed: {e}"), timed_out: false };
        }
    };
    // Drain both pipes on threads (avoids pipe-buffer deadlock), poll the
    // child here so the deadline can KILL it, not just abandon it.
    let mut out_pipe = child.stdout.take();
    let mut err_pipe = child.stderr.take();
    let out_thread = std::thread::spawn(move || {
        let mut buf = Vec::new();
        if let Some(p) = out_pipe.as_mut() {
            let _ = p.read_to_end(&mut buf);
        }
        buf
    });
    let err_thread = std::thread::spawn(move || {
        let mut buf = Vec::new();
        if let Some(p) = err_pipe.as_mut() {
            let _ = p.read_to_end(&mut buf);
        }
        buf
    });
    let deadline = std::time::Instant::now() + Duration::from_millis(timeout_ms.max(1));
    let mut code: Option<i32> = None;
    let mut timed_out = false;
    let mut wait_err: Option<String> = None;
    loop {
        match child.try_wait() {
            Ok(Some(status)) => {
                code = status.code();
                break;
            }
            Ok(None) => {
                if std::time::Instant::now() >= deadline {
                    let _ = child.kill();
                    timed_out = true;
                    break;
                }
                std::thread::sleep(Duration::from_millis(10));
            }
            Err(e) => {
                wait_err = Some(format!("wait failed: {e}"));
                break;
            }
        }
    }
    let _ = child.wait();
    let stdout_raw = out_thread.join().unwrap_or_default();
    let stderr_raw = err_thread.join().unwrap_or_default();
    let mut stderr = cap(&String::from_utf8_lossy(&stderr_raw), max_bytes);
    if timed_out {
        stderr = format!("killed after {timeout_ms} ms\n{stderr}");
    }
    if let Some(e) = wait_err {
        stderr = format!("{e}\n{stderr}");
    }
    CmdOutput {
        code,
        stdout: cap(&String::from_utf8_lossy(&stdout_raw), max_bytes),
        stderr,
        timed_out,
    }
}

fn cap(text: &str, max: usize) -> String {
    if text.len() <= max {
        text.to_string()
    } else {
        let mut end = max;
        while end > 0 && !text.is_char_boundary(end) {
            end -= 1;
        }
        format!("{}…[capped]", &text[..end])
    }
}

// ─────────────────────────────────────────────────────────────────────────────
// code_grep
// ─────────────────────────────────────────────────────────────────────────────

struct CodeGrep;
impl Tool for CodeGrep {
    fn name(&self) -> &str { "code_grep" }
    fn description(&self) -> &str { "Literal text search with file:line results inside the workspace. Skips .git/target/node_modules and binary files." }
    fn parameters(&self) -> Value {
        obj_schema(
            json!({
                "pattern": {"type": "string"},
                "path": {"type": "string", "description": "Folder or file to search, '.' for the workspace root"},
                "max_results": {"type": "integer", "minimum": 1, "maximum": 200}
            }),
            &["pattern"],
        )
    }
    fn risk(&self) -> Risk { Risk::Low }
    fn run(&self, args: &Value, ctx: &ToolCtx) -> Result<Value, String> {
        let pattern = args["pattern"].as_str().ok_or("missing pattern")?;
        let rel = args.get("path").and_then(Value::as_str).unwrap_or(".");
        let base = if rel == "." { ctx.root.clone() } else { jailed_path(&ctx.root, rel)? };
        let max = args.get("max_results").and_then(Value::as_u64).unwrap_or(50) as usize;
        let mut hits: Vec<Value> = Vec::new();
        grep_walk(&base, &ctx.root, pattern, max, &mut hits);
        Ok(json!({"pattern": pattern, "matches": hits, "truncated": hits.len() >= max}))
    }
}

fn grep_walk(dir: &Path, root: &Path, needle: &str, max: usize, hits: &mut Vec<Value>) {
    if hits.len() >= max {
        return;
    }
    if dir.is_file() {
        if let Ok(text) = std::fs::read_to_string(dir) {
            for (i, line) in text.lines().enumerate() {
                if line.contains(needle) {
                    let rel = dir.strip_prefix(root).unwrap_or(dir).to_string_lossy().replace('\\', "/");
                    hits.push(json!({"path": rel, "line": i + 1, "text": line.trim().chars().take(200).collect::<String>()}));
                    if hits.len() >= max {
                        return;
                    }
                }
            }
        }
        return;
    }
    let Ok(rd) = std::fs::read_dir(dir) else { return };
    for entry in rd.flatten() {
        if hits.len() >= max {
            return;
        }
        let p = entry.path();
        let name = entry.file_name().to_string_lossy().to_string();
        if entry.file_type().map(|t| t.is_dir()).unwrap_or(false) {
            if ![".git", "target", "node_modules", "dist"].contains(&name.as_str()) {
                grep_walk(&p, root, needle, max, hits);
            }
        } else {
            grep_walk(&p, root, needle, max, hits);
        }
    }
}

// ─────────────────────────────────────────────────────────────────────────────
// repo_map tool (thin wrapper over context::repo_map_entries)
// ─────────────────────────────────────────────────────────────────────────────

struct RepoMap;
impl Tool for RepoMap {
    fn name(&self) -> &str { "repo_map" }
    fn description(&self) -> &str { "Ranked map of the workspace files (relevance to a query, languages, key symbols). Use before reading files blindly." }
    fn parameters(&self) -> Value {
        obj_schema(
            json!({
                "query": {"type": "string", "description": "What you are looking for, e.g. 'auth token validation'"},
                "max_files": {"type": "integer", "minimum": 1, "maximum": 500},
                "path": {"type": "string"}
            }),
            &["query"],
        )
    }
    fn risk(&self) -> Risk { Risk::Low }
    fn run(&self, args: &Value, ctx: &ToolCtx) -> Result<Value, String> {
        let query = args["query"].as_str().ok_or("missing query")?;
        let rel = args.get("path").and_then(Value::as_str).unwrap_or(".");
        let base = if rel == "." { ctx.root.clone() } else { jailed_path(&ctx.root, rel)? };
        let max = args.get("max_files").and_then(Value::as_u64).unwrap_or(80) as usize;
        let entries = repo_map_entries(&base, query, max);
        let files: Vec<Value> = entries
            .iter()
            .map(|e| json!({"path": e.path, "lang": e.lang, "bytes": e.bytes, "score": e.score, "symbols": e.symbols}))
            .collect();
        Ok(json!({"query": query, "files": files}))
    }
}

// ─────────────────────────────────────────────────────────────────────────────
// apply_patch — surgical unified diff (single file)
// ─────────────────────────────────────────────────────────────────────────────

struct ApplyPatch;
impl Tool for ApplyPatch {
    fn name(&self) -> &str { "apply_patch" }
    fn description(&self) -> &str {
        "Apply a unified diff (---/+++ and @@ hunks) to one workspace file. Context and deleted lines must match exactly; a patch that does not apply is refused whole, nothing is half-written."
    }
    fn parameters(&self) -> Value {
        obj_schema(
            json!({
                "path": {"type": "string"},
                "patch": {"type": "string", "description": "Unified diff for this one file"}
            }),
            &["path", "patch"],
        )
    }
    fn risk(&self) -> Risk { Risk::Medium }
    fn run(&self, args: &Value, ctx: &ToolCtx) -> Result<Value, String> {
        let rel = args["path"].as_str().ok_or("missing path")?;
        let patch = args["patch"].as_str().ok_or("missing patch")?;
        let target = jailed_path(&ctx.root, rel)?;
        enforce_write_scope(ctx, &target)?;
        let current = if target.exists() {
            std::fs::read_to_string(&target).map_err(|e| format!("cannot read {rel}: {e}"))?
        } else {
            String::new()
        };
        let updated = apply_unified_diff(&current, patch)?;
        if let Some(parent) = target.parent() {
            std::fs::create_dir_all(parent).map_err(|e| format!("cannot create {}: {e}", parent.display()))?;
        }
        std::fs::write(&target, updated.as_bytes()).map_err(|e| format!("cannot write {rel}: {e}"))?;
        Ok(json!({"path": rel, "bytes": updated.len()}))
    }
}

/// Apply a single-file unified diff to `current` text. Hunks are placed at
/// their declared line; context/deleted lines are verified. Returns the
/// new text or a precise refusal. (ponytail: one file per patch — a
/// multi-file patch is several calls, each atomic.)
pub fn apply_unified_diff(current: &str, patch: &str) -> Result<String, String> {
    let mut lines: Vec<String> = current.lines().map(str::to_string).collect();
    let trailing_nl = current.ends_with('\n') || current.is_empty();
    let mut hunks: Vec<(usize, Vec<String>)> = Vec::new(); // (0-based start, new-side lines interleaved with markers)
    let mut cur_start: Option<usize> = None;
    let mut cur: Vec<String> = Vec::new();
    for raw in patch.lines() {
        if let Some(rest) = raw.strip_prefix("@@") {
            if let Some(prev) = cur_start.take() {
                hunks.push((prev, std::mem::take(&mut cur)));
            }
            // "@@ -12,3 +12,4 @@ optional context"
            let minus = rest.split('+').next().unwrap_or("");
            let nums: Vec<&str> = minus.split(|c: char| c == ' ' || c == ',').filter(|s| !s.is_empty()).collect();
            // nums: ["-12", "3"] roughly; start is the number after '-'
            let start_ref = nums.iter().find(|s| s.starts_with('-')).ok_or("malformed @@ hunk header")?;
            let start: i64 = start_ref[1..].parse().map_err(|_| format!("malformed @@ hunk header: {raw}"))?;
            cur_start = Some(if start <= 0 { 0 } else { (start - 1) as usize });
            continue;
        }
        if cur_start.is_some() {
            if raw.starts_with('\\') {
                continue; // "\ No newline at end of file"
            }
            cur.push(raw.to_string());
        }
    }
    if let Some(prev) = cur_start.take() {
        hunks.push((prev, cur));
    }
    if hunks.is_empty() {
        return Err("patch contains no hunks".into());
    }
    // Apply from last hunk to first so earlier offsets stay valid.
    for (start, hunk) in hunks.into_iter().rev() {
        let mut cursor = start;
        let mut replacement: Vec<String> = Vec::new();
        for line in &hunk {
            if let Some(ctx) = line.strip_prefix(' ') {
                if lines.get(cursor).map(|l| l.as_str()) != Some(ctx) {
                    return Err(format!(
                        "patch does not apply at line {}: expected context {:?}, found {:?}",
                        cursor + 1,
                        ctx,
                        lines.get(cursor)
                    ));
                }
                replacement.push(ctx.to_string());
                cursor += 1;
            } else if let Some(del) = line.strip_prefix('-') {
                if lines.get(cursor).map(|l| l.as_str()) != Some(del) {
                    return Err(format!(
                        "patch does not apply at line {}: expected deleted {:?}, found {:?}",
                        cursor + 1,
                        del,
                        lines.get(cursor)
                    ));
                }
                cursor += 1;
            } else if let Some(add) = line.strip_prefix('+') {
                replacement.push(add.to_string());
            } else if line.is_empty() {
                // An empty line in a hunk is a context line with a single
                // space that got trimmed by transport; treat as context "".
                if lines.get(cursor).map(|l| l.as_str()) != Some("") {
                    return Err(format!("patch does not apply at line {}: expected empty context", cursor + 1));
                }
                replacement.push(String::new());
                cursor += 1;
            }
        }
        let consumed = cursor - start;
        lines.splice(start..start + consumed, replacement);
    }
    let mut out = lines.join("\n");
    if trailing_nl && !out.is_empty() {
        out.push('\n');
    }
    Ok(out)
}

// ─────────────────────────────────────────────────────────────────────────────
// git_status / git_diff
// ─────────────────────────────────────────────────────────────────────────────

struct GitStatus;
impl Tool for GitStatus {
    fn name(&self) -> &str { "git_status" }
    fn description(&self) -> &str { "git status --porcelain for the workspace (bounded output)." }
    fn parameters(&self) -> Value { obj_schema(json!({}), &[]) }
    fn risk(&self) -> Risk { Risk::Low }
    fn run(&self, _args: &Value, ctx: &ToolCtx) -> Result<Value, String> {
        let out = run_bounded("git", &["status", "--porcelain"], &ctx.root, 15_000, 256 * 1024);
        if out.timed_out {
            return Err("git status timed out".into());
        }
        if out.code != Some(0) {
            return Err(format!("git status failed: {}", out.stderr.trim().chars().take(300).collect::<String>()));
        }
        Ok(json!({"porcelain": out.stdout}))
    }
}

struct GitDiff;
impl Tool for GitDiff {
    fn name(&self) -> &str { "git_diff" }
    fn description(&self) -> &str { "Unified git diff of the workspace (optionally staged), compressed and bounded." }
    fn parameters(&self) -> Value {
        obj_schema(
            json!({"staged": {"type": "boolean"}, "max_chars": {"type": "integer", "minimum": 1000, "maximum": 200_000}}),
            &[],
        )
    }
    fn risk(&self) -> Risk { Risk::Low }
    fn run(&self, args: &Value, ctx: &ToolCtx) -> Result<Value, String> {
        let staged = args.get("staged").and_then(Value::as_bool).unwrap_or(false);
        let max = args.get("max_chars").and_then(Value::as_u64).unwrap_or(40_000) as usize;
        let mut argv = vec!["diff", "--no-color"];
        if staged {
            argv.push("--cached");
        }
        let out = run_bounded("git", &argv, &ctx.root, 30_000, 4 * 1024 * 1024);
        if out.timed_out {
            return Err("git diff timed out".into());
        }
        if out.code != Some(0) {
            return Err(format!("git diff failed: {}", out.stderr.trim().chars().take(300).collect::<String>()));
        }
        Ok(json!({"staged": staged, "diff": compress_output(&out.stdout, max)}))
    }
}

// ─────────────────────────────────────────────────────────────────────────────
// test_run — cargo / npm, bounded and compressed
// ─────────────────────────────────────────────────────────────────────────────

struct TestRun;
impl Tool for TestRun {
    fn name(&self) -> &str { "test_run" }
    fn description(&self) -> &str { "Run the workspace test suite (cargo test or npm test) with an optional filter. Output is compressed head/tail; exit code is reported, never hidden." }
    fn parameters(&self) -> Value {
        obj_schema(
            json!({
                "kind": {"type": "string", "enum": ["cargo", "npm"]},
                "filter": {"type": "string"},
                "timeout_ms": {"type": "integer", "minimum": 1000, "maximum": 900_000}
            }),
            &["kind"],
        )
    }
    fn risk(&self) -> Risk { Risk::Medium }
    fn run(&self, args: &Value, ctx: &ToolCtx) -> Result<Value, String> {
        let kind = args["kind"].as_str().ok_or("missing kind")?;
        let filter = args.get("filter").and_then(Value::as_str).unwrap_or("");
        let timeout = args.get("timeout_ms").and_then(Value::as_u64).unwrap_or(300_000);
        let (program, argv): (&str, Vec<String>) = match kind {
            "cargo" => {
                let mut a = vec!["test".to_string(), "--locked".to_string()];
                if !filter.is_empty() {
                    a.push(filter.to_string());
                }
                ("cargo", a)
            }
            "npm" => {
                let mut a = vec!["test".to_string(), "--silent".to_string()];
                if !filter.is_empty() {
                    a.push("--".into());
                    a.push(filter.to_string());
                }
                ("npm", a)
            }
            other => return Err(format!("unknown test kind \"{other}\" (cargo|npm)")),
        };
        let refs: Vec<&str> = argv.iter().map(|s| s.as_str()).collect();
        let out = run_bounded(program, &refs, &ctx.root, timeout, 4 * 1024 * 1024);
        let combined = format!("{}\n{}", out.stdout, out.stderr);
        Ok(json!({
            "kind": kind,
            "exit_code": out.code,
            "timed_out": out.timed_out,
            "passed": out.code == Some(0),
            "output": compress_output(&combined, 24_000),
        }))
    }
}

/// Register all production code tools into `registry`.
pub fn register_code_tools(registry: &mut crate::tools::Registry) -> Result<(), String> {
    use std::path::PathBuf;
    use std::sync::Arc;
    for tool in [
        Arc::new(CodeGrep) as Arc<dyn Tool>,
        Arc::new(RepoMap),
        Arc::new(ApplyPatch),
        Arc::new(GitStatus),
        Arc::new(GitDiff),
        Arc::new(TestRun),
    ] {
        registry.register(tool)?;
    }
    Ok(())
}

/// The production registry: built-in fs tools + code tools + tiered
/// shell + web fetch. MCP tools join via `mcp::connect_all` when servers
/// are configured.
pub fn production_registry(root: &Path) -> Result<crate::tools::Registry, String> {
    let mut reg = crate::tools::builtin_registry(root)?;
    register_code_tools(&mut reg)?;
    crate::shelltool::register_shell_tool(&mut reg)?;
    crate::web::register_web_tool(&mut reg)?;
    Ok(reg)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::clock::FakeClock;
    use crate::journal::Journal;
    use crate::tools::{builtin_registry, Registry};
    use std::sync::atomic::AtomicBool;
    use std::sync::Arc;

    fn setup(tag: &str) -> (PathBuf, Registry) {
        let dir = std::env::temp_dir().join(format!(
            "harness-codetools-{tag}-{}-{}",
            std::process::id(),
            std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos()
        ));
        std::fs::create_dir_all(&dir).unwrap();
        let mut reg = builtin_registry(&dir).unwrap().with_journal(Arc::new(Journal::in_memory())).with_clock(Arc::new(FakeClock::new(0)));
        register_code_tools(&mut reg).unwrap();
        (dir, reg)
    }

    fn call(reg: &Registry, dir: &Path, id: &str, name: &str, args: Value) -> crate::tools::ToolOutcome {
        let cancel = Arc::new(AtomicBool::new(false));
        reg.call(&crate::tools::ToolCall { id: id.into(), name: name.into(), args }, dir, "r", None, &cancel)
    }

    #[test]
    fn grep_reports_file_and_line_and_respects_jail() {
        let (dir, reg) = setup("grep");
        std::fs::write(dir.join("a.rs"), "fn one() {}\nneedle here\nfn three() {}\n").unwrap();
        let out = call(&reg, &dir, "1", "code_grep", json!({"pattern": "needle"}));
        assert!(out.ok, "{}", out.error.clone().unwrap_or_default());
        assert_eq!(out.output["matches"][0]["line"], 2);
        let esc = call(&reg, &dir, "2", "code_grep", json!({"pattern": "x", "path": "../outside"}));
        assert!(!esc.ok);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn apply_patch_is_surgical_and_refuses_mismatch() {
        let (dir, reg) = setup("patch");
        std::fs::write(dir.join("f.txt"), "alpha\nbeta\ngamma\n").unwrap();
        let patch = "--- a/f.txt\n+++ b/f.txt\n@@ -1,3 +1,3 @@\n alpha\n-beta\n+bravo\n gamma\n";
        let out = call(&reg, &dir, "1", "apply_patch", json!({"path": "f.txt", "patch": patch}));
        assert!(out.ok, "{}", out.error.clone().unwrap_or_default());
        assert_eq!(std::fs::read_to_string(dir.join("f.txt")).unwrap(), "alpha\nbravo\ngamma\n");
        // Same patch again must refuse (context gone), file untouched.
        let again = call(&reg, &dir, "2", "apply_patch", json!({"path": "f.txt", "patch": patch}));
        assert!(!again.ok);
        assert_eq!(std::fs::read_to_string(dir.join("f.txt")).unwrap(), "alpha\nbravo\ngamma\n");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn apply_patch_creates_new_file() {
        let updated = apply_unified_diff("", "--- /dev/null\n+++ b/new.txt\n@@ -0,0 +1,2 @@\n+one\n+two\n").unwrap();
        assert_eq!(updated, "one\ntwo\n");
    }

    #[test]
    fn write_scope_blocks_out_of_scope_writes_in_tool_layer() {
        let (dir, reg) = setup("scope");
        let scoped = reg.for_scope(vec!["src".into()]);
        let ok = call(&scoped, &dir, "1", "fs_write", json!({"path": "src/a.txt", "text": "x"}));
        assert!(ok.ok, "{}", ok.error.clone().unwrap_or_default());
        let blocked = call(&scoped, &dir, "2", "fs_write", json!({"path": "other/b.txt", "text": "x"}));
        assert!(!blocked.ok);
        assert!(blocked.error.unwrap().contains("SCOPE_VIOLATION"));
        assert!(!dir.join("other/b.txt").exists());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn git_tools_report_not_a_repo_honestly() {
        let (dir, reg) = setup("git");
        let out = call(&reg, &dir, "1", "git_status", json!({}));
        // Either git is missing (spawn) or this temp dir is not a repo:
        // both are reported as errors, never as empty success.
        assert!(!out.ok, "unexpected success: {:?}", out.output);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    #[cfg(unix)]
    fn run_bounded_enforces_timeout() {
        let out = run_bounded("sleep", &["5"], Path::new("/tmp"), 120, 1024);
        assert!(out.timed_out);
    }
}
