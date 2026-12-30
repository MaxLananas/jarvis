//! Tauri commands: the strongly typed bridge between the React UI and the Rust engine.
//! Business logic lives in the modules; commands validate input, call them, and return JSON.

use crate::automation;
use crate::providers::{self, Channel, TurnOptions};
use crate::store::{log_activity, new_id, now};
use crate::tasks::{self, Task};
use crate::telegram;
use crate::tools;
use crate::{AppState, Sink, VERSION};
use base64::Engine;
use futures_util::FutureExt;
use serde_json::{json, Value};
use std::sync::Arc;
use tauri::State;

fn store_error(error: impl std::fmt::Display) -> String {
    error.to_string()
}

#[tauri::command]
pub fn bootstrap(state: State<'_, Arc<AppState>>) -> Value {
    let info = tools::system_info(&state);
    json!({
        "version": VERSION,
        "platform": std::env::consts::OS,
        "home": state.home.display().to_string(),
        "workspace": state.workspace().display().to_string(),
        "system": info,
        "provider": provider_status(&state),
        "telegram": telegram::status(&state),
    })
}

fn provider_status(state: &AppState) -> Value {
    json!({
        "baseUrl": state.provider_base_url(),
        "model": state.provider_model(),
        "keySet": state.has_secret("provider_api_key"),
        "preset": state.provider_preset(),
        "keyless": state.provider_keyless(),
        "imageProvider": state.image_provider(),
    })
}

#[tauri::command]
pub fn dashboard(state: State<'_, Arc<AppState>>) -> Value {
    let conn = state.store.lock();
    let plan = tasks::plan_day(&conn);
    let all_open = tasks::list_tasks(&conn, false, None, None, None);
    let horizon = now() + 7 * 86_400_000;
    let mut upcoming: Vec<&Task> = all_open
        .iter()
        .filter(|task| matches!(task.due_at, Some(due) if due > now() && due <= horizon))
        .collect();
    upcoming.sort_by_key(|task| task.due_at);
    upcoming.truncate(6);
    let projects: Vec<Value> = tasks::project_list(&conn)
        .into_iter()
        .filter(|p| p["archived"] != true)
        .take(5)
        .collect();
    let recent_activity: Vec<Value> = {
        let mut stmt = conn
            .prepare("SELECT id, kind, actor, title, detail, risk, status, correlation_id, created_at FROM activity ORDER BY created_at DESC LIMIT 7")
            .ok();
        let mut rows_out = Vec::new();
        if let Some(stmt) = stmt.as_mut() {
            if let Ok(rows) = stmt.query_map([], crate::store::activity_row) {
                rows_out = rows.flatten().collect();
            }
        }
        rows_out
    };
    let approvals: Vec<Value> = state
        .approvals
        .lock()
        .unwrap_or_else(|p| p.into_inner())
        .iter()
        .map(|(id, pending)| json!({"id": id, "tool": pending.tool, "explain": pending.explain, "createdAt": pending.created_at}))
        .collect();
    let running: Vec<String> = state
        .runs
        .lock()
        .unwrap_or_else(|p| p.into_inner())
        .iter()
        .filter(|(_, token)| !token.is_cancelled())
        .map(|(key, _)| key.clone())
        .collect();
    let stats = tasks::stats(&conn, 14);
    let note_summaries: Vec<Value> = state
        .notes
        .summaries()
        .into_iter()
        .take(5)
        .map(|n| json!(n))
        .collect();
    let overdue = all_open
        .iter()
        .filter(|task| matches!(task.due_at, Some(due) if due < now()))
        .count();
    let due_today = all_open.iter().filter(|task| matches!(task.due_at, Some(due) if due >= now() && due < tasks::end_of_day(tasks::local_today()))).count();
    drop(conn);
    json!({
        "localDate": tasks::local_now().format("%Y-%m-%d").to_string(),
        "localTime": tasks::local_now().to_rfc3339(),
        "greeting": greeting(),
        "plan": plan,
        "upcoming": upcoming,
        "projects": projects,
        "recentActivity": recent_activity,
        "recentNotes": note_summaries,
        "approvals": approvals,
        "running": running,
        "stats": stats,
        "counts": {"open": all_open.len(), "overdue": overdue, "dueToday": due_today},
        "provider": provider_status(&state),
        "telegram": telegram::status(&state),
    })
}

fn greeting() -> &'static str {
    let hour = tasks::local_now().hour();
    use chrono::Timelike;
    match hour {
        5..=11 => "Good morning",
        12..=17 => "Good afternoon",
        18..=22 => "Good evening",
        _ => "Working late",
    }
}

// ------------------------------ tasks ------------------------------

#[tauri::command]
pub fn list_tasks(
    state: State<'_, Arc<AppState>>,
    include_done: Option<bool>,
    project_id: Option<String>,
    tag: Option<String>,
) -> Vec<Task> {
    let conn = state.store.lock();
    tasks::list_tasks(
        &conn,
        include_done.unwrap_or(false),
        project_id.as_deref().filter(|p| !p.is_empty()),
        tag.as_deref().filter(|t| !t.is_empty()),
        None,
    )
}

#[tauri::command]
pub fn create_task(state: State<'_, Arc<AppState>>, input: Value) -> Result<Task, String> {
    let title = input["title"]
        .as_str()
        .ok_or_else(|| "a task needs a title".to_string())?;
    let tags: Vec<String> = input["tags"]
        .as_array()
        .map(|items| {
            items
                .iter()
                .filter_map(Value::as_str)
                .map(str::to_string)
                .collect()
        })
        .unwrap_or_default();
    let conn = state.store.lock();
    tasks::create_task(
        &conn,
        title,
        input["projectId"].as_str().filter(|p| !p.is_empty()),
        input["priority"].as_i64().unwrap_or(0),
        input["dueAt"].as_i64(),
        &tags,
        input["estimateMinutes"].as_i64(),
        input["recurrence"].as_str().filter(|r| !r.is_empty()),
        input["notes"].as_str().unwrap_or(""),
        None,
    )
}

#[tauri::command]
pub fn quick_add_task(
    state: State<'_, Arc<AppState>>,
    text: String,
    project_id: Option<String>,
) -> Result<Task, String> {
    let conn = state.store.lock();
    tasks::quick_add(
        &conn,
        &text,
        project_id.as_deref().filter(|p| !p.is_empty()),
    )
}

#[tauri::command]
pub fn update_task(
    state: State<'_, Arc<AppState>>,
    id: String,
    patch: Value,
) -> Result<Task, String> {
    let conn = state.store.lock();
    tasks::update_task(&conn, &id, &patch)
}

#[tauri::command]
pub fn complete_task(state: State<'_, Arc<AppState>>, id: String) -> Result<Task, String> {
    let conn = state.store.lock();
    tasks::complete_task(&conn, &id)
}

#[tauri::command]
pub fn delete_task(state: State<'_, Arc<AppState>>, id: String) -> Result<(), String> {
    let conn = state.store.lock();
    tasks::delete_task(&conn, &id)
}

#[tauri::command]
pub fn add_time(
    state: State<'_, Arc<AppState>>,
    task_id: Option<String>,
    minutes: i64,
) -> Result<(), String> {
    let conn = state.store.lock();
    tasks::add_time_entry(&conn, task_id.as_deref().filter(|t| !t.is_empty()), minutes)
}

#[tauri::command]
pub fn task_stats(state: State<'_, Arc<AppState>>, days: Option<i64>) -> Value {
    let conn = state.store.lock();
    tasks::stats(&conn, days.unwrap_or(14))
}

#[tauri::command]
pub fn focus_start(
    state: State<'_, Arc<AppState>>,
    mode: String,
    minutes: i64,
    task_id: Option<String>,
) -> Result<Value, String> {
    let conn = state.store.lock();
    tasks::focus_start(
        &conn,
        &mode,
        minutes,
        task_id.as_deref().filter(|t| !t.is_empty()),
    )
}

#[tauri::command]
pub fn focus_stop(state: State<'_, Arc<AppState>>, id: String) -> Result<Value, String> {
    let conn = state.store.lock();
    tasks::focus_stop(&conn, &id)
}

#[tauri::command]
pub fn list_projects(state: State<'_, Arc<AppState>>) -> Vec<Value> {
    let conn = state.store.lock();
    tasks::project_list(&conn)
}

#[tauri::command]
pub fn create_project(
    state: State<'_, Arc<AppState>>,
    name: String,
    color: Option<String>,
    description: Option<String>,
) -> Result<Value, String> {
    let conn = state.store.lock();
    tasks::create_project(
        &conn,
        &name,
        color.as_deref().unwrap_or("#5eead4"),
        description.as_deref().unwrap_or(""),
    )
}

#[tauri::command]
pub fn update_project(
    state: State<'_, Arc<AppState>>,
    id: String,
    patch: Value,
) -> Result<Value, String> {
    let conn = state.store.lock();
    tasks::update_project(&conn, &id, &patch)
}

#[tauri::command]
pub fn delete_project(state: State<'_, Arc<AppState>>, id: String) -> Result<(), String> {
    let conn = state.store.lock();
    tasks::delete_project(&conn, &id)
}

// ------------------------------ notes & memory ------------------------------

#[tauri::command]
pub fn list_notes(state: State<'_, Arc<AppState>>) -> Vec<Value> {
    state
        .notes
        .summaries()
        .into_iter()
        .map(|summary| json!(summary))
        .collect()
}

#[tauri::command]
pub fn read_note(state: State<'_, Arc<AppState>>, id: String) -> Result<Value, String> {
    serde_json::to_value(state.notes.read(&id)?).map_err(store_error)
}

#[tauri::command]
pub fn save_note(
    state: State<'_, Arc<AppState>>,
    id: Option<String>,
    title: String,
    body: String,
    tags: Option<Vec<String>>,
    favorite: Option<bool>,
    project_id: Option<String>,
) -> Result<Value, String> {
    let conn = state.store.lock();
    let existing = id.as_deref().and_then(|id| state.notes.read(id).ok());
    let favorite =
        favorite.unwrap_or_else(|| existing.as_ref().map(|n| n.favorite).unwrap_or(false));
    let tags = tags.unwrap_or_default();
    let note = state.notes.save(
        &conn,
        id.as_deref(),
        &title,
        &body,
        &tags,
        favorite,
        project_id.as_deref().filter(|p| !p.is_empty()),
    )?;
    serde_json::to_value(note).map_err(store_error)
}

#[tauri::command]
pub fn delete_note(state: State<'_, Arc<AppState>>, id: String) -> Result<(), String> {
    let conn = state.store.lock();
    state.notes.delete(&conn, &id)
}

#[tauri::command]
pub fn search_notes(state: State<'_, Arc<AppState>>, query: String) -> Vec<Value> {
    let conn = state.store.lock();
    state.notes.search(&conn, &query, 30)
}

#[tauri::command]
pub fn note_backlinks(state: State<'_, Arc<AppState>>, id: String) -> Vec<Value> {
    state
        .notes
        .backlinks(&id)
        .into_iter()
        .map(|summary| json!(summary))
        .collect()
}

#[tauri::command]
pub fn daily_note(state: State<'_, Arc<AppState>>) -> Result<Value, String> {
    let conn = state.store.lock();
    let note = state.notes.daily(&conn, tasks::local_today())?;
    serde_json::to_value(note).map_err(store_error)
}

