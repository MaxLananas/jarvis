//! The unified tool registry. The Rust side executes and authorizes every call; an AI model only
//! proposes a name and arguments. Each tool declares its risk: `high` tools (shell, processes,
//! desktop input) always need the owner's approval unless an automation marks the step as
//! pre-approved.

use crate::store::log_activity;
use crate::tasks;
use crate::{resolve_in, AppState};
use base64::Engine;
use serde_json::{json, Value};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Risk {
    Low,
    Medium,
    High,
}

impl Risk {
    pub fn as_str(self) -> &'static str {
        match self {
            Risk::Low => "low",
            Risk::Medium => "medium",
            Risk::High => "high",
        }
    }
}

pub struct ToolSpec {
    pub name: &'static str,
    pub description: &'static str,
    pub risk: Risk,
    pub parameters: fn() -> Value,
}

fn obj(properties: Value, required: &[&str]) -> Value {
    json!({"type": "object", "properties": properties, "required": required, "additionalProperties": false})
}

pub fn catalog() -> Vec<ToolSpec> {
    vec![
        ToolSpec {
            name: "fs_list",
            description: "List one folder inside the workspace. Paths are relative to the workspace.",
            risk: Risk::Low,
            parameters: || obj(json!({"path": {"type": "string", "description": "Relative folder, '.' for the workspace root"}}), &["path"]),
        },
        ToolSpec {
            name: "fs_read",
            description: "Read one text file inside the workspace.",
            risk: Risk::Low,
            parameters: || obj(json!({"path": {"type": "string"}}), &["path"]),
        },
        ToolSpec {
            name: "fs_write",
            description: "Create or replace one text file inside the workspace. Parent folders are created.",
            risk: Risk::Medium,
            parameters: || obj(json!({"path": {"type": "string"}, "text": {"type": "string"}}), &["path", "text"]),
        },
        ToolSpec {
            name: "fs_delete",
            description: "Delete one file inside the workspace. There is no undo.",
            risk: Risk::Medium,
            parameters: || obj(json!({"path": {"type": "string"}}), &["path"]),
        },
        ToolSpec {
            name: "fs_search",
            description: "Search file contents inside the workspace for a text needle.",
            risk: Risk::Low,
            parameters: || obj(json!({"needle": {"type": "string"}, "path": {"type": "string"}}), &["needle"]),
        },
        ToolSpec {
            name: "notes_search",
            description: "Full-text search of the owner's personal notes.",
            risk: Risk::Low,
            parameters: || obj(json!({"query": {"type": "string"}}), &["query"]),
        },
        ToolSpec {
            name: "notes_read",
            description: "Read one note by id, including its title, tags and Markdown body.",
            risk: Risk::Low,
            parameters: || obj(json!({"id": {"type": "string"}}), &["id"]),
        },
        ToolSpec {
            name: "notes_create",
            description: "Create a Markdown note in the personal knowledge base. Use [[Title]] to link notes and #tag for tags.",
            risk: Risk::Low,
            parameters: || obj(json!({"title": {"type": "string"}, "body": {"type": "string"}, "tags": {"type": "array", "items": {"type": "string"}}}), &["title", "body"]),
        },
        ToolSpec {
            name: "tasks_list",
            description: "List tasks. filter: open (default), today, overdue, done, all.",
            risk: Risk::Low,
            parameters: || obj(json!({"filter": {"type": "string", "enum": ["open", "today", "overdue", "done", "all"]}}), &[]),
        },
        ToolSpec {
            name: "tasks_create",
            description: "Create a structured task. due_at is an optional UTC millisecond timestamp; priority 0..4 (4 urgent).",
            risk: Risk::Low,
            parameters: || obj(json!({
                "title": {"type": "string"},
                "priority": {"type": "integer", "minimum": 0, "maximum": 4},
                "due_at": {"type": "integer"},
                "tags": {"type": "array", "items": {"type": "string"}},
                "estimate_minutes": {"type": "integer"},
                "recurrence": {"type": "string", "enum": ["daily", "weekly", "monthly", "weekdays"]}
            }), &["title"]),
        },
        ToolSpec {
            name: "tasks_complete",
            description: "Mark a task done by id or by its title.",
            risk: Risk::Low,
            parameters: || obj(json!({"id": {"type": "string"}, "title": {"type": "string"}}), &[]),
        },
        ToolSpec {
            name: "projects_list",
            description: "List projects with their open and done task counts.",
            risk: Risk::Low,
            parameters: || obj(json!({}), &[]),
        },
        ToolSpec {
            name: "memory_save",
            description: "Store one explicit fact the owner asked to remember. Never called implicitly.",
            risk: Risk::Low,
            parameters: || obj(json!({"text": {"type": "string"}}), &["text"]),
        },
        ToolSpec {
            name: "memory_search",
            description: "Search saved facts and memories.",
            risk: Risk::Low,
            parameters: || obj(json!({"query": {"type": "string"}}), &[]),
        },
        ToolSpec {
            name: "system_info",
            description: "Report the machine, operating system, workspace and current local time.",
            risk: Risk::Low,
            parameters: || obj(json!({}), &[]),
        },
        ToolSpec {
            name: "process_list",
            description: "List running processes with pid, parent pid and name.",
            risk: Risk::Low,
            parameters: || obj(json!({"contains": {"type": "string"}}), &[]),
        },
        ToolSpec {
            name: "app_list",
            description: "List installed applications found in the Start Menu.",
            risk: Risk::Low,
            parameters: || obj(json!({"contains": {"type": "string"}}), &[]),
        },
        ToolSpec {
            name: "app_launch",
            description: "Launch an installed application by its name from the app list. Only Start Menu entries can be launched.",
            risk: Risk::Medium,
            parameters: || obj(json!({"name": {"type": "string"}}), &["name"]),
        },
        ToolSpec {
            name: "windows_list",
            description: "List visible top-level windows with their title, process id and bounds.",
            risk: Risk::Low,
            parameters: || obj(json!({}), &[]),
        },
        ToolSpec {
            name: "screenshot",
            description: "Capture the current desktop to a BMP file and return its path.",
            risk: Risk::Medium,
            parameters: || obj(json!({"telegram": {"type": "boolean", "description": "Also send the screenshot to the owner on Telegram"}}), &[]),
        },
        ToolSpec {
            name: "desktop_action",
            description: "Control the interactive Windows desktop: focus a window, move/click the mouse, scroll, send keys or type text. High risk: always needs owner approval.",
            risk: Risk::High,
            parameters: || obj(json!({
                "action": {"type": "string", "enum": ["focus", "move", "click", "double_click", "right_click", "scroll", "shortcut", "text", "key"]},
                "id": {"type": "integer", "description": "Window id for focus (from windows_list)"},
                "x": {"type": "integer", "description": "Screen x for move/click"},
                "y": {"type": "integer", "description": "Screen y for move/click"},
                "delta": {"type": "integer", "description": "Scroll wheel delta (positive scrolls up)"},
                "codes": {"type": "array", "items": {"type": "integer"}, "description": "Virtual-key codes for shortcut"},
                "key": {"type": "integer", "description": "Single virtual-key code for key"},
                "text": {"type": "string", "description": "Text to type"},
                "explain": {"type": "string", "description": "One sentence, in your own words, shown to the owner for approval"}
            }), &["action", "explain"]),
        },
        ToolSpec {
            name: "clipboard_write",
            description: "Put text on the Windows clipboard.",
            risk: Risk::Medium,
            parameters: || obj(json!({"text": {"type": "string"}}), &["text"]),
        },
        ToolSpec {
            name: "process_run",
            description: "Run one program with an explicit argument array (no shell). Working directory is inside the workspace.",
            risk: Risk::High,
            parameters: || obj(json!({
                "program": {"type": "string"},
                "args": {"type": "array", "items": {"type": "string"}},
                "cwd": {"type": "string"},
                "timeout_seconds": {"type": "integer", "minimum": 1, "maximum": 120},
                "explain": {"type": "string", "description": "One sentence, in your own words, shown to the owner for approval"}
            }), &["program", "explain"]),
        },
        ToolSpec {
            name: "shell_pwsh",
            description: "Run a PowerShell command in the workspace. Requires an explanation. High risk: always needs owner approval.",
            risk: Risk::High,
            parameters: || obj(json!({
                "command": {"type": "string"},
                "explain": {"type": "string", "description": "One sentence, in your own words, shown to the owner for approval"},
                "timeout_seconds": {"type": "integer", "minimum": 1, "maximum": 120}
            }), &["command", "explain"]),
        },
        ToolSpec {
            name: "generate_image",
            description: "Generate an image from a text prompt and save it in the workspace under images/. Providers: pollinations (default, no key, 1 image every 45 s per IP) or vexa (free, model flux by default).",
            risk: Risk::Medium,
            parameters: || obj(json!({
                "prompt": {"type": "string", "description": "What the image shows"},
                "provider": {"type": "string", "enum": ["pollinations", "vexa"]},
                "model": {"type": "string", "description": "Optional image model (Pollinations or Vexa)"},
                "width": {"type": "integer", "minimum": 128, "maximum": 2048},
                "height": {"type": "integer", "minimum": 128, "maximum": 2048}
            }), &["prompt"]),
        },
        ToolSpec {
            name: "notify",
            description: "Show a desktop notification in Jarvis.",
            risk: Risk::Low,
            parameters: || obj(json!({"title": {"type": "string"}, "body": {"type": "string"}}), &["title", "body"]),
        },
        ToolSpec {
            name: "delegate",
            description: "Hand a self-contained sub-task to another AI provider and get its answer back. Use it when another model fits the job better, when yours is rate-limited, or to get a second opinion. The sub-agent has no tools and does not see this conversation, so write the task out in full.",
            risk: Risk::Low,
            parameters: || obj(json!({
                "task": {"type": "string", "description": "The whole task, written as if for someone who knows nothing about this conversation"},
                "provider": {"type": "string", "description": "Optional provider preset id (groq, vexa, aihorde, kilo…). Empty means the next provider that is available."}
            }), &["task"]),
        },
        ToolSpec {
            name: "skill_list",
            description: "List the skills Jarvis has already learned: name, title, and when to use each one. Read one with skill_read before reusing it.",
            risk: Risk::Low,
            parameters: || obj(json!({}), &[]),
        },
        ToolSpec {
            name: "skill_read",
            description: "Read one learned skill in full, including its Markdown steps. The read is written to the activity log.",
            risk: Risk::Low,
            parameters: || obj(json!({"name": {"type": "string", "description": "Skill name as shown by skill_list"}}), &["name"]),
        },
        ToolSpec {
            name: "skill_save",
            description: "Write a new skill, or a new version of an existing one, as skills/<name>/SKILL.md. Use it right after solving something reusable: the steps, the traps hit, and when to use it again. It is a durable artefact a person can read and edit, so write it for them.",
            risk: Risk::Medium,
            parameters: || obj(json!({
                "name": {"type": "string", "description": "Optional lowercase slug; derived from the title when absent"},
                "title": {"type": "string"},
                "when": {"type": "string", "description": "One sentence: when should this skill be used"},
                "body": {"type": "string", "description": "The Markdown steps, including what failed first"},
                "tags": {"type": "array", "items": {"type": "string"}}
            }), &["title", "body"]),
        },
        ToolSpec {
            name: "skill_search",
            description: "Full-text search across learned skills.",
            risk: Risk::Low,
            parameters: || obj(json!({"query": {"type": "string"}}), &["query"]),
        },
        ToolSpec {
            name: "subagents_run",
            description: "Run up to four isolated sub-agents in parallel, each with its own task and optionally its own model or provider. A sub-agent does not see this conversation and has no tools: give it a self-contained task and it returns an answer. Use it to split independent work instead of doing it one after another.",
            risk: Risk::Medium,
            parameters: || obj(json!({
                "subagents": {"type": "array", "items": {"type": "object", "properties": {
                    "name": {"type": "string"},
                    "task": {"type": "string", "description": "The whole task, as if for someone who knows nothing about this conversation"},
                    "model": {"type": "string"},
                    "preset": {"type": "string", "description": "Optional provider preset id"},
                    "max_seconds": {"type": "integer", "description": "10 to 300, default 90"}
                }, "required": ["task"]}}
            }), &["subagents"]),
        },
        ToolSpec {
            name: "subagents_status",
            description: "Recent sub-agent runs: name, model, status, duration, error.",
            risk: Risk::Low,
            parameters: || obj(json!({"limit": {"type": "integer"}}), &[]),
        },
    ]
}

