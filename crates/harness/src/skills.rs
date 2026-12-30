//! Skills engine: SKILL.md discovery, selective loading, traced invocation.
//!
//! The file format is deliberately the one the desktop app already uses
//! (`crates/jarvis/src/skills.rs`): a `---` header with `title`/`when`/
//! `tags`/`version`/`uses`, then a Markdown body a human can read, edit and
//! delete. Anthropic-style `name`/`description` frontmatter is also accepted
//! (`description` maps to `when`) so skills written for other harnesses
//! load here unmodified. Discovery never fails whole: a malformed SKILL.md
//! is skipped and reported in `discovery_report`, because one broken file
//! must not mute the rest (same stance as the desktop loader).
//!
//! Invocation is traced twice: a `SkillInvoked` journal event when a run_id
//! is supplied, and the persisted `uses` counter in the header.

use crate::clock::{Clock, SystemClock};
use crate::journal::{Journal, JournalEvent};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::Arc;

pub const SKILL_FILE: &str = "SKILL.md";
const MAX_BODY: usize = 120_000;
const CATALOGUE_MAX: usize = 40;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Skill {
    pub name: String,
    pub title: String,
    /// When to use it, one sentence — the field a router reads first.
    pub when: String,
    pub tags: Vec<String>,
    pub body: String,
    pub version: u32,
    pub uses: u32,
}

impl Skill {
    pub fn draft(title: &str, when: &str, tags: &[&str], body: &str) -> Skill {
        Skill {
            name: slug(title),
            title: title.trim().to_string(),
            when: when.trim().to_string(),
            tags: tags.iter().map(|t| t.trim().to_string()).filter(|t| !t.is_empty()).collect(),
            body: body.trim().to_string(),
            version: 1,
            uses: 0,
        }
    }
}

fn slug(title: &str) -> String {
    let mut out = String::new();
    let mut dash = false;
    for ch in title.chars() {
        if ch.is_ascii_alphanumeric() {
            out.push(ch.to_ascii_lowercase());
            dash = false;
        } else if !dash && !out.is_empty() {
            out.push('-');
            dash = true;
        }
        if out.len() >= 48 {
            break;
        }
    }
    while out.ends_with('-') {
        out.pop();
    }
    if out.is_empty() { "skill".to_string() } else { out }
}

pub fn clean_name(name: &str) -> Result<String, String> {
    let trimmed = name.trim().trim_matches('/');
    if trimmed.is_empty() {
        return Err("empty skill name".into());
    }
    for part in trimmed.split('/') {
        if part.is_empty() || part == "." || part == ".." {
            return Err(format!("refused skill name: {name}"));
        }
        if !part.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-' || c == '_') {
            return Err(format!("refused skill name: {name}"));
        }
    }
    Ok(trimmed.to_string())
}

/// Parse one SKILL.md. `name` is the folder name (the on-disk identity).
pub fn parse(text: &str, name: &str) -> Result<Skill, String> {
    let mut header: BTreeMap<String, String> = BTreeMap::new();
    let mut body_lines: Vec<&str> = Vec::new();
    let mut lines = text.lines().peekable();
    let mut in_header = false;
    if lines.peek().map(|l| l.trim() == "---").unwrap_or(false) {
        lines.next();
        in_header = true;
    }
    for line in lines {
        if in_header {
            if line.trim() == "---" {
                in_header = false;
                continue;
            }
            if let Some((k, v)) = line.split_once(':') {
                header.insert(k.trim().to_lowercase(), v.trim().trim_matches('"').to_string());
            }
            continue;
        }
        body_lines.push(line);
    }
    if in_header {
        return Err(format!("skill {name}: unterminated --- header"));
    }
    let body = body_lines.join("\n").trim().to_string();
    if body.len() > MAX_BODY {
        return Err(format!("skill {name}: body exceeds {MAX_BODY} bytes"));
    }
    let tags = header
        .get("tags")
        .map(|raw| raw.split(',').map(|t| t.trim().to_string()).filter(|t| !t.is_empty()).collect())
        .unwrap_or_default();
    let parse_u32 = |key: &str| header.get(key).and_then(|v| v.parse().ok()).unwrap_or(0);
    Ok(Skill {
        name: name.to_string(),
        title: header.get("title").cloned().unwrap_or_else(|| name.to_string()),
        when: header
            .get("when")
            .cloned()
            .or_else(|| header.get("description").cloned())
            .unwrap_or_default(),
        tags,
        body,
        version: parse_u32("version").max(1),
        uses: parse_u32("uses"),
    })
}

