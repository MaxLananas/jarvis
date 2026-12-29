//! Notes as portable Markdown files with a small frontmatter block.
//!
//! The files are the source of truth: they can be opened in any editor without the app or an
//! Internet connection. SQLite holds only the search index and a metadata mirror. Links are
//! `[[target]]` or `[[target|label]]`, tags are `#tag`, and backlinks are computed by scanning
//! the files so a note edited outside the app is still found.

use crate::store::now;
use chrono::Datelike;
use rusqlite::{params, Connection};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::path::{Path, PathBuf};

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Note {
    pub id: String,
    pub title: String,
    pub tags: Vec<String>,
    pub favorite: bool,
    pub project_id: Option<String>,
    pub body: String,
    pub created_at: i64,
    pub updated_at: i64,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct NoteSummary {
    pub id: String,
    pub title: String,
    pub tags: Vec<String>,
    pub favorite: bool,
    pub project_id: Option<String>,
    pub excerpt: String,
    pub updated_at: i64,
    pub created_at: i64,
    pub links: Vec<String>,
}

pub struct Notes {
    pub dir: PathBuf,
}

fn history_dir(note: &Note) -> Option<&'static str> {
    let _ = note;
    Some(".history")
}

impl Notes {
    pub fn new(dir: PathBuf) -> Notes {
        let _ = std::fs::create_dir_all(&dir);
        Notes { dir }
    }

    fn path_of(&self, id: &str) -> PathBuf {
        self.dir.join(format!("{}.md", safe_id(id)))
    }

    pub fn all(&self) -> Vec<Note> {
        let mut out = Vec::new();
        let entries = match std::fs::read_dir(&self.dir) {
            Ok(entries) => entries,
            Err(_) => return out,
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if path.extension().and_then(|e| e.to_str()) != Some("md") {
                continue;
            }
            let Some(id) = path.file_stem().and_then(|s| s.to_str()) else {
                continue;
            };
            if let Ok(raw) = std::fs::read_to_string(&path) {
                out.push(parse_note(&id.to_string(), &raw));
            }
        }
        out.sort_by(|a, b| b.updated_at.cmp(&a.updated_at));
        out
    }

    pub fn read(&self, id: &str) -> Result<Note, String> {
        let path = self.path_of(id);
        let raw = std::fs::read_to_string(&path).map_err(|_| format!("note not found: {id}"))?;
        Ok(parse_note(id, &raw))
    }

    /// Create or replace a note. Writes go to a temporary file first, so a crash never leaves a
    /// half-written note. The previous version is kept in `.history/<id>/` (last 12 versions).
    pub fn save(
        &self,
        conn: &Connection,
        id: Option<&str>,
        title: &str,
        body: &str,
        tags: &[String],
        favorite: bool,
        project_id: Option<&str>,
    ) -> Result<Note, String> {
        let id = match id {
            Some(existing) if !existing.is_empty() => safe_id(existing),
            _ => format!("n_{}", &uuid::Uuid::new_v4().simple().to_string()[..12]),
        };
        let title = if title.trim().is_empty() {
            "Untitled".to_string()
        } else {
            title.trim().to_string()
        };
        let existing = self.read(&id).ok();
        let created_at = existing.as_ref().map(|n| n.created_at).unwrap_or_else(now);
        let updated_at = now().max(created_at);
        let note = Note {
            id: id.clone(),
            title,
            tags: normalise_tags(tags),
            favorite,
            project_id: project_id.map(|s| s.to_string()).filter(|s| !s.is_empty()),
            body: body.replace("\r\n", "\n"),
            created_at,
            updated_at,
        };
        let text = render_note(&note);
        let path = self.path_of(&id);
        std::fs::create_dir_all(&self.dir).map_err(|e| e.to_string())?;
        // Keep a bounded history of the version being replaced.
        if let Ok(old) = std::fs::read_to_string(&path) {
            if old != text {
                let hist = self
                    .dir
                    .join(history_dir(&note).unwrap_or(".history"))
                    .join(&id);
                let _ = std::fs::create_dir_all(&hist);
                let _ = std::fs::write(hist.join(format!("{}.md", updated_at)), &old);
                prune_history(&hist);
            }
        }
        let tmp = self.dir.join(format!(".{id}.tmp"));
        std::fs::write(&tmp, text.as_bytes()).map_err(|e| format!("cannot write note: {e}"))?;
        std::fs::rename(&tmp, &path).map_err(|e| {
            let _ = std::fs::remove_file(&tmp);
            format!("cannot save note: {e}")
        })?;
        index_note(conn, &note);
        Ok(note)
    }

