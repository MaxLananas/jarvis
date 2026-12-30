//! Context v2: hierarchical repo-map, episodic-memory hook, tool-output
//! compression, stable-prefix prompt assembly.
//!
//! Everything here is about keeping the model's context *bounded and
//! cache-friendly*: a ranked map of the repo instead of a tree dump,
//! tool output compressed before it is fed back, and a prompt whose
//! leading bytes are identical turn after turn so provider prompt
//! caching can hit (the stable prefix is decisions + instructions +
//! repo-map; only the tail moves).
//!
//! `MemoryHook` is the decoupling seam for the app's long-term memory:
//! the harness owns the contract (pin decisions, summarize episodes,
//! recall), an external memory implementation plugs in later without
//! the harness knowing anything about it.

use crate::provider::{estimate_tokens, Message};
use serde_json::Value;
use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::Arc;

// ─────────────────────────────────────────────────────────────────────────────
// Tool-output compression
// ─────────────────────────────────────────────────────────────────────────────

/// Compress tool output before it re-enters a prompt:
/// - consecutive duplicate lines collapse to one `×N` line;
/// - JSON is re-emitted minified (whitespace is not information);
/// - over-long text keeps a head and a tail with a counted marker
///   (omitted lines and approximate tokens), never a silent cut.
pub fn compress_output(text: &str, max_chars: usize) -> String {
    let deduped = dedup_consecutive_lines(text);
    let text = match serde_json::from_str::<Value>(&deduped) {
        Ok(v) => v.to_string(),
        Err(_) => deduped,
    };
    if text.len() <= max_chars {
        return text;
    }
    let total_lines = text.lines().count();
    let head_chars = (max_chars as f64 * 0.6) as usize;
    let tail_chars = max_chars.saturating_sub(head_chars);
    let head: String = text.chars().take(head_chars).collect();
    let tail_start = text.char_indices().nth_back(tail_chars / 4).map(|(i, _)| i).unwrap_or(0);
    let tail = &text[tail_start..];
    let omitted_chars = text.len().saturating_sub(head.len() + tail.len());
    let omitted_lines = total_lines.saturating_sub(head.lines().count() + tail.lines().count());
    format!(
        "{head}\n[... compressed: {omitted_lines} lines / ~{} tokens omitted ...]\n{tail}",
        estimate_tokens(&"x".repeat(omitted_chars.min(1_000_000)))
    )
}

fn dedup_consecutive_lines(text: &str) -> String {
    let mut out: Vec<String> = Vec::new();
    let mut last: Option<&str> = None;
    let mut run = 0usize;
    for line in text.lines() {
        if Some(line) == last {
            run += 1;
            continue;
        }
        if run > 0 {
            if let Some(prev) = out.last_mut() {
                let count = run + 1;
                *prev = format!("{prev} ×{count}");
            }
            run = 0;
        }
        last = Some(line);
        out.push(line.to_string());
    }
    if run > 0 {
        if let Some(prev) = out.last_mut() {
            let count = run + 1;
            *prev = format!("{prev} ×{count}");
        }
    }
    out.join("\n")
}

// ─────────────────────────────────────────────────────────────────────────────
// Repo-map: ranked, bounded, symbolic
// ─────────────────────────────────────────────────────────────────────────────

#[derive(Clone, Debug, PartialEq)]
pub struct RepoEntry {
    pub path: String,
    pub lang: String,
    pub bytes: u64,
    pub score: i64,
    pub symbols: Vec<String>,
}

const SKIP_DIRS: &[&str] = &[".git", "target", "node_modules", "dist", ".arena", ".cache"];

fn lang_of(path: &Path) -> &'static str {
    match path.extension().and_then(|e| e.to_str()).unwrap_or("") {
        "rs" => "rust",
        "ts" | "tsx" => "typescript",
        "js" | "jsx" | "mjs" => "javascript",
        "py" => "python",
        "go" => "go",
        "md" => "markdown",
        "toml" => "toml",
        "json" => "json",
        "css" => "css",
        "tsx" => "typescript",
        _ => "text",
    }
}

