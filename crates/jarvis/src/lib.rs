//! My Jarvis: the application state shared by every subsystem.
//!
//! The desktop shell (Tauri) and the background workers (agent runs, Telegram polling, the
//! automation scheduler) all hold an `Arc<AppState>`. State owns the database, the notes folder,
//! the HTTP client, active cancellation tokens and pending approvals. Secrets are protected with
//! DPAPI for the current Windows user and never stored in plaintext.

pub mod admin;
pub mod agenda;
pub mod free_apis;
pub mod mcp;
pub mod memory;
pub mod nightworker;
pub mod proactive;
pub mod timemachine;
pub mod worktrees;
pub mod cortex;
pub mod graph;
pub mod routines;
pub mod sense;
pub mod dream;
pub mod security;
pub mod agentloop;
pub mod nightengine;
pub mod profile;
pub mod forge;
pub mod atelier;
pub mod autoplan;
pub mod capture;
pub mod dictation;
pub mod notes_graph;
pub mod automation;
pub mod commands;
pub mod gateway;
pub mod lexicon;
pub mod notes;
pub mod providers;
pub mod robust;
pub mod skills;
pub mod store;
pub mod subagents;
pub mod tasks;
pub mod teamlab;
pub mod telegram;
pub mod tools;
pub mod verifier;

/// The agent harness core, re-exported for desktop wiring
/// (planner-executor, skills engine, team runner, offline evals).
pub use my_jarvis_harness as harness;

use base64::Engine;
use notes::Notes;
use serde_json::{json, Map, Value};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use store::Store;
use tokio_util::sync::CancellationToken;

pub const VERSION: &str = env!("CARGO_PKG_VERSION");
pub const EVENT_NAME: &str = "jarvis://event";

/// Where the UI listens. Events carry a `type` field and a timestamp.
pub type Sink = Arc<dyn Fn(&str, Value) + Send + Sync>;

/// A pending "may this run?" question. The UI or Telegram callback resolves it.
pub struct PendingApproval {
    pub tool: String,
    pub explain: String,
    pub created_at: i64,
    pub responder: tokio::sync::oneshot::Sender<bool>,
}

pub struct AppState {
    pub home: PathBuf,
    pub shots: PathBuf,
    pub store: Store,
    pub notes: Notes,
    /// Les compétences apprises, rangées en fichiers Markdown.
    pub skills: skills::Skills,
    pub http: reqwest::Client,
    pub sink: Sink,
    /// Cancellation tokens by run key: chat session id, `tg:<chat>` or `wf:<run id>`.
    pub runs: Mutex<HashMap<String, CancellationToken>>,
    /// Pending approvals by id.
    pub approvals: Mutex<HashMap<String, PendingApproval>>,
    pub telegram: Mutex<Option<CancellationToken>>,
    /// Tunnel Cloudflare + passerelle d'agents externes (/px1).
    pub gateway: gateway::Gateway,
}

/// Where the desktop app keeps its database, notes and skills.
///
/// The pre-rebrand folder `%APPDATA%\\proxtrace` is moved to `%APPDATA%\\my-jarvis` on the first run of this build.
/// A plain rename keeps every file untouched; if the old build still holds the database open the rename fails and
/// the old folder is used in place, so an upgrade never loses or forks existing data.
pub const HOME_ENV: &str = "MY_JARVIS_HOME";
const LEGACY_HOME_ENV: &str = "PROXTRACE_JARVIS_HOME";

pub fn default_home() -> PathBuf {
    if let Some(custom) = std::env::var_os(HOME_ENV).or_else(|| std::env::var_os(LEGACY_HOME_ENV)) {
        return PathBuf::from(custom);
    }
    let base = std::env::var_os("APPDATA")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(PathBuf::from))
        .unwrap_or_else(|| PathBuf::from("."));
    let new_root = base.join("my-jarvis");
    let legacy_root = base.join("proxtrace");
    if !new_root.exists() && legacy_root.is_dir() {
        let _ = std::fs::rename(&legacy_root, &new_root);
    }
    let new = new_root.join("jarvis");
    if !new.exists() {
        let legacy = legacy_root.join("jarvis");
        if legacy.is_dir() && std::fs::rename(&legacy, &new).is_err() {
            // The old build is probably still running and holding the database; keep it usable.
            return legacy;
        }
    }
    new
}