    pub fn delete(&self, conn: &Connection, id: &str) -> Result<(), String> {
        let _ = std::fs::remove_file(self.path_of(id));
        let _ = std::fs::remove_dir_all(self.dir.join(".history").join(safe_id(id)));
        let _ = conn.execute("DELETE FROM notes_fts WHERE id=?1", params![id]);
        let _ = conn.execute("DELETE FROM notes_meta WHERE id=?1", params![id]);
        Ok(())
    }

    pub fn summaries(&self) -> Vec<NoteSummary> {
        self.all().iter().map(summary_of).collect()
    }

    pub fn backlinks(&self, id: &str) -> Vec<NoteSummary> {
        let target = self.read(id).ok();
        let target_title = target
            .as_ref()
            .map(|n| n.title.to_lowercase())
            .unwrap_or_default();
        self.all()
            .iter()
            .filter(|other| other.id != id)
            .filter(|other| {
                links_in(&other.body).iter().any(|link| {
                    let wanted = link.to_lowercase();
                    wanted == id.to_lowercase()
                        || (!target_title.is_empty() && wanted == target_title)
                })
            })
            .map(summary_of)
            .collect()
    }

    pub fn tags(&self) -> Vec<(String, usize)> {
        let mut counts = std::collections::BTreeMap::new();
        for note in self.all() {
            for tag in note.tags {
                *counts.entry(tag).or_insert(0usize) += 1;
            }
        }
        let mut out: Vec<(String, usize)> = counts.into_iter().collect();
        out.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));
        out
    }

    pub fn daily(&self, conn: &Connection, date: chrono::NaiveDate) -> Result<Note, String> {
        let id = format!(
            "daily-{:04}-{:02}-{:02}",
            date.year(),
            date.month(),
            date.day()
        );
        if let Ok(note) = self.read(&id) {
            return Ok(note);
        }
        let title = format!(
            "Daily · {:04}-{:02}-{:02}",
            date.year(),
            date.month(),
            date.day()
        );
        self.save(
            conn,
            Some(&id),
            &title,
            "",
            &["daily".to_string()],
            false,
            None,
        )
    }

    /// Update the search index for every file on disk. Called at startup so files edited outside
    /// the app are searchable again.
    pub fn reindex(&self, conn: &Connection) {
        let notes = self.all();
        let known: Vec<String> = notes.iter().map(|n| n.id.clone()).collect();
        let mut stale = Vec::new();
        if let Ok(mut rows) = conn.prepare("SELECT id FROM notes_meta") {
            if let Ok(ids) = rows.query_map([], |row| row.get::<_, String>(0)) {
                for id in ids.flatten() {
                    if !known.contains(&id) {
                        stale.push(id);
                    }
                }
            }
        }
        for id in stale {
            let _ = conn.execute("DELETE FROM notes_meta WHERE id=?1", params![id]);
            let _ = conn.execute("DELETE FROM notes_fts WHERE id=?1", params![id]);
        }
        for note in &notes {
            index_note(conn, note);
        }
    }

    pub fn search(&self, conn: &Connection, query: &str, limit: usize) -> Vec<Value> {
        let query = query.trim();
        if query.is_empty() {
            return Vec::new();
        }
        let terms: Vec<String> = query
            .split_whitespace()
            .map(|word| format!("\"{}\"*", word.replace('"', "")))
            .filter(|word| word.len() > 2)
            .collect();
        let mut results = Vec::new();
        if !terms.is_empty() {
            let match_expr = terms.join(" AND ");
            if let Ok(mut stmt) = conn.prepare(
                "SELECT id, title, snippet(notes_fts, 2, '«', '»', '…', 16) FROM notes_fts
                 WHERE notes_fts MATCH ?1 ORDER BY rank LIMIT ?2",
            ) {
                if let Ok(rows) = stmt.query_map(params![match_expr, limit as i64], |row| {
                    Ok((
                        row.get::<_, String>(0)?,
                        row.get::<_, String>(1)?,
                        row.get::<_, String>(2)?,
                    ))
                }) {
                    for (id, title, snippet) in rows.flatten() {
                        results.push(serde_json::json!({"id": id, "title": title, "snippet": snippet, "source": "fts"}));
                    }
                }
            }
        }
        if results.is_empty() {
            // FTS missed (short words, punctuation, or an unusual query): fall back to a plain scan.
            let needle = query.to_lowercase();
            for note in self.all() {
                let hay = format!("{} {}", note.title, note.body).to_lowercase();
                if let Some(at) = hay.find(&needle) {
                    let start = at.saturating_sub(40);
                    let excerpt: String = note.body.chars().skip(start).take(120).collect();
                    if note.title.to_lowercase().contains(&needle)
                        || note.body.to_lowercase().contains(&needle)
                    {
                        results.push(serde_json::json!({"id": note.id, "title": note.title, "snippet": excerpt, "source": "scan"}));
                        if results.len() >= limit {
                            break;
                        }
                    }
                }
            }
        }
        results
    }
}