pub fn risk_of(name: &str) -> Option<Risk> {
    catalog()
        .iter()
        .find(|tool| tool.name == name)
        .map(|tool| tool.risk)
}

/// The tool list in OpenAI function-calling format.
pub fn llm_schemas() -> Vec<Value> {
    catalog()
        .iter()
        .map(|tool| {
            json!({
                "type": "function",
                "function": {
                    "name": tool.name,
                    "description": tool.description,
                    "parameters": (tool.parameters)(),
                }
            })
        })
        .collect()
}

/// The tools almost every request needs. They are always offered, so a wrong guess about the
/// request degrades a turn instead of breaking it: the model can still look around, run a command
/// and answer.
const CORE_TOOLS: &[&str] = &[
    "fs_list",
    "fs_read",
    "fs_write",
    "shell_pwsh",
    "process_run",
    "notify",
    "skill_list",
    "skill_read",
];

const GROUP_FILES: &[&str] = &["fs_search", "fs_delete"];
const GROUP_DESKTOP: &[&str] = &[
    "desktop_action",
    "screenshot",
    "windows_list",
    "app_list",
    "app_launch",
    "clipboard_write",
];
const GROUP_NOTES: &[&str] = &[
    "notes_create",
    "notes_read",
    "notes_search",
    "memory_save",
    "memory_search",
];
const GROUP_TASKS: &[&str] = &["tasks_create", "tasks_list", "tasks_complete", "projects_list"];
const GROUP_SYSTEM: &[&str] = &["system_info", "process_list"];
const GROUP_IMAGE: &[&str] = &["generate_image"];
const GROUP_SKILLS: &[&str] = &["skill_save", "skill_search"];
const GROUP_SUBAGENTS: &[&str] = &["subagents_run", "subagents_status"];

