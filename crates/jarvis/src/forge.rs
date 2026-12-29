//! # Forge — a local, GitHub-shaped collaboration layer inside Jarvis.
//!
//! The night engine's work becomes reviewable exactly like on GitHub:
//! - a failed/blocked job opens an **issue**;
//! - a validated job opens a **pull request** (patch + critic + verification checks);
//! - the owner merges (real `git apply`, guarded by a backup branch + `apply --check`)
//!   or closes it. Nothing is ever merged without that explicit click.
//! - the repo tree, file contents and git history are browsable in the Dépôt page.
//!
//! Everything is local-first: SQLite tables here, the real git repo on disk, no external service.

use crate::nightengine::Job;
use crate::store::{log_activity, new_id, now};
use crate::AppState;
use rusqlite::{params, Connection};
use serde_json::{json, Value};
use std::path::{Component, Path, PathBuf};
use std::sync::Arc;

// ─────────────────────────────────────────────────────────────────────────────
// Schema
// ─────────────────────────────────────────────────────────────────────────────

pub fn ensure_forge_schema(conn: &Connection) -> Result<(), String> {
    conn.execute_batch(
        "CREATE TABLE IF NOT EXISTS forge_issues(
            id TEXT PRIMARY KEY,
            number INTEGER NOT NULL,
            title TEXT NOT NULL,
            body TEXT NOT NULL DEFAULT '',
            state TEXT NOT NULL DEFAULT 'open',
            labels TEXT NOT NULL DEFAULT '[]',
            author TEXT NOT NULL DEFAULT 'owner',
            provider TEXT,
            job_id TEXT,
            created_at INTEGER NOT NULL,
            updated_at INTEGER NOT NULL
        );
        CREATE TABLE IF NOT EXISTS forge_prs(
            id TEXT PRIMARY KEY,
            number INTEGER NOT NULL,
            issue_id TEXT,
            job_id TEXT,
            title TEXT NOT NULL,
            body TEXT NOT NULL DEFAULT '',
            branch TEXT NOT NULL,
            state TEXT NOT NULL DEFAULT 'open',
            patch TEXT,
            primary_provider TEXT,
            critic_provider TEXT,
            verification TEXT,
            checks_json TEXT NOT NULL DEFAULT '{}',
            created_at INTEGER NOT NULL,
            merged_at INTEGER,
            closed_at INTEGER
        );
        CREATE INDEX IF NOT EXISTS forge_issues_state ON forge_issues(state, number);
        CREATE INDEX IF NOT EXISTS forge_prs_state ON forge_prs(state, number);",
    )
    .map_err(|e| e.to_string())?;
    // criteria (acceptance checklist) column — added after the first release.
    let has_criteria: bool = conn
        .query_row(
            "SELECT COUNT(*) FROM pragma_table_info('forge_issues') WHERE name='criteria'",
            [],
            |r| r.get::<_, i64>(0),
        )
        .map(|n| n > 0)
        .unwrap_or(false);
    if !has_criteria {
        conn.execute_batch("ALTER TABLE forge_issues ADD COLUMN criteria TEXT NOT NULL DEFAULT '[]'")
            .map_err(|e| e.to_string())?;
    }
    Ok(())
}

fn next_number(conn: &Connection, table: &str) -> i64 {
    // table name is an internal constant at both call sites, never user input.
    let sql = format!("SELECT COALESCE(MAX(number),0)+1 FROM {table}");
    conn.query_row(&sql, [], |r| r.get::<_, i64>(0)).unwrap_or(1)
}

// ─────────────────────────────────────────────────────────────────────────────
// Repo root & jail
// ─────────────────────────────────────────────────────────────────────────────

/// The browsable repo: `proxtrace.repo` setting when set, else the Jarvis workspace.
/// NOTE: `setting()` locks the store internally — call this BEFORE taking a store guard.
pub fn repo_root(state: &Arc<AppState>) -> PathBuf {
    if let Some(p) = state.setting("proxtrace.repo") {
        let t = p.trim();
        if !t.is_empty() {
            return PathBuf::from(t);
        }
    }
    state.workspace()
}

/// Resolve `rel` inside `root`, refusing escapes (`..`, absolute paths, symlinks out).
fn jail(root: &Path, rel: &str) -> Result<PathBuf, String> {
    let mut out = root.to_path_buf();
    for comp in Path::new(rel).components() {
        match comp {
            Component::Normal(part) => out.push(part),
            Component::CurDir => {}
            _ => return Err(format!("path escapes the repo: {rel}")),
        }
    }
    if out.exists() {
        if let (Ok(canon), Ok(canon_root)) = (out.canonicalize(), root.canonicalize()) {
            if !canon.starts_with(&canon_root) {
                return Err(format!("path escapes the repo: {rel}"));
            }
        }
    }
    Ok(out)
}

const SKIP_DIRS: &[&str] = &["target", "target-night", "node_modules", ".git", "dist"];

pub fn repo_tree(state: &Arc<AppState>, rel: &str) -> Result<Value, String> {
    let root = repo_root(state);
    let dir = jail(&root, rel)?;
    if !dir.exists() {
        return Err(format!("folder not found in repo: {rel}"));
    }
    let mut entries = Vec::new();
    for entry in std::fs::read_dir(&dir).map_err(|e| e.to_string())? {
        let entry = entry.map_err(|e| e.to_string())?;
        let name = entry.file_name().to_string_lossy().to_string();
        if entry.path().is_dir() && SKIP_DIRS.contains(&name.as_str()) {
            continue;
        }
        let is_dir = entry.path().is_dir();
        let child_rel = if rel.is_empty() { name.clone() } else { format!("{rel}/{name}") };
        entries.push(json!({
            "name": name,
            "path": child_rel,
            "dir": is_dir,
            "size": if is_dir { Value::Null } else { json!(entry.metadata().map(|m| m.len()).unwrap_or(0)) },
        }));
    }
    entries.sort_by(|a, b| {
        let da = a.get("dir").and_then(|v| v.as_bool()).unwrap_or(false);
        let db = b.get("dir").and_then(|v| v.as_bool()).unwrap_or(false);
        db.cmp(&da).then(a.get("name").and_then(|v| v.as_str()).cmp(&b.get("name").and_then(|v| v.as_str())))
    });
    Ok(json!({
        "repo": root.file_name().map(|s| s.to_string_lossy().to_string()).unwrap_or_default(),
        "path": rel,
        "entries": entries,
    }))
}