#[tauri::command]
pub fn note_tags(state: State<'_, Arc<AppState>>) -> Vec<Value> {
    state
        .notes
        .tags()
        .into_iter()
        .map(|(tag, count)| json!({"tag": tag, "count": count}))
        .collect()
}

#[tauri::command]
pub fn list_memory(state: State<'_, Arc<AppState>>, query: Option<String>) -> Vec<Value> {
    let conn = state.store.lock();
    tasks::memory_list(&conn, query.as_deref().filter(|q| !q.is_empty()))
}

#[tauri::command]
pub fn save_memory(
    state: State<'_, Arc<AppState>>,
    text: String,
    kind: Option<String>,
) -> Result<Value, String> {
    let conn = state.store.lock();
    tasks::memory_save(&conn, &text, kind.as_deref().unwrap_or("fact"))
}

#[tauri::command]
pub fn delete_memory(state: State<'_, Arc<AppState>>, id: String) -> Result<(), String> {
    let conn = state.store.lock();
    tasks::memory_delete(&conn, &id)
}

// ------------------------------ chat & agents ------------------------------

#[tauri::command]
pub fn list_sessions(state: State<'_, Arc<AppState>>) -> Vec<Value> {
    let conn = state.store.lock();
    let Ok(mut stmt) = conn.prepare(
        "SELECT s.id, s.title, s.model, s.agent, s.created_at, s.updated_at,
           (SELECT COUNT(*) FROM messages m WHERE m.session_id=s.id)
         FROM chat_sessions s ORDER BY s.updated_at DESC LIMIT 100",
    ) else {
        return Vec::new();
    };
    stmt.query_map([], |row| {
        Ok(json!({
            "id": row.get::<_, String>(0)?,
            "title": row.get::<_, String>(1)?,
            "model": row.get::<_, Option<String>>(2)?,
            "agent": row.get::<_, String>(3)?,
            "createdAt": row.get::<_, i64>(4)?,
            "updatedAt": row.get::<_, i64>(5)?,
            "messageCount": row.get::<_, i64>(6)?,
        }))
    })
    .map(|rows| rows.flatten().collect())
    .unwrap_or_default()
}

#[tauri::command]
pub fn new_session(state: State<'_, Arc<AppState>>) -> Value {
    let id = new_id("cs");
    let stamp = now();
    {
        let conn = state.store.lock();
        let _ = conn.execute(
            "INSERT INTO chat_sessions(id, title, model, agent, created_at, updated_at) VALUES(?1, 'New conversation', NULL, 'orchestrator', ?2, ?2)",
            rusqlite::params![id, stamp],
        );
    }
    json!({"id": id, "title": "New conversation", "model": null, "agent": "orchestrator", "createdAt": stamp, "updatedAt": stamp, "messageCount": 0})
}

#[tauri::command]
pub fn delete_session(state: State<'_, Arc<AppState>>, id: String) -> Result<(), String> {
    state.cancel_run(&id);
    let conn = state.store.lock();
    conn.execute(
        "DELETE FROM messages WHERE session_id=?1",
        rusqlite::params![id],
    )
    .map_err(store_error)?;
    conn.execute(
        "DELETE FROM chat_sessions WHERE id=?1",
        rusqlite::params![id],
    )
    .map_err(store_error)?;
    Ok(())
}

#[tauri::command]
pub fn list_messages(state: State<'_, Arc<AppState>>, session_id: String) -> Vec<Value> {
    let conn = state.store.lock();
    let Ok(mut stmt) = conn.prepare(
        "SELECT id, role, content, tool_calls, tool_call_id, tool_name, created_at FROM messages
         WHERE session_id=?1 ORDER BY created_at ASC, rowid ASC LIMIT 400",
    ) else {
        return Vec::new();
    };
    stmt.query_map(rusqlite::params![session_id], |row| {
        let tool_calls: Option<String> = row.get(3)?;
        Ok(json!({
            "id": row.get::<_, String>(0)?,
            "role": row.get::<_, String>(1)?,
            "content": row.get::<_, String>(2)?,
            "toolCalls": tool_calls.and_then(|raw| serde_json::from_str::<Value>(&raw).ok()),
            "toolCallId": row.get::<_, Option<String>>(4)?,
            "toolName": row.get::<_, Option<String>>(5)?,
            "createdAt": row.get::<_, i64>(6)?,
        }))
    })
    .map(|rows| rows.flatten().collect())
    .unwrap_or_default()
}

/// One provider the owner picked for a parallel turn: a preset id and an optional model override.
#[derive(serde::Deserialize)]
pub struct MultiTargetInput {
    pub preset: String,
    pub model: Option<String>,
}

/// Ask several providers the same question at once. Each answer is persisted in the session and streamed
/// with its own target id, so the window can draw them side by side instead of flattening a room of
/// models into one voice. Returns the tags the caller should expect on `chat.multi.*` events.
/// Turn a pasted block of raw notes into structure the owner can accept or edit before anything is
/// written. One non-streaming call to the chosen provider; nothing is saved here, so a bad answer costs
/// nothing but a click.
#[tauri::command]
pub async fn organize_notes(
    state: State<'_, Arc<AppState>>,
    text: String,
    preset: Option<String>,
    model: Option<String>,
) -> Result<Value, String> {
    let text = text.trim().to_string();
    if text.is_empty() {
        return Err("il n'y a rien à organiser".into());
    }
    if text.len() > 24_000 {
        return Err("ce bloc est trop long : 24 000 caractères au maximum".into());
    }
    let st = state.inner().clone();
    let target = match preset.as_deref().map(str::trim).filter(|id| !id.is_empty()) {
        Some(id) => providers::ProviderTarget::from_preset(&st, id, model.as_deref())?,
        None => providers::ProviderTarget::from_state(&st),
    };
    let system = "Tu ranges des notes en vrac. Réponds UNIQUEMENT par un objet JSON valide, sans texte \
autour et sans balises de code, avec exactement ces clés : {\"notes\":[{\"title\":\"...\",\"body\":\"...\",\
\"tags\":[\"...\"]}],\"tasks\":[{\"title\":\"...\",\"due\":\"AAAA-MM-JJ ou null\",\"priority\":1,\
\"tags\":[\"...\"]}],\"links\":[{\"from\":\"titre\",\"to\":\"titre\"}]}. Nettoie, corrige \
l'orthographe, déduplique, titres courts. Les tâches sont des actions concrètes. Les liens relient deux \
notes quand un sujet revient.";
    let raw = providers::complete_once_with_target(&st, &target, &text, Some(system), model.as_deref()).await?;
    let value: Value = serde_json::from_str(&extract_json(&raw)).map_err(|_| {
        format!(
            "le fournisseur n'a pas répondu en JSON exploitable : {}",
            raw.chars().take(400).collect::<String>()
        )
    })?;
    Ok(json!({
        "provider": target.label,
        "model": target.model,
        "result": value,
        "raw": raw.chars().take(2000).collect::<String>(),
    }))
}

/// Models wrap JSON in a fence or add a sentence before it; keep only the object.
fn extract_json(raw: &str) -> String {
    let trimmed = raw.trim();
    let body = if let Some(start) = trimmed.find("```") {
        let after = &trimmed[start + 3..];
        let after = after.strip_prefix("json").unwrap_or(after);
        after.split("```").next().unwrap_or(after)
    } else {
        trimmed
    };
    match (body.find('{'), body.rfind('}')) {
        (Some(first), Some(last)) if last > first => body[first..=last].to_string(),
        _ => body.trim().to_string(),
    }
}

#[tauri::command]
pub async fn send_message_multi(
    state: State<'_, Arc<AppState>>,
    session_id: String,
    text: String,
    targets: Vec<MultiTargetInput>,
) -> Result<Value, String> {
    let text = text.trim().to_string();
    if text.is_empty() {
        return Err("the message is empty".into());
    }
    if targets.is_empty() {
        return Err("choose at least one provider for a parallel turn".into());
    }
    if targets.len() > 6 {
        return Err("six providers at most in one parallel turn".into());
    }
    let st = state.inner().clone();
    let mut built = Vec::with_capacity(targets.len());
    for input in &targets {
        built.push(providers::ProviderTarget::from_preset(
            &st,
            &input.preset,
            input.model.as_deref(),
        )?);
    }
    let tags: Vec<String> = built
        .iter()
        .map(|target| format!("{}::{}", target.preset, target.model))
        .collect();
    let (cancel, fresh) = st.start_run(&session_id);
    if !fresh {
        return Err("This conversation already has a running turn. Stop it first.".into());
    }
    let approver_state = st.clone();
    let approver_cancel = cancel.clone();
    let approver: providers::Approver = Arc::new(move |tool, args, explain| {
        let s = approver_state.clone();
        let c = approver_cancel.clone();
        async move { providers::wait_desktop_approval(&s, &tool, &args, &explain, &c).await }
            .boxed()
    });
    let worker = st.clone();
    let key = session_id.clone();
    crate::spawn_task(async move {
        let opts = providers::TurnOptions {
            channel: Channel::Desktop,
            model: None,
            target: None,
            approver: Some(approver),
            cancel,
            correlation: new_id("multi"),
        };
        let answers = providers::run_multi_turn(worker.clone(), &key, &text, built, opts).await;
        worker.finish_run(&key);
        let answered = answers.iter().filter(|(_, result)| result.is_ok()).count();
        worker.emit(
            "chat.multi.finished",
            json!({"sessionId": key, "answered": answered, "total": answers.len()}),
        );
    });
    Ok(json!({"targets": tags}))
}

#[tauri::command]
pub async fn send_message(
    state: State<'_, Arc<AppState>>,
    session_id: String,
    text: String,
    model: Option<String>,
) -> Result<Value, String> {
    let text = text.trim().to_string();
    if text.is_empty() {
        return Err("the message is empty".into());
    }
    let st = state.inner().clone();
    let (cancel, fresh) = st.start_run(&session_id);
    if !fresh {
        return Err("This conversation already has a running turn. Stop it first.".into());
    }
    let key = session_id.clone();
    let worker = st.clone();
    crate::spawn_task(async move {
        let approver_state = worker.clone();
        let approver_cancel = cancel.clone();
        let approver: providers::Approver = Arc::new(move |tool, args, explain| {
            let s = approver_state.clone();
            let c = approver_cancel.clone();
            async move { providers::wait_desktop_approval(&s, &tool, &args, &explain, &c).await }
                .boxed()
        });
        let opts = TurnOptions {
            channel: Channel::Desktop,
            model,
            target: None,
            approver: Some(approver),
            cancel,
            correlation: new_id("run"),
        };
        let outcome = providers::run_turn(worker.clone(), &key, &text, opts).await;
        worker.finish_run(&key);
        if let Err(error) = outcome {
            if error != "cancelled" {
                worker.emit("chat.error", json!({"sessionId": key, "message": error}));
            } else {
                worker.emit("chat.cancelled", json!({"sessionId": key}));
            }
        }
    });
    Ok(json!({"accepted": true}))
}

#[tauri::command]
pub fn cancel_chat(state: State<'_, Arc<AppState>>, session_id: String) -> bool {
    state.cancel_run(&session_id)
}

#[tauri::command]
pub fn resolve_approval(state: State<'_, Arc<AppState>>, id: String, allow: bool) -> bool {
    state.resolve_approval(&id, allow)
}