impl AppState {
    pub fn new(home: PathBuf, sink: Sink) -> Result<Arc<AppState>, String> {
        std::fs::create_dir_all(&home)
            .map_err(|e| format!("cannot create the data folder: {e}"))?;
        let shots = home.join("shots");
        let _ = std::fs::create_dir_all(&shots);
        let store = Store::open(&home.join("jarvis.sqlite"))?;
        let notes = Notes::new(home.join("notes"));
        let skills = skills::Skills::new(home.join("skills"));
        {
            let conn = store.lock();
            notes.reindex(&conn);
            // Le disque est la vérité : l'index des compétences est refait à chaque démarrage.
            skills.reindex(&conn);
            let _ = store::kv_set(&conn, "boot_at", &store::now().to_string());
            // A run that was still marked running when the app last stopped can no longer be
            // running: mark it honestly rather than leaving a ghost.
            let _ = conn.execute(
                "UPDATE workflow_runs SET status='interrupted', ended_at=?1 WHERE status='running'",
                rusqlite::params![store::now()],
            );
            // Une copie de sûreté par jour, faite par SQLite lui-même : VACUUM INTO rend une base
            // cohérente même quand le journal WAL est en cours, contrairement à une copie de fichier.
            let backup = home.join("jarvis.sauvegarde.sqlite");
            let fresh = std::fs::metadata(&backup)
                .and_then(|meta| meta.modified())
                .ok()
                .and_then(|when| when.elapsed().ok())
                .map(|age| age.as_secs() < 86_400)
                .unwrap_or(false);
            if !fresh {
                let part = home.join("jarvis.sauvegarde.partiel");
                let _ = std::fs::remove_file(&part);
                let cible = part.to_string_lossy().to_string();
                if conn.execute("VACUUM INTO ?1", rusqlite::params![cible]).is_ok() {
                    let _ = robust::swap_in(&part, &backup);
                }
            }
        }
        let http = reqwest::Client::builder()
            .connect_timeout(Duration::from_secs(10))
            .timeout(Duration::from_secs(180))
            .user_agent(format!("MyJarvis/{}", VERSION))
            .build()
            .map_err(|e| format!("cannot initialise the network client: {e}"))?;
        Ok(Arc::new(AppState {
            home,
            shots,
            store,
            notes,
            skills,
            http,
            sink,
            runs: Mutex::new(HashMap::new()),
            approvals: Mutex::new(HashMap::new()),
            telegram: Mutex::new(None),
            gateway: gateway::Gateway::new(),
        }))
    }

    /// Send a structured event to the UI. `kind` becomes the `type` field.
    pub fn emit(&self, kind: &str, payload: Value) {
        let mut map = match payload {
            Value::Object(map) => map,
            other => {
                let mut map = Map::new();
                map.insert("value".to_string(), other);
                map
            }
        };
        map.insert("type".to_string(), Value::String(kind.to_string()));
        map.insert("at".to_string(), json!(store::now()));
        (self.sink)(EVENT_NAME, Value::Object(map));
    }

    pub fn setting(&self, key: &str) -> Option<String> {
        let conn = self.store.lock();
        store::kv_get(&conn, key)
    }

    /// The browsable repository path. New key, with the pre-rebrand key read as fallback so an upgrade keeps the
    /// value that was saved before the rename.
    pub fn repo_setting(&self) -> Option<String> {
        self.setting("my-jarvis.repo").or_else(|| self.setting("proxtrace.repo"))
    }

    pub fn set_setting(&self, key: &str, value: &str) -> Result<(), String> {
        let conn = self.store.lock();
        store::kv_set(&conn, key, value)
    }