fn prune_history(dir: &Path) {
    let mut files: Vec<PathBuf> = match std::fs::read_dir(dir) {
        Ok(entries) => entries.flatten().map(|e| e.path()).collect(),
        Err(_) => return,
    };
    files.sort();
    while files.len() > 12 {
        if let Some(oldest) = files.first().cloned() {
            let _ = std::fs::remove_file(oldest);
            files.remove(0);
        } else {
            break;
        }
    }
}

fn index_note(conn: &Connection, note: &Note) {
    let _ = conn.execute(
        "INSERT INTO notes_meta(id, title, favorite, project_id, created_at, updated_at)
         VALUES(?1, ?2, ?3, ?4, ?5, ?6)
         ON CONFLICT(id) DO UPDATE SET title=excluded.title, favorite=excluded.favorite,
           project_id=excluded.project_id, updated_at=excluded.updated_at",
        params![
            note.id,
            note.title,
            note.favorite as i64,
            note.project_id,
            note.created_at,
            note.updated_at
        ],
    );
    let _ = conn.execute("DELETE FROM notes_fts WHERE id=?1", params![note.id]);
    let _ = conn.execute(
        "INSERT INTO notes_fts(id, title, body) VALUES(?1, ?2, ?3)",
        params![note.id, note.title, note.body],
    );
}

fn summary_of(note: &Note) -> NoteSummary {
    let excerpt: String = note
        .body
        .lines()
        .filter(|line| !line.trim().is_empty())
        .take(2)
        .collect::<Vec<_>>()
        .join(" ")
        .chars()
        .take(140)
        .collect();
    NoteSummary {
        id: note.id.clone(),
        title: note.title.clone(),
        tags: note.tags.clone(),
        favorite: note.favorite,
        project_id: note.project_id.clone(),
        excerpt,
        updated_at: note.updated_at,
        created_at: note.created_at,
        links: links_in(&note.body),
    }
}