#[tauri::command]
pub fn agent_status(state: State<'_, Arc<AppState>>) -> Value {
    let running: Vec<String> = state
        .runs
        .lock()
        .unwrap_or_else(|p| p.into_inner())
        .iter()
        .filter(|(_, token)| !token.is_cancelled())
        .map(|(key, _)| key.clone())
        .collect();
    let approvals: Vec<Value> = state
        .approvals
        .lock()
        .unwrap_or_else(|p| p.into_inner())
        .iter()
        .map(|(id, pending)| json!({"id": id, "tool": pending.tool, "explain": pending.explain, "createdAt": pending.created_at}))
        .collect();
    let tools: Vec<Value> = tools::catalog()
        .into_iter()
        .map(|tool| json!({"name": tool.name, "description": tool.description, "risk": tool.risk.as_str()}))
        .collect();
    let recent_calls: Vec<Value> = {
        let conn = state.store.lock();
        let Ok(mut stmt) = conn.prepare(
            "SELECT id, kind, actor, title, detail, risk, status, correlation_id, created_at FROM activity
             WHERE kind IN ('tool.call','approval.decided','telegram.denied') ORDER BY created_at DESC LIMIT 30",
        ) else {
            return json!({});
        };
        stmt.query_map([], crate::store::activity_row)
            .map(|rows| rows.flatten().collect())
            .unwrap_or_default()
    };
    json!({
        "provider": provider_status(&state),
        "telegram": telegram::status(&state),
        "running": running,
        "pendingApprovals": approvals,
        "tools": tools,
        "recentCalls": recent_calls,
        "model": state.provider_model(),
        "baseUrl": state.provider_base_url(),
    })
}

// ------------------------------ compétences, contrôles, sous-agents ------------------------------

/// Les compétences apprises, telles que l'interface les montre : le catalogue, pas les corps.
/// Skills Academy : installe le pack de départ (idempotent) et reindexe.
#[tauri::command]
pub fn skill_seed_starters(state: State<'_, Arc<AppState>>) -> Result<Value, String> {
    let added = state.skills.seed_starters()?;
    {
        let conn = state.store.lock();
        state.skills.reindex(&conn);
    }
    Ok(json!({"added": added, "total": state.skills.list().len()}))
}

/// Skills Academy : contrôle santé d'une compétence installée.
#[tauri::command]
pub fn skill_test(state: State<'_, Arc<AppState>>, name: String) -> Value {
    let conn = state.store.lock();
    state.skills.reindex(&conn);
    state.skills.test_skill(&conn, &name)
}

#[tauri::command]
pub fn skills_list(state: State<'_, Arc<AppState>>) -> Value {
    let known = state.skills.list();
    let drafts = known.iter().filter(|s| s.name.starts_with("_brouillons/")).count();
    json!({
        "count": known.len(),
        "drafts": drafts,
        "root": state.skills.root().display().to_string(),
        "skills": known
            .iter()
            .map(|skill| json!({
                "name": skill.name,
                "title": skill.title,
                "when": skill.when,
                "tags": skill.tags,
                "uses": skill.uses,
                "version": skill.version,
                "updatedAt": skill.updated_at,
                "bytes": skill.body.len(),
            }))
            .collect::<Vec<_>>(),
    })
}

#[tauri::command]
pub fn skill_read(state: State<'_, Arc<AppState>>, name: String) -> Result<Value, String> {
    let mut skill = state.skills.read(&name)?;
    {
        let conn = state.store.lock();
        state.skills.audit(&conn, "skill.read", &skill, "ok");
    }
    if let Ok(updated) = state.skills.record_use(&skill.name) {
        skill = updated;
    }
    Ok(json!({
        "name": skill.name,
        "title": skill.title,
        "when": skill.when,
        "tags": skill.tags,
        "body": skill.body,
        "uses": skill.uses,
        "version": skill.version,
        "updatedAt": skill.updated_at,
    }))
}

#[tauri::command]
pub fn skill_save(
    state: State<'_, Arc<AppState>>,
    name: Option<String>,
    title: String,
    when: Option<String>,
    body: String,
    tags: Option<Vec<String>>,
) -> Result<Value, String> {
    let title = title.trim().to_string();
    if title.is_empty() {
        return Err("une compétence a besoin d'un titre".into());
    }
    let wanted = match name.as_deref().map(str::trim).filter(|n| !n.is_empty()) {
        Some(given) => crate::skills::clean_name(given)?,
        None => crate::skills::slug(&title),
    };
    let mut skill = crate::skills::Skill::draft(&title, when.as_deref().unwrap_or(""), &body);
    skill.name = wanted.clone();
    if let Some(tags) = tags {
        skill.tags = tags
            .into_iter()
            .map(|tag| tag.trim().to_string())
            .filter(|tag| !tag.is_empty())
            .collect();
    }
    if let Ok(existing) = state.skills.read(&wanted) {
        skill.version = existing.version + 1;
        skill.uses = existing.uses;
        skill.created_at = existing.created_at;
    }
    let path = state.skills.save(&skill)?;
    {
        let conn = state.store.lock();
        let _ = conn.execute("DELETE FROM skills_fts WHERE name=?1", rusqlite::params![wanted]);
        let _ = conn.execute(
            "INSERT INTO skills_fts(name, title, when_to_use, body) VALUES(?1, ?2, ?3, ?4)",
            rusqlite::params![wanted, skill.title, skill.when, skill.body],
        );
        state.skills.audit(&conn, "skill.save", &skill, "ok");
    }
    Ok(json!({"name": wanted, "path": path.display().to_string(), "version": skill.version}))
}

#[tauri::command]
pub fn skill_delete(state: State<'_, Arc<AppState>>, name: String) -> Result<(), String> {
    let cleaned = crate::skills::clean_name(&name)?;
    state.skills.delete(&cleaned)?;
    let conn = state.store.lock();
    let _ = conn.execute("DELETE FROM skills_fts WHERE name=?1", rusqlite::params![cleaned]);
    log_activity(&conn, "skill.delete", "owner", &format!("Compétence {cleaned} supprimée"), "", "medium", "ok", None);
    Ok(())
}

#[tauri::command]
pub fn skill_search(state: State<'_, Arc<AppState>>, query: String) -> Vec<Value> {
    let conn = state.store.lock();
    state.skills.search(&conn, &query, 20)
}

#[tauri::command]
pub fn subagents_history(state: State<'_, Arc<AppState>>, limit: Option<usize>) -> Vec<Value> {
    let st = state.inner().clone();
    crate::subagents::history(&st, limit.unwrap_or(20).clamp(1, 100))
}

/// Les contrôles du système : ce qui a le droit de se relancer tout seul.
///
/// Ils vivent à deux endroits pour une raison précise : la valeur est dans la base pour que
/// l'application la lise, et recopiée dans `gardien.json` pour que le gardien PowerShell la lise
/// sans avoir à ouvrir SQLite. Une seule vérité, deux lecteurs.
#[tauri::command]
pub fn controls(state: State<'_, Arc<AppState>>) -> Value {
    let relaunch = state.setting("gardien.relaunch").unwrap_or_else(|| "on".into()) == "on";
    let tunnel = state.setting("gardien.tunnel").unwrap_or_else(|| "on".into()) == "on";
    let gateway = state.setting("gateway.auto").unwrap_or_else(|| "off".into()) == "on";
    let file = state.home.join("gardien.json");
    json!({
        "relaunch": relaunch,
        "tunnel": tunnel,
        "gateway": gateway,
        "file": file.display().to_string(),
        "exists": file.exists(),
        "meaning": {
            "relaunch": "Quand tu fermes Jarvis à la main, le gardien le laisse fermé.",
            "tunnel": "Quand le tunnel tombe, le gardien le rétablit tout seul.",
            "gateway": "Au démarrage, Jarvis rouvre le tunnel qui était ouvert avant."
        }
    })
}

#[tauri::command]
pub fn set_control(state: State<'_, Arc<AppState>>, key: String, value: bool) -> Result<Value, String> {
    let setting = match key.as_str() {
        "relaunch" => "gardien.relaunch",
        "tunnel" => "gardien.tunnel",
        "gateway" => "gateway.auto",
        other => return Err(format!("contrôle inconnu : {other}")),
    };
    state.set_setting(setting, if value { "on" } else { "off" })?;
    let relaunch = state.setting("gardien.relaunch").unwrap_or_else(|| "on".into()) == "on";
    let tunnel = state.setting("gardien.tunnel").unwrap_or_else(|| "on".into()) == "on";
    let gateway = state.setting("gateway.auto").unwrap_or_else(|| "off".into()) == "on";
    let snapshot = json!({
        "relaunch": relaunch,
        "tunnel": tunnel,
        "gateway": gateway,
        "updated": now(),
    });
    let file = state.home.join("gardien.json");
    let text = serde_json::to_string_pretty(&snapshot).map_err(|e| e.to_string())?;
    // Écriture atomique : le gardien peut lire ce fichier à tout instant, il ne doit jamais voir
    // un demi-fichier et décider n'importe quoi.
    crate::robust::atomic_write(&file, text.as_bytes())
        .map_err(|e| format!("{} cannot be written: {e}", file.display()))?;
    {
        let conn = state.store.lock();
        log_activity(
            &conn,
            "control.set",
            "owner",
            &format!("Contrôle {key} = {}", if value { "on" } else { "off" }),
            &format!("écrit dans {}", file.display()),
            "medium",
            "ok",
            None,
        );
    }
    Ok(snapshot)
}

// ------------------------------ computer ------------------------------

#[tauri::command]
pub fn system_info(state: State<'_, Arc<AppState>>) -> Value {
    tools::system_info(&state)
}

#[tauri::command]
pub fn list_processes(contains: Option<String>) -> Vec<Value> {
    let needle = contains.map(|s| s.to_lowercase());
    proxtrace_platform::inspect::processes()
        .into_iter()
        .filter(|row| {
            needle
                .as_ref()
                .map(|n| row.name.to_lowercase().contains(n))
                .unwrap_or(true)
        })
        .take(400)
        .map(|row| json!({"pid": row.pid, "parent": row.parent, "name": row.name}))
        .collect()
}

#[tauri::command]
pub fn list_apps(contains: Option<String>) -> Vec<Value> {
    let needle = contains
        .filter(|s| !s.trim().is_empty())
        .map(|s| s.to_lowercase());
    tools::list_apps()
        .into_iter()
        .filter(|app| {
            needle
                .as_ref()
                .map(|n| app.name.to_lowercase().contains(n))
                .unwrap_or(true)
        })
        .map(|app| json!({"name": app.name, "path": app.path}))
        .collect()
}

#[tauri::command]
pub fn launch_app(name: String) -> Result<Value, String> {
    let apps = tools::list_apps();
    let wanted = name.trim().to_lowercase();
    let app = apps
        .iter()
        .find(|app| app.name.to_lowercase() == wanted)
        .or_else(|| {
            apps.iter()
                .find(|app| app.name.to_lowercase().contains(&wanted))
        })
        .ok_or_else(|| format!("no Start Menu application matches '{name}'"))?;
    tools::launch_app(&app.path)?;
    Ok(json!({"launched": app.name}))
}

#[tauri::command]
pub fn list_windows() -> Result<Vec<Value>, String> {
    let report =
        proxtrace_platform::desktop::perform(&proxtrace_platform::desktop::Action::Windows)
            .map_err(|e| format!("cannot enumerate windows: {e}"))?;
    Ok(report
        .windows
        .iter()
        .map(|w| json!({"id": w.id, "title": w.title, "pid": w.pid, "active": w.active, "bounds": w.bounds}))
        .collect())
}