    /// Read a secret by name. The value in SQLite is a base64 DPAPI blob; the plaintext only
    /// exists in memory while a request uses it.
    pub fn secret(&self, name: &str) -> Option<String> {
        let stored = self.setting(&format!("secret.{name}"))?;
        let blob = base64::engine::general_purpose::STANDARD
            .decode(stored)
            .ok()?;
        my_jarvis_platform::inspect::unprotect_secret(&blob)
    }

    pub fn set_secret(&self, name: &str, value: &str) -> Result<(), String> {
        let key = format!("secret.{name}");
        if value.trim().is_empty() {
            return self.set_setting(&key, "");
        }
        let blob = my_jarvis_platform::inspect::protect_secret(value.trim())?;
        self.set_setting(
            &key,
            &base64::engine::general_purpose::STANDARD.encode(blob),
        )
    }

    pub fn has_secret(&self, name: &str) -> bool {
        self.secret(name)
            .map(|value| !value.is_empty())
            .unwrap_or(false)
    }

    pub fn workspace(&self) -> PathBuf {
        let path = self
            .setting("workspace")
            .filter(|value| !value.trim().is_empty())
            .map(PathBuf::from)
            .unwrap_or_else(|| self.home.join("workspace"));
        let _ = std::fs::create_dir_all(&path);
        path
    }

    pub fn provider_base_url(&self) -> String {
        self.setting("provider.base_url")
            .filter(|value| !value.trim().is_empty())
            .unwrap_or_else(|| "https://api.groq.com/openai/v1".to_string())
    }

    pub fn provider_model(&self) -> String {
        self.setting("provider.model")
            .filter(|value| !value.trim().is_empty())
            .unwrap_or_else(|| "openai/gpt-oss-120b".to_string())
    }

    pub fn provider_key(&self) -> Option<String> {
        // The key reaches a `Authorization: Bearer` header verbatim, so a stray newline, a space or the
        // quotes somebody's clipboard added make Groq answer 401 invalid_api_key while the key itself is
        // fine. Historic keys are already stored that way, so the cleaning belongs on the way out, not only
        // on the way in.
        self.secret("provider_api_key").and_then(|value| {
            let cleaned = value
                .trim()
                .trim_matches('"')
                .trim_matches('\'')
                .trim();
            if cleaned.is_empty() {
                None
            } else {
                Some(cleaned.to_string())
            }
        })
    }

    pub fn provider_preset(&self) -> String {
        self.setting("provider.preset").unwrap_or_default()
    }

    /// True when the selected provider works without an API key (the free presets).
    pub fn provider_keyless(&self) -> bool {
        if self
            .setting("provider.keyless")
            .map(|value| value == "on")
            .unwrap_or(false)
        {
            return true;
        }
        providers::preset_for_base(&self.provider_base_url())
            .map(|preset| preset.keyless)
            .unwrap_or(false)
    }

    pub fn image_provider(&self) -> String {
        self.setting("image.provider")
            .unwrap_or_else(|| "pollinations".to_string())
    }

    pub fn start_run(&self, key: &str) -> (CancellationToken, bool) {
        let mut runs = self.runs.lock().unwrap_or_else(|p| p.into_inner());
        if let Some(existing) = runs.get(key) {
            if !existing.is_cancelled() {
                return (existing.clone(), false);
            }
        }
        let token = CancellationToken::new();
        runs.insert(key.to_string(), token.clone());
        (token, true)
    }

    pub fn cancel_run(&self, key: &str) -> bool {
        let runs = self.runs.lock().unwrap_or_else(|p| p.into_inner());
        if let Some(token) = runs.get(key) {
            token.cancel();
            return true;
        }
        false
    }

    pub fn finish_run(&self, key: &str) {
        self.runs
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .remove(key);
    }

