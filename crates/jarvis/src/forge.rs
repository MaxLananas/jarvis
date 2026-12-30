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
use std::collections::HashMap;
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
        CREATE INDEX IF NOT EXISTS forge_prs_state ON forge_prs(state, number);
        CREATE TABLE IF NOT EXISTS forge_ci_history(
            paths_json TEXT NOT NULL DEFAULT '[]',
            failed_filters TEXT NOT NULL DEFAULT '',
            at INTEGER NOT NULL
        );
        CREATE TABLE IF NOT EXISTS forge_comments(
            id TEXT PRIMARY KEY,
            kind TEXT NOT NULL,
            target_id TEXT NOT NULL,
            author TEXT NOT NULL DEFAULT 'owner',
            body TEXT NOT NULL,
            created_at INTEGER NOT NULL
        );
        CREATE INDEX IF NOT EXISTS forge_comments_target ON forge_comments(kind, target_id, created_at);
        CREATE TABLE IF NOT EXISTS forge_reviews(
            id TEXT PRIMARY KEY,
            pr_id TEXT NOT NULL,
            reviewer TEXT NOT NULL DEFAULT 'owner',
            state TEXT NOT NULL,
            body TEXT NOT NULL DEFAULT '',
            created_at INTEGER NOT NULL
        );
        CREATE INDEX IF NOT EXISTS forge_reviews_pr ON forge_reviews(pr_id, created_at);
        CREATE TABLE IF NOT EXISTS forge_queue(
            pr_id TEXT PRIMARY KEY,
            created_at INTEGER NOT NULL
        );",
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
    // fingerprint (anti-spam dedupe) — colonnes ajoutées après la 1re version.
    for table in ["forge_issues", "forge_prs"] {
        let has_fp: bool = conn
            .query_row(
                &format!("SELECT COUNT(*) FROM pragma_table_info('{table}') WHERE name='fingerprint'"),
                [],
                |r| r.get::<_, i64>(0),
            )
            .map(|n| n > 0)
            .unwrap_or(false);
        if !has_fp {
            conn.execute(
                &format!("ALTER TABLE {table} ADD COLUMN fingerprint TEXT NOT NULL DEFAULT ''"),
                [],
            )
            .map_err(|e| e.to_string())?;
        }
    }
    conn.execute_batch(
        "CREATE INDEX IF NOT EXISTS forge_issues_fp ON forge_issues(fingerprint, state);
         CREATE INDEX IF NOT EXISTS forge_prs_fp ON forge_prs(fingerprint, state);",
    )
    .map_err(|e| e.to_string())?;
    Ok(())
}

fn next_number(conn: &Connection, table: &str) -> i64 {
    // table name is an internal constant at both call sites, never user input.
    let sql = format!("SELECT COALESCE(MAX(number),0)+1 FROM {table}");
    conn.query_row(&sql, [], |r| r.get::<_, i64>(0)).unwrap_or(1)
}

/// Max forge artifacts (issues + PRs) the night engine may open per hour.
const NIGHT_FORGE_HOURLY_CAP: i64 = 25;

/// Stable anti-spam fingerprint: normalized title (lowercase, collapsed
/// whitespace, trailing punctuation dropped) hashed. Two night-engine
/// proposals for the same work must collide on purpose.
fn fingerprint_of(title: &str) -> String {
    let normalized: String = title
        .to_lowercase()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ");
    let normalized = normalized.trim_end_matches(['.', ':', '!', '?', ',']).trim();
    let mut h = std::collections::hash_map::DefaultHasher::new();
    std::hash::Hash::hash(&normalized, &mut h);
    format!("{:016x}", std::hash::Hasher::finish(&h))
}

fn night_forge_recent_count(conn: &Connection) -> i64 {
    let since = now() - 3_600_000;
    let issues: i64 = conn
        .query_row(
            "SELECT COUNT(*) FROM forge_issues WHERE author='night-engine' AND created_at>?1",
            params![since],
            |r| r.get(0),
        )
        .unwrap_or(0);
    let prs: i64 = conn
        .query_row("SELECT COUNT(*) FROM forge_prs WHERE created_at>?1", params![since], |r| r.get(0))
        .unwrap_or(0);
    issues + prs
}

// ─────────────────────────────────────────────────────────────────────────────
// Repo root & jail
// ─────────────────────────────────────────────────────────────────────────────