#[tauri::command]
pub fn capture_screen(state: State<'_, Arc<AppState>>) -> Result<Value, String> {
    let report =
        proxtrace_platform::desktop::perform(&proxtrace_platform::desktop::Action::Capture)
            .map_err(|e| format!("cannot capture the screen: {e}"))?;
    let capture = report
        .capture
        .ok_or_else(|| "the capture returned no image".to_string())?;
    let path = state.shots.join(format!("shot-{}.bmp", now()));
    std::fs::write(&path, &capture.bmp).map_err(|e| format!("cannot save the screenshot: {e}"))?;
    let data_url = format!(
        "data:image/bmp;base64,{}",
        base64::engine::general_purpose::STANDARD.encode(&capture.bmp)
    );
    Ok(
        json!({"path": path.display().to_string(), "width": capture.width, "height": capture.height, "dataUrl": data_url}),
    )
}

#[tauri::command]
pub fn copy_clipboard(text: String) -> bool {
    proxtrace_platform::clipboard::set_text(&text)
}

#[tauri::command]
pub async fn workspace_list(
    state: State<'_, Arc<AppState>>,
    path: Option<String>,
) -> Result<Value, String> {
    let st = state.inner().clone();
    tools::execute(
        &st,
        "fs_list",
        &json!({"path": path.unwrap_or_else(|| ".".into())}),
    )
    .await
}

#[tauri::command]
pub async fn workspace_read(
    state: State<'_, Arc<AppState>>,
    path: String,
) -> Result<Value, String> {
    let st = state.inner().clone();
    tools::execute(&st, "fs_read", &json!({"path": path})).await
}

// ------------------------------ automation ------------------------------

#[tauri::command]
pub fn list_workflows(state: State<'_, Arc<AppState>>) -> Vec<Value> {
    automation::list_workflows(&state)
}

#[tauri::command]
pub fn workflow_templates() -> Value {
    automation::templates()
}

#[tauri::command]
pub fn save_workflow(
    state: State<'_, Arc<AppState>>,
    id: Option<String>,
    name: String,
    description: Option<String>,
    graph: Value,
    enabled: Option<bool>,
) -> Result<Value, String> {
    automation::save_workflow(
        &state,
        id.as_deref(),
        &name,
        description.as_deref().unwrap_or(""),
        &graph,
        enabled.unwrap_or(true),
    )
}

#[tauri::command]
pub fn delete_workflow(state: State<'_, Arc<AppState>>, id: String) -> Result<(), String> {
    automation::delete_workflow(&state, &id)
}

#[tauri::command]
pub async fn run_workflow(state: State<'_, Arc<AppState>>, id: String) -> Result<Value, String> {
    let st = state.inner().clone();
    let run_id = automation::start_run(st, &id, "manual", json!({}))?;
    Ok(json!({"runId": run_id}))
}

#[tauri::command]
pub fn cancel_workflow_run(state: State<'_, Arc<AppState>>, run_id: String) -> bool {
    state.cancel_run(&run_id)
}

#[tauri::command]
pub fn list_workflow_runs(
    state: State<'_, Arc<AppState>>,
    workflow_id: Option<String>,
    limit: Option<usize>,
) -> Vec<Value> {
    automation::list_runs(
        &state,
        workflow_id.as_deref().filter(|w| !w.is_empty()),
        limit.unwrap_or(40),
    )
}

// ------------------------------ activity, search, settings ------------------------------

#[tauri::command]
pub fn list_activity(
    state: State<'_, Arc<AppState>>,
    query: Option<String>,
    limit: Option<usize>,
    kind: Option<String>,
) -> Vec<Value> {
    let conn = state.store.lock();
    let limit = limit.unwrap_or(200).clamp(1, 1000) as i64;
    let needle = query
        .filter(|q| !q.trim().is_empty())
        .map(|q| format!("%{}%", q.to_lowercase()));
    let kind_filter = kind.filter(|k| !k.trim().is_empty() && k != "all");
    let Ok(mut stmt) = conn.prepare(
        "SELECT id, kind, actor, title, detail, risk, status, correlation_id, created_at FROM activity
         WHERE (?1 IS NULL OR lower(title) LIKE ?1 OR lower(detail) LIKE ?1 OR lower(actor) LIKE ?1)
           AND (?2 IS NULL OR kind LIKE ?2 || '%')
         ORDER BY created_at DESC LIMIT ?3",
    ) else {
        return Vec::new();
    };
    stmt.query_map(
        rusqlite::params![needle, kind_filter, limit],
        crate::store::activity_row,
    )
    .map(|rows| rows.flatten().collect())
    .unwrap_or_default()
}

#[tauri::command]
pub fn universal_search(state: State<'_, Arc<AppState>>, query: String) -> Value {
    let needle = query.trim().to_lowercase();
    if needle.is_empty() {
        return json!({"apps": [], "notes": [], "tasks": [], "projects": [], "files": [], "memories": []});
    }
    let apps: Vec<Value> = tools::list_apps()
        .into_iter()
        .filter(|app| app.name.to_lowercase().contains(&needle))
        .take(6)
        .map(|app| json!({"kind": "app", "id": app.name, "title": app.name, "subtitle": app.path}))
        .collect();
    let (notes, tasks, projects, memories) = {
        let conn = state.store.lock();
        let notes: Vec<Value> = state
            .notes
            .search(&conn, &query, 6)
            .into_iter()
            .map(|hit| json!({"kind": "note", "id": hit["id"], "title": hit["title"], "subtitle": hit["snippet"]}))
            .collect();
        let tasks: Vec<Value> = tasks::list_tasks(&conn, false, None, None, None)
            .into_iter()
            .filter(|task| task.title.to_lowercase().contains(&needle))
            .take(6)
            .map(|task| json!({"kind": "task", "id": task.id, "title": task.title, "subtitle": format!("priority {} · {}", task.priority, task.status)}))
            .collect();
        let projects: Vec<Value> = tasks::project_list(&conn)
            .into_iter()
            .filter(|project| project["name"].as_str().unwrap_or("").to_lowercase().contains(&needle))
            .take(5)
            .map(|project| json!({"kind": "project", "id": project["id"], "title": project["name"], "subtitle": format!("{} open tasks", project["openTasks"])}))
            .collect();
        let memories: Vec<Value> = tasks::memory_list(&conn, Some(&needle))
            .into_iter()
            .take(4)
            .map(|item| json!({"kind": "memory", "id": item["id"], "title": item["text"], "subtitle": "saved memory"}))
            .collect();
        (notes, tasks, projects, memories)
    };
    let files = std::fs::read_dir(state.workspace())
        .map(|entries| {
            entries
                .flatten()
                .filter(|entry| entry.file_name().to_string_lossy().to_lowercase().contains(&needle))
                .take(5)
                .map(|entry| json!({"kind": "file", "id": entry.file_name().to_string_lossy(), "title": entry.file_name().to_string_lossy(), "subtitle": "workspace file"}))
                .collect::<Vec<_>>()
        })
        .unwrap_or_default();
    json!({"apps": apps, "notes": notes, "tasks": tasks, "projects": projects, "files": files, "memories": memories})
}

#[tauri::command]
pub fn get_settings(state: State<'_, Arc<AppState>>) -> Value {
    json!({
        "theme": state.setting("ui.theme").unwrap_or_else(|| "dark".into()),
        "hotkey": state.setting("ui.hotkey").unwrap_or_else(|| "CommandOrControl+Space".into()),
        "reduceMotion": state.setting("ui.reduce_motion").unwrap_or_else(|| "off".into()) == "on",
        "notifications": state.setting("ui.notifications").unwrap_or_else(|| "on".into()) == "on",
        "workspace": state.workspace().display().to_string(),
        "dataHome": state.home.display().to_string(),
        "provider": provider_status(&state),
        "telegram": telegram::status(&state),
        "gateway": state.gateway.status(),
        "cloudflare": {"tokenSet": state.has_secret("cloudflare_token")},
        "version": VERSION,
        "timezone": "America/Guadeloupe",
    })
}

#[tauri::command]
pub fn set_setting(
    state: State<'_, Arc<AppState>>,
    key: String,
    value: String,
) -> Result<(), String> {
    match key.as_str() {
        "ui.theme" => {
            if !matches!(value.as_str(), "dark" | "light" | "system") {
                return Err("theme must be dark, light or system".into());
            }
            state.set_setting(&key, &value)
        }
        "ui.hotkey" => {
            let hotkey = value.trim();
            if hotkey.is_empty() || hotkey.len() > 64 {
                return Err("hotkey is empty or too long".into());
            }
            state.set_setting(&key, hotkey)
        }
        "ui.reduce_motion" | "ui.notifications" => {
            state.set_setting(&key, if value == "on" { "on" } else { "off" })
        }
        "provider.base_url" => {
            let trimmed = value.trim();
            if !(trimmed.starts_with("https://")
                || trimmed.starts_with("http://localhost")
                || trimmed.starts_with("http://127.0.0.1"))
            {
                return Err("the provider URL must be https, or a localhost address".into());
            }
            state.set_setting(&key, trimmed.trim_end_matches('/'))
        }
        "provider.model" => {
            if value.len() > 120 {
                return Err("model name is too long".into());
            }
            state.set_setting(&key, value.trim())
        }
        "provider.preset" => {
            let id = value.trim();
            if id != "custom" && providers::preset(id).is_none() {
                return Err(format!("unknown provider preset: {id}"));
            }
            state.set_setting(&key, id)
        }
        "provider.keyless" => state.set_setting(&key, if value == "on" { "on" } else { "off" }),
        "image.provider" => {
            if !matches!(value.as_str(), "pollinations" | "vexa") {
                return Err("image provider must be pollinations or vexa".into());
            }
            state.set_setting(&key, value.as_str())
        }
        "gateway.helper" => {
            if value.trim().len() > 500 {
                return Err("helper path is too long".into());
            }
            state.set_setting(&key, value.trim())
        }
        "workspace" => {
            let path = std::path::PathBuf::from(value.trim());
            if value.trim().is_empty() || !path.is_absolute() {
                return Err("workspace must be an absolute folder path".into());
            }
            std::fs::create_dir_all(&path)
                .map_err(|e| format!("cannot create the workspace: {e}"))?;
            state.set_setting(&key, &path.display().to_string())
        }
        other => Err(format!("unknown setting: {other}")),
    }
}

#[tauri::command]
pub fn set_secret(
    state: State<'_, Arc<AppState>>,
    name: String,
    value: String,
) -> Result<(), String> {
    match name.as_str() {
        "provider_api_key" | "telegram_bot_token" | "cloudflare_token" => {
            state.set_secret(&name, &value)?;
            let conn = state.store.lock();
            log_activity(
                &conn,
                "secret.updated",
                "owner",
                &format!("Secret updated: {name}"),
                "",
                "medium",
                "ok",
                None,
            );
            Ok(())
        }
        other => Err(format!("unknown secret: {other}")),
    }
}

#[tauri::command]
pub fn telegram_pair_start(state: State<'_, Arc<AppState>>) -> Result<String, String> {
    telegram::begin_pairing(&state)
}

#[tauri::command]
pub fn telegram_start(state: State<'_, Arc<AppState>>) -> Result<(), String> {
    telegram::start(state.inner())
}

#[tauri::command]
pub fn telegram_stop(state: State<'_, Arc<AppState>>) -> () {
    telegram::stop(&state)
}