pub fn repo_file(state: &Arc<AppState>, rel: &str) -> Result<Value, String> {
    let root = repo_root(state);
    let path = jail(&root, rel)?;
    let meta = std::fs::metadata(&path).map_err(|e| format!("cannot read {rel}: {e}"))?;
    if meta.is_dir() {
        return Err(format!("{rel} is a folder, not a file"));
    }
    if meta.len() > 262_144 {
        return Err(format!("file too large to display ({} bytes > 256 KB cap)", meta.len()));
    }
    let text = std::fs::read_to_string(&path).map_err(|e| format!("{rel} is not readable as text: {e}"))?;
    let language = path.extension().map(|e| e.to_string_lossy().to_string()).unwrap_or_default();
    Ok(json!({ "path": rel, "text": text, "language": language, "size": meta.len() }))
}

// ─────────────────────────────────────────────────────────────────────────────
// Git (read-mostly; merge applies patches only on explicit owner action)
// ─────────────────────────────────────────────────────────────────────────────

fn run_git(root: &Path, args: &[&str]) -> Result<String, String> {
    let mut cmd = std::process::Command::new("git");
    cmd.arg("-C").arg(root).args(args);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
    }
    let out = cmd.output().map_err(|e| format!("git introuvable: {e}"))?;
    if out.status.success() {
        Ok(String::from_utf8_lossy(&out.stdout).to_string())
    } else {
        Err(String::from_utf8_lossy(&out.stderr).trim().to_string())
    }
}

pub fn repo_commits(state: &Arc<AppState>) -> Result<Value, String> {
    let root = repo_root(state);
    let repo_name = root.file_name().map(|s| s.to_string_lossy().to_string()).unwrap_or_default();
    let log = run_git(&root, &["log", "--pretty=format:%H%x1f%h%x1f%an%x1f%at%x1f%s%x1e", "-n", "40"]);
    let branches = run_git(&root, &["branch"])
        .map(|s| s.lines().map(|l| l.trim().trim_start_matches('*').trim().to_string()).filter(|l| !l.is_empty()).collect::<Vec<_>>())
        .unwrap_or_default();
    let changes = run_git(&root, &["status", "--porcelain"])
        .map(|s| s.lines().filter(|l| !l.trim().is_empty()).count())
        .unwrap_or(0);
    match log {
        Ok(raw) => {
            let commits: Vec<Value> = raw
                .split('\u{1e}')
                .filter(|r| !r.trim().is_empty())
                .filter_map(|r| {
                    let f: Vec<&str> = r.trim().split('\u{1f}').collect();
                    if f.len() < 5 { return None; }
                    Some(json!({
                        "hash": f[0], "short": f[1], "author": f[2],
                        "at": f[3].parse::<i64>().unwrap_or(0) * 1000,
                        "subject": f[4],
                    }))
                })
                .collect();
            Ok(json!({ "repo": repo_name, "commits": commits, "branches": branches, "uncommitted_changes": changes }))
        }
        Err(e) => Ok(json!({
            "repo": repo_name, "commits": [], "branches": branches, "uncommitted_changes": changes,
            "note": format!("pas un dépôt git (ou git absent): {e}"),
        })),
    }
}

// ─────────────────────────────────────────────────────────────────────────────
// Issues
// ─────────────────────────────────────────────────────────────────────────────

fn issue_json(conn: &Connection, id: &str) -> Result<Value, String> {
    conn.query_row("SELECT id,number,title,body,state,labels,author,provider,job_id,created_at,updated_at,criteria FROM forge_issues WHERE id=?1",
        params![id], |r| {
            Ok(json!({
                "id": r.get::<_, String>(0)?, "number": r.get::<_, i64>(1)?,
                "title": r.get::<_, String>(2)?, "body": r.get::<_, String>(3)?,
                "state": r.get::<_, String>(4)?,
                "labels": serde_json::from_str::<Value>(&r.get::<_, String>(5)?).unwrap_or(json!([])),
                "author": r.get::<_, String>(6)?, "provider": r.get::<_, Option<String>>(7)?,
                "job_id": r.get::<_, Option<String>>(8)?,
                "created_at": r.get::<_, i64>(9)?, "updated_at": r.get::<_, i64>(10)?,
                "criteria": serde_json::from_str::<Value>(&r.get::<_, String>(11)?).unwrap_or(json!([])),
            }))
        })
        .map_err(|e| e.to_string())
}

pub fn create_issue(state: &Arc<AppState>, title: &str, body: &str, labels: &[String], author: &str, provider: Option<&str>, job_id: Option<&str>, criteria: &[String]) -> Result<Value, String> {
    let criteria_json = Value::Array(criteria.iter().map(|t| json!({ "text": t, "done": false })).collect());
    let out = {
        let conn = state.store.lock();
        ensure_forge_schema(&conn)?;
        let id = new_id("iss");
        let ts = now();
        conn.execute(
            "INSERT INTO forge_issues(id,number,title,body,state,labels,author,provider,job_id,created_at,updated_at,criteria) VALUES(?1,?2,?3,?4,'open',?5,?6,?7,?8,?9,?9,?10)",
            params![id, next_number(&conn, "forge_issues"), title, body, serde_json::to_string(&labels).unwrap_or_else(|_| "[]".into()), author, provider, job_id, ts, criteria_json.to_string()],
        )
        .map_err(|e| e.to_string())?;
        issue_json(&conn, &id)?
    };
    fire_forge_event(state, "forge:issue_opened", json!({ "issue": out.clone() }));
    Ok(out)
}

pub fn list_issues(state: &Arc<AppState>, state_filter: Option<&str>) -> Result<Vec<Value>, String> {
    let conn = state.store.lock();
    ensure_forge_schema(&conn)?;
    let sql = match state_filter {
        Some(s) => format!("SELECT id FROM forge_issues WHERE state='{s}' ORDER BY number DESC LIMIT 200"),
        None => "SELECT id FROM forge_issues ORDER BY number DESC LIMIT 200".to_string(),
    };
    let mut stmt = conn.prepare(&sql).map_err(|e| e.to_string())?;
    let ids = stmt.query_map([], |r| r.get::<_, String>(0)).map_err(|e| e.to_string())?;
    let mut out = Vec::new();
    for id in ids.flatten() {
        out.push(issue_json(&conn, &id)?);
    }
    Ok(out)
}