fn extract_symbols(text: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for line in text.lines().take(4000) {
        let t = line.trim_start();
        let mut push = |name: &str| {
            let name = name.trim();
            if !name.is_empty() && name.len() <= 48 && !out.iter().any(|s| s == name) && out.len() < 12 {
                out.push(name.to_string());
            }
        };
        for kw in ["fn ", "pub fn ", "struct ", "enum ", "trait ", "impl ", "class ", "def ", "async fn ", "export function ", "function "] {
            if let Some(rest) = t.strip_prefix(kw) {
                let name: String = rest.chars().take_while(|c| c.is_ascii_alphanumeric() || *c == '_').collect();
                push(&name);
                break;
            }
        }
    }
    out
}

fn tokenize(query: &str) -> HashSet<String> {
    query
        .to_lowercase()
        .split(|c: char| !c.is_ascii_alphanumeric() && c != '_')
        .filter(|t| t.len() >= 3)
        .map(str::to_string)
        .collect()
}

/// Walk the tree (jailed by construction: everything under `root`), score
/// files against the query, and return at most `max_files` entries, best
/// first. Content is sampled (first 64 KiB) so the map stays cheap on big
/// repos; unreadable/binary files still appear, unscored by content.
pub fn repo_map_entries(root: &Path, query: &str, max_files: usize) -> Vec<RepoEntry> {
    let tokens = tokenize(query);
    let mut entries: Vec<RepoEntry> = Vec::new();
    walk(root, root, &tokens, &mut entries, max_files.saturating_mul(4).max(64));
    entries.sort_by(|a, b| b.score.cmp(&a.score).then_with(|| a.path.cmp(&b.path)));
    entries.truncate(max_files.max(1));
    entries
}

fn walk(dir: &Path, root: &Path, tokens: &HashSet<String>, out: &mut Vec<RepoEntry>, cap: usize) {
    if out.len() >= cap {
        return;
    }
    let Ok(rd) = std::fs::read_dir(dir) else { return };
    let mut paths: Vec<PathBuf> = rd.flatten().map(|e| e.path()).collect();
    paths.sort();
    for p in paths {
        if out.len() >= cap {
            return;
        }
        let name = p.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
        if p.is_dir() {
            if !SKIP_DIRS.contains(&name.as_str()) {
                walk(&p, root, tokens, out, cap);
            }
            continue;
        }
        let rel = p.strip_prefix(root).unwrap_or(&p).to_string_lossy().replace('\\', "/");
        let lang = lang_of(&p);
        let mut score: i64 = 0;
        let rel_lower = rel.to_lowercase();
        for tok in tokens {
            if rel_lower.contains(tok.as_str()) {
                score += 3;
            }
        }
        let bytes = std::fs::metadata(&p).map(|m| m.len()).unwrap_or(0);
        let mut symbols = Vec::new();
        if bytes <= 1_048_576 && matches!(lang, "rust" | "typescript" | "javascript" | "python" | "go") {
            if let Ok(mut f) = std::fs::File::open(&p) {
                use std::io::Read;
                let mut buf = vec![0u8; 65_536];
                if let Ok(n) = f.read(&mut buf) {
                    buf.truncate(n);
                    let text = String::from_utf8_lossy(&buf);
                    symbols = extract_symbols(&text);
                    let lower = text.to_lowercase();
                    for tok in tokens {
                        let hits = lower.matches(tok.as_str()).count().min(10);
                        score += hits as i64;
                    }
                    for sym in &symbols {
                        if tokens.contains(&sym.to_lowercase()) {
                            score += 4;
                        }
                    }
                }
            }
        }
        out.push(RepoEntry { path: rel, lang: lang.to_string(), bytes, score, symbols });
    }
}