#[tauri::command]
pub fn quick_capture(state: State<'_, Arc<AppState>>, text: String) -> Result<Value, String> {
    let text = text.trim();
    if text.is_empty() {
        return Err("nothing to capture".into());
    }
    {
        let conn = state.store.lock();
        let lower = text.to_lowercase();
        let task_text = lower
            .strip_prefix("todo ")
            .or_else(|| lower.strip_prefix("task "));
        if let Some(rest) = task_text {
            let start = text.len() - rest.len();
            let task = tasks::quick_add(&conn, text[start..].trim(), None)?;
            return Ok(json!({"kind": "task", "id": task.id, "title": task.title}));
        }
        let title: String = text
            .lines()
            .next()
            .unwrap_or("Capture")
            .chars()
            .take(56)
            .collect();
        let note = state.notes.save(
            &conn,
            None,
            &title,
            text,
            &["capture".to_string()],
            false,
            None,
        )?;
        Ok(json!({"kind": "note", "id": note.id, "title": note.title}))
    }
}

#[tauri::command]
pub fn backup_export(state: State<'_, Arc<AppState>>) -> Result<Value, String> {
    let bundle = {
        let conn = state.store.lock();
        let mut tasks_all = Vec::new();
        let Ok(mut stmt) = conn.prepare("SELECT id, project_id, parent_id, title, notes, status, priority, due_at, estimate_minutes, tags, spent_minutes, recurrence, eisenhower, created_at, updated_at, completed_at, sort FROM tasks") else {
            return Err("cannot read tasks for the backup".into());
        };
        if let Ok(rows) = stmt.query_map([], crate::tasks::row_to_task_public) {
            tasks_all = rows.flatten().collect();
        }
        json!({
            "version": VERSION,
            "exportedAt": now(),
            "projects": tasks::project_list(&conn),
            "tasks": tasks_all,
            "notes": state.notes.all(),
            "memories": tasks::memory_list(&conn, None),
            "workflows": automation::list_workflows(&state),
        })
    };
    let dir = state.home.join("backups");
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let path = dir.join(format!("backup-{}.json", now()));
    std::fs::write(
        &path,
        serde_json::to_string_pretty(&bundle).map_err(|e| e.to_string())?,
    )
    .map_err(|e| e.to_string())?;
    {
        let conn = state.store.lock();
        log_activity(
            &conn,
            "backup.export",
            "owner",
            "Backup written",
            &path.display().to_string(),
            "low",
            "ok",
            None,
        );
    }
    Ok(json!({"path": path.display().to_string(), "bytes": bundle.to_string().len()}))
}

#[tauri::command]
pub fn backup_restore(state: State<'_, Arc<AppState>>, path: String) -> Result<Value, String> {
    let raw = std::fs::read_to_string(&path).map_err(|e| format!("cannot read the backup: {e}"))?;
    let bundle: Value =
        serde_json::from_str(&raw).map_err(|e| format!("not a Jarvis backup: {e}"))?;
    let mut restored =
        json!({"tasks": 0, "projects": 0, "notes": 0, "workflows": 0, "memories": 0});
    let conn = state.store.lock();
    if let Some(projects) = bundle["projects"].as_array() {
        for project in projects {
            let id = project["id"].as_str().unwrap_or("");
            if id.is_empty() {
                continue;
            }
            let ok = conn.execute(
                "INSERT OR REPLACE INTO projects(id, name, color, description, archived, created_at, updated_at) VALUES(?1,?2,?3,?4,?5,?6,?7)",
                rusqlite::params![id, project["name"].as_str().unwrap_or("Project"), project["color"].as_str().unwrap_or("#5eead4"), project["description"].as_str().unwrap_or(""), project["archived"].as_bool().unwrap_or(false) as i64, project["createdAt"].as_i64().unwrap_or_else(now), now()],
            );
            if ok.is_ok() {
                restored["projects"] = json!(restored["projects"].as_i64().unwrap_or(0) + 1);
            }
        }
    }
    if let Some(tasks_list) = bundle["tasks"].as_array() {
        for task in tasks_list {
            let id = task["id"].as_str().unwrap_or("");
            if id.is_empty() {
                continue;
            }
            let tags = task["tags"]
                .as_array()
                .map(|items| {
                    items
                        .iter()
                        .filter_map(Value::as_str)
                        .map(str::to_string)
                        .collect::<Vec<_>>()
                })
                .unwrap_or_default();
            let ok = conn.execute(
                "INSERT OR REPLACE INTO tasks(id, project_id, parent_id, title, notes, status, priority, due_at, estimate_minutes, spent_minutes, tags, recurrence, eisenhower, created_at, updated_at, completed_at, sort)
                 VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13,?14,?15,?16,?17)",
                rusqlite::params![
                    id,
                    task["projectId"].as_str(),
                    task["parentId"].as_str(),
                    task["title"].as_str().unwrap_or("Untitled"),
                    task["notes"].as_str().unwrap_or(""),
                    task["status"].as_str().unwrap_or("todo"),
                    task["priority"].as_i64().unwrap_or(0),
                    task["dueAt"].as_i64(),
                    task["estimateMinutes"].as_i64(),
                    task["spentMinutes"].as_i64().unwrap_or(0),
                    serde_json::to_string(&tags).unwrap_or_else(|_| "[]".into()),
                    task["recurrence"].as_str(),
                    task["eisenhower"].as_str(),
                    task["createdAt"].as_i64().unwrap_or_else(now),
                    task["updatedAt"].as_i64().unwrap_or_else(now),
                    task["completedAt"].as_i64(),
                    task["sort"].as_i64().unwrap_or(0),
                ],
            );
            if ok.is_ok() {
                restored["tasks"] = json!(restored["tasks"].as_i64().unwrap_or(0) + 1);
            }
        }
    }
    if let Some(notes) = bundle["notes"].as_array() {
        for note in notes {
            let id = note["id"].as_str().unwrap_or("");
            if id.is_empty() {
                continue;
            }
            let tags: Vec<String> = note["tags"]
                .as_array()
                .map(|items| {
                    items
                        .iter()
                        .filter_map(Value::as_str)
                        .map(str::to_string)
                        .collect()
                })
                .unwrap_or_default();
            let body = note["body"].as_str().unwrap_or("");
            if state
                .notes
                .save(
                    &conn,
                    Some(id),
                    note["title"].as_str().unwrap_or("Untitled"),
                    body,
                    &tags,
                    note["favorite"].as_bool().unwrap_or(false),
                    note["projectId"].as_str(),
                )
                .is_ok()
            {
                restored["notes"] = json!(restored["notes"].as_i64().unwrap_or(0) + 1);
            }
        }
    }
    if let Some(memories) = bundle["memories"].as_array() {
        for item in memories {
            let id = item["id"].as_str().unwrap_or("");
            let text = item["text"].as_str().unwrap_or("");
            if id.is_empty() || text.is_empty() {
                continue;
            }
            let ok = conn.execute(
                "INSERT OR REPLACE INTO memories(id, kind, text, source, created_at) VALUES(?1,?2,?3,?4,?5)",
                rusqlite::params![id, item["kind"].as_str().unwrap_or("fact"), text, item["source"].as_str().unwrap_or("user"), item["createdAt"].as_i64().unwrap_or_else(now)],
            );
            if ok.is_ok() {
                restored["memories"] = json!(restored["memories"].as_i64().unwrap_or(0) + 1);
            }
        }
    }
    if let Some(workflows) = bundle["workflows"].as_array() {
        for workflow in workflows {
            let id = workflow["id"].as_str().unwrap_or("");
            let name = workflow["name"].as_str().unwrap_or("Workflow");
            if id.is_empty() || automation::validate(&workflow["graph"]).is_err() {
                continue;
            }
            let ok = conn.execute(
                "INSERT OR REPLACE INTO workflows(id, name, description, graph, version, enabled, created_at, updated_at) VALUES(?1,?2,?3,?4,?5,?6,?7,?8)",
                rusqlite::params![id, name, workflow["description"].as_str().unwrap_or(""), workflow["graph"].to_string(), workflow["version"].as_i64().unwrap_or(1), workflow["enabled"].as_bool().unwrap_or(true) as i64, workflow["createdAt"].as_i64().unwrap_or_else(now), now()],
            );
            if ok.is_ok() {
                restored["workflows"] = json!(restored["workflows"].as_i64().unwrap_or(0) + 1);
            }
        }
    }
    log_activity(
        &conn,
        "backup.restore",
        "owner",
        "Backup restored",
        &path,
        "medium",
        "ok",
        None,
    );
    Ok(restored)
}

#[tauri::command]
pub fn apply_hotkey(app: tauri::AppHandle, hotkey: String) -> Result<(), String> {
    crate::register_hotkey(&app, &hotkey)
}

// ------------------------------ tunnel & external agents ------------------------------

#[tauri::command]
pub fn gateway_status(state: State<'_, Arc<AppState>>) -> Value {
    state.gateway.status()
}

#[tauri::command]
pub fn gateway_start(state: State<'_, Arc<AppState>>) -> Result<Value, String> {
    let st = state.inner().clone();
    st.gateway.start(&st)
}

#[tauri::command]
pub fn gateway_stop(state: State<'_, Arc<AppState>>) -> Value {
    let st = state.inner().clone();
    st.gateway.stop(&st)
}

#[tauri::command]
pub fn gateway_revoke(state: State<'_, Arc<AppState>>) -> Value {
    let st = state.inner().clone();
    st.gateway.revoke(&st)
}

// ------------------------------ free & keyless providers ------------------------------

#[tauri::command]
pub fn provider_presets() -> Vec<Value> {
    providers::presets_json()
}

#[tauri::command]
pub async fn provider_models(state: State<'_, Arc<AppState>>) -> Result<Value, String> {
    let st = state.inner().clone();
    providers::fetch_models(&st).await
}

#[tauri::command]
pub async fn provider_test(
    state: State<'_, Arc<AppState>>,
    model: Option<String>,
) -> Result<Value, String> {
    let st = state.inner().clone();
    providers::test_selected(&st, model.as_deref()).await
}


// ------------------------------ Power Lab: Time-Machine, Memory, Night Worker, Free APIs, MCP, Proactive, Worktrees ------------------------------

#[tauri::command]
pub fn tm_list(state: State<'_, Arc<AppState>>, limit: Option<usize>) -> Result<Vec<crate::timemachine::Snapshot>, String> {
    let conn = state.store.lock();
    crate::timemachine::list_snapshots(&conn, limit.unwrap_or(50))
}

#[tauri::command]
pub fn tm_create(state: State<'_, Arc<AppState>>, label: String, source: Option<String>) -> Result<crate::timemachine::Snapshot, String> {
    let conn = state.store.lock();
    crate::timemachine::create_snapshot(&conn, &label, source.as_deref().unwrap_or("manual"))
}

#[tauri::command]
pub fn tm_rollback(state: State<'_, Arc<AppState>>, snapshot_id: String) -> Result<usize, String> {
    let conn = state.store.lock();
    crate::timemachine::rollback_snapshot(&conn, &snapshot_id)
}

#[tauri::command]
pub fn memory_remember(
    state: State<'_, Arc<AppState>>,
    layer: String,
    title: String,
    content: String,
    tags: Option<Vec<String>>,
    importance: Option<i64>,
) -> Result<crate::memory::MemoryItem, String> {
    let conn = state.store.lock();
    let tag_vec = tags.unwrap_or_default();
    crate::memory::remember(&conn, &layer, &title, &content, &tag_vec, importance.unwrap_or(5))
}