/// Tick/untick one acceptance criterion (owner review in the Dépôt UI).
pub fn set_issue_criterion(state: &Arc<AppState>, id: &str, index: usize, done: bool) -> Result<Value, String> {
    let conn = state.store.lock();
    ensure_forge_schema(&conn)?;
    let mut criteria = issue_json(&conn, id)?.get("criteria").and_then(|v| v.as_array()).cloned().unwrap_or_default();
    let Some(item) = criteria.get_mut(index) else {
        return Err(format!("no criterion at index {index}"));
    };
    if let Some(obj) = item.as_object_mut() {
        obj.insert("done".into(), json!(done));
    }
    conn.execute(
        "UPDATE forge_issues SET criteria=?1, updated_at=?2 WHERE id=?3",
        params![serde_json::to_string(&criteria).unwrap_or_else(|_| "[]".into()), now(), id],
    )
    .map_err(|e| e.to_string())?;
    issue_json(&conn, id)
}

fn set_issue_state(state: &Arc<AppState>, id: &str, new_state: &str) -> Result<Value, String> {
    let conn = state.store.lock();
    ensure_forge_schema(&conn)?;
    conn.execute("UPDATE forge_issues SET state=?1, updated_at=?2 WHERE id=?3", params![new_state, now(), id])
        .map_err(|e| e.to_string())?;
    issue_json(&conn, id)
}

/// Hand an issue to the night engine: turns it into a queued night job (kind from a
/// `kind:<name>` label when present, else improve_code), linked back on the issue.
pub fn issue_to_job(state: &Arc<AppState>, id: &str) -> Result<Value, String> {
    let (issue, kind) = {
        let conn = state.store.lock();
        ensure_forge_schema(&conn)?;
        let iss = issue_json(&conn, id)?;
        let labels = iss.get("labels").and_then(|v| v.as_array()).cloned().unwrap_or_default();
        let mut kind = "improve_code".to_string();
        for l in labels.iter().filter_map(|v| v.as_str()) {
            if let Some(k) = l.strip_prefix("kind:") {
                if crate::nightengine::KINDS.contains(&k) { kind = k.to_string(); }
            }
        }
        conn.execute("UPDATE forge_issues SET state='open', updated_at=?1 WHERE id=?2", params![now(), id]).map_err(|e| e.to_string())?;
        (iss, kind)
    };
    let mut goal = issue.get("body").and_then(|v| v.as_str()).unwrap_or("").to_string();
    let criteria = issue.get("criteria").and_then(|v| v.as_array()).cloned().unwrap_or_default();
    if !criteria.is_empty() {
        goal.push_str("\n\nCritères d'acceptation à satisfaire et à démontrer dans le patch :\n");
        for c in &criteria {
            goal.push_str(&format!(
                "- [{}] {}\n",
                if c.get("done").and_then(|v| v.as_bool()).unwrap_or(false) { "x" } else { " " },
                c.get("text").and_then(|v| v.as_str()).unwrap_or("")
            ));
        }
    }
    let job = {
        let conn = state.store.lock();
        crate::nightengine::enqueue(
            &conn,
            &format!("Issue #{}: {}", issue.get("number").and_then(|v| v.as_i64()).unwrap_or(0), issue.get("title").and_then(|v| v.as_str()).unwrap_or("")),
            &kind,
            &goal,
            7,
            None,
        )?
    };
    {
        let conn = state.store.lock();
        let _ = conn.execute("UPDATE forge_issues SET job_id=?1 WHERE id=?2", params![job.id, id]);
    }
    Ok(json!({ "ok": true, "issue": issue, "job": job.to_json() }))
}

// ─────────────────────────────────────────────────────────────────────────────
// Pull requests (opened from validated night jobs; merged only by the owner)
// ─────────────────────────────────────────────────────────────────────────────

fn pr_json(conn: &Connection, id: &str) -> Result<Value, String> {
    conn.query_row("SELECT id,number,issue_id,job_id,title,body,branch,state,patch,primary_provider,critic_provider,verification,checks_json,created_at,merged_at,closed_at FROM forge_prs WHERE id=?1",
        params![id], |r| {
            Ok(json!({
                "id": r.get::<_, String>(0)?, "number": r.get::<_, i64>(1)?,
                "issue_id": r.get::<_, Option<String>>(2)?, "job_id": r.get::<_, Option<String>>(3)?,
                "title": r.get::<_, String>(4)?, "body": r.get::<_, String>(5)?,
                "branch": r.get::<_, String>(6)?, "state": r.get::<_, String>(7)?,
                "patch": r.get::<_, Option<String>>(8)?,
                "primary_provider": r.get::<_, Option<String>>(9)?,
                "critic_provider": r.get::<_, Option<String>>(10)?,
                "verification": r.get::<_, Option<String>>(11)?,
                "checks": serde_json::from_str::<Value>(&r.get::<_, String>(12)?).unwrap_or(json!({})),
                "created_at": r.get::<_, i64>(13)?, "merged_at": r.get::<_, Option<i64>>(14)?,
                "closed_at": r.get::<_, Option<i64>>(15)?,
            }))
        })
        .map_err(|e| e.to_string())
}

pub fn list_prs(state: &Arc<AppState>) -> Result<Vec<Value>, String> {
    let conn = state.store.lock();
    ensure_forge_schema(&conn)?;
    let mut stmt = conn.prepare("SELECT id FROM forge_prs ORDER BY number DESC LIMIT 200").map_err(|e| e.to_string())?;
    let ids = stmt.query_map([], |r| r.get::<_, String>(0)).map_err(|e| e.to_string())?;
    let mut out = Vec::new();
    for id in ids.flatten() {
        out.push(pr_json(&conn, &id)?);
    }
    Ok(out)
}