pub fn render(skill: &Skill) -> String {
    format!(
        "---\ntitle: {}\nwhen: {}\ntags: {}\nversion: {}\nuses: {}\n---\n\n{}\n",
        skill.title.replace('\n', " "),
        skill.when.replace('\n', " "),
        skill.tags.join(", "),
        skill.version,
        skill.uses,
        skill.body.trim()
    )
}

#[derive(Clone, Debug, Default)]
pub struct DiscoveryReport {
    pub skills: Vec<Skill>,
    /// Files found but refused, with the reason. Empty means a clean tree.
    pub errors: Vec<String>,
}

pub struct SkillEngine {
    roots: Vec<PathBuf>,
    journal: Option<Arc<Journal>>,
    clock: Arc<dyn Clock>,
}

impl SkillEngine {
    /// Roots are searched in order; on a name collision the FIRST root wins
    /// (put user roots before shipped ones to let the owner override).
    pub fn new(roots: Vec<PathBuf>) -> SkillEngine {
        SkillEngine { roots, journal: None, clock: Arc::new(SystemClock) }
    }

    pub fn with_journal(mut self, journal: Arc<Journal>) -> SkillEngine {
        self.journal = Some(journal);
        self
    }

    pub fn discover(&self) -> DiscoveryReport {
        let mut skills: Vec<Skill> = Vec::new();
        let mut errors = Vec::new();
        let mut seen: HashSet<String> = HashSet::new();
        for root in &self.roots {
            let Ok(entries) = std::fs::read_dir(root) else { continue };
            let mut dirs: Vec<PathBuf> = entries.flatten().map(|e| e.path()).filter(|p| p.is_dir()).collect();
            dirs.sort();
            for dir in dirs {
                let file = dir.join(SKILL_FILE);
                let Some(name) = dir.file_name().map(|n| n.to_string_lossy().to_string()) else { continue };
                if seen.contains(&name) {
                    continue;
                }
                let Ok(text) = std::fs::read_to_string(&file) else { continue };
                match parse(&text, &name) {
                    Ok(skill) => {
                        seen.insert(name);
                        skills.push(skill);
                    }
                    Err(e) => errors.push(e),
                }
            }
        }
        skills.sort_by(|a, b| a.name.cmp(&b.name));
        DiscoveryReport { skills, errors }
    }

    pub fn names(&self) -> Vec<String> {
        self.discover().skills.into_iter().map(|s| s.name).collect()
    }

    pub fn read(&self, name: &str) -> Result<Skill, String> {
        let name = clean_name(name)?;
        for root in &self.roots {
            let file = root.join(&name).join(SKILL_FILE);
            if file.exists() {
                let text = std::fs::read_to_string(&file).map_err(|e| format!("skill {name} unreadable: {e}"))?;
                return parse(&text, &name);
            }
        }
        Err(format!("skill {name} not found"))
    }