#[tauri::command]
pub fn memory_recall(
    state: State<'_, Arc<AppState>>,
    query: String,
    layer: Option<String>,
    limit: Option<usize>,
) -> Result<Vec<crate::memory::MemoryItem>, String> {
    let conn = state.store.lock();
    crate::memory::recall(&conn, &query, layer.as_deref(), limit.unwrap_or(20))
}

#[tauri::command]
pub fn memory_metrics(state: State<'_, Arc<AppState>>) -> Result<Value, String> {
    let conn = state.store.lock();
    Ok(crate::memory::recall_metrics(&conn))
}

/// One box, every silo (#94): memory (hybrid recall), notes, forge issues/PRs
/// and git commits — so "find me X" stops being five separate hunts.
#[tauri::command]
pub fn global_search(state: State<'_, Arc<AppState>>, query: String) -> Result<Value, String> {
    let q = query.trim().to_string();
    let empty = || json!({"memory": [], "notes": [], "issues": [], "prs": [], "commits": []});
    if q.is_empty() {
        return Ok(empty());
    }
    let qlow = q.to_lowercase();
    let memory: Vec<Value> = {
        let conn = state.store.lock();
        crate::memory::recall(&conn, &q, None, 8)
            .unwrap_or_default()
            .iter()
            .map(|it| serde_json::to_value(it).unwrap_or(json!({})))
            .collect()
    };
    let notes: Vec<Value> = state
        .notes
        .summaries()
        .into_iter()
        .filter_map(|s| {
            let v = serde_json::to_value(&s).ok()?;
            let hay = format!(
                "{} {} {}",
                v.get("title").and_then(|x| x.as_str()).unwrap_or(""),
                v.get("excerpt").and_then(|x| x.as_str()).unwrap_or(""),
                v.get("tags").and_then(|x| x.as_str()).unwrap_or("")
            )
            .to_lowercase();
            if hay.contains(&qlow) {
                Some(v)
            } else {
                None
            }
        })
        .take(8)
        .collect();
    let (issues, prs): (Vec<Value>, Vec<Value>) = {
        let conn = state.store.lock();
        let _ = crate::forge::ensure_forge_schema(&conn);
        let like = format!("%{q}%");
        let grab = |sql: &str| -> Vec<Value> {
            let mut out = Vec::new();
            if let Ok(mut stmt) = conn.prepare(sql) {
                if let Ok(rows) = stmt.query_map(rusqlite::params![like.clone(), like.clone()], |r| {
                    Ok(json!({"id": r.get::<_, String>(0)?, "number": r.get::<_, i64>(1)?, "title": r.get::<_, String>(2)?, "state": r.get::<_, String>(3)?}))
                }) {
                    out = rows.flatten().collect();
                }
            }
            out
        };
        (
            grab("SELECT id,number,title,state FROM forge_issues WHERE title LIKE ?1 OR body LIKE ?2 ORDER BY number DESC LIMIT 8"),
            grab("SELECT id,number,title,state FROM forge_prs WHERE title LIKE ?1 OR body LIKE ?2 ORDER BY number DESC LIMIT 8"),
        )
    };
    let commits: Vec<Value> = {
        let root = crate::forge::repo_root(state.inner());
        match crate::forge::run_git(&root, &["log", "--all", "-i", &format!("--grep={q}"), "--pretty=format:%H%x1f%s%x1f%at", "-n", "8"]) {
            Ok(raw) => raw
                .lines()
                .filter_map(|l| {
                    let f: Vec<&str> = l.split('\u{1f}').collect();
                    if f.len() < 3 {
                        return None;
                    }
                    Some(json!({"hash": f[0], "subject": f[1], "at": f[2].trim().parse::<i64>().unwrap_or(0) * 1000}))
                })
                .collect(),
            Err(_) => Vec::new(),
        }
    };
    Ok(json!({"memory": memory, "notes": notes, "issues": issues, "prs": prs, "commits": commits}))
}

/// Full memory export (#99): every non-archived item as JSON for backup/sharing.
#[tauri::command]
pub fn export_memory(state: State<'_, Arc<AppState>>) -> Result<Value, String> {
    let conn = state.store.lock();
    crate::memory::init_schema(&conn)?;
    let mut stmt = conn
        .prepare(
            "SELECT id,layer,title,content,tags,importance,access_count,created_at,updated_at FROM memory_items WHERE IFNULL(archived,0)=0 ORDER BY updated_at DESC LIMIT 5000",
        )
        .map_err(|e| e.to_string())?;
    let rows = stmt
        .query_map([], |r| {
            Ok(json!({
                "id": r.get::<_, String>(0)?, "layer": r.get::<_, String>(1)?,
                "title": r.get::<_, String>(2)?, "content": r.get::<_, String>(3)?,
                "tags": serde_json::from_str::<Value>(&r.get::<_, String>(4)?).unwrap_or(json!([])),
                "importance": r.get::<_, i64>(5)?, "access_count": r.get::<_, i64>(6)?,
                "created_at": r.get::<_, i64>(7)?, "updated_at": r.get::<_, i64>(8)?,
            }))
        })
        .map_err(|e| e.to_string())?;
    let items: Vec<Value> = rows.flatten().collect();
    Ok(json!({"kind": "jarvis-memory-export", "exported_at": crate::store::now(), "items": items}))
}

/// Graph export (#99): entities + active relations as JSON.
#[tauri::command]
pub fn export_graph(state: State<'_, Arc<AppState>>) -> Result<Value, String> {
    let conn = state.store.lock();
    let entities: Vec<Value> = {
        let mut out = Vec::new();
        if let Ok(mut stmt) = conn.prepare("SELECT name,kind,description FROM graph_entities ORDER BY name LIMIT 10000") {
            if let Ok(rows) = stmt.query_map([], |r| {
                Ok(json!({"name": r.get::<_, String>(0)?, "kind": r.get::<_, String>(1)?, "description": r.get::<_, String>(2)?}))
            }) {
                out = rows.flatten().collect();
            }
        }
        out
    };
    let relations: Vec<Value> = {
        let mut out = Vec::new();
        if let Ok(mut stmt) = conn.prepare(
            "SELECT fe.name, te.name, r.relation, r.valid_at FROM graph_relations r JOIN graph_entities fe ON fe.id=r.from_id JOIN graph_entities te ON te.id=r.to_id WHERE r.invalid_at IS NULL ORDER BY r.valid_at DESC LIMIT 20000",
        ) {
            if let Ok(rows) = stmt.query_map([], |r| {
                Ok(json!({"from": r.get::<_, String>(0)?, "to": r.get::<_, String>(1)?, "relation": r.get::<_, String>(2)?, "valid_at": r.get::<_, i64>(3)?}))
            }) {
                out = rows.flatten().collect();
            }
        }
        out
    };
    Ok(json!({"kind": "jarvis-graph-export", "exported_at": crate::store::now(), "entities": entities, "relations": relations}))
}

#[tauri::command]
pub fn night_usage_today(state: State<'_, Arc<AppState>>) -> Result<Value, String> {
    Ok(crate::nightengine::usage_summary(&state))
}

#[tauri::command]
pub fn graph_add_alias(state: State<'_, Arc<AppState>>, entity_name: String, alias: String) -> Result<Value, String> {
    let conn = state.store.lock();
    crate::graph::add_alias(&conn, &entity_name, &alias)?;
    Ok(json!({ "ok": true, "entity": entity_name, "alias": alias }))
}

#[tauri::command]
pub fn graph_list_aliases(state: State<'_, Arc<AppState>>) -> Result<Vec<(String, String)>, String> {
    let conn = state.store.lock();
    Ok(crate::graph::list_aliases(&conn))
}

#[tauri::command]
pub fn night_providers() -> Vec<crate::nightworker::ProviderSlot> {
    crate::nightworker::default_free_providers()
}

#[tauri::command]
pub fn night_enqueue(state: State<'_, Arc<AppState>>, task_prompt: String) -> Result<crate::nightworker::NightJob, String> {
    let conn = state.store.lock();
    crate::nightworker::enqueue_job(&conn, &task_prompt)
}

#[tauri::command]
pub fn night_list(state: State<'_, Arc<AppState>>, limit: Option<usize>) -> Result<Vec<crate::nightworker::NightJob>, String> {
    let conn = state.store.lock();
    crate::nightworker::list_jobs(&conn, limit.unwrap_or(50))
}

#[tauri::command]
pub fn free_apis_catalog(category: Option<String>, only_keyless: Option<bool>) -> Vec<crate::free_apis::FreeApiEntry> {
    crate::free_apis::filter_catalog(category.as_deref(), only_keyless.unwrap_or(false))
}

#[tauri::command]
pub fn mcp_register(
    state: State<'_, Arc<AppState>>,
    name: String,
    transport: String,
    endpoint_or_cmd: String,
) -> Result<crate::mcp::McpServerConfig, String> {
    let conn = state.store.lock();
    crate::mcp::register_server(&conn, &name, &transport, &endpoint_or_cmd)
}

#[tauri::command]
pub fn mcp_list(state: State<'_, Arc<AppState>>) -> Result<Vec<crate::mcp::McpServerConfig>, String> {
    let conn = state.store.lock();
    crate::mcp::list_servers(&conn)
}

#[tauri::command]
pub fn proactive_suggestions(
    state: State<'_, Arc<AppState>>,
    pending_tasks: Option<usize>,
) -> Vec<crate::proactive::ProactiveSuggestion> {
    use chrono::Timelike;
    let failed_night_jobs = {
        let conn = state.store.lock();
        crate::nightworker::list_jobs(&conn, 100)
            .map(|jobs| jobs.iter().filter(|j| j.status == "failed").count())
            .unwrap_or(0)
    };
    let ctx = crate::proactive::ContextSnapshot {
        local_hour: chrono::Local::now().hour(),
        failed_night_jobs,
        rate_limited_providers: 0,
        pending_tasks: pending_tasks.unwrap_or(0),
        unsaved_snapshots: 0,
    };
    crate::proactive::evaluate(&ctx)
}

#[tauri::command]
pub fn worktrees_list(repo_dir: String) -> Result<Vec<crate::worktrees::WorktreeInfo>, String> {
    crate::worktrees::list_worktrees(std::path::Path::new(&repo_dir))
}

// ------------------------------ cortex / graph / routines / sense / dream / agentloop ------------------------------

#[tauri::command]
pub fn cortex_briefing(state: State<'_, Arc<AppState>>, kind: String, title: String) -> Result<Value, String> {
    let conn = state.store.lock();
    // Sources collected in cortex::daily_sources (due tasks, proven memory, recent
    // activity, night verdict, routines) — one tested place instead of ad hoc SQL here.
    let sources = crate::cortex::daily_sources(&conn);
    let b = crate::cortex::synthesize(&conn, &kind, &title, &sources)?;
    Ok(serde_json::to_value(&b).unwrap_or(Value::Null))
}

#[tauri::command]
pub fn cortex_latest(state: State<'_, Arc<AppState>>, kind: String) -> Result<Value, String> {
    let conn = state.store.lock();
    let items = crate::cortex::latest(&conn, &kind, 10)?;
    Ok(serde_json::to_value(&items).unwrap_or(Value::Null))
}

#[tauri::command]
pub fn cortex_counts(state: State<'_, Arc<AppState>>) -> Result<Value, String> {
    let conn = state.store.lock();
    crate::cortex::source_counts(&conn)
}