/// Open (once) an issue + PR for a validated night job. Deduplicated by job_id:
/// re-running the cycle hooks never spawns duplicates.
pub fn open_pr_for_job(state: &Arc<AppState>, job: &Job, patch: &str, primary_provider: &str, critic_provider: Option<&str>) -> Result<Value, String> {
    {
        let conn = state.store.lock();
        ensure_forge_schema(&conn)?;
        if let Ok(existing) = conn.query_row("SELECT id FROM forge_prs WHERE job_id=?1", params![job.id], |r| r.get::<_, String>(0)) {
            return pr_json(&conn, &existing);
        }
    }
    let disagreement = job.result.get("disagreement").and_then(|v| v.as_bool()).unwrap_or(false);
    let issue = create_issue(
        state,
        &format!("Amélioration nocturne : {}", job.title),
        &format!("{objective}\n\nProposée par {primary} (rôle {role}), vérification : {verif}. En attente de relecture et merge par le propriétaire.", objective = job.objective, primary = primary_provider, role = job.role, verif = job.validation.clone().unwrap_or_default()),
        &["night".into(), "validated".into()],
        "night-engine",
        Some(primary_provider),
        Some(&job.id),
        &[],
    )?;
    let mut pr_body = job.objective.clone();
    let criteria = issue.get("criteria").and_then(|v| v.as_array()).cloned().unwrap_or_default();
    if !criteria.is_empty() {
        pr_body.push_str("\n\nCritères d'acceptation de l'issue liée (à vérifier à la relecture) :\n");
        for c in &criteria {
            pr_body.push_str(&format!(
                "- [{}] {}\n",
                if c.get("done").and_then(|v| v.as_bool()).unwrap_or(false) { "x" } else { " " },
                c.get("text").and_then(|v| v.as_str()).unwrap_or("")
            ));
        }
    }
    let conn = state.store.lock();
    ensure_forge_schema(&conn)?;
    let id = new_id("pr");
    let checks = json!({
        "verification": job.validation,
        "primary_provider": primary_provider,
        "critic_provider": critic_provider,
        "disagreement": disagreement,
        "confidence": if disagreement { "moyenne — modèles en désaccord, relecture conseillée" } else { "haute — modèles et vérification alignés" },
        "criteria_total": criteria.len(),
    });
    conn.execute(
        "INSERT INTO forge_prs(id,number,issue_id,job_id,title,body,branch,state,patch,primary_provider,critic_provider,verification,checks_json,created_at) VALUES(?1,?2,?3,?4,?5,?6,?7,'open',?8,?9,?10,?11,?12,?13)",
        params![
            id,
            next_number(&conn, "forge_prs"),
            issue.get("id").and_then(|v| v.as_str()),
            job.id,
            job.title,
            pr_body,
            format!("night/{}", &job.id.chars().take(8).collect::<String>()),
            patch,
            primary_provider,
            critic_provider,
            job.validation,
            serde_json::to_string(&checks).unwrap_or_else(|_| "{}".into()),
            now(),
        ],
    )
    .map_err(|e| e.to_string())?;
    log_activity(&conn, "forge.pr.open", "night-engine", &format!("PR ouverte pour '{}'", job.title), &checks.to_string(), "low", "ok", Some(&job.id));
    pr_json(&conn, &id)
}

/// Open an issue when a night job fails terminally (deduplicated per job).
pub fn open_issue_for_failure(state: &Arc<AppState>, job: &Job, reason: &str) -> Result<Value, String> {
    {
        let conn = state.store.lock();
        ensure_forge_schema(&conn)?;
        if let Ok(existing) = conn.query_row("SELECT id FROM forge_issues WHERE job_id=?1 AND author='night-engine'", params![job.id], |r| r.get::<_, String>(0)) {
            return issue_json(&conn, &existing);
        }
    }
    create_issue(
        state,
        &format!("Échec nocturne : {}", job.title),
        &format!("Le job '{}' a échoué ({reason}) après {} tentative(s). Objectif : {objective}", job.title, job.attempts, objective = job.objective),
        &["night".into(), "failure".into()],
        "night-engine",
        None,
        Some(&job.id),
        &[],
    )
}

// ─────────────────────────────────────────────────────────────────────────────
// Local CI gate + forge events (workflows can start on forge events)
// ─────────────────────────────────────────────────────────────────────────────

/// Fire a forge event to every enabled workflow whose trigger node is configured
/// with this exact event name (e.g. `forge:pr_merged`). Best-effort, on threads:
/// the forge never blocks on automations. (Checked here because start_run's
/// trigger filter falls back to "any trigger" when nothing matches.)
fn fire_forge_event(state: &Arc<AppState>, event: &str, payload: Value) {
    let targets: Vec<String> = {
        let conn = state.store.lock();
        let Ok(mut stmt) = conn.prepare("SELECT id, graph FROM workflows WHERE enabled=1") else {
            return;
        };
        let Ok(rows) = stmt.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?))) else {
            return;
        };
        rows.flatten()
            .filter(|(_, graph)| {
                serde_json::from_str::<Value>(graph)
                    .ok()
                    .and_then(|g| g.get("nodes").and_then(|n| n.as_array()).cloned())
                    .map(|nodes| {
                        nodes.iter().any(|n| {
                            n.get("kind").and_then(|v| v.as_str()) == Some("trigger")
                                && n.get("config").and_then(|c| c.get("trigger")).and_then(|t| t.as_str()) == Some(event)
                        })
                    })
                    .unwrap_or(false)
            })
            .map(|(id, _)| id)
            .collect()
    };
    for wid in targets {
        let st: Arc<AppState> = state.clone();
        let ev = event.to_string();
        let pl = payload.clone();
        std::thread::spawn(move || {
            let _ = crate::automation::start_run(st, &wid, &ev, pl);
        });
    }
}

fn ci_enabled(state: &Arc<AppState>) -> bool {
    // setting() locks internally: never call while holding a store guard.
    state.setting("forge.ci_enabled").map(|v| v.trim() != "0").unwrap_or(true)
}

fn ci_command(state: &Arc<AppState>) -> String {
    state
        .setting("forge.ci_command")
        .filter(|s| !s.trim().is_empty())
        .unwrap_or_else(|| {
            r#"call "C:\Program Files\Microsoft Visual Studio\2022\Community\VC\Auxiliary\Build\vcvars64.bat" >nul 2>&1 && cargo test -p proxtrace-jarvis --lib"#.to_string()
        })
}