/// Words that unlock a group of tools. Matching happens on a lowercased, accent-free copy of the
/// request, so "ecran" and "écran" land in the same place.
const UNLOCKERS: &[(&[&str], &[&str])] = &[
    (
        &["cherche", "chercher", "recherche", "trouve", "trouver", "search", "grep", "find", "scan"],
        GROUP_FILES,
    ),
    (
        &["supprime", "supprimer", "efface", "effacer", "delete", "remove", " rm ", "fichier"],
        GROUP_FILES,
    ),
    (
        &[
            "fenetre", "window", "clic", "click", "clique", "souris", "mouse", "touche",
            "clavier", "keyboard", "capture", "screenshot", "ecran", "screen", "application",
            " lance", "lance ", "ouvre", "ouvrir", " open", "launch", "demarre", "demarrer",
            "ferme", "fermer", "close", "presse-papier", "presse papier", "clipboard", "copie",
            "colle", "bureau", "desktop", "interface", "bouton",
        ],
        GROUP_DESKTOP,
    ),
    (
        &[
            "note", "notes", "memoire", "memory", "souviens", "souvenir", "retiens", "rappelle",
            "rappeler", "projet", "resume", "compte-rendu", "compte rendu",
        ],
        GROUP_NOTES,
    ),
    (
        &[
            "tache", "taches", "task", "tasks", "todo", "plan", "objectif", "echeance",
            "priorite", "agenda", "checklist", "termine", "coche", "projets",
        ],
        GROUP_TASKS,
    ),
    (
        &[
            "systeme", "system", "cpu", "ram", "memoire vive", "disque", "disk", "espace",
            "processus", "process", "pid", "charge", "perf", "sante", "temperature", "batterie",
        ],
        GROUP_SYSTEM,
    ),
    (
        &[
            "image", "images", "dessine", "dessin", "genere", "generer", "picture", "draw",
            "logo", "illustration", "photo", "affiche", "poster", "visuel",
        ],
        GROUP_IMAGE,
    ),
    (
        &[
            "competence", "competences", "skill", "skills", "savoir-faire", "savoir faire",
            "recette", "methode", "marche a suivre", "appris", "apprends", "retiens",
        ],
        GROUP_SKILLS,
    ),
    (
        &[
            "sous-agent", "sous-agents", "sous agent", "sous agents", "subagent", "subagents",
            "en parallele", "parallele", "parallelise", "plusieurs modeles", "delegue",
            "deleguer", "delegation",
        ],
        GROUP_SUBAGENTS,
    ),
];

/// Lowercase and strip the French accents, so keyword matching does not depend on how the request
/// was typed.
fn normalize_for_matching(text: &str) -> String {
    text.to_lowercase()
        .chars()
        .map(|c| match c {
            'à' | 'â' | 'ä' | 'á' | 'ã' => 'a',
            'é' | 'è' | 'ê' | 'ë' => 'e',
            'î' | 'ï' | 'í' => 'i',
            'ô' | 'ö' | 'ó' | 'õ' => 'o',
            'ù' | 'û' | 'ü' | 'ú' => 'u',
            'ç' => 'c',
            'œ' => 'e',
            other => other,
        })
        .collect()
}

/// A request that explicitly asks for everything gets everything: this is the safety valve.
fn wants_everything(normalized: &str) -> bool {
    [
        "tous les outils",
        "tout le catalogue",
        "mode complet",
        "all tools",
        "toutes tes capacites",
        "sans restriction",
        "exhaustif",
    ]
    .iter()
    .any(|needle| normalized.contains(needle))
}

/// Pick the subset of tool names worth sending to the model for one request.
///
/// Sending all the schemas on every round costs several thousand tokens per turn and dilutes the
/// model's attention over tools the request cannot possibly need. The core set is always present,
/// so a wrong guess costs a little precision rather than the turn, and anything unusual (no text, an
/// explicit request for everything) falls back to the whole catalogue.
pub fn select_names(text: &str) -> Vec<&'static str> {
    let everything = || catalog().iter().map(|tool| tool.name).collect::<Vec<_>>();
    let normalized = normalize_for_matching(text);
    let trimmed = normalized.trim();
    if trimmed.is_empty() || wants_everything(trimmed) {
        return everything();
    }
    let mut names: Vec<&'static str> = CORE_TOOLS.to_vec();
    for (words, group) in UNLOCKERS {
        if words.iter().any(|word| trimmed.contains(word)) {
            names.extend_from_slice(group);
        }
    }
    let known = catalog();
    names.retain(|name| known.iter().any(|tool| tool.name == *name));
    names.sort_unstable();
    names.dedup();
    if names.is_empty() {
        return everything();
    }
    names
}

/// Same as [`llm_schemas`], restricted to the tools unlocked by `text`.
pub fn llm_schemas_for(text: &str) -> Vec<Value> {
    let names = select_names(text);
    catalog()
        .iter()
        .filter(|tool| names.iter().any(|name| *name == tool.name))
        .map(|tool| {
            json!({
                "type": "function",
                "function": {
                    "name": tool.name,
                    "description": tool.description,
                    "parameters": (tool.parameters)(),
                }
            })
        })
        .collect()
}

/// The schemas to send for one request, honouring the `tools.subset` setting (`off` disables the
/// filtering and restores the old behaviour of offering everything).
pub fn llm_schemas_for_request(text: &str, subset: bool) -> Vec<Value> {
    if subset {
        llm_schemas_for(text)
    } else {
        llm_schemas()
    }
}

fn need_str<'a>(args: &'a Value, key: &str) -> Result<&'a str, String> {
    args.get(key)
        .and_then(Value::as_str)
        .ok_or_else(|| format!("missing string argument: {key}"))
}

fn truncate_text(text: &str, max: usize) -> String {
    if text.len() <= max {
        return text.to_string();
    }
    let mut end = max;
    while !text.is_char_boundary(end) && end > 0 {
        end -= 1;
    }
    format!("{}\n… ({} bytes omitted)", &text[..end], text.len() - end)
}

fn tail_text(text: &str, max: usize) -> String {
    if text.len() <= max {
        return text.to_string();
    }
    let mut start = text.len() - max;
    while !text.is_char_boundary(start) && start < text.len() {
        start += 1;
    }
    format!("… (omitted)\n{}", &text[start..])
}