#[tauri::command]
pub fn graph_entities(state: State<'_, Arc<AppState>>) -> Result<Value, String> {
    let conn = state.store.lock();
    let items = crate::graph::list_entities(&conn, 200)?;
    Ok(serde_json::to_value(&items).unwrap_or(Value::Null))
}

#[tauri::command]
pub fn graph_add_entity(state: State<'_, Arc<AppState>>, name: String, kind: String, description: String) -> Result<Value, String> {
    let conn = state.store.lock();
    let e = crate::graph::upsert_entity(&conn, &name, &kind, &description)?;
    Ok(serde_json::to_value(&e).unwrap_or(Value::Null))
}

#[tauri::command]
pub fn graph_add_relation(state: State<'_, Arc<AppState>>, from_name: String, to_name: String, relation: String) -> Result<Value, String> {
    let conn = state.store.lock();
    let r = crate::graph::add_relation(&conn, &from_name, &to_name, &relation, "user")?;
    Ok(serde_json::to_value(&r).unwrap_or(Value::Null))
}

#[tauri::command]
pub fn graph_neighbors(state: State<'_, Arc<AppState>>, entity_name: String) -> Result<Value, String> {
    let conn = state.store.lock();
    let items = crate::graph::neighbors(&conn, &entity_name)?;
    Ok(serde_json::to_value(&items).unwrap_or(Value::Null))
}

#[tauri::command]
pub fn graph_extract(state: State<'_, Arc<AppState>>, text: String) -> Result<Value, String> {
    let conn = state.store.lock();
    let entities = crate::graph::extract_entities(&text);
    let mut created = Vec::new();
    for name in &entities {
        if let Ok(e) = crate::graph::upsert_entity(&conn, name, "concept", "extrait automatiquement") {
            created.push(e);
        }
    }
    Ok(json!({"extracted": entities, "created": created}))
}

#[tauri::command]
pub fn routines_list(state: State<'_, Arc<AppState>>, include_done: Option<bool>) -> Result<Value, String> {
    let conn = state.store.lock();
    let items = crate::routines::list(&conn, include_done.unwrap_or(false))?;
    Ok(serde_json::to_value(&items).unwrap_or(Value::Null))
}

#[tauri::command]
pub fn routines_create(state: State<'_, Arc<AppState>>, title: String, description: String, milestones: Option<Vec<String>>) -> Result<Value, String> {
    let conn = state.store.lock();
    let r = crate::routines::create(&conn, &title, &description, &milestones.unwrap_or_default())?;
    Ok(serde_json::to_value(&r).unwrap_or(Value::Null))
}

#[tauri::command]
pub fn routines_checkin(state: State<'_, Arc<AppState>>, id: String, signal: String, progress: Option<i64>) -> Result<Value, String> {
    let conn = state.store.lock();
    let r = crate::routines::checkin(&conn, &id, &signal, progress)?;
    Ok(serde_json::to_value(&r).unwrap_or(Value::Null))
}

#[tauri::command]
pub fn routines_set_status(state: State<'_, Arc<AppState>>, id: String, status: String) -> Result<Value, String> {
    let conn = state.store.lock();
    crate::routines::set_status(&conn, &id, &status)?;
    Ok(json!({"ok": true}))
}

#[tauri::command]
pub fn sense_record(state: State<'_, Arc<AppState>>, kind: String, value: f64, unit: String) -> Result<Value, String> {
    let conn = state.store.lock();
    let s = crate::sense::record(&conn, &kind, value, &unit)?;
    Ok(serde_json::to_value(&s).unwrap_or(Value::Null))
}

#[tauri::command]
pub fn sense_latest(state: State<'_, Arc<AppState>>) -> Result<Value, String> {
    let conn = state.store.lock();
    let items = crate::sense::latest(&conn)?;
    Ok(serde_json::to_value(&items).unwrap_or(Value::Null))
}

#[tauri::command]
pub fn sense_add_trigger(state: State<'_, Arc<AppState>>, name: String, condition: String, action: String) -> Result<Value, String> {
    let conn = state.store.lock();
    let t = crate::sense::add_trigger(&conn, &name, &condition, &action)?;
    Ok(serde_json::to_value(&t).unwrap_or(Value::Null))
}

#[tauri::command]
pub fn sense_triggers(state: State<'_, Arc<AppState>>) -> Result<Value, String> {
    let conn = state.store.lock();
    let items = crate::sense::list_triggers(&conn)?;
    Ok(serde_json::to_value(&items).unwrap_or(Value::Null))
}

#[tauri::command]
pub fn sense_evaluate(state: State<'_, Arc<AppState>>) -> Result<Value, String> {
    let conn = state.store.lock();
    let fired = crate::sense::evaluate(&conn)?;
    Ok(serde_json::to_value(&fired).unwrap_or(Value::Null))
}

#[tauri::command]
pub fn dream_run(state: State<'_, Arc<AppState>>, day: String) -> Result<Value, String> {
    let conn = state.store.lock();
    // Collecte les entrées du jour : activité + notes récentes
    let mut inputs: Vec<(String, String)> = Vec::new();
    if let Ok(mut stmt) = conn.prepare("SELECT title FROM activity ORDER BY created_at DESC LIMIT 10") {
        if let Ok(rows) = stmt.query_map([], |r| r.get::<_, String>(0)) {
            let titles: Vec<String> = rows.flatten().collect();
            if !titles.is_empty() {
                inputs.push(("Activité".to_string(), titles.join("\n")));
            }
        }
    }
    let notes = state.notes.summaries();
    if !notes.is_empty() {
        let titles: Vec<String> = notes.iter().take(5).map(|n| n.title.clone()).collect();
        if !titles.is_empty() {
            inputs.push(("Notes".to_string(), titles.join("\n")));
        }
    }
    let d = crate::dream::dream_cycle(&conn, &day, &inputs)?;
    Ok(serde_json::to_value(&d).unwrap_or(Value::Null))
}

#[tauri::command]
pub fn dream_journal(state: State<'_, Arc<AppState>>) -> Result<Value, String> {
    let conn = state.store.lock();
    let items = crate::dream::journal(&conn, 30)?;
    Ok(serde_json::to_value(&items).unwrap_or(Value::Null))
}

#[tauri::command]
pub fn agentloop_run(state: State<'_, Arc<AppState>>, perception: String) -> Result<Value, String> {
    let conn = state.store.lock();
    let c = crate::agentloop::run_cycle(&conn, &perception)?;
    Ok(serde_json::to_value(&c).unwrap_or(Value::Null))
}

#[tauri::command]
pub fn agentloop_history(state: State<'_, Arc<AppState>>) -> Result<Value, String> {
    let conn = state.store.lock();
    let items = crate::agentloop::history(&conn, 50)?;
    Ok(serde_json::to_value(&items).unwrap_or(Value::Null))
}

// ── computer_details: full machine dossier for the Computer page ──────────────────
// One PowerShell/CIM round-trip returning a single JSON object: OS, CPU, RAM, GPU(s),
// disks, network adapters, battery, boot time/uptime and top processes by CPU.
// Registered as the `computer_details` Tauri command (see lib.rs generate_handler!).

#[tauri::command]
pub fn computer_details() -> Result<Value, String> {
    const SCRIPT: &str = r#"
$os = Get-CimInstance Win32_OperatingSystem
$cpu = Get-CimInstance Win32_Processor | Select-Object -First 1
$gpus = @(Get-CimInstance Win32_VideoController | Select-Object Name, AdapterRAM, DriverVersion)
$disks = @(Get-CimInstance Win32_LogicalDisk -Filter "DriveType=3" | Select-Object DeviceID, VolumeName, FileSystem, Size, FreeSpace)
$nets = @(Get-CimInstance Win32_NetworkAdapterConfiguration -Filter "IPEnabled=True" | Select-Object Description, MACAddress, @{n='IPs';e={$_.IPAddress -join ','}}, @{n='Gateway';e={$_.DefaultIPGateway -join ','}})
$bat = Get-CimInstance Win32_Battery -ErrorAction SilentlyContinue | Select-Object -First 1 EstimatedChargeRemaining, BatteryStatus
$procs = @(Get-Process | Sort-Object CPU -Descending | Select-Object -First 12 Name, Id, CPU, @{n='MemMB';e={[math]::Round($_.WorkingSet64/1MB,1)}})
$up = [DateTime]::Now - $os.LastBootUpTime
[ordered]@{
  os = @{ caption=$os.Caption; version=$os.Version; build=$os.BuildNumber; arch=$os.OSArchitecture
          total_ram_mb=[math]::Round($os.TotalVisibleMemorySize/1024); free_ram_mb=[math]::Round($os.FreePhysicalMemory/1024)
          boot=$os.LastBootUpTime.ToString('o'); uptime_hours=[math]::Round($up.TotalHours,1) }
  cpu = @{ name=($cpu.Name.Trim()); cores=$cpu.NumberOfCores; logical=$cpu.NumberOfLogicalProcessors; max_clock_mhz=$cpu.MaxClockSpeed }
  gpus = $gpus; disks = $disks; networks = $nets; battery = $bat; top_processes = $procs
} | ConvertTo-Json -Depth 5 -Compress
"#;
    let mut cmd = std::process::Command::new("powershell");
    cmd.args(["-NoProfile", "-NonInteractive", "-Command", SCRIPT]);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000); // CREATE_NO_WINDOW: never flash a console on the desktop
    }
    let out = cmd.output().map_err(|e| format!("powershell introuvable: {e}"))?;
    if !out.status.success() {
        let err = String::from_utf8_lossy(&out.stderr);
        return Err(format!("échec de la collecte système: {}", err.trim().chars().take(300).collect::<String>()));
    }
    let text = String::from_utf8_lossy(&out.stdout);
    serde_json::from_str::<Value>(&text).map_err(|e| format!("JSON système illisible: {e}"))
}

/// The Tauri setup hook calls this once to wire the event sink to the app handle.
pub fn make_sink<F>(emit: F) -> Sink
where
    F: Fn(&str, Value) + Send + Sync + 'static,
{
    Arc::new(emit)
}

// ── Harness agent runs (proxtrace-harness, AgentRuns view) ──────────────────
//
// The executor is synchronous by design (the harness crate owns no async
// runtime), so runs execute on a blocking thread spawned from the Tauri
// async context. Durable state lives in the same SQLite file as the app
// store, in additive `harness_*` tables owned by the harness store — the
// app schema is never touched.

use crate::harness::clock::{Clock, SystemClock};
use crate::harness::codetools::production_registry;
use crate::harness::journal::Journal;
use crate::harness::mcp::{connect_all, McpServerConfig};
use crate::harness::planner::{decompose, Budget, Executor, Plan, RunState};
use crate::harness::provider::{CostLedger, LlmProvider, ModelRouter, RetryPolicy, RetryProvider};
use crate::harness::real::{AnthropicProvider, OpenAiCompatProvider};
use crate::harness::secrets::Secret;
use crate::harness::store::{RunStore, SqliteRunStore};
use crate::harness::tools::ToolApprover;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};

fn harness_store(state: &AppState) -> Result<Arc<dyn RunStore>, String> {
    let path = state.home.join("jarvis.sqlite");
    SqliteRunStore::open(&path).map(|store| Arc::new(store) as Arc<dyn RunStore>)
}