/// Run the local CI command in the repo root, capturing the tail. Never called
/// while holding the store lock (it can take minutes). 15 min hard timeout.
pub fn run_local_ci(state: &Arc<AppState>, root: &Path) -> Value {
    let started = std::time::Instant::now();
    let dir = state.home.join("forge");
    let _ = std::fs::create_dir_all(&dir);
    let log_path = dir.join("ci.log");
    let command = ci_command(state);
    let line = format!("{command} > \"{}\" 2>&1", log_path.display());
    let mut cmd = std::process::Command::new("cmd");
    cmd.arg("/c").arg(&line).current_dir(root);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000);
    }
    let mut passed = false;
    let mut timed_out = false;
    let mut note = String::new();
    match cmd.spawn() {
        Ok(mut child) => {
            let pid = child.id();
            let deadline = std::time::Instant::now() + std::time::Duration::from_secs(900);
            loop {
                match child.try_wait() {
                    Ok(Some(status)) => {
                        passed = status.success();
                        break;
                    }
                    Ok(None) => {
                        if std::time::Instant::now() >= deadline {
                            timed_out = true;
                            let _ = std::process::Command::new("taskkill")
                                .args(["/PID", &pid.to_string(), "/T", "/F"])
                                .output();
                            let _ = child.kill();
                            break;
                        }
                        std::thread::sleep(std::time::Duration::from_millis(500));
                    }
                    Err(e) => {
                        note = format!("attente CI impossible: {e}");
                        break;
                    }
                }
            }
        }
        Err(e) => note = format!("CI impossible à lancer: {e}"),
    }
    let raw = std::fs::read_to_string(&log_path).unwrap_or_default();
    let tail: String = raw.chars().rev().take(2000).collect::<String>().chars().rev().collect();
    json!({
        "passed": passed && !timed_out,
        "at": now(),
        "duration_s": started.elapsed().as_secs(),
        "timed_out": timed_out,
        "command": command,
        "tail": if note.is_empty() { tail } else { format!("{note}\n{tail}") },
    })
}

/// Run the local CI for a PR now and persist the result in its checks.
pub fn pr_run_ci(state: &Arc<AppState>, id: &str) -> Result<Value, String> {
    let root = repo_root(state);
    {
        let conn = state.store.lock();
        ensure_forge_schema(&conn)?;
        let pr = pr_json(&conn, id)?;
        if pr.get("state").and_then(|v| v.as_str()) != Some("open") {
            return Err(format!("PR #{id} is not open"));
        }
    }
    let ci = run_local_ci(state, &root);
    let conn = state.store.lock();
    ensure_forge_schema(&conn)?;
    let mut checks = pr_json(&conn, id)?.get("checks").cloned().unwrap_or(json!({}));
    if let Some(obj) = checks.as_object_mut() {
        obj.insert("ci".into(), ci);
    }
    conn.execute(
        "UPDATE forge_prs SET checks_json=?1 WHERE id=?2",
        params![serde_json::to_string(&checks).unwrap_or_else(|_| "{}".into()), id],
    )
    .map_err(|e| e.to_string())?;
    pr_json(&conn, id)
}

/// After a successful `git apply`: stage the patched paths and create the merge
/// commit carrying the AI-authorship trailer (blame answered by git itself).
/// Falls back to leaving the changes uncommitted if git refuses.
#[allow(clippy::too_many_arguments)]
fn commit_applied_patch(
    root: &Path,
    patch: &str,
    number: i64,
    title: &str,
    primary: &str,
    critic: Option<&str>,
    job_id: Option<&str>,
    backup: &str,
    ci_note: &str,
) -> String {
    let critic_txt = critic.unwrap_or("personne");
    let mut paths: Vec<String> = Vec::new();
    for line in patch.lines() {
        if let Some(rest) = line.strip_prefix("+++ b/") {
            paths.push(rest.trim().to_string());
        }
    }
    let add_result = if paths.is_empty() {
        run_git(root, &["add", "-u"])
    } else {
        let mut args: Vec<&str> = vec!["add", "--"];
        args.extend(paths.iter().map(|s| s.as_str()));
        run_git(root, &args).or_else(|_| run_git(root, &["add", "-u"]))
    };
    if let Err(e) = add_result {
        return format!("{ci_note}patch appliqué à l'arbre de travail (branche de secours : {backup}) ; commit impossible ({e}) — changements laissés en attente, relisez avec git status");
    }
    let msg = format!(
        "Fusion PR #{number} : {title}\n\nPatch proposé par {primary}, relu par {critic_txt}, fusionné par le propriétaire.\n\nJarvis-PR: #{number} ({primary} relu par {critic_txt})\nJarvis-Job: {}",
        job_id.unwrap_or("-")
    );
    match run_git(root, &["commit", "-m", &msg]) {
        Ok(_) => {
            let short = run_git(root, &["rev-parse", "--short", "HEAD"]).unwrap_or_default();
            let short = short.trim();
            format!("{ci_note}patch appliqué et commité ({short}) avec trailer Jarvis-PR — branche de secours : {backup}. Annulation possible : git revert {short}")
        }
        Err(e) => format!("{ci_note}patch appliqué à l'arbre de travail (branche de secours : {backup}) ; commit refusé ({e}) — changements laissés en attente"),
    }
}

/// Memory contradictions found by the dreaming pass become ONE reviewable issue
/// (deduplicated: at most one open per ~20h window).
pub fn open_issue_for_memory_conflict(state: &Arc<AppState>, closed: u32, dupes: u32) -> Result<Value, String> {
    {
        let conn = state.store.lock();
        ensure_forge_schema(&conn)?;
        let cutoff = now() - 20 * 3600 * 1000;
        let existing: Option<String> = conn
            .query_row(
                "SELECT id FROM forge_issues WHERE author='memory-graph' AND state='open' AND created_at>?1 ORDER BY created_at DESC LIMIT 1",
                params![cutoff],
                |r| r.get(0),
            )
            .ok();
        if let Some(existing) = existing {
            return issue_json(&conn, &existing);
        }
    }
    create_issue(
        state,
        &format!("Conflit de mémoire : {closed} fait(s) fermé(s), {dupes} doublon(s)"),
        &format!(
            "Le passe-mémoire (rêve) du moteur de nuit a fermé {closed} relation(s) contradictoire(s) du graphe (fermeture bi-temporelle : invalid_at, aucune suppression) et détecté {dupes} mémoire(s) en double.\n\nÀ trancher par le propriétaire dans Cerveau : les faits fermés restent consultables ; rouvre ou corrige ici si le graphe s'est trompé."
        ),
        &["memory".into(), "contradiction".into()],
        "memory-graph",
        None,
        None,
        &[
            "faits contradictoires relus dans Cerveau".into(),
            "aucun fait supprimé sans décision du propriétaire".into(),
        ],
    )
}