/// Render the ranked entries as a bounded, hierarchical context block:
/// grouped by top-level directory, best matches first.
pub fn render_repo_map(entries: &[RepoEntry], max_chars: usize) -> String {
    let mut out = String::from("Repository map (ranked for the task):\n");
    let mut current_group = String::new();
    for e in entries {
        let group = e.path.split('/').next().unwrap_or("").to_string();
        if group != current_group {
            current_group = group.clone();
            out.push_str(&format!("\n{group}/\n"));
        }
        let sym = if e.symbols.is_empty() {
            String::new()
        } else {
            format!(" — {}", e.symbols.join(", "))
        };
        let line = format!("  {} ({}, {} B){sym}\n", e.path, e.lang, e.bytes);
        if out.len() + line.len() > max_chars {
            out.push_str("  [... map truncated ...]\n");
            break;
        }
        out.push_str(&line);
    }
    out
}

// ─────────────────────────────────────────────────────────────────────────────
// MemoryHook: the decoupling seam for app memory (agent 3 plugs in later)
// ─────────────────────────────────────────────────────────────────────────────

/// Contract between the harness context and an external memory system.
/// The harness guarantees: decisions are reported exactly once, in order
/// (`on_decision`); compaction asks the hook to summarize episodes before
/// falling back to local truncation; recall is asked at boot/context-build
/// time, never per-token.
pub trait MemoryHook: Send + Sync {
    fn on_decision(&self, decision: &str);
    fn summarize_episode(&self, turns: &[String]) -> String;
    fn recall(&self, query: &str, limit: usize) -> Vec<String>;
}

/// In-memory hook used by tests and headless runs: keeps decisions and
/// episodic summaries in RAM, recalls by keyword overlap.
#[derive(Default)]
pub struct InMemoryHook {
    decisions: std::sync::Mutex<Vec<String>>,
    episodes: std::sync::Mutex<Vec<String>>,
}

impl MemoryHook for InMemoryHook {
    fn on_decision(&self, decision: &str) {
        self.decisions.lock().expect("hook poisoned").push(decision.to_string());
    }

    fn summarize_episode(&self, turns: &[String]) -> String {
        let summary = crate::planner::truncate_summarize(turns);
        self.episodes.lock().expect("hook poisoned").push(summary.clone());
        summary
    }

    fn recall(&self, query: &str, limit: usize) -> Vec<String> {
        let tokens = tokenize(query);
        let mut hits: Vec<String> = self
            .decisions
            .lock()
            .expect("hook poisoned")
            .iter()
            .filter(|d| tokenize(d).iter().any(|t| tokens.contains(t)))
            .cloned()
            .collect();
        hits.truncate(limit.max(1));
        hits
    }
}

// ─────────────────────────────────────────────────────────────────────────────
// Stable-prefix prompt assembly (provider-cache friendly)
// ─────────────────────────────────────────────────────────────────────────────

/// Builds the message list for a model turn so the leading bytes are
/// identical across turns of a run: `[system: stable prefix][system:
/// history][user task]`. `stable_hash` lets callers/logs verify the
/// prefix did not drift mid-run (a drift silently destroys prompt-cache
/// hits on Anthropic/OpenAI).
pub struct PromptAssembler {
    pub stable_prefix: String,
}

impl PromptAssembler {
    /// `instructions` + pinned `decisions` + optional `repo_map` form the
    /// stable prefix. The caller rebuilds this when — and only when — one
    /// of those inputs changes.
    pub fn new(instructions: &str, decisions: &[String], repo_map: Option<&str>) -> PromptAssembler {
        let mut prefix = String::from(instructions.trim());
        if !decisions.is_empty() {
            prefix.push_str("\n\nPinned decisions (do not contradict):\n");
            for d in decisions {
                prefix.push_str(&format!("- {d}\n"));
            }
        }
        if let Some(map) = repo_map {
            if !map.is_empty() {
                prefix.push_str("\n\n");
                prefix.push_str(map);
            }
        }
        PromptAssembler { stable_prefix: prefix }
    }