    /// Register an approval question and return its id.
    pub fn ask_approval(
        &self,
        tool: &str,
        args: &Value,
        explain: &str,
    ) -> (String, tokio::sync::oneshot::Receiver<bool>) {
        let id = store::new_id("ap");
        let (tx, rx) = tokio::sync::oneshot::channel();
        self.approvals
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .insert(
                id.clone(),
                PendingApproval {
                    tool: tool.to_string(),
                    explain: explain.to_string(),
                    created_at: store::now(),
                    responder: tx,
                },
            );
        {
            let conn = self.store.lock();
            let _ = conn.execute(
                "INSERT INTO approvals(id, channel, tool, args, explain, status, created_at) VALUES(?1,'owner',?2,?3,?4,'pending',?5)",
                rusqlite::params![id, tool, args.to_string(), explain, store::now()],
            );
        }
        (id, rx)
    }

    pub fn resolve_approval(&self, id: &str, allow: bool) -> bool {
        let pending = self
            .approvals
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .remove(id);
        let Some(pending) = pending else { return false };
        {
            let conn = self.store.lock();
            let _ = conn.execute(
                "UPDATE approvals SET status=?2, decided_at=?3 WHERE id=?1",
                rusqlite::params![id, if allow { "allowed" } else { "denied" }, store::now()],
            );
            store::log_activity(
                &conn,
                "approval.decided",
                "owner",
                &format!(
                    "{} {}",
                    if allow { "Allowed" } else { "Denied" },
                    pending.tool
                ),
                &pending.explain,
                "high",
                if allow { "ok" } else { "denied" },
                Some(id),
            );
        }
        pending.responder.send(allow).is_ok()
    }
}

/// Resolve a relative path inside `root`, refusing anything that leaves it.
///
/// The lexical check runs first (absolute paths, `..`, prefixes) and the canonical check runs
/// second on the nearest existing ancestor, so a junction or symlink that points outside is
/// refused too.
pub fn resolve_in(root: &Path, relative: &str) -> Result<PathBuf, String> {
    // Windows drive-letter (`C:/...`, `C:...`) and UNC (`\\host\share`, `//host/share`) paths are absolute on
    // Windows even when this build runs elsewhere; refuse them on every platform so a workspace rule does not
    // silently depend on the host the test ran on.
    let bytes = relative.as_bytes();
    let windows_absolute = relative.starts_with("\\\\")
        || relative.starts_with("//")
        || (bytes.len() >= 2 && bytes[0].is_ascii_alphabetic() && bytes[1] == b':');
    let requested = Path::new(relative);
    if requested.is_absolute() || windows_absolute {
        return Err("path must be relative to the workspace".into());
    }
    let mut out = root.to_path_buf();
    for component in requested.components() {
        match component {
            std::path::Component::Normal(part) => out.push(part),
            std::path::Component::CurDir => {}
            _ => return Err("path leaves the workspace, which is not allowed".into()),
        }
    }
    let root_canonical = std::fs::canonicalize(root).unwrap_or_else(|_| root.to_path_buf());
    let mut probe = out.clone();
    while !probe.exists() {
        if !probe.pop() {
            break;
        }
    }
    if let Ok(probe_canonical) = std::fs::canonicalize(&probe) {
        if !probe_canonical.starts_with(&root_canonical) {
            return Err("path resolves outside the workspace, which is not allowed".into());
        }
    }
    Ok(out)
}

/// Spawn a background task on the current Tokio runtime when there is one, and on Tauri's
/// runtime otherwise (the setup hook runs outside a Tokio context).
pub fn spawn_task<F>(future: F)
where
    F: std::future::Future<Output = ()> + Send + 'static,
{
    match tokio::runtime::Handle::try_current() {
        Ok(handle) => {
            handle.spawn(future);
        }
        Err(_) => {
            tauri::async_runtime::spawn(future);
        }
    }
}