/// Owner merge. If the patch is a real unified diff and `git apply --check` passes,
/// a backup branch is created and the patch is applied to the working tree
/// (uncommitted, so the owner reviews `git status` like a GitHub merge queue).
/// Either way the PR, its issue and the source job are transitioned consistently.
pub fn pr_merge(state: &Arc<AppState>, id: &str) -> Result<Value, String> {
    let root = repo_root(state); // before taking the store guard (setting() locks internally)
    let (patch, job_id, issue_id, number, title, primary_provider, critic_provider) = {
        let conn = state.store.lock();
        ensure_forge_schema(&conn)?;
        let pr = pr_json(&conn, id)?;
        if pr.get("state").and_then(|v| v.as_str()) != Some("open") {
            return Err(format!("PR #{id} is not open"));
        }
        (
            pr.get("patch").and_then(|v| v.as_str()).unwrap_or("").to_string(),
            pr.get("job_id").and_then(|v| v.as_str()).map(|s| s.to_string()),
            pr.get("issue_id").and_then(|v| v.as_str()).map(|s| s.to_string()),
            pr.get("number").and_then(|v| v.as_i64()).unwrap_or(0),
            pr.get("title").and_then(|v| v.as_str()).unwrap_or("").to_string(),
            pr.get("primary_provider").and_then(|v| v.as_str()).unwrap_or("inconnu").to_string(),
            pr.get("critic_provider").and_then(|v| v.as_str()).map(|s| s.to_string()),
        )
    };

    // Local CI gate: a red build refuses the merge (PR stays open, result kept in checks).
    let mut ci_note = String::new();
    let mut applied_ok = !(patch.contains("diff --git") || patch.contains("\n@@"));
    if ci_enabled(state) {
        let fresh: Option<Value> = {
            let conn = state.store.lock();
            let _ = ensure_forge_schema(&conn);
            pr_json(&conn, id).ok().and_then(|pr| {
                let ci = pr.get("checks")?.get("ci")?.clone();
                let ok = ci.get("passed").and_then(|v| v.as_bool()).unwrap_or(false);
                let at = ci.get("at").and_then(|v| v.as_i64()).unwrap_or(0);
                (ok && at > now() - 3_600_000).then_some(ci)
            })
        };
        let ci = fresh.unwrap_or_else(|| run_local_ci(state, &root));
        let ci_passed = ci.get("passed").and_then(|v| v.as_bool()).unwrap_or(false);
        let ci_duration = ci.get("duration_s").and_then(|v| v.as_u64()).unwrap_or(0);
        {
            let conn = state.store.lock();
            ensure_forge_schema(&conn)?;
            let mut checks = pr_json(&conn, id)?.get("checks").cloned().unwrap_or(json!({}));
            if let Some(obj) = checks.as_object_mut() {
                obj.insert("ci".into(), ci.clone());
            }
            conn.execute(
                "UPDATE forge_prs SET checks_json=?1 WHERE id=?2",
                params![serde_json::to_string(&checks).unwrap_or_else(|_| "{}".into()), id],
            )
            .map_err(|e| e.to_string())?;
        }
        if !ci_passed {
            let tail = ci.get("tail").and_then(|v| v.as_str()).unwrap_or("");
            let short_tail: String = tail.chars().rev().take(600).collect::<String>().chars().rev().collect();
            return Err(format!(
                "CI locale rouge — fusion refusée (aucun patch appliqué). Corrige, relance la CI depuis la PR, puis fusionne.\n\n{short_tail}"
            ));
        }
        ci_note = format!("CI locale verte ({}s). ", ci_duration);
    }

    let mut apply_report = "patch absent ou non-diff : rien à appliquer".to_string();
    if patch.contains("diff --git") || patch.contains("\n@@") {
        let dir = state.home.join("forge");
        let _ = std::fs::create_dir_all(&dir);
        let patch_path = dir.join(format!("{id}.patch"));
        if crate::robust::atomic_write(&patch_path, patch.as_bytes()).is_ok() {
            match run_git(&root, &["rev-parse", "--is-inside-work-tree"]) {
                Ok(_) => {
                    let backup = format!("jarvis/backup-avant-pr-{number}");
                    let _ = run_git(&root, &["branch", &backup]);
                    match run_git(&root, &["apply", "--check", patch_path.to_str().unwrap_or("")]) {
                        Ok(_) => match run_git(&root, &["apply", patch_path.to_str().unwrap_or("")]) {
                            Ok(_) => {
                                applied_ok = true;
                                apply_report = commit_applied_patch(&root, &patch, number, &title, &primary_provider, critic_provider.as_deref(), job_id.as_deref(), &backup, &ci_note);
                            }
                            Err(e) => apply_report = format!("git apply a échoué malgré le check: {e}"),
                        },
                        Err(e) => apply_report = format!("patch non applicable proprement (git apply --check): {}", e.chars().take(240).collect::<String>()),
                    }
                }
                Err(e) => apply_report = format!("dépôt git introuvable, application ignorée: {e}"),
            }
        }
    }

    let conn = state.store.lock();
    ensure_forge_schema(&conn)?;
    if !ci_note.is_empty() && !apply_report.starts_with(&ci_note) {
        apply_report = format!("{ci_note}{apply_report}");
    }
    let mut checks = pr_json(&conn, id)?.get("checks").cloned().unwrap_or(json!({}));
    if let Some(obj) = checks.as_object_mut() {
        obj.insert("apply_report".into(), json!(apply_report));
        obj.insert("merged_by".into(), json!("owner"));
    }
    conn.execute(
        "UPDATE forge_prs SET state='merged', merged_at=?1, checks_json=?2 WHERE id=?3",
        params![now(), serde_json::to_string(&checks).unwrap_or_else(|_| "{}".into()), id],
    )
    .map_err(|e| e.to_string())?;
    if let Some(issue) = &issue_id {
        let _ = conn.execute("UPDATE forge_issues SET state='closed', updated_at=?1 WHERE id=?2", params![now(), issue]);
    }
    if let Some(job) = &job_id {
        let _ = conn.execute("UPDATE night_queue SET status='integrated', updated_at=?1 WHERE id=?2 AND status='validated_awaiting_approval'", params![now(), job]);
    }
    log_activity(&conn, "forge.pr.merge", "owner", &format!("PR #{number} mergée"), &apply_report, "high", "ok", job_id.as_deref());
    drop(conn);
    if applied_ok {
        let st: Arc<AppState> = state.clone();
        let payload = json!({ "pr": id, "number": number, "title": title, "apply_report": apply_report.clone() });
        std::thread::spawn(move || fire_forge_event(&st, "forge:pr_merged", payload));
    }
    Ok(json!({ "ok": true, "merged": id, "apply_report": apply_report }))
}

pub fn pr_close(state: &Arc<AppState>, id: &str) -> Result<Value, String> {
    let conn = state.store.lock();
    ensure_forge_schema(&conn)?;
    conn.execute("UPDATE forge_prs SET state='closed', closed_at=?1 WHERE id=?2 AND state='open'", params![now(), id])
        .map_err(|e| e.to_string())?;
    pr_json(&conn, id)
}