pub async fn execute(state: &Arc<AppState>, name: &str, args: &Value) -> Result<Value, String> {
    match name {
        "skill_list" => {
            let known = state.skills.list();
            Ok(json!({
                "count": known.len(),
                "root": state.skills.root().display().to_string(),
                "skills": known
                    .iter()
                    .map(|skill| json!({
                        "name": skill.name,
                        "title": skill.title,
                        "when": skill.when,
                        "uses": skill.uses,
                        "tags": skill.tags,
                    }))
                    .collect::<Vec<_>>(),
            }))
        }
        "skill_read" => {
            let name = need_str(args, "name")?;
            let mut skill = state.skills.read(name)?;
            {
                let conn = state.store.lock();
                state.skills.audit(&conn, "skill.read", &skill, "ok");
            }
            // Une lecture prouve l'usage : le compteur monte, mais un échec d'écriture ne prive pas
            // de la compétence qu'on vient de lire.
            if let Ok(updated) = state.skills.record_use(&skill.name) {
                skill = updated;
            }
            Ok(json!({
                "name": skill.name,
                "title": skill.title,
                "when": skill.when,
                "body": skill.body,
                "uses": skill.uses,
                "version": skill.version,
            }))
        }
        "skill_save" => {
            let title = need_str(args, "title")?.trim().to_string();
            let body = need_str(args, "body")?.to_string();
            let when = args.get("when").and_then(Value::as_str).unwrap_or("").to_string();
            let name = match args.get("name").and_then(Value::as_str) {
                Some(given) if !given.trim().is_empty() => crate::skills::clean_name(given)?,
                _ => crate::skills::slug(&title),
            };
            let mut skill = crate::skills::Skill::draft(&title, &when, &body);
            skill.name = name.clone();
            if let Some(tags) = args.get("tags").and_then(Value::as_array) {
                skill.tags = tags
                    .iter()
                    .filter_map(Value::as_str)
                    .map(|tag| tag.trim().to_string())
                    .filter(|tag| !tag.is_empty())
                    .collect();
            }
            if let Ok(existing) = state.skills.read(&name) {
                skill.version = existing.version + 1;
                skill.uses = existing.uses;
                skill.created_at = existing.created_at;
            }
            let path = state.skills.save(&skill)?;
            {
                let conn = state.store.lock();
                let _ = conn.execute("DELETE FROM skills_fts WHERE name=?1", rusqlite::params![name]);
                let _ = conn.execute(
                    "INSERT INTO skills_fts(name, title, when_to_use, body) VALUES(?1, ?2, ?3, ?4)",
                    rusqlite::params![name, skill.title, skill.when, skill.body],
                );
                state.skills.audit(&conn, "skill.save", &skill, "ok");
            }
            Ok(json!({"name": name, "path": path.display().to_string(), "version": skill.version}))
        }
        "skill_search" => {
            let query = need_str(args, "query")?;
            let conn = state.store.lock();
            let hits = state.skills.search(&conn, query, 10);
            Ok(json!({"query": query, "hits": hits}))
        }
        "subagents_run" => {
            let specs = crate::subagents::parse_specs(args)?;
            let outcomes = crate::subagents::run_many(state, specs.clone()).await;
            for (spec, outcome) in specs.iter().zip(outcomes.iter()) {
                crate::subagents::record(state, spec, outcome);
            }
            Ok(json!({
                "count": outcomes.len(),
                "results": outcomes.iter().map(|outcome| outcome.to_json()).collect::<Vec<_>>(),
            }))
        }
        "subagents_status" => {
            let limit = args
                .get("limit")
                .and_then(Value::as_u64)
                .unwrap_or(10)
                .clamp(1, 50) as usize;
            Ok(json!({"runs": crate::subagents::history(state, limit)}))
        }
        "generate_image" => {
            let prompt = need_str(args, "prompt")?;
            let provider = args.get("provider").and_then(Value::as_str);
            let model = args.get("model").and_then(Value::as_str);
            let width = args.get("width").and_then(Value::as_u64).map(|v| v as u32);
            let height = args.get("height").and_then(Value::as_u64).map(|v| v as u32);
            crate::providers::generate_image(state, prompt, width, height, model, provider).await
        }
        "fs_list" => {
            let rel = args.get("path").and_then(Value::as_str).unwrap_or(".");
            let root = state.workspace();
            let path = resolve_in(&root, rel)?;
            let mut entries = Vec::new();
            let dir = std::fs::read_dir(&path).map_err(|e| format!("cannot list {rel}: {e}"))?;
            for entry in dir.flatten().take(500) {
                let meta = entry.metadata().ok();
                entries.push(json!({
                    "name": entry.file_name().to_string_lossy(),
                    "dir": meta.as_ref().map(|m| m.is_dir()).unwrap_or(false),
                    "size": meta.as_ref().map(|m| m.len()).unwrap_or(0),
                }));
            }
            entries.sort_by(|a, b| {
                b["dir"].as_bool().cmp(&a["dir"].as_bool()).then(
                    a["name"]
                        .as_str()
                        .unwrap_or("")
                        .to_lowercase()
                        .cmp(&b["name"].as_str().unwrap_or("").to_lowercase()),
                )
            });
            Ok(json!({"path": rel, "entries": entries}))
        }
        "fs_read" => {
            let rel = need_str(args, "path")?;
            let path = resolve_in(&state.workspace(), rel)?;
            let meta = std::fs::metadata(&path).map_err(|e| format!("cannot read {rel}: {e}"))?;
            if meta.len() > 512 * 1024 {
                return Err(format!(
                    "file is too large to read through a tool ({} bytes)",
                    meta.len()
                ));
            }
            let bytes = std::fs::read(&path).map_err(|e| format!("cannot read {rel}: {e}"))?;
            if bytes.contains(&0) {
                return Ok(
                    json!({"path": rel, "binary": true, "base64": base64::engine::general_purpose::STANDARD.encode(&bytes[..bytes.len().min(64 * 1024)])}),
                );
            }
            Ok(json!({"path": rel, "text": String::from_utf8_lossy(&bytes)}))
        }
        "fs_write" => {
            let rel = need_str(args, "path")?;
            let text = need_str(args, "text")?;
            if text.len() > 2 * 1024 * 1024 {
                return Err("file text is too large (2 MB at most)".into());
            }
            let path = resolve_in(&state.workspace(), rel)?;
            if let Some(parent) = path.parent() {
                std::fs::create_dir_all(parent)
                    .map_err(|e| format!("cannot create parent folder: {e}"))?;
                let root = state.workspace();
                let parent_canonical = std::fs::canonicalize(parent)
                    .map_err(|e| format!("cannot verify folder: {e}"))?;
                let root_canonical = std::fs::canonicalize(&root).unwrap_or(root);
                if !parent_canonical.starts_with(&root_canonical) {
                    return Err("path resolves outside the workspace, which is not allowed".into());
                }
            }
            let tmp = path.with_extension(format!(
                "{}.tmp",
                path.extension().and_then(|e| e.to_str()).unwrap_or("txt")
            ));
            std::fs::write(&tmp, text.as_bytes())
                .map_err(|e| format!("cannot write {rel}: {e}"))?;
            std::fs::rename(&tmp, &path).map_err(|e| format!("cannot save {rel}: {e}"))?;
            let conn = state.store.lock();
            log_activity(
                &conn,
                "fs.write",
                "agent",
                &format!("Wrote {}", rel),
                &format!("{} bytes", text.len()),
                "medium",
                "ok",
                None,
            );
            Ok(json!({"path": rel, "bytes": text.len()}))
        }
        "fs_delete" => {
            let rel = need_str(args, "path")?;
            let path = resolve_in(&state.workspace(), rel)?;
            let meta = std::fs::metadata(&path).map_err(|e| format!("cannot delete {rel}: {e}"))?;
            if meta.is_dir() {
                return Err(format!("{rel} is a folder; fs_delete removes files only"));
            }
            std::fs::remove_file(&path).map_err(|e| format!("cannot delete {rel}: {e}"))?;
            let conn = state.store.lock();
            log_activity(
                &conn,
                "fs.delete",
                "agent",
                &format!("Deleted {rel}"),
                &format!("{} bytes", meta.len()),
                "medium",
                "ok",
                None,
            );
            Ok(json!({"path": rel, "deleted": true}))
        }
        "fs_search" => {
            let needle = need_str(args, "needle")?;
            if needle.is_empty() {
                return Err("needle must not be empty".into());
            }
            let rel = args.get("path").and_then(Value::as_str).unwrap_or(".");
            let root = state.workspace();
            let start = resolve_in(&root, rel)?;
            let mut hits = Vec::new();
            let mut scanned = 0usize;
            search_dir(&start, &root, needle, &mut hits, &mut scanned);
            Ok(json!({"needle": needle, "scanned": scanned, "hits": hits}))
        }
        "notes_search" => {
            let query = need_str(args, "query")?;
            let conn = state.store.lock();
            Ok(json!({"query": query, "results": state.notes.search(&conn, query, 12)}))
        }
        "notes_read" => {
            let id = need_str(args, "id")?;
            serde_json::to_value(state.notes.read(id)?).map_err(|e| e.to_string())
        }
        "notes_create" => {
            let title = need_str(args, "title")?;
            let body = args.get("body").and_then(Value::as_str).unwrap_or("");
            let tags: Vec<String> = args
                .get("tags")
                .and_then(Value::as_array)
                .map(|items| {
                    items
                        .iter()
                        .filter_map(Value::as_str)
                        .map(str::to_string)
                        .collect()
                })
                .unwrap_or_default();
            let conn = state.store.lock();
            let note = state
                .notes
                .save(&conn, None, title, body, &tags, false, None)?;
            log_activity(
                &conn,
                "note.created",
                "agent",
                &format!("Note created: {}", note.title),
                "",
                "low",
                "ok",
                None,
            );
            serde_json::to_value(note).map_err(|e| e.to_string())
        }
        "tasks_list" => {
            let filter = args.get("filter").and_then(Value::as_str).unwrap_or("open");
            let conn = state.store.lock();
            let mut items =
                tasks::list_tasks(&conn, filter == "done" || filter == "all", None, None, None);
            let now = crate::store::now();
            match filter {
                "today" => {
                    let (_, end) = tasks::day_bounds(tasks::local_today());
                    items.retain(|task| {
                        task.status != "done" && matches!(task.due_at, Some(due) if due < end)
                    });
                }
                "overdue" => items.retain(|task| matches!(task.due_at, Some(due) if due < now)),
                "done" => {}
                _ => {}
            }
            Ok(json!({"tasks": items}))
        }
        "tasks_create" => {
            let title = need_str(args, "title")?;
            let priority = args.get("priority").and_then(Value::as_i64).unwrap_or(0);
            let due_at = args.get("due_at").and_then(Value::as_i64);
            let tags: Vec<String> = args
                .get("tags")
                .and_then(Value::as_array)
                .map(|items| {
                    items
                        .iter()
                        .filter_map(Value::as_str)
                        .map(str::to_string)
                        .collect()
                })
                .unwrap_or_default();
            let estimate = args.get("estimate_minutes").and_then(Value::as_i64);
            let recurrence = args.get("recurrence").and_then(Value::as_str);
            let conn = state.store.lock();
            let task = tasks::create_task(
                &conn, title, None, priority, due_at, &tags, estimate, recurrence, "", None,
            )?;
            Ok(serde_json::to_value(task).map_err(|e| e.to_string())?)
        }
        "tasks_complete" => {
            let conn = state.store.lock();
            let id = if let Some(id) = args.get("id").and_then(Value::as_str) {
                id.to_string()
            } else if let Some(title) = args.get("title").and_then(Value::as_str) {
                tasks::find_task(&conn, title)
                    .map(|task| task.id)
                    .ok_or_else(|| format!("no open task matches '{title}'"))?
            } else {
                return Err("give a task id or title".into());
            };
            let task = tasks::complete_task(&conn, &id)?;
            Ok(serde_json::to_value(task).map_err(|e| e.to_string())?)
        }
        "projects_list" => {
            let conn = state.store.lock();
            Ok(json!({"projects": tasks::project_list(&conn)}))
        }
        "memory_save" => {
            let text = need_str(args, "text")?;
            let conn = state.store.lock();
            tasks::memory_save(&conn, text, "fact")
        }
        "memory_search" => {
            let query = args.get("query").and_then(Value::as_str);
            let conn = state.store.lock();
            Ok(json!({"memories": tasks::memory_list(&conn, query)}))
        }
        "system_info" => Ok(system_info(state)),
        "process_list" => {
            let needle = args
                .get("contains")
                .and_then(Value::as_str)
                .map(|s| s.to_lowercase());
            let mut rows: Vec<Value> = my_jarvis_platform::inspect::processes()
                .into_iter()
                .filter(|row| {
                    needle
                        .as_ref()
                        .map(|needle| row.name.to_lowercase().contains(needle))
                        .unwrap_or(true)
                })
                .take(600)
                .map(|row| json!({"pid": row.pid, "parent": row.parent, "name": row.name}))
                .collect();
            rows.truncate(600);
            Ok(json!({"processes": rows}))
        }
        "app_list" => {
            let needle = args
                .get("contains")
                .and_then(Value::as_str)
                .map(|s| s.to_lowercase());
            let apps: Vec<Value> = list_apps()
                .into_iter()
                .filter(|app| {
                    needle
                        .as_ref()
                        .map(|n| app.name.to_lowercase().contains(n))
                        .unwrap_or(true)
                })
                .map(|app| json!({"name": app.name, "path": app.path}))
                .collect();
            Ok(json!({"apps": apps}))
        }
        "app_launch" => {
            let name = need_str(args, "name")?.trim().to_lowercase();
            let apps = list_apps();
            let app = apps
                .iter()
                .find(|app| app.name.to_lowercase() == name)
                .or_else(|| {
                    apps.iter()
                        .find(|app| app.name.to_lowercase().contains(&name))
                })
                .ok_or_else(|| format!("no Start Menu application matches '{name}'"))?;
            launch_app(&app.path)?;
            let conn = state.store.lock();
            log_activity(
                &conn,
                "app.launch",
                "agent",
                &format!("Launched {}", app.name),
                &app.path,
                "medium",
                "ok",
                None,
            );
            Ok(json!({"launched": app.name, "path": app.path}))
        }
        "windows_list" => {
            let report =
                my_jarvis_platform::desktop::perform(&my_jarvis_platform::desktop::Action::Windows)
                    .map_err(|e| format!("cannot enumerate windows: {e}"))?;
            let windows: Vec<Value> = report
                .windows
                .iter()
                .map(|w| json!({"id": w.id, "title": w.title, "pid": w.pid, "active": w.active, "bounds": w.bounds}))
                .collect();
            Ok(json!({"windows": windows}))
        }
        "screenshot" => {
            let report =
                my_jarvis_platform::desktop::perform(&my_jarvis_platform::desktop::Action::Capture)
                    .map_err(|e| format!("cannot capture the screen: {e}"))?;
            let capture = report
                .capture
                .ok_or_else(|| "the capture returned no image".to_string())?;
            let path = state
                .shots
                .join(format!("shot-{}.bmp", crate::store::now()));
            std::fs::write(&path, &capture.bmp)
                .map_err(|e| format!("cannot save the screenshot: {e}"))?;
            let conn = state.store.lock();
            log_activity(
                &conn,
                "screen.capture",
                "agent",
                "Screenshot captured",
                &path.display().to_string(),
                "medium",
                "ok",
                None,
            );
            let mut out = json!({
                "path": path.display().to_string(),
                "width": capture.width,
                "height": capture.height,
            });
            if args
                .get("telegram")
                .and_then(Value::as_bool)
                .unwrap_or(false)
            {
                out["attach"] = Value::String(path.display().to_string());
            }
            Ok(out)
        }
        "desktop_action" => {
            use my_jarvis_platform::desktop::Action;
            let explain = args.get("explain").and_then(Value::as_str).unwrap_or("");
            if explain.trim().is_empty() {
                return Err("explain is required before a desktop action is shown to the owner".into());
            }
            let action_name = need_str(args, "action")?;
            let int = |key: &str| args.get(key).and_then(Value::as_i64);
            let action = match action_name {
                "focus" => Action::Focus(
                    int("id").ok_or_else(|| "focus needs an integer id from windows_list".to_string())?
                        as u64,
                ),
                "move" => Action::Move(
                    int("x").ok_or_else(|| "move needs x".to_string())? as i32,
                    int("y").ok_or_else(|| "move needs y".to_string())? as i32,
                ),
                "click" => Action::Click(
                    int("x").ok_or_else(|| "click needs x".to_string())? as i32,
                    int("y").ok_or_else(|| "click needs y".to_string())? as i32,
                ),
                "double_click" => Action::DoubleClick(
                    int("x").ok_or_else(|| "double_click needs x".to_string())? as i32,
                    int("y").ok_or_else(|| "double_click needs y".to_string())? as i32,
                ),
                "right_click" => Action::RightClick(
                    int("x").ok_or_else(|| "right_click needs x".to_string())? as i32,
                    int("y").ok_or_else(|| "right_click needs y".to_string())? as i32,
                ),
                "scroll" => Action::Scroll(
                    int("delta").ok_or_else(|| "scroll needs delta".to_string())? as i32,
                ),
                "shortcut" => {
                    let codes: Vec<u16> = args
                        .get("codes")
                        .and_then(Value::as_array)
                        .map(|items| items.iter().filter_map(Value::as_u64).map(|v| v as u16).collect())
                        .unwrap_or_default();
                    if codes.is_empty() || codes.len() > 4 {
                        return Err("shortcut needs 1 to 4 virtual-key codes".into());
                    }
                    Action::Shortcut(codes)
                }
                "text" => Action::Text(need_str(args, "text")?.to_string()),
                "key" => Action::Key(
                    int("key").ok_or_else(|| "key needs a virtual-key code".to_string())? as u16,
                ),
                other => return Err(format!("unknown desktop action: {other}")),
            };
            my_jarvis_platform::desktop::perform(&action)
                .map_err(|e| format!("desktop action failed: {e}"))?;
            let conn = state.store.lock();
            log_activity(
                &conn,
                "desktop.action",
                "agent",
                &format!("Desktop action: {action_name}"),
                explain,
                "high",
                "ok",
                None,
            );
            Ok(json!({"done": true, "action": action_name, "verified": true}))
        }
        "clipboard_write" => {
            let text = need_str(args, "text")?;
            if text.len() > 64 * 1024 {
                return Err("clipboard text is too large".into());
            }
            let ok = my_jarvis_platform::clipboard::set_text(text);
            Ok(json!({"copied": ok, "bytes": text.len()}))
        }
        "process_run" => {
            let program = need_str(args, "program")?;
            let explain = args.get("explain").and_then(Value::as_str).unwrap_or("");
            if explain.trim().is_empty() {
                return Err(
                    "explain is required: one sentence about what this command does".into(),
                );
            }
            let argv: Vec<String> = args
                .get("args")
                .and_then(Value::as_array)
                .map(|items| {
                    items
                        .iter()
                        .filter_map(Value::as_str)
                        .map(str::to_string)
                        .collect()
                })
                .unwrap_or_default();
            let cwd = match args
                .get("cwd")
                .and_then(Value::as_str)
                .filter(|s| !s.is_empty())
            {
                Some(rel) => resolve_in(&state.workspace(), rel)?,
                None => state.workspace(),
            };
            let timeout = args
                .get("timeout_seconds")
                .and_then(Value::as_u64)
                .unwrap_or(30)
                .clamp(1, 120);
            run_command(program, &argv, &cwd, timeout).await
        }
        "shell_pwsh" => {
            let command = need_str(args, "command")?;
            let explain = args.get("explain").and_then(Value::as_str).unwrap_or("");
            if explain.trim().is_empty() {
                return Err("px1.pwsh.no_explanation: a shell call must explain what it does before it is shown to the owner".into());
            }
            let timeout = args
                .get("timeout_seconds")
                .and_then(Value::as_u64)
                .unwrap_or(60)
                .clamp(1, 120);
            let argv = vec![
                "-NoProfile".to_string(),
                "-NonInteractive".to_string(),
                "-Command".to_string(),
                command.to_string(),
            ];
            let cwd = state.workspace();
            let shell = if std::process::Command::new("where")
                .arg("pwsh")
                .output()
                .map(|out| out.status.success())
                .unwrap_or(false)
            {
                "pwsh"
            } else {
                "powershell"
            };
            run_command(shell, &argv, &cwd, timeout).await
        }
        "notify" => {
            let title = need_str(args, "title")?;
            let body = args.get("body").and_then(Value::as_str).unwrap_or("");
            state.emit(
                "notification",
                json!({"title": title, "body": body, "level": "info"}),
            );
            Ok(json!({"shown": true}))
        }
        other => Err(format!("unknown tool: {other}")),
    }
}