/// Build the run provider from the app's configured provider settings:
/// Anthropic when the base URL points there, otherwise the OpenAI-
/// compatible path (keyless presets included). No model name is
/// hardcoded — whatever the owner picked in Réglages is what runs.
fn harness_provider(state: &AppState) -> Result<(Arc<dyn LlmProvider>, String), String> {
    let model = state.provider_model();
    let base = state.provider_base_url();
    if base.contains("anthropic") {
        let key = state
            .secret("anthropic_api_key")
            .or_else(|| state.provider_key())
            .ok_or("no Anthropic API key configured — set it in Réglages")?;
        let provider = AnthropicProvider::new(Secret::new(key), model.clone()).map_err(|e| e.to_string())?;
        Ok((with_retry(Arc::new(provider)), model))
    } else if state.provider_keyless() {
        let provider = OpenAiCompatProvider::new(base, model.clone()).map_err(|e| e.to_string())?;
        Ok((with_retry(Arc::new(provider)), model))
    } else {
        let key = state.provider_key().ok_or("no provider API key configured — set it in Réglages")?;
        let provider = OpenAiCompatProvider::with_api_key(base, Secret::new(key), model.clone()).map_err(|e| e.to_string())?;
        Ok((with_retry(Arc::new(provider)), model))
    }
}

/// Transient-failure retry with jittered exponential backoff: a 429 or
/// a dropped connection should not kill a multi-step run.
fn with_retry(inner: Arc<dyn LlmProvider>) -> Arc<dyn LlmProvider> {
    Arc::new(RetryProvider::new(inner, RetryPolicy::exponential(3, 500).with_jitter(250)))
}

/// Synchronous AskDesk bridge for the harness tool layer. Same policy as
/// `providers::wait_desktop_approval` (auto-allow unless the owner turned
/// `approvals.ask` on), same approvals table, same `approval.requested`
/// event the UI already renders — the owner approves shell tiers in the
/// usual place, and every call is journaled either way. This runs on the
/// executor's blocking thread, so it polls the oneshot receiver.
fn harness_approver(state: Arc<AppState>, cancel: Arc<AtomicBool>) -> ToolApprover {
    Arc::new(move |command: &str, explain: &str| {
        if state.setting("approvals.ask").map(|value| value != "on").unwrap_or(true) {
            return true;
        }
        let args = json!({"command": command});
        let (id, mut rx) = state.ask_approval("shell_exec", &args, explain);
        state.emit("approval.requested", json!({"id": id, "tool": "shell_exec", "args": args, "explain": explain}));
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(120);
        loop {
            match rx.try_recv() {
                Ok(allow) => return allow,
                Err(tokio::sync::oneshot::error::TryRecvError::Closed) => return false,
                Err(tokio::sync::oneshot::error::TryRecvError::Empty) => {
                    let expired = std::time::Instant::now() >= deadline;
                    if cancel.load(Ordering::SeqCst) || expired {
                        state.approvals.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).remove(&id);
                        if expired {
                            state.emit("approval.expired", json!({"id": id, "tool": "shell_exec"}));
                        }
                        return false;
                    }
                    std::thread::sleep(std::time::Duration::from_millis(100));
                }
            }
        }
    })
}

fn harness_spawn(state: Arc<AppState>, run_id: String, goal: String, root: PathBuf, cancel: Arc<AtomicBool>, resume: Option<RunState>) {
    crate::spawn_task(async move {
        let _ = tauri::async_runtime::spawn_blocking(move || {
            harness_run_blocking(state, run_id, goal, root, cancel, resume);
        })
        .await;
    });
}

fn harness_run_blocking(state: Arc<AppState>, run_id: String, goal: String, root: PathBuf, cancel: Arc<AtomicBool>, resume: Option<RunState>) {
    let finish = |state: &AppState, ok: bool, detail: String, tokens: u64, cost: i64, ms: u64| {
        state.harness_runs.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).remove(&run_id);
        state.emit(
            "harness.finished",
            json!({"runId": run_id.clone(), "ok": ok, "detail": detail, "tokens": tokens, "costMillicents": cost, "ms": ms}),
        );
    };
    let store = match harness_store(&state) {
        Ok(store) => store,
        Err(error) => return finish(&state, false, format!("harness store: {error}"), 0, 0, 0),
    };
    let (provider, model) = match harness_provider(&state) {
        Ok(pair) => pair,
        Err(error) => {
            let _ = store.init_run(&run_id, &goal, now());
            let _ = store.set_run_status(&run_id, "failed", &error, now());
            return finish(&state, false, error, 0, 0, 0);
        }
    };
    let mut registry = match production_registry(&root) {
        Ok(registry) => registry,
        Err(error) => return finish(&state, false, format!("tool registry: {error}"), 0, 0, 0),
    };
    if let Some(raw) = state.setting("harness.mcp") {
        match serde_json::from_str::<Vec<McpServerConfig>>(&raw) {
            Ok(configs) => {
                let report = connect_all(&configs, &mut registry);
                for error in &report.errors {
                    state.emit("harness.notice", json!({"runId": run_id, "message": format!("MCP: {error}")}));
                }
            }
            Err(error) => state.emit("harness.notice", json!({"runId": run_id, "message": format!("harness.mcp setting ignored: {error}")})),
        }
    }
    let tools_schema = registry.schemas_json();
    let registry = registry.with_approver(harness_approver(state.clone(), cancel.clone()));
    let journal = Arc::new(Journal::in_memory());
    {
        let sink_state = state.clone();
        let hook_run_id = run_id.clone();
        journal.set_hook(Arc::new(move |event| {
            if let Ok(value) = serde_json::to_value(event) {
                sink_state.emit("harness.event", json!({"runId": hook_run_id, "event": value}));
            }
        }));
    }
    let mut ledger = CostLedger::new();
    if let Some(raw) = state.setting("harness.prices") {
        // prices_from_json consumes self even on error — parse into a
        // throwaway ledger and only keep it on success.
        match CostLedger::new().prices_from_json(&raw) {
            Ok(with_prices) => ledger = with_prices,
            Err(error) => state.emit("harness.notice", json!({"runId": run_id, "message": format!("harness.prices setting ignored: {error}")})),
        }
    }
    let router = ModelRouter::new(model.clone(), model.clone());
    let clock: Arc<dyn Clock> = Arc::new(SystemClock);
    let is_resume = resume.is_some();
    let mut executor = Executor::new(registry, journal, clock)
        .with_model(provider.clone(), router, Arc::new(ledger))
        .with_store(store.clone())
        .with_lease(120_000, is_resume);
    let plan = match &resume {
        Some(existing) => existing.plan.clone().unwrap_or_else(|| Plan { goal: goal.clone(), steps: vec![] }),
        None => {
            let plan_router = ModelRouter::new(model.clone(), model.clone());
            match decompose(provider.as_ref(), &plan_router, &goal, &tools_schema) {
                Ok(plan) => plan,
                Err(error) => {
                    let _ = store.init_run(&run_id, &goal, now());
                    let _ = store.set_run_status(&run_id, "failed", &error, now());
                    return finish(&state, false, error, 0, 0, 0);
                }
            }
        }
    };
    let report = executor.run(&plan, &run_id, &Budget::default(), &cancel, resume, &root);
    finish(&state, report.ok, report.detail.clone(), report.tokens_used, report.cost_millicents, report.ms);
}

fn harness_register_active(state: &AppState, run_id: &str) -> Arc<AtomicBool> {
    let cancel = Arc::new(AtomicBool::new(false));
    state
        .harness_runs
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
        .insert(run_id.to_string(), cancel.clone());
    cancel
}

fn harness_is_active(state: &AppState, run_id: &str) -> bool {
    state
        .harness_runs
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
        .contains_key(run_id)
}

#[tauri::command]
pub fn harness_start_run(state: State<'_, Arc<AppState>>, goal: String, root: Option<String>) -> Result<Value, String> {
    let goal = goal.trim().to_string();
    if goal.is_empty() {
        return Err("goal is empty".into());
    }
    let root = root
        .filter(|value| !value.trim().is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(|| state.workspace());
    std::fs::create_dir_all(&root).map_err(|error| format!("workspace {}: {error}", root.display()))?;
    let run_id = new_id("hr");
    let cancel = harness_register_active(&state, &run_id);
    // The harness store persists goals and states, not roots; remember
    // this run's root app-side so Resume can re-enter the same jail.
    let _ = state.set_setting(&format!("harness.root.{run_id}"), &root.display().to_string());
    harness_spawn(state.inner().clone(), run_id.clone(), goal, root, cancel, None);
    Ok(json!({"runId": run_id}))
}

#[tauri::command]
pub fn harness_cancel_run(state: State<'_, Arc<AppState>>, run_id: String) -> bool {
    let runs = state.harness_runs.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    match runs.get(&run_id) {
        Some(cancel) => {
            cancel.store(true, Ordering::SeqCst);
            true
        }
        None => false,
    }
}

#[tauri::command]
pub fn harness_resume_run(state: State<'_, Arc<AppState>>, run_id: String) -> Result<Value, String> {
    if harness_is_active(&state, &run_id) {
        return Err(format!("run {run_id} is already active"));
    }
    let store = harness_store(&state)?;
    let existing = store
        .load_state(&run_id)
        .map_err(|error| error.to_string())?
        .ok_or_else(|| format!("run {run_id} not found in the harness store"))?;
    let root = state
        .setting(&format!("harness.root.{run_id}"))
        .map(PathBuf::from)
        .unwrap_or_else(|| state.workspace());
    let cancel = harness_register_active(&state, &run_id);
    harness_spawn(state.inner().clone(), run_id.clone(), existing.goal.clone(), root, cancel, Some(existing));
    Ok(json!({"runId": run_id, "resumed": true}))
}

fn harness_run_json(state: &AppState, row: &crate::harness::store::RunRow) -> Value {
    json!({
        "runId": row.run_id,
        "goal": row.goal,
        "status": row.status,
        "detail": row.detail,
        "createdAt": row.created_at,
        "updatedAt": row.updated_at,
        "active": harness_is_active(state, &row.run_id),
    })
}

#[tauri::command]
pub fn harness_list_runs(state: State<'_, Arc<AppState>>, limit: Option<usize>) -> Result<Value, String> {
    let store = harness_store(&state)?;
    let rows = store.list_runs(limit.unwrap_or(30)).map_err(|error| error.to_string())?;
    Ok(json!({"runs": rows.iter().map(|row| harness_run_json(&state, row)).collect::<Vec<_>>()}))
}

#[tauri::command]
pub fn harness_run_detail(state: State<'_, Arc<AppState>>, run_id: String) -> Result<Value, String> {
    let store = harness_store(&state)?;
    let row = store
        .get_run(&run_id)
        .map_err(|error| error.to_string())?
        .ok_or_else(|| format!("run {run_id} not found"))?;
    let steps: Vec<Value> = store
        .steps_for(&run_id)
        .map_err(|error| error.to_string())?
        .iter()
        .map(crate::harness::store::step_status_json)
        .collect();
    let (tokens, cost) = store.team_budget_get(&run_id).unwrap_or((0, 0));
    let events: Vec<Value> = store
        .events_for(&run_id, 0, 300)
        .map_err(|error| error.to_string())?
        .iter()
        .map(|(seq, kind, payload, ts)| json!({"seq": seq, "kind": kind, "payload": payload, "ts": ts}))
        .collect();
    Ok(json!({
        "run": harness_run_json(&state, &row),
        "steps": steps,
        "tokens": tokens,
        "costMillicents": cost,
        "events": events,
    }))
}