    /// Selective loading: score every discovered skill against the query's
    /// tokens (tags weigh most, then title/name, then the `when` line) and
    /// return the best `limit`, best first. Zero-score skills are excluded:
    /// loading everything is the failure mode this exists to prevent.
    pub fn select(&self, query: &str, limit: usize) -> Vec<Skill> {
        let tokens: HashSet<String> = tokenize(query);
        if tokens.is_empty() {
            return Vec::new();
        }
        let mut scored: Vec<(i64, Skill)> = self
            .discover()
            .skills
            .into_iter()
            .map(|s| (score(&s, &tokens), s))
            .filter(|(n, _)| *n > 0)
            .collect();
        scored.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| a.1.name.cmp(&b.1.name)));
        scored.truncate(limit.max(1));
        scored.into_iter().map(|(_, s)| s).collect()
    }

    /// Load a skill for a run: journal the invocation and persist the use.
    /// Returns the skill body to put in front of the model.
    pub fn invoke(&self, name: &str, run_id: Option<&str>) -> Result<Skill, String> {
        let mut skill = self.read(name)?;
        if let Some(j) = &self.journal {
            if let Some(run_id) = run_id {
                j.record(JournalEvent::SkillInvoked {
                    run_id: run_id.to_string(),
                    skill: skill.name.clone(),
                    ts: self.clock.now_ms(),
                });
            }
        }
        skill.uses = skill.uses.saturating_add(1);
        // Persist the counter (best effort: a read-only skills tree must not
        // make invocation fail — the journal entry above is the record).
        let _ = self.write(&skill);
        skill.version = skill.version.max(1);
        Ok(skill)
    }

    /// Write (or rewrite) a skill atomically: temp file then rename, so a
    /// crash leaves the old version intact.
    pub fn write(&self, skill: &Skill) -> Result<PathBuf, String> {
        let name = clean_name(&skill.name)?;
        if skill.body.trim().is_empty() {
            return Err("a skill without a body teaches nothing".into());
        }
        let root = self.roots.first().ok_or("no skills root configured")?;
        let dir = root.join(&name);
        std::fs::create_dir_all(&dir).map_err(|e| format!("cannot create {}: {e}", dir.display()))?;
        let file = dir.join(SKILL_FILE);
        let tmp = file.with_extension("tmp");
        std::fs::write(&tmp, render(skill)).map_err(|e| format!("cannot write {}: {e}", tmp.display()))?;
        std::fs::rename(&tmp, &file).map_err(|e| format!("cannot install {}: {e}", file.display()))?;
        Ok(file)
    }

    /// Compact catalogue for a system prompt: name + when, never bodies.
    pub fn catalogue(&self) -> String {
        let skills = self.discover().skills;
        if skills.is_empty() {
            return String::new();
        }
        let mut out = String::from("\nSkills available (read one before using it):\n");
        for s in skills.iter().take(CATALOGUE_MAX) {
            if s.when.is_empty() {
                out.push_str(&format!("- {}\n", s.name));
            } else {
                out.push_str(&format!("- {} — when: {}\n", s.name, s.when));
            }
        }
        out
    }
}

fn tokenize(text: &str) -> HashSet<String> {
    text.to_lowercase()
        .split(|c: char| !c.is_ascii_alphanumeric() && c != '-' && c != '_')
        .filter(|t| t.len() >= 3)
        .map(str::to_string)
        .collect()
}

fn score(skill: &Skill, tokens: &HashSet<String>) -> i64 {
    let mut n: i64 = 0;
    for tag in &skill.tags {
        if tokens.contains(&tag.to_lowercase()) {
            n += 3;
        }
    }
    if tokens.contains(&skill.name.to_lowercase()) {
        n += 2;
    }
    for tok in tokenize(&skill.title) {
        if tokens.contains(tok.as_str()) {
            n += 2;
        }
    }
    for tok in tokenize(&skill.when) {
        if tokens.contains(&tok) {
            n += 1;
        }
    }
    n
}