fn search_dir(dir: &Path, root: &Path, needle: &str, hits: &mut Vec<Value>, scanned: &mut usize) {
    if hits.len() >= 60 || *scanned >= 1200 {
        return;
    }
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    let needle_lower = needle.to_lowercase();
    for entry in entries.flatten() {
        if hits.len() >= 60 || *scanned >= 1200 {
            return;
        }
        let path = entry.path();
        let name = entry.file_name().to_string_lossy().to_string();
        if matches!(
            name.as_str(),
            ".git" | "node_modules" | "target" | "dist" | ".venv" | "__pycache__"
        ) {
            continue;
        }
        let Ok(meta) = entry.metadata() else { continue };
        if meta.is_dir() {
            if path
                .strip_prefix(root)
                .ok()
                .map(|p| p.components().count())
                .unwrap_or(0)
                < 6
            {
                search_dir(&path, root, needle, hits, scanned);
            }
        } else if meta.is_file() && meta.len() <= 512 * 1024 {
            *scanned += 1;
            let Ok(bytes) = std::fs::read(&path) else {
                continue;
            };
            if bytes.iter().take(2048).any(|b| *b == 0) {
                continue;
            }
            let text = String::from_utf8_lossy(&bytes);
            if let Some((line_no, line)) = text
                .lines()
                .enumerate()
                .find(|(_, line)| line.to_lowercase().contains(&needle_lower))
            {
                let rel = path
                    .strip_prefix(root)
                    .unwrap_or(&path)
                    .to_string_lossy()
                    .replace('\\', "/");
                hits.push(json!({"path": rel, "line": line_no + 1, "text": truncate_text(line.trim(), 200)}));
            }
        }
    }
}