/// A title that can also be used as a file name: anything that is not a letter, digit, dash or
/// underscore becomes a dash. Ids are generated by the app, but a note imported from disk may carry
/// anything, and a path separator must never escape the notes folder.
pub fn safe_id(id: &str) -> String {
    let cleaned: String = id
        .chars()
        .map(|c| {
            if c.is_alphanumeric() || c == '-' || c == '_' {
                c
            } else {
                '-'
            }
        })
        .collect();
    if cleaned.is_empty() || cleaned == "." || cleaned == ".." {
        "note".to_string()
    } else {
        cleaned
    }
}

fn normalise_tags(tags: &[String]) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for tag in tags {
        let clean = tag.trim().trim_start_matches('#').to_lowercase();
        if !clean.is_empty() && !out.contains(&clean) {
            out.push(clean);
        }
    }
    out
}

pub fn links_in(body: &str) -> Vec<String> {
    let mut links = Vec::new();
    let mut rest = body;
    while let Some(start) = rest.find("[[") {
        let after = &rest[start + 2..];
        let Some(end) = after.find("]]") else { break };
        let inner = &after[..end];
        let target = inner.split('|').next().unwrap_or("").trim();
        if !target.is_empty() && !links.iter().any(|l: &String| l == target) {
            links.push(target.to_string());
        }
        rest = &after[end + 2..];
    }
    links
}

/// Tags typed in the body: `#word` at a word boundary.
pub fn tags_in(body: &str) -> Vec<String> {
    let mut tags = Vec::new();
    for word in body.split_whitespace() {
        let candidate = word
            .trim_start_matches(['(', '[', '"', '\''])
            .trim_end_matches([',', '.', ';', ')', ']']);
        if let Some(tag) = candidate.strip_prefix('#') {
            if !tag.is_empty()
                && tag
                    .chars()
                    .all(|c| c.is_alphanumeric() || c == '-' || c == '_')
                && tag.chars().any(|c| c.is_alphabetic())
                && !tags.iter().any(|t| t == &tag.to_lowercase())
            {
                tags.push(tag.to_lowercase());
            }
        }
    }
    tags
}

fn render_note(note: &Note) -> String {
    let tags = note.tags.join(", ");
    let project = note.project_id.clone().unwrap_or_default();
    format!(
        "---\nid: {}\ntitle: {}\ntags: [{}]\nfavorite: {}\nproject: {}\ncreated: {}\nupdated: {}\n---\n{}",
        note.id, single_line(&note.title), tags, note.favorite, project, note.created_at, note.updated_at, note.body
    )
}

fn single_line(text: &str) -> String {
    text.replace(['\n', '\r'], " ").trim().to_string()
}