/// Header numbers for the Dépôt page.
pub fn overview(state: &Arc<AppState>) -> Result<Value, String> {
    let root = repo_root(state);
    let (issues_open, prs_open, prs_merged) = {
        let conn = state.store.lock();
        ensure_forge_schema(&conn)?;
        let count = |sql: &str| conn.query_row(sql, [], |r| r.get::<_, i64>(0)).unwrap_or(0);
        (
            count("SELECT COUNT(*) FROM forge_issues WHERE state='open'"),
            count("SELECT COUNT(*) FROM forge_prs WHERE state='open'"),
            count("SELECT COUNT(*) FROM forge_prs WHERE state='merged'"),
        )
    };
    let git_ok = run_git(&root, &["rev-parse", "--is-inside-work-tree"]).is_ok();
    let branch = run_git(&root, &["branch", "--show-current"]).map(|s| s.trim().to_string()).unwrap_or_default();
    let uncommitted = run_git(&root, &["status", "--porcelain"])
        .map(|s| s.lines().filter(|l| !l.trim().is_empty()).count())
        .unwrap_or(0);
    Ok(json!({
        "repo": root.file_name().map(|s| s.to_string_lossy().to_string()).unwrap_or_default(),
        "repo_path": root.to_string_lossy(),
        "git": git_ok,
        "branch": branch,
        "uncommitted_changes": uncommitted,
        "issues_open": issues_open,
        "prs_open": prs_open,
        "prs_merged": prs_merged,
    }))
}

// ─────────────────────────────────────────────────────────────────────────────
// Tauri commands
// ─────────────────────────────────────────────────────────────────────────────

#[tauri::command]
pub fn forge_overview(state: tauri::State<'_, Arc<AppState>>) -> Result<Value, String> {
    overview(state.inner())
}

#[tauri::command]
pub fn forge_tree(state: tauri::State<'_, Arc<AppState>>, path: String) -> Result<Value, String> {
    repo_tree(state.inner(), &path)
}

#[tauri::command]
pub fn forge_file(state: tauri::State<'_, Arc<AppState>>, path: String) -> Result<Value, String> {
    repo_file(state.inner(), &path)
}

#[tauri::command]
pub fn forge_commits(state: tauri::State<'_, Arc<AppState>>) -> Result<Value, String> {
    repo_commits(state.inner())
}

#[tauri::command]
pub fn forge_issues(state: tauri::State<'_, Arc<AppState>>, state_filter: Option<String>) -> Result<Vec<Value>, String> {
    list_issues(state.inner(), state_filter.as_deref())
}

#[tauri::command]
pub fn forge_issue_create(state: tauri::State<'_, Arc<AppState>>, title: String, body: String, labels: Option<Vec<String>>, criteria: Option<Vec<String>>) -> Result<Value, String> {
    create_issue(state.inner(), &title, &body, &labels.unwrap_or_default(), "owner", None, None, &criteria.unwrap_or_default())
}

#[tauri::command]
pub fn forge_issue_criterion(state: tauri::State<'_, Arc<AppState>>, id: String, index: usize, done: bool) -> Result<Value, String> {
    set_issue_criterion(state.inner(), &id, index, done)
}

#[tauri::command]
pub fn forge_issue_close(state: tauri::State<'_, Arc<AppState>>, id: String) -> Result<Value, String> {
    set_issue_state(state.inner(), &id, "closed")
}

#[tauri::command]
pub fn forge_issue_reopen(state: tauri::State<'_, Arc<AppState>>, id: String) -> Result<Value, String> {
    set_issue_state(state.inner(), &id, "open")
}

#[tauri::command]
pub fn forge_issue_to_job(state: tauri::State<'_, Arc<AppState>>, id: String) -> Result<Value, String> {
    issue_to_job(state.inner(), &id)
}

#[tauri::command]
pub fn forge_prs(state: tauri::State<'_, Arc<AppState>>) -> Result<Vec<Value>, String> {
    list_prs(state.inner())
}

#[tauri::command]
pub fn forge_pr_merge(state: tauri::State<'_, Arc<AppState>>, id: String) -> Result<Value, String> {
    pr_merge(state.inner(), &id)
}

#[tauri::command]
pub fn forge_pr_close(state: tauri::State<'_, Arc<AppState>>, id: String) -> Result<Value, String> {
    pr_close(state.inner(), &id)
}