/// Run one program with an explicit argv (never a shell string), a whitelisted environment, a
/// deadline and bounded captures. The child is killed when the deadline passes.
pub async fn run_command(
    program: &str,
    argv: &[String],
    cwd: &Path,
    timeout_seconds: u64,
) -> Result<Value, String> {
    if program.trim().is_empty() || program.contains('\0') {
        return Err("program is empty".into());
    }
    let mut command = tokio::process::Command::new(program);
    command
        .args(argv)
        .current_dir(cwd)
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .kill_on_drop(true);
    command.env_clear();
    for key in [
        "PATH",
        "PATHEXT",
        "SystemRoot",
        "SYSTEMROOT",
        "windir",
        "ComSpec",
        "COMSPEC",
        "TEMP",
        "TMP",
        "HOME",
        "USERPROFILE",
        "LOCALAPPDATA",
        "APPDATA",
        "PSModulePath",
        "LANG",
    ] {
        if let Some(value) = std::env::var_os(key) {
            command.env(key, value);
        }
    }
    #[cfg(windows)]
    {
        command.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
    }
    let started = std::time::Instant::now();
    let child = command
        .spawn()
        .map_err(|e| format!("{program} could not be started: {e}"))?;
    let pid = child.id();
    let output = match tokio::time::timeout(
        Duration::from_secs(timeout_seconds),
        child.wait_with_output(),
    )
    .await
    {
        Ok(Ok(output)) => output,
        Ok(Err(e)) => return Err(format!("{program} failed: {e}")),
        Err(_) => {
            return Err(format!(
                "{program} did not finish within {timeout_seconds}s and was stopped"
            ))
        }
    };
    let code = output.status.code();
    Ok(json!({
        "program": program,
        "args": argv,
        "pid": pid,
        "code": code,
        "ok": code == Some(0),
        "ms": started.elapsed().as_millis() as u64,
        "stdout": tail_text(&String::from_utf8_lossy(&output.stdout), 16 * 1024),
        "stderr": tail_text(&String::from_utf8_lossy(&output.stderr), 16 * 1024),
    }))
}