/// The browsable repo: `my-jarvis.repo` setting when set, else the Jarvis workspace.
/// NOTE: `setting()` locks the store internally — call this BEFORE taking a store guard.
pub fn repo_root(state: &Arc<AppState>) -> PathBuf {
    if let Some(p) = state.repo_setting() {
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

pub(crate) fn run_git(root: &Path, args: &[&str]) -> Result<String, String> {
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

fn parse_hunk_header(line: &str) -> (i64, i64, i64, i64) {
    fn part(s: &str, sign: char) -> (i64, i64) {
        let s = s.trim_start_matches(sign);
        match s.split_once(',') {
            Some((a, b)) => (a.parse().unwrap_or(0), b.parse().unwrap_or(1)),
            None => (s.parse().unwrap_or(0), 1),
        }
    }
    let nums: Vec<&str> = line.split_whitespace().collect();
    let o = nums.get(1).map(|s| part(s, '-')).unwrap_or((0, 1));
    let n = nums.get(2).map(|s| part(s, '+')).unwrap_or((0, 1));
    (o.0, o.1, n.0, n.1)
}

/// Parse a unified diff into structured files/hunks/lines (pure, testable).
/// Line numbers are reconstructed from hunk headers — GitHub-grade rendering
/// without ever handing raw patch text to the UI as the only view.
pub fn parse_unified_diff(patch: &str) -> Vec<Value> {
    let mut files: Vec<Value> = Vec::new();
    let mut cur_old = 0i64;
    let mut cur_new = 0i64;
    for line in patch.lines() {
        if let Some(rest) = line.strip_prefix("diff --git ") {
            let (old_p, new_p) = match rest.rsplit_once(" b/") {
                Some((a, b)) => (a.trim_start_matches("a/").to_string(), b.to_string()),
                None => (rest.to_string(), rest.to_string()),
            };
            files.push(json!({"path": new_p, "old_path": old_p, "additions": 0, "deletions": 0, "binary": false, "hunks": []}));
            continue;
        }
        if line.starts_with("Binary files ") || line.starts_with("GIT binary patch") {
            if let Some(last) = files.last_mut() {
                last["binary"] = json!(true);
            }
            continue;
        }
        if line.starts_with("@@") {
            let (os, ol, ns, nl) = parse_hunk_header(line);
            cur_old = os;
            cur_new = ns;
            if files.is_empty() {
                files.push(json!({"path": "", "old_path": "", "additions": 0, "deletions": 0, "binary": false, "hunks": []}));
            }
            if let Some(f) = files.last_mut() {
                f["hunks"].as_array_mut().unwrap().push(json!({
                    "header": line, "old_start": os, "old_lines": ol, "new_start": ns, "new_lines": nl, "lines": []
                }));
            }
            continue;
        }
        let in_hunk = files
            .last()
            .and_then(|f| f["hunks"].as_array())
            .map(|h| !h.is_empty())
            .unwrap_or(false);
        if !in_hunk {
            if let Some(rest) = line.strip_prefix("+++ ") {
                let p = rest.trim().trim_start_matches("b/").trim_start_matches("a/").to_string();
                if files.is_empty() {
                    files.push(json!({"path": p.clone(), "old_path": p, "additions": 0, "deletions": 0, "binary": false, "hunks": []}));
                } else if files.last().unwrap()["path"].as_str() == Some("") {
                    files.last_mut().unwrap()["path"] = json!(p.clone());
                    files.last_mut().unwrap()["old_path"] = json!(p);
                }
            }
            continue;
        }
        let file = files.last_mut().unwrap();
        let hunks = file["hunks"].as_array_mut().unwrap();
        let hunk = hunks.last_mut().unwrap();
        let lines = hunk["lines"].as_array_mut().unwrap();
        if let Some(text) = line.strip_prefix('+') {
            lines.push(json!({"kind": "+", "text": text, "old_no": Value::Null, "new_no": cur_new}));
            cur_new += 1;
            let a = file["additions"].as_i64().unwrap_or(0) + 1;
            file["additions"] = json!(a);
        } else if let Some(text) = line.strip_prefix('-') {
            lines.push(json!({"kind": "-", "text": text, "old_no": cur_old, "new_no": Value::Null}));
            cur_old += 1;
            let d = file["deletions"].as_i64().unwrap_or(0) + 1;
            file["deletions"] = json!(d);
        } else if let Some(text) = line.strip_prefix(' ') {
            lines.push(json!({"kind": " ", "text": text, "old_no": cur_old, "new_no": cur_new}));
            cur_old += 1;
            cur_new += 1;
        } else if line.starts_with('\\') {
            lines.push(json!({"kind": "\\", "text": line, "old_no": Value::Null, "new_no": Value::Null}));
        }
    }
    files
}

fn diff_totals(files: &[Value]) -> (i64, i64) {
    files.iter().fold((0i64, 0i64), |(a, d), f| {
        (
            a + f["additions"].as_i64().unwrap_or(0),
            d + f["deletions"].as_i64().unwrap_or(0),
        )
    })
}

fn short_of(hash: &str) -> String {
    hash.chars().take(7).collect()
}

fn parse_numstat_lines(raw: &str) -> Vec<Value> {
    let mut out = Vec::new();
    for line in raw.lines() {
        if line.trim().is_empty() {
            continue;
        }
        let parts: Vec<&str> = line.split('\t').collect();
        if parts.len() < 3 {
            continue;
        }
        let binary = parts[0] == "-";
        let path_raw = parts[2..].join("\t");
        let (path, old_path) = match path_raw.split_once(" => ") {
            Some((o, n)) if !o.contains('{') => (n.to_string(), json!(o)),
            _ => (path_raw.clone(), Value::Null),
        };
        out.push(json!({
            "path": path,
            "old_path": old_path,
            "additions": if binary { 0 } else { parts[0].parse::<i64>().unwrap_or(0) },
            "deletions": if binary { 0 } else { parts[1].parse::<i64>().unwrap_or(0) },
            "binary": binary,
        }));
    }
    out
}

/// Rich commit list: parents, refs (branches/tags/HEAD), per-commit numstat,
/// optional branch/grep/author filters. The old 5-field listing is kept as a
/// compatible wrapper (`repo_commits`) for existing callers.
pub fn repo_commits_ext(
    state: &Arc<AppState>,
    query: Option<&str>,
    author: Option<&str>,
    branch: Option<&str>,
    limit: usize,
) -> Result<Value, String> {
    let root = repo_root(state);
    let repo_name = root.file_name().map(|s| s.to_string_lossy().to_string()).unwrap_or_default();
    let limit = limit.clamp(1, 200);

    let mut filters: Vec<String> = Vec::new();
    if let Some(b) = branch.filter(|s| !s.trim().is_empty()) {
        filters.push(b.trim().to_string());
    }
    if let Some(q) = query.filter(|s| !s.trim().is_empty()) {
        filters.push("--grep".into());
        filters.push(q.trim().to_string());
        filters.push("-i".into());
    }
    if let Some(a) = author.filter(|s| !s.trim().is_empty()) {
        filters.push(format!("--author={}", a.trim()));
    }
    let with_filters = |head: &[&str], filters: &[String]| -> Vec<String> {
        let mut v: Vec<String> = head.iter().map(|s| s.to_string()).collect();
        v.extend(filters.iter().cloned());
        v.push("-n".into());
        v.push(limit.to_string());
        v
    };

    let log_args = with_filters(
        &["log", "--pretty=format:%H%x1f%h%x1f%P%x1f%an%x1f%ae%x1f%at%x1f%s%x1f%D%x1e"],
        &filters,
    );
    let log_refs: Vec<&str> = log_args.iter().map(|s| s.as_str()).collect();
    let log = run_git(&root, &log_refs);

    // numstat pass, keyed by full hash: \x1eHASH then "a<tab>d<tab>path" lines.
    let mut stats: HashMap<String, (i64, i64, i64)> = HashMap::new();
    let ns_args = with_filters(&["log", "--numstat", "--pretty=format:%x1e%H"], &filters);
    let ns_refs: Vec<&str> = ns_args.iter().map(|s| s.as_str()).collect();
    if let Ok(raw) = run_git(&root, &ns_refs) {
        for chunk in raw.split('\u{1e}') {
            let mut lines = chunk.lines();
            let Some(hash_line) = lines.next() else { continue };
            let hash = hash_line.trim().to_string();
            if hash.is_empty() {
                continue;
            }
            let files = parse_numstat_lines(&lines.collect::<Vec<_>>().join("\n"));
            let (mut a, mut d) = (0i64, 0i64);
            for f in &files {
                a += f["additions"].as_i64().unwrap_or(0);
                d += f["deletions"].as_i64().unwrap_or(0);
            }
            stats.insert(hash, (a, d, files.len() as i64));
        }
    }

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
                    if f.len() < 8 {
                        return None;
                    }
                    let parents: Vec<String> = f[2].split_whitespace().map(|s| s.to_string()).collect();
                    let mut refs: Vec<Value> = Vec::new();
                    for deco in f[7].split(", ") {
                        let deco = deco.trim();
                        if deco.is_empty() {
                            continue;
                        }
                        if let Some(t) = deco.strip_prefix("tag: ") {
                            refs.push(json!({"kind": "tag", "name": t}));
                        } else if let Some(b) = deco.strip_prefix("HEAD -> ") {
                            refs.push(json!({"kind": "branch", "name": b, "head": true}));
                        } else if deco == "HEAD" {
                            refs.push(json!({"kind": "head", "name": "HEAD", "head": true}));
                        } else {
                            refs.push(json!({"kind": "remote", "name": deco}));
                        }
                    }
                    let (adds, dels, nfiles) = stats.get(f[0]).copied().unwrap_or((0, 0, 0));
                    Some(json!({
                        "hash": f[0], "short": f[1], "parents": parents,
                        "author": f[3], "email": f[4],
                        "at": f[5].parse::<i64>().unwrap_or(0) * 1000,
                        "subject": f[6], "refs": refs,
                        "additions": adds, "deletions": dels, "files_changed": nfiles,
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

pub fn repo_commits(state: &Arc<AppState>) -> Result<Value, String> {
    repo_commits_ext(state, None, None, None, 40)
}

/// One commit, precisely: meta, body, parents, per-file numstat, structured
/// diff (capped), tags pointing here, branches containing it.
pub fn commit_detail(state: &Arc<AppState>, hash: &str) -> Result<Value, String> {
    let hash = hash.trim();
    if hash.len() < 7 || hash.len() > 40 || !hash.chars().all(|c| c.is_ascii_hexdigit()) {
        return Err(format!("hash invalide: {hash}"));
    }
    let root = repo_root(state);
    let meta = run_git(&root, &["show", "-s", "--format=%H%x1f%h%x1f%P%x1f%an%x1f%ae%x1f%at%x1f%s", hash])?;
    let f: Vec<&str> = meta.trim().split('\u{1f}').collect();
    if f.len() < 7 {
        return Err(format!("commit introuvable: {hash}"));
    }
    let body = run_git(&root, &["show", "-s", "--format=%b", hash]).unwrap_or_default();
    let numstat = run_git(&root, &["show", "--format=", "--numstat", hash]).unwrap_or_default();
    let files = parse_numstat_lines(&numstat);
    let (additions, deletions) = diff_totals(&files);
    let raw_diff = run_git(&root, &["show", "--format=", hash]).unwrap_or_default();
    let char_count = raw_diff.chars().count();
    let (diff_text, truncated) = if char_count > 600_000 {
        (raw_diff.chars().take(600_000).collect::<String>(), true)
    } else {
        (raw_diff, false)
    };
    let diff = parse_unified_diff(&diff_text);
    let tags_here: Vec<String> = repo_tags(state)
        .unwrap_or_default()
        .iter()
        .filter(|t| t["commit"].as_str() == Some(f[0]))
        .filter_map(|t| t["name"].as_str().map(|s| s.to_string()))
        .collect();
    let branches_here: Vec<String> = run_git(&root, &["branch", "--contains", hash])
        .map(|s| {
            s.lines()
                .map(|l| l.trim().trim_start_matches('*').trim().to_string())
                .filter(|l| !l.is_empty())
                .collect()
        })
        .unwrap_or_default();
    Ok(json!({
        "hash": f[0], "short": f[1],
        "parents": f[2].split_whitespace().collect::<Vec<_>>(),
        "author": f[3], "email": f[4],
        "at": f[5].parse::<i64>().unwrap_or(0) * 1000,
        "subject": f[6], "body": body.trim(),
        "files": files, "additions": additions, "deletions": deletions,
        "diff": diff, "truncated": truncated,
        "tags": tags_here, "branches": branches_here,
    }))
}

fn valid_ref_name(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= 128
        && name.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-' | '/'))
        && !name.starts_with('-')
        && !name.starts_with('/')
        && !name.ends_with('/')
        && !name.ends_with('.')
        && !name.contains("..")
        && !name.contains("//")
}

/// All tags, newest first: name, annotated/lightweight, target commit, date.
pub fn repo_tags(state: &Arc<AppState>) -> Result<Vec<Value>, String> {
    let root = repo_root(state);
    let raw = run_git(
        &root,
        &["tag", "--list", "--sort=-creatordate", "--format=%(refname:short)%09%(objecttype)%09%(objectname)%09%(*objectname)%09%(creatordate:unix)%09%(subject)"],
    );
    match raw {
        Ok(raw) => Ok(raw
            .lines()
            .filter(|l| !l.trim().is_empty())
            .map(|line| {
                let f: Vec<&str> = line.split('\t').collect();
                let get = |i: usize| f.get(i).copied().unwrap_or("");
                let deref = get(3);
                let commit = if deref.is_empty() { get(2) } else { deref };
                json!({
                    "name": get(0),
                    "annotated": get(1) == "tag",
                    "commit": commit,
                    "short": short_of(commit),
                    "at": get(4).parse::<i64>().unwrap_or(0) * 1000,
                    "subject": f.get(5..).map(|r| r.join("\t")).unwrap_or_default(),
                })
            })
            .collect()),
        Err(_) => Ok(Vec::new()),
    }
}

pub fn create_tag(state: &Arc<AppState>, name: &str, target: Option<&str>) -> Result<Value, String> {
    let name = name.trim();
    if !valid_ref_name(name) {
        return Err(format!("nom de tag invalide: {name}"));
    }
    let root = repo_root(state);
    let mut args: Vec<&str> = vec!["tag", name];
    let target = target.map(|t| t.trim()).filter(|t| !t.is_empty());
    if let Some(t) = target {
        let ok_hex = t.len() >= 7 && t.len() <= 40 && t.chars().all(|c| c.is_ascii_hexdigit());
        if !ok_hex && !valid_ref_name(t) {
            return Err(format!("cible invalide: {t}"));
        }
        args.push(t);
    }
    run_git(&root, &args)?;
    repo_tags(state)?
        .into_iter()
        .find(|t| t["name"].as_str() == Some(name))
        .ok_or_else(|| "tag créé mais introuvable".to_string())
}

pub fn delete_tag(state: &Arc<AppState>, name: &str) -> Result<Value, String> {
    let name = name.trim();
    if !valid_ref_name(name) {
        return Err(format!("nom de tag invalide: {name}"));
    }
    let root = repo_root(state);
    run_git(&root, &["tag", "-d", name])?;
    Ok(json!({"deleted": name}))
}

/// All local branches with upstream + ahead/behind counts.
pub fn repo_branches(state: &Arc<AppState>) -> Result<Vec<Value>, String> {
    let root = repo_root(state);
    let raw = run_git(
        &root,
        &["branch", "--format=%(refname:short)%09%(upstream:short)%09%(HEAD)%09%(objectname)%09%(creatordate:unix)%09%(subject)"],
    );
    let raw = match raw {
        Ok(r) => r,
        Err(_) => return Ok(Vec::new()),
    };
    let mut out = Vec::new();
    for line in raw.lines().filter(|l| !l.trim().is_empty()) {
        let f: Vec<&str> = line.split('\t').collect();
        let get = |i: usize| f.get(i).copied().unwrap_or("");
        let (mut ahead, mut behind) = (0i64, 0i64);
        if !get(1).is_empty() {
            let range = format!("{}...{}", get(0), get(1));
            if let Ok(counts) = run_git(&root, &["rev-list", "--left-right", "--count", &range]) {
                let p: Vec<&str> = counts.split_whitespace().collect();
                ahead = p.first().and_then(|s| s.parse().ok()).unwrap_or(0);
                behind = p.get(1).and_then(|s| s.parse().ok()).unwrap_or(0);
            }
        }
        out.push(json!({
            "name": get(0),
            "upstream": if get(1).is_empty() { Value::Null } else { json!(get(1)) },
            "current": get(2) == "*",
            "hash": get(3), "short": short_of(get(3)),
            "at": get(4).parse::<i64>().unwrap_or(0) * 1000,
            "subject": f.get(5..).map(|r| r.join("\t")).unwrap_or_default(),
            "ahead": ahead, "behind": behind,
        }));
    }
    Ok(out)
}

/// Structured diff of a stored PR patch.
static DIFF_CACHE: std::sync::OnceLock<std::sync::Mutex<HashMap<String, (String, Value)>>> = std::sync::OnceLock::new();

fn diff_cache_lookup(id: &str, fp: &str) -> Option<Value> {
    let map = DIFF_CACHE.get_or_init(|| std::sync::Mutex::new(HashMap::new()));
    let guard = map.lock().unwrap_or_else(|p| p.into_inner());
    guard.get(id).filter(|(stored, _)| stored == fp).map(|(_, v)| v.clone())
}

fn diff_cache_store(id: &str, fp: &str, v: &Value) {
    let map = DIFF_CACHE.get_or_init(|| std::sync::Mutex::new(HashMap::new()));
    let mut guard = map.lock().unwrap_or_else(|p| p.into_inner());
    if guard.len() > 64 {
        guard.clear();
    }
    guard.insert(id.to_string(), (fp.to_string(), v.clone()));
}

pub fn pr_diff(state: &Arc<AppState>, id: &str) -> Result<Value, String> {
    let (patch, number) = {
        let conn = state.store.lock();
        ensure_forge_schema(&conn)?;
        let pr = pr_json(&conn, id)?;
        (
            pr.get("patch").and_then(|v| v.as_str()).unwrap_or("").to_string(),
            pr.get("number").and_then(|v| v.as_i64()).unwrap_or(0),
        )
    };
    let fp = fingerprint_of(&patch);
    if let Some(cached) = diff_cache_lookup(id, &fp) {
        return Ok(cached);
    }
    let files = parse_unified_diff(&patch);
    let (additions, deletions) = diff_totals(&files);
    let out = json!({
        "id": id, "number": number, "files": files,
        "additions": additions, "deletions": deletions,
        "truncated": patch.chars().count() > 600_000,
    });
    diff_cache_store(id, &fp, &out);
    Ok(out)
}

/// Working-tree status (porcelain) merged with `diff HEAD --numstat`:
/// every uncommitted file with its exact status and +/- counts.
pub fn worktree_status(state: &Arc<AppState>) -> Result<Value, String> {
    let root = repo_root(state);
    let porcelain = match run_git(&root, &["status", "--porcelain"]) {
        Ok(s) => s,
        Err(e) => {
            return Ok(json!({
                "files": [], "total": 0, "additions": 0, "deletions": 0,
                "counts": {}, "note": format!("pas un dépôt git (ou git absent): {e}"),
            }))
        }
    };
    let mut num: HashMap<String, (i64, i64)> = HashMap::new();
    let mut tot_a = 0i64;
    let mut tot_d = 0i64;
    if let Ok(raw) = run_git(&root, &["diff", "HEAD", "--numstat"]) {
        for f in parse_numstat_lines(&raw) {
            let a = f["additions"].as_i64().unwrap_or(0);
            let d = f["deletions"].as_i64().unwrap_or(0);
            tot_a += a;
            tot_d += d;
            if let Some(p) = f["path"].as_str() {
                num.insert(p.to_string(), (a, d));
            }
            if let Some(o) = f["old_path"].as_str() {
                num.insert(o.to_string(), (a, d));
            }
        }
    }
    let mut files: Vec<Value> = Vec::new();
    let mut counts: HashMap<String, i64> = HashMap::new();
    for line in porcelain.lines() {
        if line.len() < 4 {
            continue;
        }
        let code = &line[0..2];
        let rest = &line[3..]; // porcelain v1: XY + espace + chemin
        let (path, old_path): (String, Option<String>) = match rest.split_once(" -> ") {
            Some((o, n)) => (n.to_string(), Some(o.to_string())),
            None => (rest.to_string(), None),
        };
        let primary = code.chars().find(|c| *c != ' ').unwrap_or(' ');
        let status = match primary {
            '?' => "untracked",
            'A' => "added",
            'D' => "deleted",
            'R' | 'C' => "renamed",
            _ => "modified",
        };
        *counts.entry(status.to_string()).or_insert(0) += 1;
        let (adds, dels) = num
            .get(&path)
            .or_else(|| old_path.as_ref().and_then(|o| num.get(o)))
            .copied()
            .unwrap_or((-1, -1));
        files.push(json!({
            "path": path,
            "old_path": old_path,
            "status": status,
            "code": code,
            "staged": code.starts_with(|c: char| c != ' ' && c != '?'),
            "unstaged": code.chars().nth(1).map(|c| c != ' ').unwrap_or(false),
            "additions": if adds < 0 { Value::Null } else { json!(adds) },
            "deletions": if dels < 0 { Value::Null } else { json!(dels) },
        }));
    }
    Ok(json!({
        "files": files,
        "total": files.len(),
        "additions": tot_a,
        "deletions": tot_d,
        "counts": counts,
    }))
}

/// Structured diff of one uncommitted file (`git diff HEAD -- <path>`);
/// untracked files fall back to a text preview.
pub fn worktree_file_diff(state: &Arc<AppState>, rel: &str) -> Result<Value, String> {
    let root = repo_root(state);
    let path = jail(&root, rel)?; // validation only; diff goes through git with `--`
    let diff_text = run_git(&root, &["diff", "HEAD", "--", rel]).unwrap_or_default();
    if diff_text.trim().is_empty() {
        if path.exists() && path.is_file() {
            let text = std::fs::read_to_string(&path).unwrap_or_default();
            let preview: String = text.chars().take(20_000).collect();
            return Ok(json!({
                "path": rel, "untracked": true, "empty": false,
                "text": preview, "text_truncated": text.chars().count() > 20_000, "files": [],
            }));
        }
        return Ok(json!({"path": rel, "untracked": false, "empty": true, "files": []}));
    }
    let files = parse_unified_diff(&diff_text);
    let (additions, deletions) = diff_totals(&files);
    Ok(json!({
        "path": rel, "untracked": false, "empty": false, "files": files,
        "additions": additions, "deletions": deletions,
    }))
}

/// Per-line blame via `git blame --line-porcelain` (capped at 1000 lines).
pub fn file_blame(state: &Arc<AppState>, rel: &str) -> Result<Value, String> {
    let root = repo_root(state);
    let _ = jail(&root, rel)?;
    let raw = run_git(&root, &["blame", "--line-porcelain", "--", rel])?;
    let mut out: Vec<Value> = Vec::new();
    let (mut hash, mut author, mut at, mut summary, mut final_no) = (String::new(), String::new(), 0i64, String::new(), 0i64);
    for line in raw.lines() {
        let parts: Vec<&str> = line.split_whitespace().collect();
        if parts.len() == 4 && parts[0].len() == 40 && parts[0].chars().all(|c| c.is_ascii_hexdigit()) {
            if let (Ok(_), Ok(fin)) = (parts[1].parse::<i64>(), parts[2].parse::<i64>()) {
                hash = parts[0].to_string();
                final_no = fin;
                author.clear();
                summary.clear();
                at = 0;
                continue;
            }
        }
        if let Some(v) = line.strip_prefix("author ") {
            author = v.to_string();
        } else if let Some(v) = line.strip_prefix("author-time ") {
            at = v.parse::<i64>().unwrap_or(0) * 1000;
        } else if let Some(v) = line.strip_prefix("summary ") {
            summary = v.to_string();
        } else if let Some(text) = line.strip_prefix('\t') {
            out.push(json!({
                "line": final_no,
                "hash": hash.clone(),
                "short": short_of(&hash),
                "author": author.clone(),
                "at": at,
                "summary": summary.clone(),
                "text": text,
            }));
            if out.len() >= 1000 {
                break;
            }
        }
    }
    Ok(json!({"path": rel, "lines": out}))
}

// ─────────────────────────────────────────────────────────────────────────────
// Issues
// ─────────────────────────────────────────────────────────────────────────────

fn issue_json(conn: &Connection, id: &str) -> Result<Value, String> {
    conn.query_row("SELECT id,number,title,body,state,labels,author,provider,job_id,created_at,updated_at,criteria,fingerprint FROM forge_issues WHERE id=?1",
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
                "fingerprint": r.get::<_, String>(12)?,
            }))
        })
        .map_err(|e| e.to_string())
}

pub fn create_issue(state: &Arc<AppState>, title: &str, body: &str, labels: &[String], author: &str, provider: Option<&str>, job_id: Option<&str>, criteria: &[String]) -> Result<Value, String> {
    let criteria_json = Value::Array(criteria.iter().map(|t| json!({ "text": t, "done": false })).collect());
    let out = {
        let conn = state.store.lock();
        ensure_forge_schema(&conn)?;
        let fp = fingerprint_of(title);
        if author == "night-engine" {
            // Anti-spam (rework 2026-12-29): same normalized title already open =>
            // return it instead of spawning a duplicate; hourly fuse refuses floods
            // even if every upstream brake fails at once.
            if let Ok(existing) = conn.query_row(
                "SELECT id FROM forge_issues WHERE fingerprint=?1 AND author='night-engine' AND state='open' ORDER BY created_at DESC LIMIT 1",
                params![fp],
                |r| r.get::<_, String>(0),
            ) {
                return issue_json(&conn, &existing);
            }
            if night_forge_recent_count(&conn) >= NIGHT_FORGE_HOURLY_CAP {
                return Err(format!(
                    "forge refusé : fusible anti-spam ({NIGHT_FORGE_HOURLY_CAP} créations de nuit/heure atteintes)"
                ));
            }
        }
        let id = new_id("iss");
        let ts = now();
        conn.execute(
            "INSERT INTO forge_issues(id,number,title,body,state,labels,author,provider,job_id,created_at,updated_at,criteria,fingerprint) VALUES(?1,?2,?3,?4,'open',?5,?6,?7,?8,?9,?9,?10,?11)",
            params![id, next_number(&conn, "forge_issues"), title, body, serde_json::to_string(&labels).unwrap_or_else(|_| "[]".into()), author, provider, job_id, ts, criteria_json.to_string(), fp],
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
    let (sql, filter): (&str, Option<String>) = match state_filter {
        Some(s) => (
            "SELECT id FROM forge_issues WHERE state=?1 ORDER BY number DESC LIMIT 200",
            Some(s.to_string()),
        ),
        None => ("SELECT id FROM forge_issues ORDER BY number DESC LIMIT 200", None),
    };
    let ids: Vec<String> = {
        let mut stmt = conn.prepare(sql).map_err(|e| e.to_string())?;
        let mut rows: Vec<String> = Vec::new();
        if let Some(s) = &filter {
            let mut mapped = stmt
                .query_map(params![s], |r| r.get::<_, String>(0))
                .map_err(|e| e.to_string())?;
            for row in &mut mapped {
                rows.push(row.map_err(|e| e.to_string())?);
            }
        } else {
            let mut mapped = stmt
                .query_map([], |r| r.get::<_, String>(0))
                .map_err(|e| e.to_string())?;
            for row in &mut mapped {
                rows.push(row.map_err(|e| e.to_string())?);
            }
        }
        rows
    };
    let mut out = Vec::new();
    for id in ids {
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
        // Idempotence: un second clic ne doit pas spawner un second job tant que
        // le premier est encore actif (queued/running/validé en attente).
        if let Some(prev) = iss.get("job_id").and_then(|v| v.as_str()).filter(|s| !s.is_empty()) {
            let prev_status: Option<String> = conn
                .query_row("SELECT status FROM night_queue WHERE id=?1", params![prev], |r| r.get(0))
                .ok();
            if matches!(
                prev_status.as_deref(),
                Some("queued" | "running" | "interrupted" | "validated_awaiting_approval")
            ) {
                return Err(format!("issue déjà confiée au moteur (job {prev}, statut {})", prev_status.as_deref().unwrap_or("?")));
            }
        }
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
    let v: Value = conn.query_row("SELECT id,number,issue_id,job_id,title,body,branch,state,patch,primary_provider,critic_provider,verification,checks_json,created_at,merged_at,closed_at FROM forge_prs WHERE id=?1",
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
        .map_err(|e| e.to_string())?;
    // Bidirectional revert links (#52): the revert PR carries
    // checks.revert_of; the original finds its reverters by the reverse scan.
    let number = v.get("number").and_then(|x| x.as_i64()).unwrap_or(0);
    let reverts_number = v.get("checks").and_then(|c| c.get("revert_of")).and_then(|x| x.as_i64());
    let mut reverted_by: Vec<i64> = Vec::new();
    if let Ok(mut stmt) = conn.prepare(
        "SELECT number FROM forge_prs WHERE CAST(json_extract(checks_json,'$.revert_of') AS INTEGER) = ?1 ORDER BY number",
    ) {
        if let Ok(rows) = stmt.query_map(params![number], |r| r.get::<_, i64>(0)) {
            reverted_by = rows.flatten().collect();
        }
    }
    let mut v = v;
    if let Some(obj) = v.as_object_mut() {
        obj.insert("reverts_number".into(), json!(reverts_number));
        obj.insert("reverted_by".into(), json!(reverted_by));
    }
    Ok(v)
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


/// Keyset pagination over PRs (#96): cursor = (number, id) of the last row of
/// the previous page — stable under concurrent inserts, unlike OFFSET.
#[tauri::command]
pub fn forge_prs_page(
    state: tauri::State<'_, Arc<AppState>>,
    cursor_number: Option<i64>,
    cursor_id: Option<String>,
    limit: Option<i64>,
) -> Result<Value, String> {
    let conn = state.store.lock();
    ensure_forge_schema(&conn)?;
    let lim = limit.unwrap_or(50).clamp(1, 200);
    let mut stmt = conn.prepare(
        "SELECT id FROM forge_prs WHERE (?1 IS NULL OR number < ?1 OR (number = ?1 AND id < ?2)) ORDER BY number DESC, id DESC LIMIT ?3",
    ).map_err(|e| e.to_string())?;
    let rows = stmt
        .query_map(params![cursor_number, cursor_id, lim + 1], |r| r.get::<_, String>(0))
        .map_err(|e| e.to_string())?;
    let ids: Vec<String> = rows.flatten().collect();
    let has_more = ids.len() > lim as usize;
    let page_ids: Vec<String> = ids.into_iter().take(lim as usize).collect();
    let mut prs = Vec::new();
    for id in &page_ids {
        prs.push(pr_json(&conn, id)?);
    }
    let next_cursor = prs.last().map(|p| {
        json!({
            "number": p.get("number").cloned().unwrap_or(json!(0)),
            "id": p.get("id").cloned().unwrap_or(json!("")),
        })
    });
    Ok(json!({"prs": prs, "has_more": has_more, "next_cursor": next_cursor}))
}
/// Open (once) an issue + PR for a validated night job. Deduplicated by job_id:
/// re-running the cycle hooks never spawns duplicates.
/// Close open PRs spawned by sibling jobs (same parent job) (#51): a fresh
/// proposal supersedes the older one — leaving both open invites merging a
/// stale duplicate. Returns how many were closed.
fn supersede_parent_prs(conn: &Connection, new_job_id: &str, parent_id: &str) -> u32 {
    let mut olds: Vec<String> = Vec::new();
    if let Ok(mut stmt) = conn.prepare(
        "SELECT p.id FROM forge_prs p JOIN night_queue j ON j.id = p.job_id WHERE j.parent_id=?1 AND p.state='open' AND p.job_id != ?2",
    ) {
        if let Ok(rows) = stmt.query_map(params![parent_id, new_job_id], |r| r.get::<_, String>(0)) {
            olds = rows.flatten().collect();
        }
    }
    let mut closed = 0u32;
    for old in olds {
        let _ = conn.execute("UPDATE forge_prs SET state='closed', closed_at=?1 WHERE id=?2", params![now(), old]);
        let _ = conn.execute(
            "INSERT INTO forge_comments(id, kind, target_id, author, body, created_at) VALUES(?1,'pr',?2,'night-engine',?3,?4)",
            params![new_id("cmt"), old, format!("Fermée automatiquement : supersédée par le job {new_job_id} (même job parent)."), now()],
        );
        closed += 1;
    }
    closed
}

pub fn open_pr_for_job(state: &Arc<AppState>, job: &Job, patch: &str, primary_provider: &str, critic_provider: Option<&str>) -> Result<Value, String> {
    // Défense en profondeur (le moteur filtre déjà) : une analyse n'est pas un diff.
    if matches!(job.kind.as_str(), "explore" | "research" | "team_run") {
        return Err(format!(
            "forge: pas de PR pour un job de type {} (analyse/rapport, pas un changement de code)",
            job.kind
        ));
    }
    // Scan anti-secrets pré-PR (#79) : un patch portant une clé probable ne part jamais en PR.
    let hits = crate::security::scan_secrets(patch);
    if !hits.is_empty() {
        return Err(format!(
            "forge refusé : {} secret(s) probable(s) détecté(s) dans le patch ({}) — PR bloquée",
            hits.len(),
            hits[0].kind
        ));
    }
    {
        let conn = state.store.lock();
        ensure_forge_schema(&conn)?;
        if let Ok(existing) = conn.query_row("SELECT id FROM forge_prs WHERE job_id=?1", params![job.id], |r| r.get::<_, String>(0)) {
            return pr_json(&conn, &existing);
        }
    }
    let fp = fingerprint_of(&job.title);
    {
        let conn = state.store.lock();
        ensure_forge_schema(&conn)?;
        if let Ok(existing) = conn.query_row(
            "SELECT id FROM forge_prs WHERE fingerprint=?1 AND state='open' ORDER BY created_at DESC LIMIT 1",
            params![fp],
            |r| r.get::<_, String>(0),
        ) {
            return pr_json(&conn, &existing);
        }
        if night_forge_recent_count(&conn) >= NIGHT_FORGE_HOURLY_CAP {
            return Err(format!(
                "forge refusé : fusible anti-spam ({NIGHT_FORGE_HOURLY_CAP} créations de nuit/heure atteintes)"
            ));
        }
    }
    if let Some(parent_id) = job.parent_id.as_deref() {
        if !parent_id.is_empty() {
            let conn = state.store.lock();
            let _ = ensure_forge_schema(&conn);
            let n = supersede_parent_prs(&conn, &job.id, parent_id);
            if n > 0 {
                log_activity(&conn, "forge.pr.supersede", "night-engine", &format!("{n} PR(s) supersédée(s) par le job '{}'", job.title), parent_id, "low", "ok", Some(&job.id));
            }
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
    // Real git branch (best-effort, hors lock) : le champ `branch` n'est plus
    // fictif. Le merge réapplique le patch sur la branche courante puis supprime
    // cette branche de repère ; un échec ici (pas de dépôt) ne bloque jamais la PR.
    let branch = format!("night/{}", &job.id.chars().take(8).collect::<String>());
    {
        let root = repo_root(state);
        let _ = run_git(&root, &["branch", &branch]);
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
        "patch_is_diff": patch.contains("diff --git") || patch.contains("\n@@"),
    });
    conn.execute(
        "INSERT INTO forge_prs(id,number,issue_id,job_id,title,body,branch,state,patch,primary_provider,critic_provider,verification,checks_json,created_at,fingerprint) VALUES(?1,?2,?3,?4,?5,?6,?7,'open',?8,?9,?10,?11,?12,?13,?14)",
        params![
            id,
            next_number(&conn, "forge_prs"),
            issue.get("id").and_then(|v| v.as_str()),
            job.id,
            job.title,
            pr_body,
            branch,
            patch,
            primary_provider,
            critic_provider,
            job.validation,
            serde_json::to_string(&checks).unwrap_or_else(|_| "{}".into()),
            now(),
            fp,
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
            r#"call "C:\Program Files\Microsoft Visual Studio\2022\Community\VC\Auxiliary\Build\vcvars64.bat" >nul 2>&1 && cargo test -p my-jarvis --lib"#.to_string()
        })
}

/// Run the local CI command in the repo root, capturing the tail. Never called
/// while holding the store lock (it can take minutes). 15 min hard timeout.
pub fn run_local_ci(state: &Arc<AppState>, root: &Path) -> Value {
    run_ci_command(state, root, &ci_command(state))
}

fn run_ci_command(state: &Arc<AppState>, root: &Path, command: &str) -> Value {
    let started = std::time::Instant::now();
    let dir = state.home.join("forge");
    let _ = std::fs::create_dir_all(&dir);
    let log_path = dir.join("ci.log");
    let command = command.to_string();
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

pub(crate) fn ci_module_filter(path: &str) -> Option<String> {
    let p = path.replace('\\', "/");
    let idx = p.find("/src/")?;
    let rest = &p[idx + 5..];
    let first = rest.split('/').next()?;
    if let Some(m) = first.strip_suffix(".rs") {
        if m == "lib" || m == "main" {
            return None;
        }
        Some(format!("{m}::"))
    } else {
        Some(format!("{first}::"))
    }
}

/// Core-file guard (#47): a patch touching the crate wiring (lib.rs/main.rs)
/// can break any module — predictive filters are structurally insufficient
/// there, so callers fall back to the full suite.
pub(crate) fn patch_touches_core(patch: &str) -> bool {
    parse_unified_diff(patch).iter().any(|file| {
        let p = file["path"].as_str().unwrap_or("").replace('\\', "/");
        let base = p.rsplit('/').next().unwrap_or("");
        matches!(base, "lib.rs" | "main.rs")
    })
}

fn patch_paths(patch: &str) -> Vec<String> {
    parse_unified_diff(patch)
        .iter()
        .filter_map(|file| file["path"].as_str().map(|s| s.to_string()))
        .collect()
}

fn dir_of(path: &str) -> String {
    let p = path.replace('\\', "/");
    match p.rfind('/') {
        Some(i) => p[..i].to_string(),
        None => String::new(),
    }
}

/// Learn from past predictive-CI failures (#46, Meta-PTS style): remember which
/// filters failed for which touched directories, and re-include them whenever a
/// new patch touches the same directories — the static mapping alone misses
/// cross-module breakage that history has already demonstrated.
fn record_ci_failure(conn: &Connection, patch: &str, failed_filters: &[String]) {
    if failed_filters.is_empty() {
        return;
    }
    let _ = ensure_forge_schema(conn);
    let paths = patch_paths(patch);
    let _ = conn.execute(
        "INSERT INTO forge_ci_history(paths_json, failed_filters, at) VALUES(?1,?2,?3)",
        params![
            serde_json::to_string(&paths).unwrap_or_else(|_| "[]".into()),
            failed_filters.join(" "),
            now()
        ],
    );
}

fn learned_ci_filters(conn: &Connection, patch: &str) -> Vec<String> {
    let _ = ensure_forge_schema(conn);
    let dirs: Vec<String> = patch_paths(patch).iter().map(|p| dir_of(p)).collect();
    let mut out: Vec<String> = Vec::new();
    if let Ok(mut stmt) = conn.prepare("SELECT paths_json, failed_filters FROM forge_ci_history ORDER BY at DESC LIMIT 200") {
        if let Ok(rows) = stmt.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?))) {
            for r in rows.flatten() {
                let past: Vec<String> = serde_json::from_str(&r.0).unwrap_or_default();
                if past.iter().any(|p| dirs.contains(&dir_of(p))) {
                    for flt in r.1.split_whitespace() {
                        if !out.iter().any(|x| x == flt) {
                            out.push(flt.to_string());
                        }
                    }
                }
            }
        }
    }
    out
}

pub(crate) fn ci_filters_for_patch(patch: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for file in parse_unified_diff(patch) {
        if let Some(p) = file["path"].as_str() {
            if let Some(flt) = ci_module_filter(p) {
                if !out.contains(&flt) {
                    out.push(flt);
                }
            }
        }
    }
    out
}

/// Predictive CI: when the owner has not set a custom `forge.ci_command`, run
/// only the tests of the modules the patch touches. A filter matching nothing
/// (0 tests run but green) is inconclusive and falls back to the full suite —
/// a predictive run can never produce a false green.
pub fn run_local_ci_for(state: &Arc<AppState>, root: &Path, patch: Option<&str>) -> Value {
    let custom = state.setting("forge.ci_command").map(|v| !v.trim().is_empty()).unwrap_or(false);
    let predictive_off = state.setting("forge.ci_predictive").map(|v| v.trim() == "0").unwrap_or(false);
    if custom || predictive_off {
        return run_local_ci(state, root);
    }
    let patch_str = patch.unwrap_or("");
    if patch_touches_core(patch_str) {
        return run_local_ci(state, root);
    }
    let mut filters = patch.map(ci_filters_for_patch).unwrap_or_default();
    {
        let conn = state.store.lock();
        let _ = ensure_forge_schema(&conn);
        for flt in learned_ci_filters(&conn, patch_str) {
            if !filters.contains(&flt) {
                filters.push(flt);
            }
        }
    }
    if filters.is_empty() {
        return run_local_ci(state, root);
    }
    let filter_args = filters.join(" ");
    let cmdline = format!(
        r#"call "C:\Program Files\Microsoft Visual Studio\2022\Community\VC\Auxiliary\Build\vcvars64.bat" >nul 2>&1 && cargo test -p my-jarvis --lib --target-dir target-night -- {filter_args}"#
    );
    let mut res = run_ci_command(state, root, &cmdline);
    let passed = res.get("passed").and_then(|v| v.as_bool()).unwrap_or(false);
    if !passed {
        let conn = state.store.lock();
        let _ = ensure_forge_schema(&conn);
        record_ci_failure(&conn, patch_str, &filters);
    }
    let tail = res.get("tail").and_then(|v| v.as_str()).unwrap_or("").to_string();
    if passed && tail.contains("0 passed") {
        let mut full = run_local_ci(state, root);
        if let Some(obj) = full.as_object_mut() {
            obj.insert("predictive_inconclusive".into(), json!(true));
            obj.insert("predictive_filters".into(), json!(filters));
        }
        return full;
    }
    if let Some(obj) = res.as_object_mut() {
        obj.insert("predictive".into(), json!(true));
        obj.insert("predictive_filters".into(), json!(filters));
    }
    res
}

/// Run the local CI for a PR now and persist the result in its checks.
pub fn pr_run_ci(state: &Arc<AppState>, id: &str) -> Result<Value, String> {
    let root = repo_root(state);
    let patch = {
        let conn = state.store.lock();
        ensure_forge_schema(&conn)?;
        let pr = pr_json(&conn, id)?;
        if pr.get("state").and_then(|v| v.as_str()) != Some("open") {
            return Err(format!("PR #{id} is not open"));
        }
        pr.get("patch").and_then(|v| v.as_str()).unwrap_or("").to_string()
    };
    let ci = run_local_ci_for(state, &root, Some(&patch));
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
    let require_review = state.setting("forge.require_review").map(|v| v.trim() == "1").unwrap_or(false);
    let (patch, job_id, issue_id, number, title, primary_provider, critic_provider, branch_name) = {
        let conn = state.store.lock();
        ensure_forge_schema(&conn)?;
        let pr = pr_json(&conn, id)?;
        if pr.get("state").and_then(|v| v.as_str()) != Some("open") {
            return Err(format!("PR #{id} is not open"));
        }
        if require_review {
            review_gate_ok(&conn, id)?;
        }
        (
            pr.get("patch").and_then(|v| v.as_str()).unwrap_or("").to_string(),
            pr.get("job_id").and_then(|v| v.as_str()).map(|s| s.to_string()),
            pr.get("issue_id").and_then(|v| v.as_str()).map(|s| s.to_string()),
            pr.get("number").and_then(|v| v.as_i64()).unwrap_or(0),
            pr.get("title").and_then(|v| v.as_str()).unwrap_or("").to_string(),
            pr.get("primary_provider").and_then(|v| v.as_str()).unwrap_or("inconnu").to_string(),
            pr.get("critic_provider").and_then(|v| v.as_str()).map(|s| s.to_string()),
            pr.get("branch").and_then(|v| v.as_str()).unwrap_or("").to_string(),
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
        let ci = fresh.unwrap_or_else(|| run_local_ci_for(state, &root, Some(&patch)));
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

    let is_diff = patch.contains("diff --git") || patch.contains("\n@@");
    let conn = state.store.lock();
    ensure_forge_schema(&conn)?;
    if !ci_note.is_empty() && !apply_report.starts_with(&ci_note) {
        apply_report = format!("{ci_note}{apply_report}");
    }
    let mut checks = pr_json(&conn, id)?.get("checks").cloned().unwrap_or(json!({}));
    if let Some(obj) = checks.as_object_mut() {
        obj.insert("apply_report".into(), json!(apply_report));
        obj.insert("merged_by".into(), json!("owner"));
        obj.insert("patch_is_diff".into(), json!(is_diff));
        obj.insert("patch_applied".into(), json!(is_diff && applied_ok));
    }
    conn.execute(
        "UPDATE forge_prs SET state='merged', merged_at=?1, checks_json=?2 WHERE id=?3",
        params![now(), serde_json::to_string(&checks).unwrap_or_else(|_| "{}".into()), id],
    )
    .map_err(|e| e.to_string())?;
    let _ = conn.execute("DELETE FROM forge_queue WHERE pr_id=?1", params![id]); // sortie de file sur merge
    if let Some(issue) = &issue_id {
        let _ = conn.execute("UPDATE forge_issues SET state='closed', updated_at=?1 WHERE id=?2", params![now(), issue]);
    }
    if let Some(job) = &job_id {
        let _ = conn.execute("UPDATE night_queue SET status='integrated', updated_at=?1 WHERE id=?2 AND status='validated_awaiting_approval'", params![now(), job]);
    }
    log_activity(&conn, "forge.pr.merge", "owner", &format!("PR #{number} mergée"), &apply_report, "high", "ok", job_id.as_deref());
    drop(conn);
    if applied_ok {
        // La branche de repère a fait son office : le patch est commité sur la
        // branche courante (avec la branche de secours jarvis/backup-avant-pr-N).
        if !branch_name.is_empty() {
            let _ = run_git(&root, &["branch", "-D", &branch_name]);
        }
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
    let _ = conn.execute("DELETE FROM forge_queue WHERE pr_id=?1", params![id]);
    pr_json(&conn, id)
}

/// Owner rejection: PR + linked issue -> 'rejected', source job -> 'rejected'
/// (terminal, never re-queued). Distinct from close: a refusal is a kept decision.
pub fn pr_reject(state: &Arc<AppState>, id: &str, reason: &str) -> Result<Value, String> {
    let (issue_id, job_id, number) = {
        let conn = state.store.lock();
        ensure_forge_schema(&conn)?;
        let pr = pr_json(&conn, id)?;
        if pr.get("state").and_then(|v| v.as_str()) != Some("open") {
            return Err(format!("PR #{id} is not open"));
        }
        (
            pr.get("issue_id").and_then(|v| v.as_str()).map(|s| s.to_string()),
            pr.get("job_id").and_then(|v| v.as_str()).map(|s| s.to_string()),
            pr.get("number").and_then(|v| v.as_i64()).unwrap_or(0),
        )
    };
    let conn = state.store.lock();
    ensure_forge_schema(&conn)?;
    let mut checks = pr_json(&conn, id)?.get("checks").cloned().unwrap_or(json!({}));
    if let Some(obj) = checks.as_object_mut() {
        obj.insert("rejected_reason".into(), json!(reason));
        obj.insert("rejected_by".into(), json!("owner"));
    }
    conn.execute(
        "UPDATE forge_prs SET state='rejected', closed_at=?1, checks_json=?2 WHERE id=?3 AND state='open'",
        params![now(), serde_json::to_string(&checks).unwrap_or_else(|_| "{}".into()), id],
    )
    .map_err(|e| e.to_string())?;
    let _ = conn.execute("DELETE FROM forge_queue WHERE pr_id=?1", params![id]);
    if let Some(issue) = &issue_id {
        let _ = conn.execute(
            "UPDATE forge_issues SET state='rejected', updated_at=?1 WHERE id=?2",
            params![now(), issue],
        );
    }
    if let Some(job) = &job_id {
        let _ = conn.execute(
            "UPDATE night_queue SET status='rejected', updated_at=?1 WHERE id=?2 AND status='validated_awaiting_approval'",
            params![now(), job],
        );
    }
    log_activity(&conn, "forge.pr.reject", "owner", &format!("PR #{number} refusée"), reason, "medium", "warn", job_id.as_deref());
    pr_json(&conn, id)
}

/// Owner revert of a merged PR: locate the merge commit (Jarvis-PR trailer),
/// run a mechanical `git revert -n` in a throwaway worktree, capture the staged
/// diff as a fresh PR patch for human review. The live tree is never touched
/// until the owner merges the revert PR like any other.
pub fn pr_revert(state: &Arc<AppState>, id: &str) -> Result<Value, String> {
    let root = repo_root(state);
    let (number, title) = {
        let conn = state.store.lock();
        ensure_forge_schema(&conn)?;
        let pr = pr_json(&conn, id)?;
        if pr.get("state").and_then(|v| v.as_str()) != Some("merged") {
            return Err(format!("PR #{id} is not merged — rien à revert"));
        }
        (
            pr.get("number").and_then(|v| v.as_i64()).unwrap_or(0),
            pr.get("title").and_then(|v| v.as_str()).unwrap_or("").to_string(),
        )
    };
    let commit = run_git(&root, &["log", "--grep", &format!("Jarvis-PR: #{number}"), "--format=%H", "-1"])?
        .trim()
        .to_string();
    if commit.len() < 7 {
        return Err("commit de fusion introuvable (trailer Jarvis-PR: absent)".to_string());
    }
    let dir = state
        .home
        .join("forge")
        .join(format!("revert-{}", &id.chars().take(8).collect::<String>()));
    let dir_str = dir.to_string_lossy().to_string();
    if let Some(parent) = dir.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    let _ = run_git(&root, &["worktree", "remove", "--force", &dir_str]);
    let _ = std::fs::remove_dir_all(&dir);
    let cleanup = |root: &Path, dir: &Path, dir_str: &str| {
        let _ = run_git(root, &["worktree", "remove", "--force", dir_str]);
        let _ = run_git(root, &["worktree", "prune"]);
        let _ = std::fs::remove_dir_all(dir);
    };
    if let Err(e) = run_git(&root, &["worktree", "add", "--detach", &dir_str, "HEAD"]) {
        return Err(format!("worktree temporaire impossible: {e}"));
    }
    let patch = match run_git(&dir, &["revert", "-n", &commit]) {
        Ok(_) => run_git(&dir, &["diff", "--cached"]).unwrap_or_default(),
        Err(e) => {
            cleanup(&root, &dir, &dir_str);
            return Err(format!("git revert impossible (conflit probable) : {}", e.chars().take(240).collect::<String>()));
        }
    };
    cleanup(&root, &dir, &dir_str);
    if patch.trim().is_empty() {
        return Err("revert vide : rien à annuler".to_string());
    }
    let issue = create_issue(
        state,
        &format!("Revert PR #{number}: {title}"),
        &format!("PR inverse générée mécaniquement depuis le commit de fusion {commit} (worktree temporaire, `git revert -n`). À relire puis fusionner pour annuler la PR #{number}."),
        &["revert".into()],
        "owner",
        None,
        None,
        &[],
    )?;
    let branch = format!("night/revert{}", &new_id("r").chars().take(6).collect::<String>());
    let _ = run_git(&root, &["branch", &branch]);
    let conn = state.store.lock();
    ensure_forge_schema(&conn)?;
    let pr_id = new_id("pr");
    let checks = json!({
        "verification": "revert-auto",
        "revert_of": number,
        "revert_commit": commit,
        "patch_is_diff": true,
        "confidence": "revert mécanique du commit de fusion — relecture conseillée",
    });
    conn.execute(
        "INSERT INTO forge_prs(id,number,issue_id,job_id,title,body,branch,state,patch,primary_provider,critic_provider,verification,checks_json,created_at,fingerprint) VALUES(?1,?2,?3,NULL,?4,?5,?6,'open',?7,'revert-auto',NULL,'revert-auto',?8,?9,?10)",
        params![
            pr_id,
            next_number(&conn, "forge_prs"),
            issue.get("id").and_then(|v| v.as_str()),
            format!("Revert PR #{number}: {title}"),
            format!("Annule la PR #{number} (« {title} ») via le revert mécanique de son commit de fusion."),
            branch,
            patch,
            serde_json::to_string(&checks).unwrap_or_else(|_| "{}".into()),
            now(),
            fingerprint_of(&format!("Revert PR #{number}: {title}")),
        ],
    )
    .map_err(|e| e.to_string())?;
    log_activity(&conn, "forge.pr.revert", "owner", &format!("PR de revert créée pour #{number}"), &commit, "medium", "ok", None);
    pr_json(&conn, &pr_id)
}

// ─────────────────────────────────────────────────────────────────────────────
// Comments, reviews & merge queue (GitHub social layer)
// ─────────────────────────────────────────────────────────────────────────────

fn forge_target_exists(conn: &Connection, kind: &str, target_id: &str) -> Result<(), String> {
    match kind {
        "issue" => {
            issue_json(conn, target_id)?;
            Ok(())
        }
        "pr" => {
            pr_json(conn, target_id)?;
            Ok(())
        }
        _ => Err(format!("kind invalide: {kind} (attendu issue|pr)")),
    }
}

pub fn add_comment(state: &Arc<AppState>, kind: &str, target_id: &str, author: &str, body: &str) -> Result<Value, String> {
    let body = body.trim();
    if body.is_empty() {
        return Err("commentaire vide".to_string());
    }
    let conn = state.store.lock();
    ensure_forge_schema(&conn)?;
    forge_target_exists(&conn, kind, target_id)?;
    let id = new_id("cmt");
    conn.execute(
        "INSERT INTO forge_comments(id,kind,target_id,author,body,created_at) VALUES(?1,?2,?3,?4,?5,?6)",
        params![id, kind, target_id, author, body, now()],
    )
    .map_err(|e| e.to_string())?;
    conn.query_row(
        "SELECT id,kind,target_id,author,body,created_at FROM forge_comments WHERE id=?1",
        params![id],
        |r| {
            Ok(json!({
                "id": r.get::<_, String>(0)?, "kind": r.get::<_, String>(1)?,
                "target_id": r.get::<_, String>(2)?, "author": r.get::<_, String>(3)?,
                "body": r.get::<_, String>(4)?, "created_at": r.get::<_, i64>(5)?,
            }))
        },
    )
    .map_err(|e| e.to_string())
}

pub fn list_comments(state: &Arc<AppState>, kind: &str, target_id: &str) -> Result<Vec<Value>, String> {
    if !matches!(kind, "issue" | "pr") {
        return Err(format!("kind invalide: {kind}"));
    }
    let conn = state.store.lock();
    ensure_forge_schema(&conn)?;
    let mut stmt = conn
        .prepare("SELECT id,kind,target_id,author,body,created_at FROM forge_comments WHERE kind=?1 AND target_id=?2 ORDER BY created_at ASC, rowid ASC LIMIT 500")
        .map_err(|e| e.to_string())?;
    let rows = stmt
        .query_map(params![kind, target_id], |r| {
            Ok(json!({
                "id": r.get::<_, String>(0)?, "kind": r.get::<_, String>(1)?,
                "target_id": r.get::<_, String>(2)?, "author": r.get::<_, String>(3)?,
                "body": r.get::<_, String>(4)?, "created_at": r.get::<_, i64>(5)?,
            }))
        })
        .map_err(|e| e.to_string())?;
    Ok(rows.flatten().collect())
}

pub fn add_review(state: &Arc<AppState>, pr_id: &str, reviewer: &str, review_state: &str, body: &str) -> Result<Value, String> {
    if !matches!(review_state, "approved" | "changes_requested" | "commented") {
        return Err(format!("état de revue invalide: {review_state}"));
    }
    let conn = state.store.lock();
    ensure_forge_schema(&conn)?;
    let pr = pr_json(&conn, pr_id)?;
    if pr.get("state").and_then(|v| v.as_str()) != Some("open") {
        return Err(format!("PR #{pr_id} is not open"));
    }
    let id = new_id("rev");
    conn.execute(
        "INSERT INTO forge_reviews(id,pr_id,reviewer,state,body,created_at) VALUES(?1,?2,?3,?4,?5,?6)",
        params![id, pr_id, reviewer, review_state, body.trim(), now()],
    )
    .map_err(|e| e.to_string())?;
    conn.query_row(
        "SELECT id,pr_id,reviewer,state,body,created_at FROM forge_reviews WHERE id=?1",
        params![id],
        |r| {
            Ok(json!({
                "id": r.get::<_, String>(0)?, "pr_id": r.get::<_, String>(1)?,
                "reviewer": r.get::<_, String>(2)?, "state": r.get::<_, String>(3)?,
                "body": r.get::<_, String>(4)?, "created_at": r.get::<_, i64>(5)?,
            }))
        },
    )
    .map_err(|e| e.to_string())
}

pub fn list_reviews(state: &Arc<AppState>, pr_id: &str) -> Result<Vec<Value>, String> {
    let conn = state.store.lock();
    ensure_forge_schema(&conn)?;
    let mut stmt = conn
        .prepare("SELECT id,pr_id,reviewer,state,body,created_at FROM forge_reviews WHERE pr_id=?1 ORDER BY created_at DESC, rowid DESC LIMIT 200")
        .map_err(|e| e.to_string())?;
    let rows = stmt
        .query_map(params![pr_id], |r| {
            Ok(json!({
                "id": r.get::<_, String>(0)?, "pr_id": r.get::<_, String>(1)?,
                "reviewer": r.get::<_, String>(2)?, "state": r.get::<_, String>(3)?,
                "body": r.get::<_, String>(4)?, "created_at": r.get::<_, i64>(5)?,
            }))
        })
        .map_err(|e| e.to_string())?;
    Ok(rows.flatten().collect())
}

/// Merge gate (forge.require_review=1): at least one reviewer whose LATEST
/// review is an approval, and nobody whose latest review requests changes.
fn review_gate_ok(conn: &Connection, pr_id: &str) -> Result<(), String> {
    let mut stmt = conn
        .prepare("SELECT reviewer, state FROM forge_reviews WHERE pr_id=?1 ORDER BY created_at ASC, rowid ASC")
        .map_err(|e| e.to_string())?;
    let rows = stmt
        .query_map(params![pr_id], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))
        .map_err(|e| e.to_string())?;
    let mut latest: HashMap<String, String> = HashMap::new();
    for row in rows.flatten() {
        latest.insert(row.0, row.1);
    }
    let any_approved = latest.values().any(|s| s == "approved");
    let any_changes = latest.values().any(|s| s == "changes_requested");
    if any_changes {
        return Err("merge refusé : des changements sont demandés (revue non résolue)".to_string());
    }
    if !any_approved {
        return Err("merge refusé : aucune revue approuvée (forge.require_review=1)".to_string());
    }
    Ok(())
}

pub fn queue_enqueue(state: &Arc<AppState>, pr_id: &str) -> Result<Value, String> {
    {
        let conn = state.store.lock();
        ensure_forge_schema(&conn)?;
        let pr = pr_json(&conn, pr_id)?;
        if pr.get("state").and_then(|v| v.as_str()) != Some("open") {
            return Err(format!("PR #{pr_id} is not open"));
        }
        conn.execute(
            "INSERT OR IGNORE INTO forge_queue(pr_id, created_at) VALUES(?1, ?2)",
            params![pr_id, now()],
        )
        .map_err(|e| e.to_string())?;
        log_activity(&conn, "forge.queue.enqueue", "owner", &format!("PR #{} en file de fusion", pr.get("number").and_then(|v| v.as_i64()).unwrap_or(0)), "", "low", "ok", pr.get("job_id").and_then(|v| v.as_str()));
    }
    Ok(json!({"ok": true, "queue": queue_list(state)?}))
}

pub fn queue_remove(state: &Arc<AppState>, pr_id: &str) -> Result<Value, String> {
    {
        let conn = state.store.lock();
        ensure_forge_schema(&conn)?;
        conn.execute("DELETE FROM forge_queue WHERE pr_id=?1", params![pr_id])
            .map_err(|e| e.to_string())?;
    }
    Ok(json!({"ok": true, "queue": queue_list(state)?}))
}

pub fn queue_list(state: &Arc<AppState>) -> Result<Vec<Value>, String> {
    let conn = state.store.lock();
    ensure_forge_schema(&conn)?;
    let mut stmt = conn
        .prepare(
            "SELECT q.pr_id, q.created_at, p.number, p.title, p.state FROM forge_queue q JOIN forge_prs p ON p.id=q.pr_id ORDER BY q.created_at ASC, q.rowid ASC",
        )
        .map_err(|e| e.to_string())?;
    let rows = stmt
        .query_map([], |r| {
            Ok(json!({
                "pr_id": r.get::<_, String>(0)?, "created_at": r.get::<_, i64>(1)?,
                "number": r.get::<_, i64>(2)?, "title": r.get::<_, String>(3)?,
                "state": r.get::<_, String>(4)?,
            }))
        })
        .map_err(|e| e.to_string())?;
    Ok(rows.flatten().collect())
}

/// Drain the merge queue in order. Each PR goes through the full pr_merge
/// pipeline (review gate, CI, apply). A failure dequeues that PR and stops
/// the drain — later PRs stay queued, exactly like GitHub.
/// Joint-applicability probe for the merge queue (#55): does this patch still
/// apply cleanly on HEAD right now (i.e. on top of whatever the queue drained
/// before it)? Checked in a throwaway detached worktree; any infra failure
/// answers true (never block the drain on a broken probe).
fn patch_applies_on_head(state: &Arc<AppState>, patch: &str) -> bool {
    let root = repo_root(state);
    let stamp: String = fingerprint_of(patch).chars().take(12).collect();
    let dir = state.home.join("forge").join(format!("precheck-{stamp}"));
    let dir_str = dir.to_string_lossy().to_string();
    let patch_file = state.home.join("forge").join(format!("precheck-{stamp}.patch"));
    if let Some(parent) = dir.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    if std::fs::write(&patch_file, patch).is_err() {
        return true;
    }
    let _ = run_git(&root, &["worktree", "remove", "--force", &dir_str]);
    let _ = std::fs::remove_dir_all(&dir);
    if run_git(&root, &["worktree", "add", "--detach", &dir_str, "HEAD"]).is_err() {
        let _ = std::fs::remove_file(&patch_file);
        return true;
    }
    let pf = patch_file.to_string_lossy().to_string();
    let ok = run_git(&dir, &["apply", "--check", &pf]).is_ok();
    let _ = run_git(&root, &["worktree", "remove", "--force", &dir_str]);
    let _ = run_git(&root, &["worktree", "prune"]);
    let _ = std::fs::remove_dir_all(&dir);
    let _ = std::fs::remove_file(&patch_file);
    ok
}

pub fn process_merge_queue(state: &Arc<AppState>) -> Result<Value, String> {
    let mut merged: Vec<String> = Vec::new();
    let mut skipped: Vec<String> = Vec::new();
    let mut failed: Option<Value> = None;
    loop {
        let next: Option<String> = {
            let conn = state.store.lock();
            ensure_forge_schema(&conn)?;
            conn.query_row(
                "SELECT pr_id FROM forge_queue ORDER BY created_at ASC, rowid ASC LIMIT 1",
                [],
                |r| r.get::<_, String>(0),
            )
            .ok()
        };
        let Some(pr_id) = next else { break };
        let st: Option<String> = {
            let conn = state.store.lock();
            pr_json(&conn, &pr_id).ok().and_then(|p| p.get("state").and_then(|v| v.as_str()).map(|s| s.to_string()))
        };
        if st.as_deref() != Some("open") {
            let conn = state.store.lock();
            let _ = conn.execute("DELETE FROM forge_queue WHERE pr_id=?1", params![pr_id]);
            skipped.push(pr_id);
            continue;
        }
        // Joint applicability (#55): skip (don't die on) a queued PR whose
        // patch no longer applies after the merges drained before it.
        let qpatch: String = {
            let conn = state.store.lock();
            pr_json(&conn, &pr_id)
                .ok()
                .and_then(|p| p.get("patch").and_then(|v| v.as_str()).map(|s| s.to_string()))
                .unwrap_or_default()
        };
        if (qpatch.contains("diff --git") || qpatch.contains("\n@@")) && !patch_applies_on_head(state, &qpatch) {
            let conn = state.store.lock();
            let _ = conn.execute("DELETE FROM forge_queue WHERE pr_id=?1", params![pr_id]);
            log_activity(&conn, "forge.queue.skip", "forge", &format!("PR {pr_id} ignorée dans la file de merge : ne s'applique plus après les fusions précédentes"), "", "medium", "warn", None);
            skipped.push(pr_id);
            continue;
        }
        match pr_merge(state, &pr_id) {
            Ok(_) => merged.push(pr_id),
            Err(e) => {
                let conn = state.store.lock();
                let _ = conn.execute("DELETE FROM forge_queue WHERE pr_id=?1", params![pr_id]);
                failed = Some(json!({"id": pr_id, "error": e}));
                break;
            }
        }
    }
    let remaining = queue_list(state)?.len();
    Ok(json!({
        "ok": true, "merged": merged, "failed": failed,
        "skipped": skipped, "remaining": remaining,
    }))
}

/// Changelog between two refs (default: last 50 commits to HEAD), enriched
/// with the merged PRs found via their Jarvis-PR trailers.
/// PR number referenced by a commit (#57): the forge trailer wins, then the
/// GitHub-style "(#123)" / "PR #123" mentions in subject or body — manual
/// commits get linked too, not just forge merges.
fn extract_pr_number(subject: &str, body: &str) -> Option<i64> {
    let digits_after = |hay: &str, needle: &str| -> Option<i64> {
        hay.find(needle).and_then(|pos| {
            let d: String = hay[pos + needle.len()..].chars().take_while(|c| c.is_ascii_digit()).collect();
            d.parse().ok()
        })
    };
    digits_after(body, "Jarvis-PR: #")
        .or_else(|| digits_after(subject, "(#"))
        .or_else(|| digits_after(subject, "PR #"))
        .or_else(|| digits_after(body, "(#"))
        .or_else(|| digits_after(body, "PR #"))
}

pub fn changelog(state: &Arc<AppState>, from: Option<&str>, to: Option<&str>) -> Result<Value, String> {
    let root = repo_root(state);
    let to = to.map(|t| t.trim()).filter(|t| !t.is_empty()).unwrap_or("HEAD");
    let from = from.map(|t| t.trim()).filter(|t| !t.is_empty());
    let mut args: Vec<String> = vec!["log".into(), "--pretty=format:%H%x1f%s%x1f%b%x1e".into()];
    match from {
        Some(fr) => args.push(format!("{fr}..{to}")),
        None => {
            args.push(to.to_string());
            args.push("-n".into());
            args.push("50".into());
        }
    }
    let arg_refs: Vec<&str> = args.iter().map(|s| s.as_str()).collect();
    let raw = run_git(&root, &arg_refs)?;
    // PR directory by number for trailer enrichment.
    let mut prs_by_number: HashMap<i64, (String, String)> = HashMap::new();
    {
        let conn = state.store.lock();
        ensure_forge_schema(&conn)?;
        let mut stmt = conn
            .prepare("SELECT number, title, COALESCE(primary_provider,'') FROM forge_prs")
            .map_err(|e| e.to_string())?;
        let rows = stmt
            .query_map([], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?, r.get::<_, String>(2)?)))
            .map_err(|e| e.to_string())?;
        for row in rows.flatten() {
            prs_by_number.insert(row.0, (row.1, row.2));
        }
    }
    let mut commits: Vec<Value> = Vec::new();
    let mut md = format!("# Changelog {} → {}\n\n", from.unwrap_or("(50 derniers)"), to);
    for record in raw.split('\u{1e}').filter(|r| !r.trim().is_empty()) {
        let flds: Vec<&str> = record.trim().split('\u{1f}').collect();
        if flds.len() < 3 {
            continue;
        }
        let (hash, subject, body) = (flds[0].trim(), flds[1].trim(), flds[2]);
        let pr_number = extract_pr_number(subject, body);
        let (pr_title, provider) = match pr_number.and_then(|n| prs_by_number.get(&n)) {
            Some((t, p)) => (t.clone(), p.clone()),
            None => (String::new(), String::new()),
        };
        let mut line = format!("- {subject} ({})", short_of(hash));
        if let Some(n) = pr_number {
            line.push_str(&format!(" — PR #{n}"));
            if !pr_title.is_empty() {
                line.push_str(&format!(": {pr_title}"));
            }
            if !provider.is_empty() {
                line.push_str(&format!(" ({provider})"));
            }
        }
        md.push_str(&line);
        md.push('\n');
        commits.push(json!({
            "hash": hash, "short": short_of(hash), "subject": subject,
            "pr_number": pr_number, "pr_title": pr_title, "provider": provider,
        }));
    }
    Ok(json!({
        "from": from, "to": to, "commits": commits, "text": md,
    }))
}

/// Automated bisection, implemented directly instead of `git bisect run`:
/// Git-for-Windows requotes the checker through sh/cmd layers, which can
/// silently turn `cmd /c <checker>` into an interactive shell always exiting
/// 0 (false "good" verdicts — proven in tests). Here each probe is checked
/// out in a detached temporary worktree (the user's own checkout, index and
/// HEAD are never touched) and the checker — a .bat so compound commands
/// work — is spawned by Rust straight through cmd.exe. Exit codes follow
/// the git convention: 0 = good, 125 = skip, anything else = bad; the
/// search is the classic binary narrowing between the trusted endpoints.
pub fn bisect(state: &Arc<AppState>, good: &str, bad: &str, command: &str) -> Result<Value, String> {
    let root = repo_root(state);
    let (good, bad, command) = (good.trim(), bad.trim(), command.trim());
    if good.is_empty() || bad.is_empty() || command.is_empty() {
        return Err("bisect: good, bad et commande requis".to_string());
    }
    let range = format!("{good}..{bad}");
    let raw = run_git(&root, &["rev-list", "--reverse", &range])?;
    let commits: Vec<String> = raw
        .lines()
        .filter(|l| !l.trim().is_empty())
        .map(|l| l.trim().to_string())
        .collect();
    if commits.is_empty() {
        return Err(format!("bisect: aucun commit dans {range}"));
    }
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis())
        .unwrap_or(0);
    let bat = std::env::temp_dir().join(if cfg!(windows) {
        format!("jarvis-bisect-check-{stamp}.bat")
    } else {
        format!("jarvis-bisect-check-{stamp}.sh")
    });
    #[cfg(windows)]
    let body = format!("@echo off\r\n{command}\r\nexit /b %errorlevel%\r\n");
    #[cfg(not(windows))]
    let body = format!("#!/bin/sh\n{command}\nexit $?\n");
    std::fs::write(&bat, body).map_err(|e| format!("bisect: impossible d'écrire le checker: {e}"))?;
    let wt = std::env::temp_dir().join(format!("jarvis-bisect-wt-{stamp}"));
    let wt_arg = wt.to_string_lossy().to_string();

    let search = |root: &Path, wt: &Path, bat: &Path, commits: &[String]| -> Result<(String, usize, Vec<String>, String), String> {
        run_git(root, &["worktree", "add", "--detach", &wt.to_string_lossy(), &commits[0]])
            .map_err(|e| format!("bisect: worktree add: {e}"))?;
        let mut lo: i64 = -1;
        let mut hi: i64 = commits.len() as i64 - 1;
        let mut done: std::collections::HashSet<i64> = std::collections::HashSet::new();
        let mut skipped: Vec<String> = Vec::new();
        let mut probes = 0usize;
        let mut tail = String::new();
        while hi - lo > 1 {
            let center = (lo + hi) / 2;
            let mut mid = center;
            if done.contains(&mid) {
                let mut found: Option<i64> = None;
                let mut d = 1i64;
                while lo + d < hi {
                    for cand in [center + d, center - d] {
                        if cand > lo && cand < hi && !done.contains(&cand) {
                            found = Some(cand);
                            break;
                        }
                    }
                    if found.is_some() {
                        break;
                    }
                    d += 1;
                }
                mid = match found {
                    Some(c) => c,
                    None => return Err("bisect: plus aucun commit testable entre good et bad (tous skippés)".to_string()),
                };
            }
            let hash = &commits[mid as usize];
            run_git(wt, &["checkout", "-q", hash]).map_err(|e| format!("bisect: checkout {hash}: {e}"))?;
            #[cfg(windows)]
            let launched = std::process::Command::new("cmd.exe")
                .args(["/c", &bat.to_string_lossy()])
                .current_dir(wt)
                .output();
            #[cfg(not(windows))]
            let launched = std::process::Command::new("sh").arg(bat).current_dir(wt).output();
            let out = launched.map_err(|e| format!("bisect: lancement du checker: {e}"))?;
            probes += 1;
            done.insert(mid);
            let code = out.status.code().unwrap_or(-1) as i64;
            let text = format!("{}{}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr));
            tail = text.chars().rev().take(600).collect::<String>().chars().rev().collect();
            match code {
                0 => lo = mid,
                125 => skipped.push(short_of(hash)),
                _ => hi = mid,
            }
        }
        Ok((commits[hi as usize].clone(), probes, skipped, tail))
    };

    let found = search(&root, &wt, &bat, &commits);
    let _ = run_git(&root, &["worktree", "remove", "--force", &wt_arg]);
    let _ = std::fs::remove_dir_all(&wt);
    let _ = std::fs::remove_file(&bat);
    let (culprit, probes, skipped, tail) = found?;
    let meta = run_git(&root, &["log", "-1", "--format=%H%x1f%s%x1f%an%x1f%at", &culprit]).unwrap_or_default();
    let f: Vec<&str> = meta.trim().split('\u{1f}').collect();
    Ok(json!({
        "culprit": culprit,
        "short": short_of(&culprit),
        "subject": f.get(1).copied().unwrap_or(""),
        "author": f.get(2).copied().unwrap_or(""),
        "at": f.get(3).and_then(|s| s.parse::<i64>().ok()).unwrap_or(0) * 1000,
        "probes": probes,
        "skipped": skipped,
        "output_tail": tail,
    }))
}

/// Commit graph data for the visual lane view: recent commits across all refs
/// with their parents (short hashes, matching `short`) and decorations, plus the
/// branch/tag tips extracted from those decorations.
/// Keep a commit-graph beside the repo (#49): `git log --all` re-walks history
/// on every call without one. Written once (existence check is a stat).
fn ensure_commit_graph(root: &Path) {
    let common = match run_git(root, &["rev-parse", "--git-common-dir"]) {
        Ok(s) => s.trim().to_string(),
        Err(_) => return,
    };
    if common.is_empty() {
        return;
    }
    let common_path = if Path::new(&common).is_absolute() {
        PathBuf::from(&common)
    } else {
        root.join(&common)
    };
    let cg = common_path.join("objects").join("info").join("commit-graph");
    if !cg.exists() {
        let _ = run_git(root, &["commit-graph", "write", "--reachable"]);
    }
}

pub fn repo_graph(state: &Arc<AppState>, limit: i64) -> Result<Value, String> {
    let root = repo_root(state);
    ensure_commit_graph(&root);
    let limit = limit.clamp(1, 200);
    let raw = run_git(
        &root,
        &[
            "log",
            "--all",
            "--pretty=format:%H%x1f%P%x1f%s%x1f%an%x1f%at%x1f%D%x1f%G?%x1e",
            "--topo-order",
            "-n",
            &limit.to_string(),
        ],
    )?;
    let mut commits: Vec<Value> = Vec::new();
    let mut tips: Vec<Value> = Vec::new();
    for record in raw.split('\u{1e}').filter(|r| !r.trim().is_empty()) {
        let f: Vec<&str> = record.trim().split('\u{1f}').collect();
        if f.len() < 7 {
            continue;
        }
        let hash = f[0].trim();
        let parents: Vec<String> = f[1].split_whitespace().map(short_of).collect();
        let refs: Vec<String> = f[5].split(", ").map(|s| s.trim().to_string()).filter(|s| !s.is_empty()).collect();
        for r in &refs {
            let tip_name = r
                .strip_prefix("HEAD -> ")
                .or_else(|| r.strip_prefix("tag: "))
                .unwrap_or(r.as_str());
            if tip_name != "HEAD" && !tip_name.is_empty() {
                tips.push(json!({"name": tip_name, "hash": hash, "short": short_of(hash)}));
            }
        }
        commits.push(json!({
            "hash": hash,
            "short": short_of(hash),
            "parents": parents,
            "subject": f[2],
            "author": f[3],
            "at": f[4].trim().parse::<i64>().unwrap_or(0) * 1000,
            "refs": refs,
            "sig": f[6].trim(),
        }));
    }
    Ok(json!({"commits": commits, "tips": tips}))
}

/// Header numbers for the Dépôt page.
pub fn overview(state: &Arc<AppState>) -> Result<Value, String> {
    let root = repo_root(state);
    let (issues_open, issues_closed, issues_rejected, prs_open, prs_merged, prs_rejected, prs_closed, queue_count) = {
        let conn = state.store.lock();
        ensure_forge_schema(&conn)?;
        let count = |sql: &str| conn.query_row(sql, [], |r| r.get::<_, i64>(0)).unwrap_or(0);
        (
            count("SELECT COUNT(*) FROM forge_issues WHERE state='open'"),
            count("SELECT COUNT(*) FROM forge_issues WHERE state='closed'"),
            count("SELECT COUNT(*) FROM forge_issues WHERE state='rejected'"),
            count("SELECT COUNT(*) FROM forge_prs WHERE state='open'"),
            count("SELECT COUNT(*) FROM forge_prs WHERE state='merged'"),
            count("SELECT COUNT(*) FROM forge_prs WHERE state='rejected'"),
            count("SELECT COUNT(*) FROM forge_prs WHERE state='closed'"),
            count("SELECT COUNT(*) FROM forge_queue"),
        )
    };
    let git_ok = run_git(&root, &["rev-parse", "--is-inside-work-tree"]).is_ok();
    let branch = run_git(&root, &["branch", "--show-current"]).map(|s| s.trim().to_string()).unwrap_or_default();
    let uncommitted = run_git(&root, &["status", "--porcelain"])
        .map(|s| s.lines().filter(|l| !l.trim().is_empty()).count())
        .unwrap_or(0);
    let tags_count = run_git(&root, &["tag", "--list"])
        .map(|s| s.lines().filter(|l| !l.trim().is_empty()).count())
        .unwrap_or(0);
    let branches_count = run_git(&root, &["branch", "--format=%(refname)"])
        .map(|s| s.lines().filter(|l| !l.trim().is_empty()).count())
        .unwrap_or(0);
    Ok(json!({
        "repo": root.file_name().map(|s| s.to_string_lossy().to_string()).unwrap_or_default(),
        "repo_path": root.to_string_lossy(),
        "git": git_ok,
        "branch": branch,
        "uncommitted_changes": uncommitted,
        "issues_open": issues_open,
        "issues_closed": issues_closed,
        "issues_rejected": issues_rejected,
        "prs_open": prs_open,
        "prs_merged": prs_merged,
        "prs_rejected": prs_rejected,
        "prs_closed": prs_closed,
        "tags_count": tags_count,
        "branches_count": branches_count,
        "queue_count": queue_count,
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
pub fn forge_commits(state: tauri::State<'_, Arc<AppState>>, q: Option<String>, author: Option<String>, branch: Option<String>, limit: Option<usize>) -> Result<Value, String> {
    repo_commits_ext(state.inner(), q.as_deref(), author.as_deref(), branch.as_deref(), limit.unwrap_or(50))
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

#[tauri::command]
pub fn forge_pr_reject(state: tauri::State<'_, Arc<AppState>>, id: String, reason: Option<String>) -> Result<Value, String> {
    pr_reject(state.inner(), &id, &reason.unwrap_or_default())
}

#[tauri::command]
pub fn forge_commit_detail(state: tauri::State<'_, Arc<AppState>>, hash: String) -> Result<Value, String> {
    commit_detail(state.inner(), &hash)
}

#[tauri::command]
pub fn forge_tags(state: tauri::State<'_, Arc<AppState>>) -> Result<Vec<Value>, String> {
    repo_tags(state.inner())
}

#[tauri::command]
pub fn forge_tag_create(state: tauri::State<'_, Arc<AppState>>, name: String, target: Option<String>) -> Result<Value, String> {
    create_tag(state.inner(), &name, target.as_deref())
}

#[tauri::command]
pub fn forge_tag_delete(state: tauri::State<'_, Arc<AppState>>, name: String) -> Result<Value, String> {
    delete_tag(state.inner(), &name)
}

#[tauri::command]
pub fn forge_branches(state: tauri::State<'_, Arc<AppState>>) -> Result<Vec<Value>, String> {
    repo_branches(state.inner())
}

#[tauri::command]
pub fn forge_pr_diff(state: tauri::State<'_, Arc<AppState>>, id: String) -> Result<Value, String> {
    pr_diff(state.inner(), &id)
}

#[tauri::command]
pub fn forge_pr_revert(state: tauri::State<'_, Arc<AppState>>, id: String) -> Result<Value, String> {
    pr_revert(state.inner(), &id)
}

#[tauri::command]
pub fn forge_worktree(state: tauri::State<'_, Arc<AppState>>) -> Result<Value, String> {
    worktree_status(state.inner())
}

#[tauri::command]
pub fn forge_worktree_file_diff(state: tauri::State<'_, Arc<AppState>>, path: String) -> Result<Value, String> {
    worktree_file_diff(state.inner(), &path)
}

#[tauri::command]
pub fn forge_file_blame(state: tauri::State<'_, Arc<AppState>>, path: String) -> Result<Value, String> {
    file_blame(state.inner(), &path)
}

#[tauri::command]
pub fn forge_comments(state: tauri::State<'_, Arc<AppState>>, kind: String, id: String) -> Result<Vec<Value>, String> {
    list_comments(state.inner(), &kind, &id)
}

#[tauri::command]
pub fn forge_comment_add(state: tauri::State<'_, Arc<AppState>>, kind: String, id: String, body: String) -> Result<Value, String> {
    add_comment(state.inner(), &kind, &id, "owner", &body)
}

#[tauri::command]
pub fn forge_pr_reviews(state: tauri::State<'_, Arc<AppState>>, id: String) -> Result<Vec<Value>, String> {
    list_reviews(state.inner(), &id)
}

#[tauri::command]
pub fn forge_review_add(state: tauri::State<'_, Arc<AppState>>, id: String, review_state: String, body: String) -> Result<Value, String> {
    add_review(state.inner(), &id, "owner", &review_state, &body)
}

#[tauri::command]
pub fn forge_queue(state: tauri::State<'_, Arc<AppState>>) -> Result<Vec<Value>, String> {
    queue_list(state.inner())
}

#[tauri::command]
pub fn forge_queue_enqueue(state: tauri::State<'_, Arc<AppState>>, id: String) -> Result<Value, String> {
    queue_enqueue(state.inner(), &id)
}

#[tauri::command]
pub fn forge_queue_remove(state: tauri::State<'_, Arc<AppState>>, id: String) -> Result<Value, String> {
    queue_remove(state.inner(), &id)
}

#[tauri::command]
pub fn forge_queue_process(state: tauri::State<'_, Arc<AppState>>) -> Result<Value, String> {
    process_merge_queue(state.inner())
}

#[tauri::command]
pub fn forge_changelog(state: tauri::State<'_, Arc<AppState>>, from: Option<String>, to: Option<String>) -> Result<Value, String> {
    changelog(state.inner(), from.as_deref(), to.as_deref())
}

#[tauri::command]
pub fn forge_bisect(state: tauri::State<'_, Arc<AppState>>, good: String, bad: String, command: String) -> Result<Value, String> {
    bisect(state.inner(), &good, &bad, &command)
}

#[tauri::command]
pub fn forge_repo_graph(state: tauri::State<'_, Arc<AppState>>, limit: Option<i64>) -> Result<Value, String> {
    repo_graph(state.inner(), limit.unwrap_or(150))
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
    fn night_engine_issues_dedupe_by_fingerprint() {
        let state = test_state();
        let a = create_issue(&state, "Explore : Architecture", "", &[], "night-engine", None, None, &[]).unwrap();
        let b = create_issue(&state, "  explore :   architecture  ", "", &[], "night-engine", None, None, &[]).unwrap();
        assert_eq!(a.get("id"), b.get("id"), "même titre normalisé = même issue, pas un doublon");
        let c = create_issue(&state, "Explore : Architecture", "", &[], "owner", None, None, &[]).unwrap();
        assert_ne!(a.get("id"), c.get("id"), "le propriétaire garde le droit de créer librement");
    }

    #[test]
    fn forge_fuse_caps_night_engine_creations() {
        let state = test_state();
        {
            let conn = state.store.lock();
            ensure_forge_schema(&conn).unwrap();
            for i in 0..30 {
                conn.execute(
                    "INSERT INTO forge_issues(id,number,title,state,author,created_at,updated_at) VALUES(?1,?2,?3,'open','night-engine',?4,?4)",
                    params![new_id("iss"), i + 1, format!("Spam {i}"), now()],
                )
                .unwrap();
            }
        }
        let err = create_issue(&state, "Encore une proposition", "", &[], "night-engine", None, None, &[]).unwrap_err();
        assert!(err.contains("fusible"), "err: {err}");
    }

    #[test]
    fn pr_open_refuses_non_code_kinds() {
        let state = test_state();
        let job = {
            let conn = state.store.lock();
            crate::nightengine::ensure_schema(&conn).unwrap();
            crate::nightengine::enqueue(&conn, "Explore: architecture", "explore", "objectif", 5, None).unwrap()
        };
        assert!(open_pr_for_job(&state, &job, "texte", "kilo", None).is_err());
    }

    #[test]
    fn pr_reject_transitions_pr_issue_and_job() {
        let state = test_state();
        let job = {
            let conn = state.store.lock();
            crate::nightengine::ensure_schema(&conn).unwrap();
            let j = crate::nightengine::enqueue(&conn, "Idée molle", "improve_code", "objectif", 5, None).unwrap();
            conn.execute("UPDATE night_queue SET status='validated_awaiting_approval' WHERE id=?1", params![j.id]).unwrap();
            j
        };
        let pr = open_pr_for_job(&state, &job, "pas un diff", "kilo", None).unwrap();
        let pr_id = pr.get("id").and_then(|v| v.as_str()).unwrap().to_string();
        let rejected = pr_reject(&state, &pr_id, "pas assez concret").unwrap();
        assert_eq!(rejected.get("state").and_then(|v| v.as_str()), Some("rejected"));
        assert_eq!(
            rejected.get("checks").and_then(|c| c.get("rejected_reason")).and_then(|v| v.as_str()),
            Some("pas assez concret")
        );
        assert!(pr_merge(&state, &pr_id).is_err(), "une PR rejetée ne se fusionne jamais");
        let conn = state.store.lock();
        let st: String = conn.query_row("SELECT status FROM night_queue WHERE id=?1", params![job.id], |r| r.get(0)).unwrap();
        assert_eq!(st, "rejected");
        let iss_state: String = conn.query_row("SELECT state FROM forge_issues WHERE job_id=?1", params![job.id], |r| r.get(0)).unwrap();
        assert_eq!(iss_state, "rejected");
    }

    #[test]
    fn pr_open_creates_real_branch() {
        let state = test_state();
        let root = state.workspace();
        std::fs::create_dir_all(&root).unwrap();
        git_ok(&root, &["init", "-b", "main"]);
        git_ok(&root, &["config", "user.email", "t@l"]);
        git_ok(&root, &["config", "user.name", "T"]);
        std::fs::write(root.join("a.txt"), "x\n").unwrap();
        git_ok(&root, &["add", "-A"]);
        git_ok(&root, &["commit", "-m", "init"]);
        let job = {
            let conn = state.store.lock();
            crate::nightengine::ensure_schema(&conn).unwrap();
            crate::nightengine::enqueue(&conn, "Ajoute la branche", "improve_code", "objectif", 5, None).unwrap()
        };
        let pr = open_pr_for_job(&state, &job, "diff --git a/a.txt b/a.txt\n--- a/a.txt\n+++ b/a.txt\n@@ -1 +1,2 @@\n x\n+y\n", "kilo", None).unwrap();
        let branch = pr.get("branch").and_then(|v| v.as_str()).unwrap_or("").to_string();
        assert!(branch.starts_with("night/"), "branch: {branch}");
        let out = std::process::Command::new("git").arg("-C").arg(&root).args(["branch", "--list", &branch]).output().unwrap();
        assert!(String::from_utf8_lossy(&out.stdout).contains(&branch), "branche réelle créée à l'ouverture de la PR");
    }

    #[test]
    fn diff_parser_structures_files_hunks_and_lines() {
        let patch = "diff --git a/a.txt b/a.txt\n--- a/a.txt\n+++ b/a.txt\n@@ -1,2 +1,2 @@\n hello\n-old\n+new\ndiff --git a/b.txt b/b.txt\nnew file mode 100644\n--- /dev/null\n+++ b/b.txt\n@@ -0,0 +1 @@\n+fraîche\n";
        let files = parse_unified_diff(patch);
        assert_eq!(files.len(), 2);
        assert_eq!(files[0]["path"].as_str(), Some("a.txt"));
        assert_eq!(files[0]["additions"].as_i64(), Some(1));
        assert_eq!(files[0]["deletions"].as_i64(), Some(1));
        let lines = files[0]["hunks"][0]["lines"].as_array().unwrap();
        let kinds: Vec<&str> = lines.iter().filter_map(|l| l["kind"].as_str()).collect();
        assert_eq!(kinds, vec![" ", "-", "+"]);
        assert_eq!(lines[1]["old_no"].as_i64(), Some(2));
        assert_eq!(lines[2]["new_no"].as_i64(), Some(2));
        assert_eq!(files[1]["path"].as_str(), Some("b.txt"));
        assert_eq!(files[1]["additions"].as_i64(), Some(1));
    }

    fn init_git_repo(state: &AppState) -> PathBuf {
        let root = state.workspace();
        std::fs::create_dir_all(&root).unwrap();
        git_ok(&root, &["init", "-b", "main"]);
        git_ok(&root, &["config", "user.email", "t@l"]);
        git_ok(&root, &["config", "user.name", "Test"]);
        root
    }

    #[test]
    fn tags_branches_and_commit_detail_are_precise() {
        let state = test_state();
        let root = init_git_repo(&state);
        std::fs::write(root.join("a.txt"), "un\n").unwrap();
        git_ok(&root, &["add", "-A"]);
        git_ok(&root, &["commit", "-m", "premier"]);
        let tag = create_tag(&state, "v1.0", None).unwrap();
        assert_eq!(tag["name"].as_str(), Some("v1.0"));
        git_ok(&root, &["checkout", "-b", "feature/x"]);
        std::fs::write(root.join("a.txt"), "un\ndeux\n").unwrap();
        std::fs::write(root.join("b.txt"), "b\n").unwrap();
        git_ok(&root, &["add", "-A"]);
        git_ok(&root, &["commit", "-m", "sujet-unique-feature"]);

        let tags = repo_tags(&state).unwrap();
        assert!(tags.iter().any(|t| t["name"].as_str() == Some("v1.0")), "tags: {tags:?}");
        let branches = repo_branches(&state).unwrap();
        assert!(branches.iter().any(|b| b["name"].as_str() == Some("main")));
        let feat = branches.iter().find(|b| b["name"].as_str() == Some("feature/x")).expect("feature/x");
        assert_eq!(feat["current"].as_bool(), Some(true));
        assert_eq!(feat["subject"].as_str(), Some("sujet-unique-feature"));

        let detail = commit_detail(&state, tag["commit"].as_str().unwrap()).unwrap();
        assert_eq!(detail["subject"].as_str(), Some("premier"));
        assert_eq!(detail["tags"].as_array().unwrap().len(), 1);
        assert_eq!(detail["files"].as_array().unwrap().len(), 1);
        assert!(detail["additions"].as_i64().unwrap_or(0) >= 1);
    }

    #[test]
    fn commits_ext_filters_by_branch_text_and_author() {
        let state = test_state();
        let root = init_git_repo(&state);
        std::fs::write(root.join("a.txt"), "base\n").unwrap();
        git_ok(&root, &["add", "-A"]);
        git_ok(&root, &["commit", "-m", "base-123"]);
        git_ok(&root, &["checkout", "-b", "feature/x"]);
        std::fs::write(root.join("a.txt"), "base\nplus\n").unwrap();
        git_ok(&root, &["add", "-A"]);
        git_ok(&root, &["commit", "-m", "sujet-unique-xyz"]);

        let subjects = |v: &Value| -> Vec<String> {
            v["commits"].as_array().unwrap().iter().filter_map(|c| c["subject"].as_str().map(|s| s.to_string())).collect()
        };
        let by_branch = repo_commits_ext(&state, None, None, Some("feature/x"), 50).unwrap();
        assert!(subjects(&by_branch).iter().any(|s| s == "sujet-unique-xyz"), "branche: {by_branch:?}");
        assert_eq!(by_branch["commits"][0]["additions"].as_i64(), Some(1), "numstat précis");
        let by_text = repo_commits_ext(&state, Some("sujet-unique"), None, None, 50).unwrap();
        assert_eq!(subjects(&by_text).len(), 1);
        let by_author = repo_commits_ext(&state, None, Some("Personne-absente"), None, 50).unwrap();
        assert_eq!(by_author["commits"].as_array().unwrap().len(), 0);
    }

    #[test]
    fn worktree_status_and_blame_are_precise() {
        let state = test_state();
        let root = init_git_repo(&state);
        std::fs::write(root.join("a.txt"), "ligne1\n").unwrap();
        git_ok(&root, &["add", "-A"]);
        git_ok(&root, &["commit", "-m", "init"]);
        std::fs::write(root.join("a.txt"), "ligne1 modifiée\n").unwrap();
        let wt = worktree_status(&state).unwrap();
        let entry = wt["files"].as_array().unwrap().iter().find(|f| f["path"].as_str() == Some("a.txt")).expect("a.txt dans le statut");
        assert_eq!(entry["status"].as_str(), Some("modified"));
        git_ok(&root, &["add", "-A"]);
        git_ok(&root, &["commit", "-m", "modif"]);
        let blame = file_blame(&state, "a.txt").unwrap();
        let lines = blame["lines"].as_array().unwrap();
        assert_eq!(lines.len(), 1);
        assert!(lines[0]["author"].as_str().unwrap_or("").contains("Test"), "blame auteur: {lines:?}");
        assert!(lines[0]["text"].as_str().unwrap_or("").contains("modifiée"));
    }

    #[test]
    fn extract_pr_number_prefers_trailer_then_mentions() {
        assert_eq!(extract_pr_number("sujet", "texte\nJarvis-PR: #42\n"), Some(42));
        assert_eq!(extract_pr_number("fix bug (#7)", ""), Some(7));
        assert_eq!(extract_pr_number("sujet", "voir PR #9 pour le contexte"), Some(9));
        assert_eq!(extract_pr_number("rien ici", "aucun numero"), None);
        // Trailer wins over a coincidental mention.
        assert_eq!(extract_pr_number("fix (#1)", "Jarvis-PR: #42"), Some(42));
    }

    #[test]
    fn core_patch_detection_guards_predictive_ci() {
        assert!(patch_touches_core("diff --git a/crates/jarvis/src/lib.rs b/crates/jarvis/src/lib.rs\n"));
        assert!(!patch_touches_core("diff --git a/crates/jarvis/src/memory.rs b/crates/jarvis/src/memory.rs\n"));
        assert!(!patch_touches_core("texte libre sans diff"));
    }

    #[test]
    fn learned_ci_filters_follow_past_failures_by_directory() {
        let conn = Connection::open_in_memory().unwrap();
        ensure_forge_schema(&conn).unwrap();
        let patch_memory = "diff --git a/crates/jarvis/src/memory.rs b/crates/jarvis/src/memory.rs\n";
        assert!(learned_ci_filters(&conn, patch_memory).is_empty());
        record_ci_failure(&conn, patch_memory, &["graph::".to_string()]);
        let learned = learned_ci_filters(&conn, patch_memory);
        assert!(learned.contains(&"graph::".to_string()), "same directory re-includes the failed filter: {learned:?}");
        let patch_elsewhere = "diff --git a/desktop/src/App.tsx b/desktop/src/App.tsx\n";
        assert!(learned_ci_filters(&conn, patch_elsewhere).is_empty(), "different directory stays clean");
    }

    #[test]
    fn supersede_parent_prs_closes_sibling() {
        let conn = Connection::open_in_memory().unwrap();
        ensure_forge_schema(&conn).unwrap();
        conn.execute_batch("CREATE TABLE night_queue(id TEXT PRIMARY KEY, parent_id TEXT);").unwrap();
        conn.execute("INSERT INTO night_queue(id,parent_id) VALUES('jobA','par1'),('jobB','par1')", []).unwrap();
        conn.execute("INSERT INTO forge_prs(id,number,job_id,title,branch,created_at) VALUES('prA',1,'jobA','t','night/jobA',1)", []).unwrap();
        conn.execute("INSERT INTO forge_prs(id,number,job_id,title,branch,created_at) VALUES('prB',2,'jobB','t','night/jobB',2)", []).unwrap();
        let closed = supersede_parent_prs(&conn, "jobB", "par1");
        assert_eq!(closed, 1);
        let state_a: String = conn.query_row("SELECT state FROM forge_prs WHERE id='prA'", [], |r| r.get(0)).unwrap();
        let state_b: String = conn.query_row("SELECT state FROM forge_prs WHERE id='prB'", [], |r| r.get(0)).unwrap();
        assert_eq!(state_a, "closed");
        assert_eq!(state_b, "open");
    }

    #[test]
    fn pr_json_links_reverts_both_ways() {
        let conn = Connection::open_in_memory().unwrap();
        ensure_forge_schema(&conn).unwrap();
        conn.execute("INSERT INTO forge_prs(id,number,title,branch,state,checks_json,created_at) VALUES('pr3',3,'Originale','night/x','merged','{}',1)", []).unwrap();
        conn.execute("INSERT INTO forge_prs(id,number,title,branch,state,checks_json,created_at) VALUES('pr5',5,'Revert PR #3: Originale','night/r','open','{\"revert_of\":3}',2)", []).unwrap();
        let orig = pr_json(&conn, "pr3").unwrap();
        assert_eq!(orig.get("reverted_by").and_then(|v| v.as_array()).map(|a| a.len()).unwrap_or(99), 1);
        assert_eq!(orig["reverted_by"][0].as_i64(), Some(5));
        let rev = pr_json(&conn, "pr5").unwrap();
        assert_eq!(rev.get("reverts_number").and_then(|v| v.as_i64()), Some(3));
    }

    #[test]
    fn diff_cache_keyed_by_patch_fingerprint() {
        diff_cache_store("pr-test-cache", "fp1", &json!({"id": "pr-test-cache"}));
        assert!(diff_cache_lookup("pr-test-cache", "fp1").is_some());
        assert!(diff_cache_lookup("pr-test-cache", "fp2").is_none(), "changed patch invalidates");
        assert!(diff_cache_lookup("pr-inconnue", "fp1").is_none());
    }

    #[test]
    fn pr_diff_and_revert_roundtrip() {
        let state = test_state();
        let root = init_git_repo(&state);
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
        let pr = open_pr_for_job(&state, &job, patch, "kilo", None).unwrap();
        let pr_id = pr.get("id").and_then(|v| v.as_str()).unwrap().to_string();
        let diff = pr_diff(&state, &pr_id).unwrap();
        assert_eq!(diff["files"].as_array().unwrap().len(), 1);
        assert_eq!(diff["additions"].as_i64(), Some(1));
        pr_merge(&state, &pr_id).unwrap();
        let rev = pr_revert(&state, &pr_id).unwrap();
        assert_eq!(rev["state"].as_str(), Some("open"));
        let rev_patch = rev["patch"].as_str().unwrap_or("");
        assert!(rev_patch.contains("-world"), "patch de revert doit retirer world: {rev_patch}");
        assert_eq!(rev["checks"]["revert_of"].as_i64(), pr["number"].as_i64());
    }

    #[test]
    fn comments_roundtrip_on_issue_and_pr() {
        let state = test_state();
        let issue = create_issue(&state, "Sujet commenté", "", &[], "owner", None, None, &[]).unwrap();
        let iid = issue["id"].as_str().unwrap().to_string();
        add_comment(&state, "issue", &iid, "owner", "premier commentaire").unwrap();
        add_comment(&state, "issue", &iid, "night-engine", "réponse agent").unwrap();
        let list = list_comments(&state, "issue", &iid).unwrap();
        assert_eq!(list.len(), 2);
        assert_eq!(list[0]["body"].as_str(), Some("premier commentaire"));
        assert!(add_comment(&state, "issue", "inexistant", "owner", "x").is_err());
        assert!(add_comment(&state, "issue", &iid, "owner", "   ").is_err());
    }

    #[test]
    fn review_gate_blocks_merge_until_approved() {
        let state = test_state();
        let _ = state.set_setting("forge.require_review", "1");
        let _ = state.set_setting("forge.ci_enabled", "0");
        let job = {
            let conn = state.store.lock();
            crate::nightengine::ensure_schema(&conn).unwrap();
            crate::nightengine::enqueue(&conn, "Travail revu", "improve_code", "objectif", 5, None).unwrap()
        };
        let pr = open_pr_for_job(&state, &job, "pas un diff", "kilo", None).unwrap();
        let pr_id = pr["id"].as_str().unwrap().to_string();
        let err = pr_merge(&state, &pr_id).unwrap_err();
        assert!(err.contains("revue"), "attendu refus faute de revue: {err}");
        add_review(&state, &pr_id, "owner", "changes_requested", "à corriger").unwrap();
        assert!(pr_merge(&state, &pr_id).is_err(), "changes_requested bloque");
        add_review(&state, &pr_id, "owner", "approved", "ok maintenant").unwrap();
        assert!(pr_merge(&state, &pr_id).is_ok(), "approve (dernier avis) débloque");
    }

    #[test]
    fn merge_queue_processes_in_order_and_stops_on_failure() {
        let state = test_state();
        let _ = state.set_setting("forge.ci_enabled", "0");
        let mk_pr = |state: &Arc<AppState>, title: &str| -> String {
            let job = {
                let conn = state.store.lock();
                crate::nightengine::ensure_schema(&conn).unwrap();
                crate::nightengine::enqueue(&conn, title, "improve_code", "objectif", 5, None).unwrap()
            };
            open_pr_for_job(state, &job, "pas un diff", "kilo", None).unwrap()["id"].as_str().unwrap().to_string()
        };
        // Ordre d'enfilement différent de l'ordre de création : pr_b d'abord.
        let pr_a = mk_pr(&state, "Première créée");
        let pr_b = mk_pr(&state, "Seconde créée");
        queue_enqueue(&state, &pr_b).unwrap();
        queue_enqueue(&state, &pr_a).unwrap();
        let order = queue_list(&state).unwrap();
        assert_eq!(order[0]["pr_id"].as_str(), Some(pr_b.as_str()), "FIFO sur l'enfilement");
        let res = process_merge_queue(&state).unwrap();
        assert_eq!(res["merged"].as_array().unwrap().len(), 2);
        assert_eq!(res["remaining"].as_i64(), Some(0));
        assert!(queue_list(&state).unwrap().is_empty());
        // Échec CI : la première sort de la file, la seconde reste en attente.
        let _ = state.set_setting("forge.ci_enabled", "1");
        let _ = state.set_setting("forge.ci_command", "exit 3");
        let pr_c = mk_pr(&state, "C va échouer");
        let pr_d = mk_pr(&state, "D attend");
        queue_enqueue(&state, &pr_c).unwrap();
        queue_enqueue(&state, &pr_d).unwrap();
        let res2 = process_merge_queue(&state).unwrap();
        assert!(!res2["failed"].is_null(), "échec attendu: {res2}");
        assert_eq!(res2["remaining"].as_i64(), Some(1));
        assert_eq!(queue_list(&state).unwrap()[0]["pr_id"].as_str(), Some(pr_d.as_str()));
    }

    #[test]
    fn predictive_ci_filters_map_patch_paths_to_modules() {
        let patch = "diff --git a/crates/jarvis/src/forge.rs b/crates/jarvis/src/forge.rs\n--- a/crates/jarvis/src/forge.rs\n+++ b/crates/jarvis/src/forge.rs\n@@ -1 +1 @@\n-x\n+y\ndiff --git a/crates/jarvis/src/nightengine.rs b/crates/jarvis/src/nightengine.rs\n--- a/crates/jarvis/src/nightengine.rs\n+++ b/crates/jarvis/src/nightengine.rs\n@@ -1 +1 @@\n-x\n+y\ndiff --git a/crates/jarvis/src/lib.rs b/crates/jarvis/src/lib.rs\n--- a/crates/jarvis/src/lib.rs\n+++ b/crates/jarvis/src/lib.rs\n@@ -1 +1 @@\n-x\n+y\n";
        let filters = ci_filters_for_patch(patch);
        assert!(filters.contains(&"forge::".to_string()), "filters: {filters:?}");
        assert!(filters.contains(&"nightengine::".to_string()));
        assert!(!filters.iter().any(|f| f.contains("lib")), "lib.rs sans filtre: {filters:?}");
        assert_eq!(ci_module_filter("crates/core/src/store.rs").as_deref(), Some("store::"));
    }

    #[test]
    fn changelog_enriches_commits_with_merged_prs() {
        let state = test_state();
        let root = init_git_repo(&state);
        std::fs::write(root.join("a.txt"), "v1\n").unwrap();
        git_ok(&root, &["add", "-A"]);
        git_ok(&root, &["commit", "-m", "base v1"]);
        git_ok(&root, &["tag", "v1.0"]);
        // Une vraie PR #1 en base pour l'enrichissement trailer.
        let _ = state.set_setting("forge.ci_enabled", "0");
        let job = {
            let conn = state.store.lock();
            crate::nightengine::ensure_schema(&conn).unwrap();
            crate::nightengine::enqueue(&conn, "Ajoute la feature", "improve_code", "objectif", 5, None).unwrap()
        };
        let pr = open_pr_for_job(&state, &job, "pas un diff", "kilo", None).unwrap();
        let n = pr["number"].as_i64().unwrap();
        std::fs::write(root.join("a.txt"), "v1\nfeature\n").unwrap();
        git_ok(&root, &["add", "-A"]);
        git_ok(&root, &["commit", "-m", "feat: enrichi", "-m", &format!("Jarvis-PR: #{n} (kilo relu par personne)")]);
        let cl = changelog(&state, Some("v1.0"), None).unwrap();
        let text = cl["text"].as_str().unwrap_or("");
        assert!(text.contains("feat: enrichi"), "changelog: {text}");
        assert!(text.contains(&format!("PR #{n}")), "trailer enrichi: {text}");
        assert_eq!(cl["commits"].as_array().unwrap().len(), 1);
    }

    #[test]
    fn bisect_finds_first_bad_commit() {
        let state = test_state();
        let root = init_git_repo(&state);
        std::fs::write(root.join("a.txt"), "bon\n").unwrap();
        std::fs::write(root.join("check.py"), "import sys\nsys.exit(0 if 'bad' not in open('a.txt').read() else 1)\n").unwrap();
        git_ok(&root, &["add", "-A"]);
        git_ok(&root, &["commit", "-m", "bon"]);
        let head = |root: &Path| -> String {
            let out = std::process::Command::new("git").arg("-C").arg(root).args(["rev-parse", "HEAD"]).output().unwrap();
            String::from_utf8_lossy(&out.stdout).trim().to_string()
        };
        let good = head(&root);
        std::fs::write(root.join("a.txt"), "bad\n").unwrap();
        git_ok(&root, &["add", "-A"]);
        git_ok(&root, &["commit", "-m", "mauvais coupable"]);
        let culprit = head(&root);
        std::fs::write(root.join("a.txt"), "bad\nencore\n").unwrap();
        git_ok(&root, &["add", "-A"]);
        git_ok(&root, &["commit", "-m", "encore mauvais"]);
        #[cfg(windows)]
        let checker = "python check.py";
        #[cfg(not(windows))]
        let checker = "python3 check.py";
        let res = bisect(&state, &good, "HEAD", checker).unwrap();
        assert_eq!(res["culprit"].as_str(), Some(culprit.as_str()), "bisect: {res}");
        assert_eq!(res["subject"].as_str(), Some("mauvais coupable"));
    }

    #[test]
    fn repo_graph_links_parents_tips_and_merges() {
        let state = test_state();
        let root = init_git_repo(&state);
        let branch_of = |root: &Path| -> String {
            let out = std::process::Command::new("git").arg("-C").arg(root).args(["rev-parse", "--abbrev-ref", "HEAD"]).output().unwrap();
            String::from_utf8_lossy(&out.stdout).trim().to_string()
        };
        std::fs::write(root.join("a.txt"), "base\n").unwrap();
        git_ok(&root, &["add", "-A"]);
        git_ok(&root, &["commit", "-m", "base"]);
        let main = branch_of(&root);
        git_ok(&root, &["checkout", "-b", "dev"]);
        std::fs::write(root.join("b.txt"), "dev\n").unwrap();
        git_ok(&root, &["add", "-A"]);
        git_ok(&root, &["commit", "-m", "sur dev"]);
        git_ok(&root, &["checkout", &main]);
        std::fs::write(root.join("c.txt"), "main\n").unwrap();
        git_ok(&root, &["add", "-A"]);
        git_ok(&root, &["commit", "-m", "sur main"]);
        git_ok(&root, &["merge", "--no-ff", "dev", "-m", "merge dev"]);
        let g = repo_graph(&state, 50).unwrap();
        let commits = g["commits"].as_array().unwrap();
        assert!(commits.len() >= 4, "graphe: {commits:?}");
        let merge = commits.iter().find(|c| c["subject"] == "merge dev").expect("merge commit présent");
        assert_eq!(merge["parents"].as_array().unwrap().len(), 2, "merge à 2 parents: {merge}");
        let tip_names: Vec<&str> = g["tips"].as_array().unwrap().iter().map(|t| t["name"].as_str().unwrap_or("")).collect();
        assert!(tip_names.contains(&main.as_str()), "tip branche courante ({main}): {tip_names:?}");
        assert!(tip_names.contains(&"dev"), "tip branche dev: {tip_names:?}");
        assert!(commits.iter().all(|c| c["short"].as_str().map(|s| s.len()) == Some(7)), "shorts de 7: {commits:?}");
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