/// The skills shipped with the harness crate (ponytail, tdd,
/// systematic-debugging, verification-before-completion), by manifest path.
pub fn shipped_skills_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("skills")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_root(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "harness-skills-{tag}-{}-{}",
            std::process::id(),
            std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos()
        ));
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn write_skill(root: &Path, name: &str, text: &str) {
        let dir = root.join(name);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join(SKILL_FILE), text).unwrap();
    }

    #[test]
    fn parse_accepts_desktop_and_anthropic_headers() {
        let desktop = "---\ntitle: Rust Tests\nwhen: when writing Rust tests\ntags: rust, tests\nversion: 2\nuses: 5\n---\n\nBody text.\n";
        let s = parse(desktop, "rust-tests").unwrap();
        assert_eq!(s.title, "Rust Tests");
        assert_eq!(s.when, "when writing Rust tests");
        assert_eq!(s.tags, vec!["rust".to_string(), "tests".to_string()]);
        assert_eq!((s.version, s.uses), (2, 5));
        assert_eq!(s.body, "Body text.");

        let anthropic = "---\nname: debugging\ndescription: Use when a bug resists\n---\n\nSteps.\n";
        let s2 = parse(anthropic, "debugging").unwrap();
        assert_eq!(s2.when, "Use when a bug resists");

        assert!(parse("---\ntitle: x\nno end", "x").is_err());
    }

    #[test]
    fn discovery_skips_broken_files_but_reports_them() {
        let root = temp_root("disc");
        write_skill(&root, "good", "---\ntitle: Good\nwhen: for good things\n---\n\nOK.\n");
        write_skill(&root, "broken", "---\ntitle: never closed\n");
        let engine = SkillEngine::new(vec![root.clone()]);
        let report = engine.discover();
        assert_eq!(report.skills.len(), 1);
        assert_eq!(report.skills[0].name, "good");
        assert_eq!(report.errors.len(), 1);
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn select_loads_only_relevant_skills() {
        let root = temp_root("sel");
        write_skill(&root, "rust-tests", "---\ntitle: Rust testing\nwhen: when verifying Rust code with cargo test\ntags: rust, cargo\n---\n\nRun cargo test.\n");
        write_skill(&root, "cooking", "---\ntitle: Cooking\nwhen: when preparing food\ntags: kitchen\n---\n\nBoil water.\n");
        let engine = SkillEngine::new(vec![root.clone()]);
        let picked = engine.select("please verify the rust code with cargo test", 5);
        assert_eq!(picked.len(), 1);
        assert_eq!(picked[0].name, "rust-tests");
        assert!(engine.select("quantum chromodynamics", 5).is_empty());
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn invoke_journals_and_persists_the_use_counter() {
        let root = temp_root("inv");
        write_skill(&root, "demo", "---\ntitle: Demo\nwhen: for demos\nuses: 2\n---\n\nDo the demo.\n");
        let journal = Arc::new(Journal::in_memory());
        let engine = SkillEngine::new(vec![root.clone()]).with_journal(journal.clone());
        let skill = engine.invoke("demo", Some("run-9")).unwrap();
        assert_eq!(skill.uses, 3);
        let events = journal.events_for("run-9");
        assert_eq!(events.len(), 1);
        assert_eq!(engine.read("demo").unwrap().uses, 3);
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn shipped_skills_discover_and_select() {
        let engine = SkillEngine::new(vec![shipped_skills_root()]);
        let report = engine.discover();
        assert!(report.errors.is_empty(), "{:?}", report.errors);
        let names: Vec<&str> = report.skills.iter().map(|s| s.name.as_str()).collect();
        for expected in ["ponytail", "tdd", "systematic-debugging", "verification-before-completion"] {
            assert!(names.contains(&expected), "missing shipped skill {expected}; have {names:?}");
        }
        let picked = engine.select("simplest change stdlib reuse existing code delete", 3);
        assert_eq!(picked[0].name, "ponytail");
        assert!(engine.catalogue().contains("ponytail"));
    }

    #[test]
    fn clean_name_refuses_escapes() {
        assert!(clean_name("../evil").is_err());
        assert!(clean_name("Upper Case").is_err());
        assert_eq!(clean_name("ok-name_1").unwrap(), "ok-name_1");
    }
}