pub fn system_info(state: &Arc<AppState>) -> Value {
    let local = tasks::local_now();
    json!({
        "version": crate::VERSION,
        "os": std::env::consts::OS,
        "arch": std::env::consts::ARCH,
        "hostname": std::env::var("COMPUTERNAME").or_else(|_| std::env::var("HOSTNAME")).unwrap_or_default(),
        "user": std::env::var("USERNAME").or_else(|_| std::env::var("USER")).unwrap_or_default(),
        "cpus": std::thread::available_parallelism().map(|n| n.get()).unwrap_or(0),
        "workspace": state.workspace().display().to_string(),
        "home": state.home.display().to_string(),
        "timezone": "America/Guadeloupe",
        "localTime": local.to_rfc3339(),
        "localDate": local.format("%Y-%m-%d").to_string(),
    })
}

#[derive(Clone, Debug)]
pub struct AppEntry {
    pub name: String,
    pub path: String,
}

/// Applications from the two Start Menu folders (system and user). Sorted, deduplicated, bounded.
pub fn list_apps() -> Vec<AppEntry> {
    let mut roots: Vec<PathBuf> = Vec::new();
    if let Some(program_data) = std::env::var_os("ProgramData") {
        roots.push(PathBuf::from(program_data).join("Microsoft/Windows/Start Menu/Programs"));
    }
    if let Some(app_data) = std::env::var_os("APPDATA") {
        roots.push(PathBuf::from(app_data).join("Microsoft/Windows/Start Menu/Programs"));
    }
    let mut seen = BTreeMap::new();
    for root in roots {
        collect_apps(&root, &mut seen, 0);
    }
    let mut apps: Vec<AppEntry> = seen.into_values().collect();
    apps.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()));
    apps.truncate(600);
    apps
}

fn collect_apps(dir: &Path, out: &mut BTreeMap<String, AppEntry>, depth: usize) {
    if depth > 3 || out.len() >= 600 {
        return;
    }
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        let name = entry.file_name().to_string_lossy().to_string();
        if name.starts_with('.') {
            continue;
        }
        if path.is_dir() {
            collect_apps(&path, out, depth + 1);
            continue;
        }
        let ext = path
            .extension()
            .and_then(|e| e.to_str())
            .map(|e| e.to_lowercase())
            .unwrap_or_default();
        if !matches!(ext.as_str(), "lnk" | "url" | "exe" | "bat" | "cmd") {
            continue;
        }
        let stem = path
            .file_stem()
            .map(|s| s.to_string_lossy().to_string())
            .unwrap_or_else(|| name.clone());
        if is_uninstaller(&stem) {
            continue;
        }
        let key = stem.to_lowercase();
        out.entry(key).or_insert_with(|| AppEntry {
            name: stem,
            path: path.display().to_string(),
        });
    }
}

fn is_uninstaller(name: &str) -> bool {
    let lower = name.to_lowercase();
    [
        "uninstall",
        "readme",
        "help",
        "website",
        "documentation",
        "release notes",
        "license",
    ]
    .iter()
    .any(|word| lower == *word || lower.starts_with(word))
}