#[tauri::command]
pub fn forge_pr_ci(state: tauri::State<'_, Arc<AppState>>, id: String) -> Result<Value, String> {
    pr_run_ci(state.inner(), &id)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn test_state() -> Arc<AppState> {
        let home = std::env::temp_dir().join(format!("jarvis-forge-{}-{}", std::process::id(), new_id("h")));
        AppState::new(home, Arc::new(|_, _| {})).unwrap()
    }

    #[test]
    fn issue_lifecycle_and_numbering() {
        let state = test_state();
        let a = create_issue(&state, "Bug A", "body", &["night".into()], "owner", None, None, &[]).unwrap();
        let b = create_issue(&state, "Bug B", "", &[], "night-engine", Some("kilo"), None, &[]).unwrap();
        assert_eq!(a.get("number").and_then(|v| v.as_i64()), Some(1));
        assert_eq!(b.get("number").and_then(|v| v.as_i64()), Some(2));
        let id = a.get("id").and_then(|v| v.as_str()).unwrap().to_string();
        assert_eq!(set_issue_state(&state, &id, "closed").unwrap().get("state").and_then(|v| v.as_str()), Some("closed"));
        assert_eq!(set_issue_state(&state, &id, "open").unwrap().get("state").and_then(|v| v.as_str()), Some("open"));
        assert_eq!(list_issues(&state, Some("open")).unwrap().len(), 2);
    }

    #[test]
    fn pr_dedupes_and_merge_transitions_everything() {
        let state = test_state();
        let job = {
            let conn = state.store.lock();
            crate::nightengine::ensure_schema(&conn).unwrap();
            let j = crate::nightengine::enqueue(&conn, "Améliore le parser", "improve_code", "ajouter un garde-fou", 5, None).unwrap();
            conn.execute("UPDATE night_queue SET status='validated_awaiting_approval', validation='cargo-check' WHERE id=?1", params![j.id]).unwrap();
            j
        };
        let pr1 = open_pr_for_job(&state, &job, "pas un diff, juste une idée", "kilo", Some("vireonix")).unwrap();
        let pr2 = open_pr_for_job(&state, &job, "pas un diff, juste une idée", "kilo", Some("vireonix")).unwrap();
        assert_eq!(pr1.get("id"), pr2.get("id"), "one PR per job, ever");
        assert_eq!(pr1.get("state").and_then(|v| v.as_str()), Some("open"));
        let pr_id = pr1.get("id").and_then(|v| v.as_str()).unwrap().to_string();
        let _ = state.set_setting("forge.ci_enabled", "0");
        let merged = pr_merge(&state, &pr_id).unwrap();
        assert!(merged.get("ok").and_then(|v| v.as_bool()).unwrap_or(false));
        assert_eq!(list_prs(&state).unwrap()[0].get("state").and_then(|v| v.as_str()), Some("merged"));
        // Linked issue closed, source job integrated.
        let issues = list_issues(&state, Some("closed")).unwrap();
        assert_eq!(issues.len(), 1);
        let conn = state.store.lock();
        let st: String = conn.query_row("SELECT status FROM night_queue WHERE id=?1", params![job.id], |r| r.get(0)).unwrap();
        assert_eq!(st, "integrated");
    }

    #[test]
    fn tree_jail_refuses_escapes() {
        let state = test_state();
        assert!(repo_tree(&state, "../").is_err());
        assert!(repo_tree(&state, "a/../../b").is_err());
        let t = repo_tree(&state, "").unwrap();
        assert!(t.get("entries").and_then(|v| v.as_array()).is_some());
    }

    #[test]
    fn criteria_roundtrip_and_tick() {
        let state = test_state();
        let a = create_issue(&state, "Contrat", "faire ceci", &[], "owner", None, None, &["premier".into(), "deuxième".into()]).unwrap();
        let id = a.get("id").and_then(|v| v.as_str()).unwrap().to_string();
        let crit = a.get("criteria").and_then(|v| v.as_array()).unwrap();
        assert_eq!(crit.len(), 2);
        assert_eq!(crit[0].get("done").and_then(|v| v.as_bool()), Some(false));
        let ticked = set_issue_criterion(&state, &id, 1, true).unwrap();
        let crit2 = ticked.get("criteria").and_then(|v| v.as_array()).unwrap();
        assert_eq!(crit2[1].get("done").and_then(|v| v.as_bool()), Some(true));
        assert!(set_issue_criterion(&state, &id, 9, true).is_err());
    }

    #[test]
    fn memory_conflict_issue_dedupes() {
        let state = test_state();
        let a = open_issue_for_memory_conflict(&state, 2, 1).unwrap();
        let b = open_issue_for_memory_conflict(&state, 5, 3).unwrap();
        assert_eq!(a.get("id"), b.get("id"));
        assert_eq!(a.get("author").and_then(|v| v.as_str()), Some("memory-graph"));
    }

    fn git_ok(dir: &Path, args: &[&str]) {
        let out = std::process::Command::new("git").arg("-C").arg(dir).args(args).output().unwrap();
        assert!(out.status.success(), "git {:?}: {}", args, String::from_utf8_lossy(&out.stderr));
    }

    #[test]
    fn merge_commits_patch_with_trailer() {
        let state = test_state();
        let root = state.workspace();
        std::fs::create_dir_all(&root).unwrap();
        git_ok(&root, &["init", "-b", "main"]);
        git_ok(&root, &["config", "user.email", "test@local"]);
        git_ok(&root, &["config", "user.name", "Test"]);
        std::fs::write(root.join("a.txt"), "hello\n").unwrap();
        git_ok(&root, &["add", "-A"]);
        git_ok(&root, &["commit", "-m", "initial"]);
        let _ = state.set_setting("forge.ci_enabled", "0");
        let job = {
            let conn = state.store.lock();
            crate::nightengine::ensure_schema(&conn).unwrap();
            crate::nightengine::enqueue(&conn, "Ajoute world", "improve_code", "objectif", 5, None).unwrap()
        };
        let patch = "diff --git a/a.txt b/a.txt\n--- a/a.txt\n+++ b/a.txt\n@@ -1 +1,2 @@\n hello\n+world\n";
        let pr = open_pr_for_job(&state, &job, patch, "kilo", Some("vireonix")).unwrap();
        let pr_id = pr.get("id").and_then(|v| v.as_str()).unwrap().to_string();
        let merged = pr_merge(&state, &pr_id).unwrap();
        let report = merged.get("apply_report").and_then(|v| v.as_str()).unwrap_or("");
        assert!(report.contains("commité"), "report: {report}");
        let log = std::process::Command::new("git").arg("-C").arg(&root).args(["log", "-1", "--format=%B"]).output().unwrap();
        let body = String::from_utf8_lossy(&log.stdout);
        assert!(body.contains("Jarvis-PR:"), "commit body: {body}");
        assert!(body.contains("kilo relu par vireonix"), "commit body: {body}");
        assert_eq!(std::fs::read_to_string(root.join("a.txt")).unwrap(), "hello\nworld\n");
    }

    #[test]
    fn ci_gate_refuses_red_merge() {
        let state = test_state();
        let _ = state.set_setting("forge.ci_enabled", "1");
        let _ = state.set_setting("forge.ci_command", "exit 3");
        let job = {
            let conn = state.store.lock();
            crate::nightengine::ensure_schema(&conn).unwrap();
            crate::nightengine::enqueue(&conn, "Travail rouge", "improve_code", "objectif", 5, None).unwrap()
        };
        let pr = open_pr_for_job(&state, &job, "pas un diff", "kilo", None).unwrap();
        let pr_id = pr.get("id").and_then(|v| v.as_str()).unwrap().to_string();
        let err = pr_merge(&state, &pr_id).unwrap_err();
        assert!(err.contains("CI locale rouge"), "err: {err}");
        let prs = list_prs(&state).unwrap();
        assert_eq!(prs[0].get("state").and_then(|v| v.as_str()), Some("open"));
        assert_eq!(
            prs[0].get("checks").and_then(|c| c.get("ci")).and_then(|ci| ci.get("passed")).and_then(|v| v.as_bool()),
            Some(false)
        );
    }

    #[test]
    fn overview_reports_branch_and_counts() {
        let state = test_state();
        let ov = overview(&state).unwrap();
        assert!(ov.get("branch").and_then(|v| v.as_str()).is_some());
        assert!(ov.get("uncommitted_changes").and_then(|v| v.as_u64()).is_some());
        assert_eq!(ov.get("git").and_then(|v| v.as_bool()), Some(false));
    }
}