pub fn parse_note(fallback_id: &str, raw: &str) -> Note {
    let normalised = raw.replace("\r\n", "\n");
    let mut id = fallback_id.to_string();
    let mut title = fallback_id.to_string();
    let mut tags: Vec<String> = Vec::new();
    let mut favorite = false;
    let mut project_id = None;
    let mut created_at = 0i64;
    let mut updated_at = 0i64;
    let mut body = normalised.clone();
    if let Some(after) = normalised.strip_prefix("---\n") {
        if let Some(end) = after.find("\n---\n") {
            let head = &after[..end];
            body = after[end + 5..].to_string();
            for line in head.lines() {
                if let Some((key, value)) = line.split_once(':') {
                    let value = value.trim();
                    match key.trim() {
                        "id" if !value.is_empty() => id = value.to_string(),
                        "title" => title = value.to_string(),
                        "tags" => {
                            tags = value
                                .trim_start_matches('[')
                                .trim_end_matches(']')
                                .split(',')
                                .map(|t| t.trim().trim_matches('"').to_lowercase())
                                .filter(|t| !t.is_empty())
                                .collect();
                        }
                        "favorite" => favorite = value == "true",
                        "project" if !value.is_empty() => project_id = Some(value.to_string()),
                        "created" => created_at = value.parse().unwrap_or(0),
                        "updated" => updated_at = value.parse().unwrap_or(0),
                        _ => {}
                    }
                }
            }
        } else if let Some(stripped) = normalised.strip_suffix("---\n") {
            let _ = stripped;
        }
    } else if let Some(rest) = normalised.strip_prefix("---\r\n") {
        let _ = rest;
    }
    // Tags in the body are indexed with the frontmatter tags.
    for tag in tags_in(&body) {
        if !tags.contains(&tag) {
            tags.push(tag);
        }
    }
    Note {
        id,
        title,
        tags,
        favorite,
        project_id,
        body,
        created_at,
        updated_at,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_notes(name: &str) -> (Notes, Connection) {
        let dir =
            std::env::temp_dir().join(format!("jarvis-notes-{}-{}", name, std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let conn = Connection::open(dir.join("index.db")).unwrap();
        conn.execute_batch("CREATE TABLE notes_meta(id TEXT PRIMARY KEY, title TEXT, favorite INTEGER, project_id TEXT, created_at INTEGER, updated_at INTEGER); CREATE VIRTUAL TABLE notes_fts USING fts5(id UNINDEXED, title, body);").unwrap();
        (Notes::new(dir.join("notes")), conn)
    }

    #[test]
    fn notes_round_trip_as_markdown_and_survive_a_restart() {
        let (notes, conn) = temp_notes("roundtrip");
        let saved = notes
            .save(
                &conn,
                None,
                "Rust project",
                "Track [[Daily log]] and #build ideas",
                &["dev".into()],
                true,
                None,
            )
            .unwrap();
        assert!(notes.dir.join(format!("{}.md", saved.id)).exists());
        // A fresh instance reads the same file with no database.
        let reopened = Notes::new(notes.dir.clone());
        let read = reopened.read(&saved.id).unwrap();
        assert_eq!(read.title, "Rust project");
        assert!(read.tags.contains(&"build".to_string()) && read.tags.contains(&"dev".to_string()));
        assert!(read.favorite);
        let _ = std::fs::remove_dir_all(notes.dir.parent().unwrap());
    }

    #[test]
    fn backlinks_find_notes_that_point_at_a_title_or_id() {
        let (notes, conn) = temp_notes("backlinks");
        let target = notes
            .save(&conn, None, "Minecraft mod", "crash logs", &[], false, None)
            .unwrap();
        let source = notes
            .save(
                &conn,
                None,
                "Debug day",
                "See [[Minecraft mod]] for details",
                &[],
                false,
                None,
            )
            .unwrap();
        let links = notes.backlinks(&target.id);
        assert_eq!(links.len(), 1);
        assert_eq!(links[0].id, source.id);
    }

    #[test]
    fn search_finds_a_word_in_the_body_and_a_deleted_note_is_gone() {
        let (notes, conn) = temp_notes("search");
        let note = notes
            .save(
                &conn,
                None,
                "Groq notes",
                "streaming tool calling over SSE",
                &[],
                false,
                None,
            )
            .unwrap();
        let hits = notes.search(&conn, "streaming", 10);
        assert!(hits.iter().any(|hit| hit["id"] == note.id));
        notes.delete(&conn, &note.id).unwrap();
        assert!(notes.read(&note.id).is_err());
        let _ = std::fs::remove_dir_all(notes.dir.parent().unwrap());
    }

    #[test]
    fn a_daily_note_is_created_once_and_reused() {
        let (notes, conn) = temp_notes("daily");
        let date = chrono::NaiveDate::from_ymd_opt(2026, 12, 25).unwrap();
        let first = notes.daily(&conn, date).unwrap();
        assert_eq!(first.id, "daily-2026-12-25");
        let second = notes.daily(&conn, date).unwrap();
        assert_eq!(first.id, second.id);
        let _ = std::fs::remove_dir_all(notes.dir.parent().unwrap());
    }

    #[test]
    fn ids_cannot_escape_the_notes_folder() {
        assert_eq!(safe_id("../../etc/passwd"), "------etc-passwd");
        let _ = history_dir;
    }
}