/// Launch a `.lnk`, `.url` or executable. The path always comes from [`list_apps`], never from
/// model text; callers only pass an index into that list.
pub fn launch_app(path: &str) -> Result<(), String> {
    let target = std::fs::canonicalize(path).unwrap_or_else(|_| PathBuf::from(path));
    if !target.exists() {
        return Err("the application entry no longer exists".into());
    }
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        std::process::Command::new("cmd")
            .args(["/C", "start", "", &target.display().to_string()])
            .creation_flags(0x0800_0000)
            .spawn()
            .map_err(|e| format!("cannot start the application: {e}"))?;
        Ok(())
    }
    #[cfg(not(windows))]
    {
        Err("launching applications is only supported on Windows".into())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_tool_has_a_valid_openai_schema() {
        for schema in llm_schemas() {
            assert_eq!(schema["type"], "function");
            assert!(schema["function"]["name"]
                .as_str()
                .map(|n| !n.is_empty())
                .unwrap_or(false));
            assert!(schema["function"]["parameters"]["properties"].is_object());
        }
        assert_eq!(risk_of("shell_pwsh"), Some(Risk::High));
        assert_eq!(risk_of("fs_read"), Some(Risk::Low));
        assert_eq!(risk_of("does_not_exist"), None);
    }

    #[tokio::test]
    async fn pwsh_without_an_explanation_is_refused_before_anyone_is_asked() {
        let home = std::env::temp_dir().join(format!("jarvis-tools-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&home);
        let state = AppState::new(home.clone(), Arc::new(|_, _| {})).unwrap();
        let error = execute(&state, "shell_pwsh", &json!({"command": "echo hi"}))
            .await
            .unwrap_err();
        assert!(error.contains("px1.pwsh.no_explanation"), "{error}");
        let _ = std::fs::remove_dir_all(&home);
    }

    #[tokio::test]
    async fn the_filesystem_tools_refuse_paths_outside_the_workspace() {
        let home = std::env::temp_dir().join(format!("jarvis-tools-jail-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&home);
        let state = AppState::new(home.clone(), Arc::new(|_, _| {})).unwrap();
        let error = execute(&state, "fs_read", &json!({"path": "../../windows/win.ini"}))
            .await
            .unwrap_err();
        assert!(
            error.contains("leaves the workspace") || error.contains("outside the workspace"),
            "{error}"
        );
        let error = execute(
            &state,
            "fs_write",
            &json!({"path": "../escape.txt", "text": "x"}),
        )
        .await
        .unwrap_err();
        assert!(error.contains("leaves the workspace"), "{error}");
        // A normal write and read round-trips.
        execute(
            &state,
            "fs_write",
            &json!({"path": "notes/a.txt", "text": "hello"}),
        )
        .await
        .unwrap();
        let read = execute(&state, "fs_read", &json!({"path": "notes/a.txt"}))
            .await
            .unwrap();
        assert_eq!(read["text"], "hello");
        let _ = std::fs::remove_dir_all(&home);
    }

    #[tokio::test]
    async fn process_run_runs_without_a_shell_and_captures_output() {
        let cwd = std::env::temp_dir();
        #[cfg(windows)]
        let result = run_command(
            "cmd",
            &["/C".into(), "echo".into(), "hello-jarvis".into()],
            &cwd,
            10,
        )
        .await
        .unwrap();
        #[cfg(not(windows))]
        let result = run_command("echo", &["hello-jarvis".into()], &cwd, 10)
            .await
            .unwrap();
        assert_eq!(result["ok"], true);
        assert!(result["stdout"].as_str().unwrap().contains("hello-jarvis"));
    }

    #[tokio::test]
    #[ignore]
    async fn live_tools_probe() {
        let home = std::env::temp_dir().join(format!("jarvis-tools-probe-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&home);
        let state = std::sync::Arc::new(AppState::new(home.clone(), std::sync::Arc::new(|_, _| {})).unwrap());
        let exec = |name: &'static str, args: Value| {
            let state = state.clone();
            async move { (name, execute(&state, name, &args).await) }
        };
        let (_, r) = exec("fs_write", json!({"path": "probe/hello.txt", "text": "bonjour my-jarvis"})).await;
        eprintln!("TOOL fs_write | {:?}", r);
        let (_, r) = exec("fs_read", json!({"path": "probe/hello.txt"})).await;
        eprintln!("TOOL fs_read | {:?}", r);
        let (_, r) = exec("fs_list", json!({"path": "probe"})).await;
        eprintln!("TOOL fs_list | {:?}", r);
        let (_, r) = exec("fs_search", json!({"needle": "my-jarvis", "path": "."})).await;
        eprintln!("TOOL fs_search | {:?}", r);
        let (_, r) = exec("fs_delete", json!({"path": "probe/hello.txt"})).await;
        eprintln!("TOOL fs_delete | {:?}", r);
        let (_, r) = exec("fs_read", json!({"path": "probe/hello.txt"})).await;
        eprintln!("TOOL fs_read_after_delete | {:?}", r);
        let (_, r) = exec("clipboard_write", json!({"text": "my-jarvis-clip-probe"})).await;
        eprintln!("TOOL clipboard_write | {:?}", r);
        let (_, r) = exec("system_info", json!({})).await;
        eprintln!("TOOL system_info | {:?}", r);
        let (_, r) = exec("process_list", json!({"contains": "explorer"})).await;
        eprintln!("TOOL process_list | {:?}", r.as_ref().map(|v| v["processes"].as_array().map(|a| a.len())));
        let (_, r) = exec("app_list", json!({"contains": "note"})).await;
        eprintln!("TOOL app_list | {:?}", r.as_ref().map(|v| v["apps"].as_array().map(|a| a.len())));
        let (_, r) = exec("windows_list", json!({})).await;
        eprintln!("TOOL windows_list | {:?}", r.as_ref().map(|v| v["windows"].as_array().map(|a| a.len())));
        let (_, r) = exec("screenshot", json!({})).await;
        eprintln!("TOOL screenshot | {:?}", r);
        let (_, r) = exec("shell_pwsh", json!({"command": "Write-Output 'probe-ok'", "explain": "test shell"})).await;
        eprintln!("TOOL shell_pwsh | {:?}", r);
        let (_, r) = exec("shell_pwsh", json!({"command": "Write-Output 'probe-ok'"})).await;
        eprintln!("TOOL shell_pwsh_no_explain | {:?}", r);
        let (_, r) = exec("process_run", json!({"program": "cmd", "args": ["/C", "echo probe-ok"], "explain": "test cmd"})).await;
        eprintln!("TOOL process_run | {:?}", r);
        let (_, r) = exec("desktop_action", json!({"action": "move", "x": 200, "y": 200, "explain": "move mouse"} )).await;
        eprintln!("TOOL desktop_action_no_approval_bridge | {:?}", r);
        let (_, r) = exec("desktop_action", json!({"action": "move", "x": 200, "y": 200})).await;
        eprintln!("TOOL desktop_action_no_explain | {:?}", r);
        let _ = std::fs::remove_dir_all(&home);
    }

}

#[cfg(test)]
mod subset_tests {
    use super::*;

    fn names(text: &str) -> Vec<&'static str> {
        select_names(text)
    }

    #[test]
    fn core_is_always_present() {
        let picked = names("bonjour");
        for tool in CORE_TOOLS {
            assert!(picked.contains(tool), "core tool {tool} is missing");
        }
    }

    #[test]
    fn screenshots_unlock_the_desktop_group() {
        let picked = names("fais une capture d'écran de la fenêtre au premier plan");
        assert!(picked.contains(&"screenshot"));
        assert!(picked.contains(&"desktop_action"));
        assert!(picked.contains(&"windows_list"));
    }

    #[test]
    fn accented_and_plain_spellings_agree() {
        assert_eq!(names("capture d'écran"), names("capture d'ecran"));
    }

    #[test]
    fn a_plain_request_does_not_carry_the_whole_catalogue() {
        let picked = names("bonjour, comment vas-tu ce matin ?");
        assert!(
            picked.len() < catalog().len(),
            "the subset ({}) should be smaller than the catalogue ({})",
            picked.len(),
            catalog().len()
        );
    }

    #[test]
    fn no_text_falls_back_to_everything() {
        assert_eq!(names("").len(), catalog().len());
        assert_eq!(names("   ").len(), catalog().len());
        assert_eq!(names("tous les outils").len(), catalog().len());
    }

    #[test]
    fn only_real_tool_names_are_offered() {
        let catalogue: Vec<&str> = catalog().iter().map(|tool| tool.name).collect();
        for text in [
            "supprime le fichier inutile",
            "génère une image de chat",
            "montre moi les processus",
            "écris une note",
        ] {
            for tool in names(text) {
                assert!(catalogue.contains(&tool), "{tool} is not a real tool");
            }
        }
    }

    #[test]
    fn schemas_match_the_selected_names() {
        let text = "génère une image";
        let schemas = llm_schemas_for(text);
        let selected = select_names(text);
        assert_eq!(schemas.len(), selected.len());
        for schema in &schemas {
            let name = schema["function"]["name"].as_str().unwrap_or("");
            assert!(selected.contains(&name));
        }
    }

    #[test]
    fn disabling_the_subset_restores_every_schema() {
        assert_eq!(llm_schemas_for_request("bonjour", false).len(), catalog().len());
        assert!(llm_schemas_for_request("bonjour", true).len() < catalog().len());
    }

    #[test]
    fn mesure_le_gain_de_jetons() {
        let complet = llm_schemas().len();
        let poids = |schemas: Vec<Value>| schemas.iter().map(|s| s.to_string().len()).sum::<usize>();
        let texte_complet = poids(llm_schemas());
        let texte_simple = poids(llm_schemas_for("bonjour, comment vas-tu ?"));
        let texte_ecran = poids(llm_schemas_for("fais une capture d'écran de la fenêtre"));
        eprintln!(
            "SCHEMAS complet={} outils / {} octets | requete simple={} outils / {} octets | ecran={} outils / {} octets",
            complet,
            texte_complet,
            select_names("bonjour, comment vas-tu ?").len(),
            texte_simple,
            select_names("fais une capture d'écran de la fenêtre").len(),
            texte_ecran
        );
        assert!(texte_simple < texte_complet);
    }
}