/// Register the global launcher shortcut, replacing any previous one. `CommandOrControl+Space` is
/// the default; the value lives in settings so the owner can change it.
pub fn register_hotkey(app: &tauri::AppHandle, hotkey: &str) -> Result<(), String> {
    use tauri_plugin_global_shortcut::GlobalShortcutExt;
    let manager = app.global_shortcut();
    let _ = manager.unregister_all();
    manager
        .register(hotkey)
        .map_err(|e| format!("cannot register {hotkey}: {e}"))
}

/// Show or hide the quick-capture overlay. It works without the main window being open.
pub fn toggle_capture(app: &tauri::AppHandle) {
    use tauri::{Emitter, Manager};
    if let Some(window) = app.get_webview_window("capture") {
        if window.is_visible().unwrap_or(false) {
            let _ = window.hide();
        } else {
            let _ = window.show();
            let _ = window.set_focus();
            let _ = window.emit("capture.focus", ());
        }
    }
}

/// Start the Tauri application. Called from `main.rs`.
pub fn run() {
    let _ = tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env().unwrap_or_else(|_| "info".into()),
        )
        .try_init();
    let home = default_home();
    // Deux choses qu'une application censée vivre longtemps ne peut pas laisser au hasard : savoir
    // qu'elle a planté, et refuser d'être ouverte deux fois. Deux instances qui écrivent ensemble
    // dans la même base et le même binaire, c'est la panne qui a coûté une soirée entière.
    robust::install_panic_hook(&home);
    let instance = match robust::SingleInstance::claim() {
        Ok(robust::Claim::Mine(guard)) => Some(guard),
        Ok(robust::Claim::AlreadyRunning) => {
            // La seconde instance réveille la première puis se retire, au lieu de laisser deux
            // applications se disputer le même état.
            tracing::warn!("une autre instance de JARVIS tourne déjà : celle-ci se retire");
            return;
        }
        Err(reason) => {
            tracing::warn!("verrou d'instance indisponible ({reason}) : je continue sans");
            None
        }
    };
    tauri::Builder::default()
        .plugin(
            tauri_plugin_global_shortcut::Builder::new()
                .with_handler(|app, _shortcut, event| {
                    if event.state() == tauri_plugin_global_shortcut::ShortcutState::Pressed {
                        toggle_capture(app);
                    }
                })
                .build(),
        )
        .setup(move |app| {
            use tauri::{Emitter, Manager};
            let handle = app.handle().clone();
            let sink: Sink = Arc::new(move |event: &str, payload: Value| {
                let _ = handle.emit(event, payload);
            });
            let state = AppState::new(home.clone(), sink)
                .map_err(|e| -> Box<dyn std::error::Error> { e.into() })?;
            let hotkey = state
                .setting("ui.hotkey")
                .unwrap_or_else(|| "CommandOrControl+Space".into());
            if let Err(error) = register_hotkey(app.handle(), &hotkey) {
                tracing::warn!("global hotkey not registered: {error}");
            }
            if state.has_secret("telegram_bot_token")
                && state
                    .setting("telegram.owner_id")
                    .map(|v| !v.is_empty())
                    .unwrap_or(false)
            {
                if let Err(error) = telegram::start(&state) {
                    tracing::warn!("telegram polling not started: {error}");
                }
            }
            automation::start_scheduler(state.clone());
            // Relance le moteur de nuit s'il était actif (reprise après redémarrage).
            crate::nightengine::ensure_running(state.clone());
            if let Some(guard) = instance.as_ref() {
                let handle = app.handle().clone();
                guard.on_focus(move || {
                    if let Some(window) = handle.get_webview_window("main") {
                        let _ = window.unminimize();
                        let _ = window.show();
                        let _ = window.set_focus();
                    }
                });
            }
            let was_open = state
                .setting("gateway.auto")
                .map(|value| value == "on")
                .unwrap_or(false);
            app.manage(state.clone());
            if was_open {
                // Le tunnel était ouvert quand l'application s'est arrêtée. Une coupure ne doit pas
                // demander de mémoire humaine : il se rouvre seul, et l'adresse neuve est republiée.
                let resume = state.clone();
                spawn_task(async move {
                    tokio::time::sleep(Duration::from_secs(4)).await;
                    match resume.gateway.start(&resume) {
                        Ok(_) => {
                            let now = resume.gateway.status();
                            resume.emit("gateway.status", now);
                        }
                        Err(reason) => tracing::warn!("reprise du tunnel impossible : {reason}"),
                    }
                });
            }
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            commands::bootstrap,
            commands::dashboard,
            commands::list_tasks,
            commands::create_task,
            commands::quick_add_task,
            commands::update_task,
            commands::complete_task,
            commands::delete_task,
            commands::add_time,
            commands::task_stats,
            commands::focus_start,
            commands::focus_stop,
            commands::list_projects,
            commands::create_project,
            commands::update_project,
            commands::delete_project,
            commands::list_notes,
            commands::read_note,
            commands::save_note,
            commands::delete_note,
            commands::search_notes,
            commands::note_backlinks,
            commands::daily_note,
            commands::note_tags,
            commands::list_memory,
            commands::save_memory,
            commands::delete_memory,
            commands::list_sessions,
            commands::new_session,
            commands::delete_session,
            commands::list_messages,
            commands::send_message,
            commands::send_message_multi,
            commands::organize_notes,
            commands::cancel_chat,
            commands::resolve_approval,
            commands::agent_status,
            commands::system_info,
            commands::list_processes,
            commands::list_apps,
            commands::launch_app,
            commands::list_windows,
            commands::capture_screen,
            commands::copy_clipboard,
            commands::workspace_list,
            commands::workspace_read,
            commands::list_workflows,
            commands::workflow_templates,
            commands::save_workflow,
            commands::delete_workflow,
            commands::run_workflow,
            commands::cancel_workflow_run,
            commands::list_workflow_runs,
            commands::list_activity,
            commands::universal_search,
            commands::get_settings,
            commands::set_setting,
            commands::set_secret,
            commands::telegram_pair_start,
            commands::telegram_start,
            commands::telegram_stop,
            commands::quick_capture,
            commands::backup_export,
            commands::backup_restore,
            commands::apply_hotkey,
            commands::gateway_status,
            commands::gateway_start,
            commands::gateway_stop,
            commands::gateway_revoke,
            commands::provider_presets,
            commands::provider_models,
            commands::provider_test,
            commands::tm_list,
            commands::tm_create,
            commands::tm_rollback,
            commands::memory_remember,
            commands::memory_recall,
            commands::memory_metrics,
            commands::global_search,
            commands::export_memory,
            commands::export_graph,
            commands::night_usage_today,
            commands::graph_add_alias,
            commands::graph_list_aliases,
            commands::night_providers,
            commands::night_enqueue,
            commands::night_list,
            commands::free_apis_catalog,
            commands::mcp_register,
            commands::mcp_list,
            commands::proactive_suggestions,
            commands::worktrees_list,
            commands::cortex_briefing,
            commands::cortex_latest,
            commands::cortex_counts,
            commands::graph_entities,
            commands::graph_add_entity,
            commands::graph_add_relation,
            commands::graph_neighbors,
            graph::graph_expand,
            graph::graph_path,
            commands::graph_extract,
            commands::routines_list,
            commands::routines_create,
            commands::routines_checkin,
            commands::routines_set_status,
            commands::sense_record,
            commands::sense_latest,
            commands::sense_add_trigger,
            commands::sense_triggers,
            commands::sense_evaluate,
            commands::dream_run,
            commands::dream_journal,
            commands::agentloop_run,
            commands::agentloop_history,
            commands::skills_list,
            commands::skill_read,
            commands::skill_save,
            commands::skill_delete,
            commands::skill_search,
            commands::skill_seed_starters,
            commands::skill_test,
            commands::subagents_history,
            commands::controls,
            commands::set_control,
            atelier::atelier_parse_note,
            atelier::atelier_graph,
            atelier::atelier_plan,
            atelier::atelier_capture,
            atelier::atelier_dictation,
            atelier::atelier_week,
            nightengine::night_engine_status,
            nightengine::night_engine_start,
            nightengine::night_engine_stop,
            nightengine::night_queue,
            nightengine::night_enqueue_v2,
            nightengine::night_cycle,
            nightengine::night_decisions,
            nightengine::night_report,
            nightengine::night_seed,
            nightengine::night_roles,
            nightengine::night_recover,
            nightengine::night_integrate,
            nightengine::night_consolidate,
            nightengine::night_proposals,
            nightengine::night_proposal_decide,
            nightengine::night_skillscan,
            nightengine::night_delete_job,
            nightengine::night_provider_pool,
            nightengine::night_set_workers,
            nightengine::night_cancel_job,
            nightengine::night_spawn_children,
            verifier::verifier_run,
            teamlab::team_presets,
            teamlab::team_run_start,
            teamlab::team_run_status,
            teamlab::team_runs_list,
            teamlab::team_cancel,
            admin::db_integrity,
            admin::db_backup,
            admin::db_repair,
            admin::perf_report,
            admin::fanout_compare,
            memory::memory_consolidate,
            memory::memory_stats,
            profile::profile_seed,
            profile::profile_list,
            profile::profile_delete,
            forge::forge_overview,
            forge::forge_tree,
            forge::forge_file,
            forge::forge_commits,
            forge::forge_issues,
            forge::forge_issue_create,
            forge::forge_issue_close,
            forge::forge_issue_reopen,
            forge::forge_issue_to_job,
            forge::forge_prs,
            forge::forge_prs_page,
            forge::forge_pr_merge,
            forge::forge_pr_close,
            forge::forge_issue_criterion,
            forge::forge_pr_ci,
            forge::forge_pr_reject,
            forge::forge_commit_detail,
            forge::forge_tags,
            forge::forge_tag_create,
            forge::forge_tag_delete,
            forge::forge_branches,
            forge::forge_pr_diff,
            forge::forge_pr_revert,
            forge::forge_worktree,
            forge::forge_worktree_file_diff,
            forge::forge_file_blame,
            forge::forge_comments,
            forge::forge_comment_add,
            forge::forge_pr_reviews,
            forge::forge_review_add,
            forge::forge_queue,
            forge::forge_queue_enqueue,
            forge::forge_queue_remove,
            forge::forge_queue_process,
            forge::forge_changelog,
            forge::forge_bisect,
            forge::forge_repo_graph,
            commands::computer_details,
            atelier::atelier_ics,
        ])
        .run(tauri::generate_context!())
        .expect("My Jarvis failed to start");
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_workspace_line_refuses_escapes() {
        let root = std::env::temp_dir().join(format!("jarvis-jail-{}", std::process::id()));
        std::fs::create_dir_all(root.join("inside")).unwrap();
        assert!(resolve_in(&root, "inside/notes.txt").is_ok());
        assert!(resolve_in(&root, "../outside.txt").is_err());
        assert!(resolve_in(&root, "C:/Windows/win.ini").is_err());
        assert!(resolve_in(&root, "/etc/passwd").is_err());
        let _ = std::fs::remove_dir_all(&root);
    }

    #[cfg(windows)]
    #[test]
    fn secrets_are_encrypted_at_rest_and_round_trip() {
        let home = std::env::temp_dir().join(format!("jarvis-secret-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&home);
        let state = AppState::new(home.clone(), Arc::new(|_, _| {})).unwrap();
        state
            .set_secret("provider_api_key", "gsk-test-secret")
            .unwrap();
        let raw = state.setting("secret.provider_api_key").unwrap();
        assert!(
            !raw.contains("gsk-test-secret"),
            "the stored value must not be plaintext"
        );
        assert_eq!(
            state.secret("provider_api_key").as_deref(),
            Some("gsk-test-secret")
        );
        let _ = std::fs::remove_dir_all(&home);
    }
}