    pub fn stable_hash(&self) -> String {
        // FNV-1a hex — same tiny hash as the store idempotency keys.
        let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
        for b in self.stable_prefix.as_bytes() {
            hash ^= *b as u64;
            hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
        }
        format!("{hash:016x}")
    }

    pub fn messages(&self, history: &str, task: impl Into<String>) -> Vec<Message> {
        let mut out = vec![Message::system(self.stable_prefix.clone())];
        let history = history.trim();
        if !history.is_empty() {
            out.push(Message::system(format!("Run history so far:\n{history}")));
        }
        out.push(Message::user(task));
        out
    }
}

pub type SharedHook = Arc<dyn MemoryHook>;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn compression_dedupes_and_marks_truncation_with_counts() {
        let text = "same\nsame\nsame\nother\n".repeat(50);
        let out = compress_output(&text, 400);
        assert!(out.contains("×150") || out.contains("same ×"), "{out}");
        assert!(out.contains("tokens omitted"), "{out}");
        assert!(out.len() < 700, "{}", out.len());
    }

    #[test]
    fn compression_minifies_json() {
        let out = compress_output("{ \"a\" : 1,   \"b\" : [ 1, 2 ] }", 10_000);
        assert_eq!(out, "{\"a\":1,\"b\":[1,2]}");
    }

    fn fixture_tree(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "harness-repomap-{tag}-{}-{}",
            std::process::id(),
            std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos()
        ));
        std::fs::create_dir_all(dir.join("src")).unwrap();
        std::fs::create_dir_all(dir.join("docs")).unwrap();
        std::fs::write(dir.join("src/parser.rs"), "pub fn parse_tokens(input: &str) {}\nstruct Lexer;\nfn helper() {}\n").unwrap();
        std::fs::write(dir.join("src/main.rs"), "fn main() {}\n").unwrap();
        std::fs::write(dir.join("docs/notes.md"), "parser parser parser\n").unwrap();
        dir
    }

    #[test]
    fn repo_map_ranks_relevant_files_first_and_extracts_symbols() {
        let dir = fixture_tree("rank");
        let entries = repo_map_entries(&dir, "parser tokens lexer", 10);
        assert!(!entries.is_empty());
        assert_eq!(entries[0].path, "src/parser.rs", "{entries:?}");
        assert!(entries[0].symbols.contains(&"parse_tokens".to_string()), "{:?}", entries[0].symbols);
        let rendered = render_repo_map(&entries, 400);
        assert!(rendered.contains("src/parser.rs"));
        assert!(rendered.len() <= 460);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn memory_hook_records_decisions_and_recalls_by_keyword() {
        let hook = InMemoryHook::default();
        hook.on_decision("use the jailed root for all writes");
        hook.on_decision("deploy happens on Fridays");
        let hits = hook.recall("where do writes go? jailed root", 5);
        assert_eq!(hits.len(), 1);
        assert!(hits[0].contains("jailed"));
        let summary = hook.summarize_episode(&["turn one".into(), "turn two".into()]);
        assert!(summary.contains("turn one"));
    }

    #[test]
    fn stable_prefix_hash_is_constant_for_same_inputs() {
        let a = PromptAssembler::new("Be brief.", &["d1".into()], None);
        let b = PromptAssembler::new("Be brief.", &["d1".into()], None);
        assert_eq!(a.stable_hash(), b.stable_hash());
        let c = PromptAssembler::new("Be brief.", &["d2".into()], None);
        assert_ne!(a.stable_hash(), c.stable_hash());
        let msgs = a.messages("did x", "next task");
        assert_eq!(msgs.len(), 3);
        assert!(msgs[0].content.contains("Pinned decisions"));
        assert_eq!(msgs[2].role, "user");
    }
}
