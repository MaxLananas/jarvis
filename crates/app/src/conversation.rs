//! Conversation-first panel, retaining the existing permission and audit screens.
use crate::live::Live;
use my_jarvis_screen::{cells, Frame, Key, Panel, Screen, Size, Tab};
use my_jarvis_server::chat::{Chat, TEXT_LIMIT};
use std::sync::{Arc, Mutex};

const COMMANDS: &[&str] = &["/help", "/setup", "/dashboard", "/recap", "/status", "/folder", "/pair", "/permissions", "/journal", "/clear", "/quit", "/panels", "/access", "/agents", "/revoke-agent", "/tasks", "/toolsets", "/mode", "/context", "/compact", "/stop"];

#[derive(Default)]
struct Editor {
    input: String,
    history: Vec<String>,
    position: Option<usize>,
    draft: String,
    /// An in-progress Tab cycle: the prefix being completed and which match is showing. Typing, deleting,
    /// recalling history or submitting breaks the cycle — Tab-cycling is a way of looking at the matches,
    /// and any other edit means the person has moved on from looking.
    cycle: Option<(String, usize)>,
    /// Cursor as a byte offset into `input`, always on a char boundary. Every edit goes through the
    /// methods below so the invariant holds by construction; history recall and completion put it at the end.
    cursor: usize,
}
impl Editor {
    fn previous(&mut self) {
        self.cycle = None;
        if self.history.is_empty() { return; }
        let index = match self.position { None => { self.draft = self.input.clone(); self.history.len() - 1 }, Some(i) => i.saturating_sub(1) };
        self.position = Some(index);
        self.input = self.history[index].clone();
        self.cursor = self.input.len();
    }
    fn next(&mut self) {
        self.cycle = None;
        if let Some(i) = self.position {
            if i + 1 < self.history.len() { self.position = Some(i + 1); self.input = self.history[i + 1].clone(); }
            else { self.position = None; self.input = std::mem::take(&mut self.draft); }
        }
        self.cursor = self.input.len();
    }
    fn submit(&mut self) -> String {
        let text = std::mem::take(&mut self.input);
        if !text.trim().is_empty() {
            if self.history.len() == 128 { self.history.remove(0); }
            self.history.push(text.clone());
        }
        self.position = None;
        self.cycle = None;
        self.cursor = 0;
        text
    }
    fn complete(&mut self) {
        // Tab cycles through every command with the typed prefix, like a palette: first press shows the
        // first match, the next press the next, wrapping around. The prefix is remembered separately from
        // the input because the input is now showing a match, not the typed text.
        let prefix = self.cycle.as_ref().map(|(p, _)| p.clone()).unwrap_or_else(|| self.input.clone());
        let matches: Vec<_> = COMMANDS.iter().filter(|c| c.starts_with(&prefix)).copied().collect();
        if matches.is_empty() { self.cycle = None; return; }
        let index = self.cycle.as_ref().map(|(_, i)| i + 1).unwrap_or(0) % matches.len();
        self.input = matches[index].to_string();
        self.cursor = self.input.len();
        self.cycle = Some((prefix, index));
    }
    /// Insert at the cursor and step over the new character. The only way typing enters the draft.
    fn insert(&mut self, c: char) {
        self.input.insert(self.cursor, c);
        self.cursor += c.len_utf8();
    }
    fn backspace(&mut self) {
        if self.cursor > 0 {
            let n = self.input[..self.cursor].chars().next_back().map(char::len_utf8).unwrap_or(0);
            self.cursor -= n;
            self.input.remove(self.cursor);
        }
    }
    fn delete(&mut self) {
        if self.cursor < self.input.len() { self.input.remove(self.cursor); }
    }
    fn left(&mut self) {
        if self.cursor > 0 {
            self.cursor -= self.input[..self.cursor].chars().next_back().map(char::len_utf8).unwrap_or(0);
        }
    }
    fn right(&mut self) {
        if self.cursor < self.input.len() {
            self.cursor += self.input[self.cursor..].chars().next().map(char::len_utf8).unwrap_or(0);
        }
    }
    fn home(&mut self) { self.cursor = 0; }
    fn end(&mut self) { self.cursor = self.input.len(); }
    /// Ctrl-K: everything from the cursor to the end of the line goes; the head stays editable.
    fn kill_to_end(&mut self) { self.input.truncate(self.cursor); }
    /// Ctrl-W: rub out the word behind the cursor — trailing spaces first, then the word. The text after
    /// the cursor is untouched, so a mid-line correction stays surgical.
    fn delete_word(&mut self) {
        if self.cursor == 0 { return; }
        let head: String = self.input[..self.cursor].chars().collect();
        let trimmed = head.trim_end().trim_end_matches(|c: char| !c.is_whitespace());
        let keep = trimmed.len();
        self.input.replace_range(keep..self.cursor, "");
        self.cursor = keep;
    }
    /// Ctrl-U: the whole line goes, but the history position and saved draft survive (unlike Ctrl-C).
    fn clear_line(&mut self) {
        self.input.clear();
        self.cursor = 0;
        self.cycle = None;
    }
    /// Ctrl-C in the conversation: the line is dropped, the history is kept, and nothing else happens.
    /// Disconnecting a session must stay an explicit act (/quit, Ctrl-X), never a stray key.
    fn clear(&mut self) {
        self.input.clear();
        self.draft.clear();
        self.position = None;
        self.cycle = None;
        self.cursor = 0;
    }
}

pub struct Conversation<'a> {
    live: &'a mut Live,
    chat: Arc<Mutex<Chat>>,
    editor: Editor,
    lines: Vec<String>,
    scroll: usize,
    panels: bool,
    dashboard: bool,
    setup: Option<bool>,
    pending_execution: bool,
    pending_profile: Option<my_jarvis_core::access::Grant>,
    approval_scroll: usize,
    approval_id: Option<u64>,
    pending_pairing: Option<String>,
    pending_since_ms: u64,
    seen_feed: Vec<(String, String, String)>,
    seen_host_job: String,
}

/// Never allow remote text or file names to become terminal escape sequences.
fn safe(text: &str) -> String {
    text.chars().map(|c| if c.is_control() { ' ' } else { c }).collect()
}
fn authority_banner(host: &serde_json::Value) -> String {
    let privilege = match host["privilege"].as_str() {
        Some("standard-user") => "standard", Some("elevated-execution-disabled") => "ELEVATED/DISABLED", _ => "UNKNOWN/DISABLED",
    };
    // Full-auto is the one lease where nothing will ever interrupt the work to ask — the banner has to say
    // so at a glance, in every view, for as long as it lasts. Supervised and folder keep the quiet line.
    if host["profile"].as_str() == Some("full") {
        return format!("⚠ FULL AUTO · sans approbation, journalisé · exec={} · reste {}s · Ctrl-R révoquer · Ctrl-X arrêt", host["rules"]["exec"].as_str().unwrap_or("auto"), host["remaining_seconds"]);
    }
    format!("PC {} exec={} {}s token={}", host["profile"].as_str().unwrap_or("folder"), host["rules"]["exec"].as_str().unwrap_or("deny"), host["remaining_seconds"], privilege)
}

/// The header's short form of the active lease — three words that fit on the title line next to the state,
/// the budget and the roster size, so the mode is impossible to miss without opening `/mode`.
fn mode_short(host: &serde_json::Value) -> &'static str {
    match host["profile"].as_str() {
        Some("full") => "FULL AUTO",
        Some("supervised") => "SUPERVISÉ",
        _ => "DOSSIER",
    }
}

/// A braille spinner frame for the title line, advanced by the panel tick while something is in flight
/// (a host job running, a pairing awaiting its code) and absent when the conversation is merely waiting —
/// motion only where there is motion to report.
fn spinner(tick: u64) -> &'static str {
    const FRAMES: [&str; 10] = ["⠋", "⠙", "⠹", "⠸", "⠼", "⠴", "⠦", "⠧", "⠇", "⠏"];
    FRAMES[(tick % 10) as usize]
}

/// The role an agent name declares, by the convention coordinators and workers already use when they ask
/// to be let in (`coord-…`, `worker-…`). Display only — admission never reads the name — so `/agents` can
/// group a roster the way the person addressing it thinks about it, without inventing a registry.
fn agent_role(name: &str) -> &'static str {
    let lower = name.to_ascii_lowercase();
    if lower.contains("coord") { "coordinateur" }
    else if lower.contains("worker") || lower.contains("ouvrier") { "exécutant" }
    else { "agent" }
}

/// One line of the `/tasks` board: the state-machine mark for a journal kind (done / intent / refusal),
/// in the spirit of a task list — pending intents are still in flight, refusals are finished and failed.
fn task_state(kind: &str) -> &'static str {
    if kind.contains("refus") || kind.contains("denied") || kind.contains("expired") { "✕ refus" }
    else if kind.ends_with(".done") { "✓ fait" }
    else if kind.ends_with(".intent") || kind.ends_with("-intent") { "● en cours" }
    else { "•" }
}

/// The profile behind a status string, so `/mode` can speak in ladder labels rather than wire values.
fn profile_of(name: &str) -> my_jarvis_core::access::Profile {
    use my_jarvis_core::access::Profile;
    match name { "supervised" => Profile::Supervised, "full" => Profile::Full, _ => Profile::Folder }
}

/// `/mode` and `/context` share this line: the active lease in words — ladder label, approval behaviour,
/// time left, and the three rules a person can still change. Pure over the host status JSON so it is testable
/// without a window.
fn mode_summary(host: &serde_json::Value) -> String {
    let profile = profile_of(host["profile"].as_str().unwrap_or("folder"));
    format!(
        "{} · {} · reste {}s · exec={} observe={} input={}",
        profile.label(),
        profile.approval_label(),
        host["remaining_seconds"],
        host["rules"]["exec"].as_str().unwrap_or("deny"),
        host["rules"]["observe"].as_str().unwrap_or("deny"),
        host["rules"]["input"].as_str().unwrap_or("deny"),
    )
}

/// `/context`, in the Claude Code sense: what is occupying this conversation right now — lines held, an
/// approximate size, the session budget that remains, how many agents are in, and the mode they work under.
fn context_summary(lines: &[String], budget: &str, agents: usize, mode: &str) -> String {
    let chars: usize = lines.iter().map(|l| l.chars().count()).sum();
    format!("Contexte · {} lignes · ~{} caractères en mémoire · budget restant {} · agents {} · {}", lines.len(), chars, budget, agents, mode)
}

fn push_unique(list: &mut Vec<String>, item: String) {
    if !list.contains(&item) { list.push(item); }
}

/// `/compact`: an extractive, deterministic summary of the history being dropped — the commands the person
/// typed, the files that were named, and the refusals (the lines most likely to matter tomorrow). No model
/// call, no new facts: everything in the summary already appears verbatim in the lines it replaces, and the
/// security journal is untouched either way.
fn summarize_history(lines: &[String]) -> Vec<String> {
    let mut commands: Vec<String> = Vec::new();
    let mut paths: Vec<String> = Vec::new();
    let mut refusals: Vec<String> = Vec::new();
    for line in lines {
        if let Some(rest) = line.strip_prefix("Vous · /") {
            if let Some(word) = rest.split_whitespace().next() { push_unique(&mut commands, format!("/{}", word.trim_end_matches('·'))); }
        }
        if line.starts_with("Refus ·") || line.starts_with("Erreur ·") {
            push_unique(&mut refusals, line.chars().take(90).collect());
        }
        for token in line.split_whitespace() {
            let token = token.trim_matches(|c| matches!(c, '·' | '(' | ')' | '[' | ']' | ',' | ':'));
            let looks_like_path = token.len() >= 6
                && token.contains('/')
                && token.rsplit('/').next().map(|f| f.contains('.')).unwrap_or(false)
                && token.chars().next().map(|c| c.is_alphanumeric() || c == '.').unwrap_or(false);
            if looks_like_path { push_unique(&mut paths, token.to_string()); }
        }
    }
    let joined = |items: &[String], cap: usize| -> String {
        if items.is_empty() { "aucun".to_string() } else { items.iter().take(cap).cloned().collect::<Vec<_>>().join(" · ") }
    };
    vec![
        format!("Système · /compact résumé de {} lignes (extrait local, déterministe)", lines.len()),
        format!("· commandes : {}", joined(&commands, 12)),
        format!("· fichiers cités : {}", joined(&paths, 12)),
        format!("· refus/erreurs ({}) : {}", refusals.len(), if refusals.is_empty() { "aucun".to_string() } else { refusals.iter().take(6).cloned().collect::<Vec<_>>().join(" | ") }),
    ]
}
fn wrap(text: &str, width: usize) -> Vec<String> {
    let mut rows = Vec::new();
    let mut row = String::new();
    let mut used = 0;
    for c in text.chars() {
        let n = cells::width(&c.to_string());
        if used + n > width && !row.is_empty() { rows.push(std::mem::take(&mut row)); used = 0; }
        row.push(c); used += n;
    }
    rows.push(row);
    rows
}

/// A pairing lifecycle line from `Live`'s printed-mode output, reduced to what the conversation may show.
///
/// The asking variant deliberately drops the code it was parsed from: the code lives only in the Session panel,
/// never in the chat. The refused variant carries a static reason (`px1.pair.cooldown` and its kin), not a code.
#[derive(Clone, Debug, PartialEq, Eq)]
enum PairingLine {
    Asking(String),
    Refused(String, String),
    Paired(String),
}

fn pairing_line(line: &str) -> Option<PairingLine> {
    if let Some(rest) = line.strip_prefix("pairing: ") {
        if let Some((name, _code)) = rest.split_once(" is asking. the code is ") {
            return Some(PairingLine::Asking(name.trim().to_string()));
        }
        if let Some((name, reason)) = rest.split_once(" was refused (") {
            return Some(PairingLine::Refused(
                name.trim().to_string(),
                reason.trim_end_matches(')').trim().to_string(),
            ));
        }
        return None;
    }
    line.strip_prefix("paired: ")
        .map(|name| PairingLine::Paired(name.trim().to_string()))
}

fn pairing_banner(name: &str) -> String {
    format!("Appairage en attente · {} · /pair : code (panneau Session)", safe(name))
}

fn pairing_status_line(pending: Option<&str>) -> String {
    match pending {
        Some(name) => format!(
            "Appairage · en attente de {} — code uniquement dans le panneau Session (/pair), jamais ici.",
            safe(name)
        ),
        None => "Appairage · aucune demande en attente.".to_string(),
    }
}

fn pairing_expired(since_ms: u64, now_ms: u64) -> bool {
    since_ms != 0
        && now_ms > since_ms.saturating_add(my_jarvis_core::pairing::DEFAULT_TTL_MS)
}

/// Which overlay a back key (`Q`, `Échap`, `Ctrl-C`) closes first. The conversation is the home view: overlays
/// opened on top of it (a Session note, the dashboard, the panels) close one level at a time back to it, and
/// none of them is allowed to end the session — `Q` used to be forwarded to the panel below, whose `q` meant
/// "quit the app", tunnel and pairing included.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum PanelClose {
    Note,
    Dashboard,
    Panels,
}

fn panel_close_level(session_open: bool, panels: bool, dashboard: bool) -> Option<PanelClose> {
    if session_open {
        Some(PanelClose::Note)
    } else if dashboard {
        Some(PanelClose::Dashboard)
    } else if panels {
        Some(PanelClose::Panels)
    } else {
        None
    }
}

/// Said plainly instead of the bare « Un agent doit être admis. » that used to lose the prepared profile with it:
/// what to do next, and the reassurance that the request typed so far is kept (see the confirm handlers).
const ADMISSION_FIRST: &str = "Un agent doit d'abord être admis : tapez /pair, laissez l'agent démarrer pair/begin, lisez-lui le code affiché dans le panneau Session, puis confirmez à nouveau — votre demande en cours est conservée.";

fn setup_welcome(workspace: &str, agent: Option<&str>) -> String {
    format!(
        "Bienvenue · 1/3 Dossier partagé : {}\n2/3 Agent : {}. Appairage : /pair (le code s'affiche dans le panneau Session ; l'assistant se met en pause, aucun droit n'est activé d'ici là).\n3/3 Choisissez : 1 dossier seulement ; 2 supervisé (approbations) ; 3 FULL AUTO (sans demander, journalisé, temporaire — droits larges du compte). Entrez 1, 2 ou 3 ; les profils 2/3 ne s'activent qu'après l'admission d'un agent.",
        workspace,
        agent.unwrap_or("aucun agent admis")
    )
}

fn folder_setup_done(agent: Option<&str>) -> String {
    match agent {
        Some(name) => format!(
            "Dossier seulement. Agent {} admis ; /dashboard pour suivre ; /permissions pour les outils historiques.",
            safe(name)
        ),
        None => "Dossier seulement. Prochaine étape : /pair (l'agent démarre pair/begin, le code s'affiche dans le panneau Session à lui lire) ; /dashboard pour suivre ; /permissions pour les outils historiques.".to_string(),
    }
}

/// `/access full SECONDES` or `/access supervised SECONDES [regles…]`, where supervised rules may be one
/// comma-separated word or several space-separated words (joined back with commas for the core parser).
fn parse_access_grant(words: &[&str]) -> Result<my_jarvis_core::access::Grant, String> {
    let seconds: u64 = words
        .get(2)
        .and_then(|n| n.parse().ok())
        .ok_or_else(|| "Indiquez une durée en secondes (1 à 14400), par exemple /access supervised 900.".to_string())?;
    match words.get(1).copied() {
        Some("full") if words.len() == 3 => {
            my_jarvis_core::access::Grant::full(seconds, false).map_err(str::to_string)
        }
        Some("full") => Err("Le profil automatique ne prend aucune règle : /access full SECONDES.".to_string()),
        Some("supervised") => {
            let rules = if words.len() > 3 {
                // The /access help spells the list bracketed ([exec=ask,observe=auto]), and a space-separated
                // copy gains a doubled comma where the words join; both spellings mean the same list.
                words[3..].join(",").trim().trim_start_matches('[').trim_end_matches(']').trim().to_string()
            } else {
                "exec,observe,input".to_string()
            };
            my_jarvis_core::access::Grant::supervised(seconds, &rules, false).map_err(str::to_string)
        }
        Some("preset") if words.len() == 4 => {
            my_jarvis_core::access::Grant::preset(seconds, words[3], false).map_err(str::to_string)
        }
        Some("preset") => Err("Utilisation : /access preset SECONDES coding|lecture|bureau|discret (voir /toolsets).".to_string()),
        _ => Err("Commande /access inconnue.".to_string()),
    }
}

impl<'a> Conversation<'a> {
    pub fn new(live: &'a mut Live) -> Self {
        let chat = live.server.lock().unwrap_or_else(|p| p.into_inner()).chat();
        let history = live.editor_history();
        Self { live, chat, editor: Editor { history, ..Editor::default() }, lines: vec![
            "My Jarvis — conversation sécurisée et actions distantes".into(),
            "Système · Aucun modèle intégré. L’agent doit utiliser chat-v1 (poll/send).".into(),
            "Bienvenue · /setup pour démarrer pas à pas ; /dashboard pour suivre la session. Ctrl-X arrêt. Ne saisissez aucun secret.".into(),
        ], scroll: 0, panels: false, dashboard: false, setup: None, pending_execution: false, pending_profile: None, approval_scroll: 0, approval_id: None, pending_pairing: None, pending_since_ms: 0, seen_feed: Vec::new(), seen_host_job: String::new() }
    }
    fn say(&mut self, text: String) {
        for (index, line) in text.lines().enumerate() {
            self.lines.push(if index == 0 { safe(line) } else { format!("  │ {}", safe(line)) });
        }
        if self.lines.len() > 1000 { self.lines.drain(..self.lines.len() - 1000); }
    }
    /// Close one overlay level back toward the conversation. Never ends the session: ending it is `/quit`
    /// or the Ctrl-X emergency, both explicit, so a stray `Q` in a panel cannot drop the tunnel and the pairing.
    fn close_panel_level(&mut self) {
        match panel_close_level(self.live.session_open, self.panels, self.dashboard) {
            Some(PanelClose::Note) => self.live.session_open = false,
            Some(PanelClose::Dashboard) => self.dashboard = false,
            Some(PanelClose::Panels) => self.panels = false,
            None => {}
        }
    }
    fn execute(&mut self, text: String) {
        let text = text.trim();
        if text.is_empty() { return; }
        self.scroll = 0;
        if text == "/stop" { self.live.emergency(); return; }
        if text == "/quit" { self.live.done = true; return; }
        if let Some(full) = self.setup {
            if text == "/setup cancel" || text == "/access revoke" { self.setup = None; self.say("Assistant annulé ; aucun droit ajouté.".into()); if text == "/access revoke" { self.pending_profile = None; self.pending_execution = false; self.live.revoke_host(); } return; }
            // Pairing used to require cancelling the wizard first, which is how the sequence got lost. Opening
            // the Session panel pauses the wizard (nothing is granted from here anyway); /setup restarts it after.
            if text == "/pair" { self.setup = None; self.panels = true; self.live.tab = Tab::Session; self.say("Assistant mis en pause (aucun droit ajouté). Système · L’agent doit démarrer pair/begin ; le code reste dans le panneau Session, jamais dans le chat. Relancez /setup après l’admission d’un agent.".into()); return; }
            if text == "1" || text == "2" || text == "3" {
                if text == "1" { self.setup = None; self.live.revoke_host(); self.say(folder_setup_done(self.live.view().agent.as_deref())); return; }
                self.setup = Some(text == "3");
                self.say("Choisissez une durée en secondes (60 à 14400 conseillé). Entrez par exemple 900. /setup cancel pour annuler.".into()); return;
            }
            if let Ok(seconds) = text.parse::<u64>() {
                self.setup = None;
                self.execute(format!("/access {} {}", if full { "full" } else { "supervised" }, seconds));
                return;
            }
            self.say("Assistant · 1 dossier, 2 supervisé, 3 FULL AUTO ; puis durée en secondes. /setup cancel pour annuler. Aucun droit activé sans confirmation.".into()); return;
        }
        match text {
            "/setup" => {
                self.pending_profile = None; self.pending_execution = false;
                self.setup = Some(false);
                self.say(setup_welcome(&self.live.workspace, self.live.view().agent.as_deref()));
            }
            "/dashboard" => { self.dashboard = true; }
            _ if text.starts_with("/recap export ") => {
                let path = text.trim_start_matches("/recap export ").trim().trim_matches('"');
                let snapshot = self.live.host.lock().unwrap_or_else(|p| p.into_inner()).mission();
                let audited = self.live.kernel.lock().unwrap_or_else(|p| p.into_inner()).note(crate::now_ms(), "mission.export.intent", "explicit local metadata export; path and content omitted").is_ok();
                if !audited { self.say("Export refusé : journal indisponible.".into()); return; }
                self.say(match my_jarvis_server::mission::export_snapshot(&snapshot, std::path::Path::new(path)) {
                    Ok(()) => "Carnet exporté en JSON par création exclusive. Aucun écrasement ; aucun contenu de capture/frappe/sortie. Gardez ce fichier dans un emplacement privé.".into(),
                    Err(_) => "Export impossible : indiquez un chemin absolu privé dans un dossier existant et un nom neuf. Vérifiez les droits et l’espace disque ; un fichier partiel peut subsister si l’écriture a échoué.".into(),
                });
            }
            "/recap" => {
                let mission = self.live.host.lock().unwrap_or_else(|p| p.into_inner()).mission();
                self.say(format!("Récapitulatif de mission · {} événements ; {} anciens hors mémoire. Vérifié = état précis relu, PAS réussite globale. Aucun secret/capture conservé ici.", mission["total_events"], mission["dropped_events"]));
                self.say(format!("Système · {}", pairing_status_line(self.pending_pairing.as_deref())));
                for event in mission["events"].as_array().into_iter().flatten() {
                    self.say(format!("#{} {} · {} · preuve={}", event["sequence"], event["action"].as_str().unwrap_or("?"), event["state"].as_str().unwrap_or("?"), event["verified"]));
                }
                self.say("Révoquer n’annule pas les effets passés. Ce récapitulatif n’est pas le journal de sécurité.".into());
            }
            "/access" => {
                let status = self.live.host.lock().unwrap_or_else(|p| p.into_inner()).status();
                self.say(format!("Permissions PC · {}\n/access full SECONDES : exécution automatique très large ; /access supervised SECONDES [exec=ask,observe=ask,input=ask] : règles par capacité (ask/auto/deny). Échelle : dossier = lecture seule · supervisé = demander selon les règles · full = jamais demander (journalisé, Ctrl-R révoque). Corbeille de dossier : demande toujours. Durée 1..14400 s. Confirmer ensuite avec /access confirm-profile.\n/access revoke ou Ctrl-R : révoquer/interrompre ; Ctrl-X : arrêt session. Bureau Windows : capture/clic/saisie ; UAC non implémenté. Fichiers/réseau/applications accessibles par les commandes, pas une sandbox. Outils historiques indépendants : /permissions.", status));
            }
            _ if text.starts_with("/access full ") || text.starts_with("/access supervised ") => {
                self.pending_execution = false;
                self.pending_profile = None;
                let words: Vec<_> = text.split_whitespace().collect();
                let grant = parse_access_grant(&words);
                match grant {
                    Ok(grant) => {
                        let automatic = grant.profile == my_jarvis_core::access::Profile::Full;
                        self.pending_profile = Some(grant);
                        self.say(format!("DANGER · droits du compte hors dossier : fichiers accessibles (secrets compris), création, écrasement, suppression, sessions, réseau et programmes arbitraires. Ce n’est pas une sandbox. Aucun retour arrière garanti. Mode {}. Vérifiez les règles avec /access après activation. Temporaire, non enregistré ; UAC non implémenté ; bureau Windows seulement. Tapez /access confirm-profile pour activer, /access revoke pour annuler.", if automatic { "FULL AUTO : AUCUNE confirmation par commande (chaque action est journalisée ; Ctrl-R révoque)" } else { "SUPERVISÉ : règles ask/auto/deny sélectionnées" }));
                    }
                    Err(reason) => self.say(format!("Refus · {}", reason)),
                }
            }
            "/access confirm-profile" => {
                // Cloned, not taken: a refusal (no agent admitted yet, elevated, audit down) keeps the prepared
                // profile, so pairing first and confirming again is enough — the duration is not retyped.
                let grant = self.pending_profile.clone();
                let result: Result<(), String> = (|| {
                    let grant = grant.ok_or("Choisissez d’abord /access full SECONDES ou /access supervised SECONDES.")?;
                    if my_jarvis_platform::controlled::elevated()? { return Err("Relancez sans administrateur ; UAC non implémenté.".into()); }
                    let mut kernel = self.live.kernel.lock().unwrap_or_else(|p| p.into_inner());
                    if kernel.state() != my_jarvis_core::session::State::Admitted { return Err(ADMISSION_FIRST.into()); }
                    kernel.note(crate::now_ms(), "host.access.grant-intent", &format!("profile={}; seconds={}; volatile; standard user", grant.profile.name(), grant.seconds)).map_err(|e| format!("audit: {:?}", e))?;
                    self.live.host.lock().unwrap_or_else(|p| p.into_inner()).activate(grant).map_err(str::to_string)
                })();
                match result {
                    Ok(()) => { self.pending_profile = None; self.say("Profil activé ; durée et mode visibles dans la bannière. Ctrl-R révoque ; Ctrl-X arrête la session.".into()); }
                    Err(reason) => self.say(format!("Refus · {}", reason)),
                }
            }
            "/access request-execution" => {
                self.pending_profile = None;
                self.pending_execution = true;
                self.say("DANGER · Autoriser un programme donne les droits du compte Windows, au-delà du dossier : lecture de secrets accessibles, création, écrasement, suppression, réseau et lancement de programmes peuvent en découler. Ce n’est pas une sandbox, ni un accès administrateur. Aucun retour arrière garanti.\nPermission temporaire de 15 minutes, non enregistrée. Chaque lancement demandera encore une approbation.\nPour confirmer cet élargissement, tapez /access confirm-execution ; /access revoke pour annuler.".into());
            }
            "/access confirm-execution" => {
                let result: Result<(), String> = (|| {
                    if !self.pending_execution { return Err("Demandez d’abord /access request-execution et lisez l’avertissement.".into()); }
                    if my_jarvis_platform::controlled::elevated()? { return Err("Relancez My Jarvis sans administrateur. L’élévation UAC n’est pas implémentée.".into()); }
                    let mut kernel = self.live.kernel.lock().unwrap_or_else(|p| p.into_inner());
                    if kernel.state() != my_jarvis_core::session::State::Admitted { return Err(ADMISSION_FIRST.into()); }
                    kernel.note(crate::now_ms(), "host.access.grant-intent", "session only; current-user execution; always ask").map_err(|e| format!("audit: {:?}", e))?;
                    self.live.host.lock().unwrap_or_else(|p| p.into_inner()).grant().map_err(str::to_string)
                })();
                // Kept on refusal for the same reason as the profile above: pair first, confirm again.
                match result {
                    Ok(()) => { self.pending_execution = false; self.say("Permissions PC · Exécution hors dossier AUTORISÉE pour cette session ; chaque commande demande confirmation.".into()); }
                    Err(reason) => self.say(format!("Refus · {}", reason)),
                }
            }
            "/access revoke" => {
                self.pending_execution = false;
                self.pending_profile = None;
                self.live.revoke_host();
                self.say("Permissions PC · Exécution révoquée, interruption demandée. Les effets déjà produits ne sont pas annulés. Les autres outils gardent leurs permissions ; /stop coupe la session.".into());
            }
            "/stop" => self.live.emergency(),
            "/help" => self.say("Système · Conversation : /help /clear /compact /context /quit\nAccès PC : /setup /access /toolsets /mode /permissions /folder\nAgents : /pair /agents /revoke-agent /tasks /status /recap /journal /dashboard /panels\nEnvoi : tapez, Entrée. ↑↓ historique · Tab compléter · ←→ défiler\nÉchap/Q retour conversation · Ctrl-C efface la ligne · Ctrl-X arrêt d’urgence · Ctrl-R révoquer\nApprobation : y oui · n non · t motif. Édition : ←→ curseur · Ctrl-W mot · Ctrl-A/E début/fin · Ctrl-K fin · Ctrl-U ligne. Messages en mémoire seulement ; historique des commandes en fichier local.".into()),
            "/status" => { let v = self.live.view(); let polled = self.chat.lock().unwrap_or_else(|p| p.into_inner()).polled; self.say(format!("Système · État : {} · agent : {} · agents admis : {} · tunnel : {} · budget restant : {} · chat interrogé : {} (pas une garantie de présence) · {}", v.state, v.agent.unwrap_or_else(|| "aucun".into()), self.live.agents.len(), v.tunnel, v.budget, polled, pairing_status_line(self.pending_pairing.as_deref()))); }
            "/folder" => self.say(format!("Dossier · {}", self.live.workspace)),
            "/agents" => {
                if self.live.agents.is_empty() {
                    self.say("Agents · aucun admis. L’agent démarre pair/begin ; le code s’affiche dans le panneau Session (/pair), jamais dans le chat.".into());
                } else {
                    let names = self.live.agents.iter().map(|n| format!("{} ({})", safe(n), agent_role(n))).collect::<Vec<_>>().join(" · ");
                    self.say(format!("Agents · {} admis (6 places) : {}", self.live.agents.len(), names));
                }
            }
            _ if text.starts_with("/revoke-agent ") => {
                let name = text.trim_start_matches("/revoke-agent ").trim();
                if name.is_empty() {
                    self.say("Agents · /revoke-agent <nom> — voir /agents pour les noms admis.".into());
                } else if self.live.revoke_agent(name) {
                    self.say(format!("Agents · {} révoqué ; les autres agents restent admis. /agents pour la liste.", safe(name)));
                } else {
                    self.say(format!("Agents · refus : aucun agent admis sous le nom {}. /agents pour la liste.", safe(name)));
                }
            }
            "/mode" => {
                let host = self.live.host.lock().unwrap_or_else(|p| p.into_inner()).status();
                self.say(format!("Système · {}", mode_summary(&host)));
            }
            "/context" => {
                let budget = self.live.view().budget;
                let host = self.live.host.lock().unwrap_or_else(|p| p.into_inner()).status();
                self.say(format!("Système · {}", context_summary(&self.lines, &budget, self.live.agents.len(), &mode_summary(&host))));
            }
            "/tasks" => {
                if self.live.feed.is_empty() {
                    self.say("Tâches · aucune action dans le journal de session pour l’instant.".into());
                } else {
                    let mut board = String::from("Tâches · dernières actions de la session :");
                    for row in self.live.feed.iter().rev().take(12).rev() {
                        board.push_str(&format!("\n{} {} · {}", task_state(&row.kind), safe(&row.kind), safe(&row.detail)));
                    }
                    self.say(board);
                }
            }
            "/toolsets" => {
                let lines: Vec<String> = my_jarvis_core::access::PRESET_NAMES.iter()
                    .map(|n| format!("{} : {}", n, my_jarvis_core::access::preset_rules(n).unwrap_or_default()))
                    .collect();
                self.say(format!("Toolsets · {}\nChaque preset est un profil supervisé abrégé. Activer : /access preset SECONDES <nom>, puis /access confirm-profile. /toolsets lui-même ne donne aucun droit.", lines.join("\n")));
            }
            "/compact" => {
                let total = self.lines.len();
                let mut compacted = summarize_history(&self.lines);
                let tail: Vec<String> = self.lines.iter().skip(self.lines.len().saturating_sub(24)).cloned().collect();
                self.lines.clear();
                self.lines.append(&mut compacted);
                self.lines.extend(tail);
                self.say(format!("Système · /compact : {} lignes résumées en tête, récentes conservées. Le journal de sécurité et /recap restent la référence.", total));
            }
            "/pair" => { self.panels = true; self.live.tab = Tab::Session; self.say("Système · L’agent doit démarrer pair/begin ; le code reste dans le panneau Session, jamais dans le chat.".into()); }
            "/permissions" => { self.panels = true; self.live.tab = Tab::Policy; self.live.selected = 0; }
            "/journal" | "/panels" => { self.panels = true; self.live.tab = Tab::Session; self.live.selected = 0; }
            "/clear" => { self.lines.clear(); self.say("Système · Affichage effacé ; journal de sécurité et messages en attente conservés.".into()); }
            "/quit" => self.live.done = true,
            _ if text.starts_with('/') => self.say("Erreur · Commande inconnue ; /help.".into()),
            _ => {
                if self.live.view().state != "admitted" {
                    self.say("Erreur · Agent non admis ou session suspendue : message non envoyé.".into()); return;
                }
                let sent = self.chat.lock().unwrap_or_else(|p| p.into_inner()).send(text.to_string());
                match sent {
                    Ok(id) => self.say(format!("Vous · {}\nSystème · Message #{} en attente de lecture via chat-v1 ; aucune réponse simulée.", text, id)),
                    Err(error) => self.say(format!("Erreur · {}", error)),
                }
            }
        }
    }
}
impl Panel for Conversation<'_> {
    fn frame(&self, size: Size, tick: u64) -> Frame {
        if self.live.typing.is_none() {
            if let Some(ask) = self.live.desk.head() {
                let (w, h) = (size.columns as usize, size.rows as usize);
                let mut f = Frame::new(w, h);
                if w < 48 || h < 12 { f.set(0, "Approbation suspendue : agrandir. Ctrl-X arrêt."); return f; }
                f.set(0, " APPROBATION PRIORITAIRE — Ctrl-X : arrêt d’urgence");
                let host = self.live.host.lock().unwrap_or_else(|p| p.into_inner()).status();
                f.set(1, &authority_banner(&host));
                let text = format!("{}\nDéclaration de l’agent : {}", ask.line(), ask.detail.as_deref().unwrap_or("aucune"));
                let rows: Vec<_> = text.lines().flat_map(|s| wrap(&safe(s), w - 2)).collect();
                let visible = h - 5;
                let start = self.approval_scroll.min(rows.len().saturating_sub(visible));
                for (i, row) in rows.iter().skip(start).take(visible).enumerate() { f.set(i + 2, &format!(" {}", row)); }
                f.rule(h - 3);
                f.set(h - 2, " y oui · n non · t motif · ↑↓ défiler · Ctrl-R révoquer");
                let waited_s = crate::now_ms().saturating_sub(ask.asked_ms) / 1000;
                f.set(h - 1, &format!(" lignes {}–{}/{} · attente {}s · brouillon conservé · Ctrl-X arrêt", start + 1, (start + visible).min(rows.len()), rows.len(), waited_s));
                return f;
            }
        }
        if self.dashboard && self.live.typing.is_none() {
            let (w, h) = (size.columns as usize, size.rows as usize);
            let mut f = Frame::new(w, h);
            if w < 48 || h < 12 { f.set(0, "Agrandir le terminal · Ctrl-X arrêt · Échap retour"); return f; }
            let (status, mission) = {
                let host = self.live.host.lock().unwrap_or_else(|p| p.into_inner());
                (host.status(), host.mission())
            }; // Release Host before view() inspects Kernel.
            let v = self.live.view();
            f.set(0, " MY-JARVIS · POSTE DE CONTRÔLE · Ctrl-X ARRÊT");
            f.set(1, &authority_banner(&status));
            f.set(2, &format!(" Agent {} · session {} · tunnel {} · agents {}", safe(v.agent.as_deref().unwrap_or("absent")), safe(&v.state), safe(&v.tunnel), self.live.agents.len()));
            f.set(3, &format!(" Règles exec={} observation={} saisie={}", status["rules"]["exec"], status["rules"]["observe"], status["rules"]["input"]));
            f.set(4, &format!(" Job {} · {} · code {}", status["job"]["id"], status["job"]["state"], status["job"]["code"]));
            f.set(5, " PREUVES DE SESSION · ✓ état relu / ? effet applicatif non vérifié");
            let events = mission["events"].as_array();
            if let Some(events) = events {
                let count = h.saturating_sub(9);
                for (i, event) in events.iter().skip(events.len().saturating_sub(count)).enumerate() {
                    f.set(6+i, &safe(&format!(" {} #{} {} · {}", if event["verified"] == true { "✓" } else { "?" }, event["sequence"], event["action"].as_str().unwrap_or("?"), event["state"].as_str().unwrap_or("?"))));
                }
            }
            f.set(h-2, &format!(" {} événements · {} anciens hors mémoire · aucun contenu privé ici", mission["total_events"], mission["dropped_events"]));
            f.set(h-1, " Échap retour · Ctrl-R révoquer · Ctrl-X ARRÊT · /recap après retour");
            return f;
        }
        if self.panels || self.live.typing.is_some() {
            let view = self.live.view();
            let mut f = my_jarvis_screen::render::render(&view, size, tick);
            let host = self.live.host.lock().unwrap_or_else(|p| p.into_inner()).status();
            f.set(1, &authority_banner(&host));
            if f.height() > 0 { let last = f.height() - 1; let old = f.line(last).to_string(); f.set(last, &format!("Q/Échap retour conversation · Ctrl-X ARRÊT | {}", old)); }
            return f;
        }
        let (w, h) = (size.columns as usize, size.rows as usize);
        let mut f = Frame::new(w, h);
        if w < 48 || h < 12 { f.set(0, "Agrandissez le terminal (48 × 12 minimum)."); return f; }
        let v = self.live.view();
        let host = self.live.host.lock().unwrap_or_else(|p| p.into_inner()).status();
        // Title line carries the whole session at a glance — state, agent, budget, roster, mode — with a
        // spinner only while work is actually in flight, so stillness and activity read differently.
        let busy = !host["job"].is_null() || self.pending_pairing.is_some();
        f.set(0, &format!("\x1b[38;5;173m My Jarvis\x1b[0m  {} · {} · budget {} · agents {} · {}{}", safe(&v.state), safe(v.agent.as_deref().unwrap_or("en attente d’agent")), safe(&v.budget), self.live.agents.len(), mode_short(&host), if busy { format!(" {}", spinner(tick)) } else { String::new() }));
        f.set(1, &format!(" {} · tunnel {}", safe(&v.workspace), safe(&v.tunnel)));
        f.set(2, &authority_banner(&host));
        let rows: Vec<_> = self.lines.iter().flat_map(|line| wrap(line, w.saturating_sub(2))).collect();
        let count = h - 9;
        let end = rows.len().saturating_sub(self.scroll.min(rows.len().saturating_sub(count)));
        let start = end.saturating_sub(count);
        for (i, line) in rows[start..end].iter().enumerate() { f.set(i + 3, &format!(" {}", line)); }
        let status = if let Some(ask) = v.ask { format!("APPROBATION · {} · y oui / n non / t motif", safe(&ask.line())) }
            else if let Some(busy) = v.busy { format!("En cours · {}", safe(&busy)) }
            else if let Some(name) = &self.pending_pairing { pairing_banner(name) }
            else { format!("{} · {}", safe(&v.state), safe(&v.hint)) };
        f.set(h - 6, &status);
        f.rule(h - 5);
        // Keep the cursor visible, measured in terminal cells: shift the window right until the cursor is
        // on screen, then draw it as a block over the character it stands on (or at the end of the line).
        let full = &self.editor.input;
        let cursor = self.editor.cursor.min(full.len());
        let mut start = 0;
        while start < cursor && cells::width(&full[start..cursor]) >= w.saturating_sub(6) {
            start += full[start..].chars().next().map(char::len_utf8).unwrap_or(1);
        }
        let (before, after) = (&full[start..cursor], &full[cursor..]);
        let waiting = self.live.desk.head().is_some();
        if waiting { f.set(h - 4, " Approbation : saisie suspendue, brouillon conservé."); }
        else { f.set(h - 4, &format!(" ❯ {}█{}", safe(before), safe(after))); }
        f.rule(h - 3);
        f.set(h - 2, if waiting { " y accepter · n refuser · t motiver le refus" }
            else { " /help · Tab compléter · ↑↓ historique · ←→ défiler" });
        f.set(h - 1, " Échap panneaux · Ctrl-X ARRÊT · Ctrl-R révoquer · chat-v1 requis");
        f
    }
    fn key(&mut self, key: Key) {
        if key == Key::Emergency { self.live.emergency(); return; }
        if key == Key::RevokeHost { self.setup = None; self.pending_profile = None; self.pending_execution = false; self.live.revoke_host(); return; }
        // A pending approval is a modal interaction, never a character in the message draft.
        if self.live.typing.is_some() { self.live.key(key); return; }
        if self.live.desk.head().is_some() {
            match key {
                Key::Down | Key::Left => self.approval_scroll = self.approval_scroll.saturating_add(1),
                Key::Up | Key::Right => self.approval_scroll = self.approval_scroll.saturating_sub(1),
                Key::Character('y' | 'n' | 't') => self.live.key(key),
                _ => {}
            }
            return;
        }
        // Overlays close one level at a time back to the conversation (`Q`, `Échap`, `Ctrl-C` alike). They used
        // to forward `Q`/`Ctrl-C` to the panel below, whose reading of both is "quit the app" — tunnel and
        // pairing dropped for a navigation key. The conversation stays the home view, like a chat should.
        if self.dashboard {
            match key {
                Key::Escape | Key::Enter | Key::Interrupt | Key::Character('q') => self.close_panel_level(),
                _ => {}
            }
            return;
        }
        if self.panels {
            match key {
                Key::Escape | Key::Interrupt | Key::Character('q') => self.close_panel_level(),
                _ => self.live.key(key),
            }
            return;
        }
        // Ctrl-C here is a terminal habit, not a door: it clears the draft. `Échap` opens the panels overlay.
        if key == Key::Interrupt { self.editor.clear(); return; }
        match key {
            Key::Character(c) if !c.is_control() && self.editor.input.len() + c.len_utf8() <= TEXT_LIMIT => { self.editor.cycle = None; self.editor.insert(c); }
            Key::Backspace => { self.editor.cycle = None; self.editor.backspace(); }
            Key::Delete => { self.editor.cycle = None; self.editor.delete(); }
            Key::Home => self.editor.home(),
            Key::End => self.editor.end(),
            Key::KillToEnd => { self.editor.cycle = None; self.editor.kill_to_end(); }
            Key::ClearLine => self.editor.clear_line(),
            Key::WordBackspace => { self.editor.cycle = None; self.editor.delete_word(); },
            Key::Up => self.editor.previous(), Key::Down => self.editor.next(),
            Key::Tab => self.editor.complete(),
            // Arrows edit the draft while there is one; on an empty draft they keep their older job of
            // scrolling the conversation, so neither habit has to be unlearned.
            Key::Left => if self.editor.input.is_empty() { self.scroll = self.scroll.saturating_add(5); } else { self.editor.left(); },
            Key::Right => if self.editor.input.is_empty() { self.scroll = self.scroll.saturating_sub(5); } else { self.editor.right(); },
            Key::Escape => { self.panels = true; }
            Key::Enter => { let text = self.editor.submit(); self.live.save_editor_history(&self.editor.history); self.execute(text); }
            _ => {}
        }
    }
    fn tick(&mut self) {
        self.live.tick();
        let ask_id = self.live.desk.head().map(|a| a.id);
        if self.approval_id != ask_id { self.approval_scroll = 0; self.approval_id = ask_id; }
        // `Live` puts pairing lifecycle lines (including the code itself) on its printed-mode output queue. The
        // conversation never drained that queue, so an asking agent was invisible here and its hint aged away in
        // seconds. Surface only the lifecycle — name and refusal reason, never the code, which stays in the
        // Session panel — and expire a pending ask on the same clock the desk uses. Draining also keeps the
        // printed-mode queue from growing without bound for the life of the window.
        for line in self.live.take_output() {
            match pairing_line(&line) {
                Some(PairingLine::Asking(name)) => {
                    if self.pending_pairing.as_deref() != Some(name.as_str()) {
                        self.pending_pairing = Some(name.clone());
                        self.pending_since_ms = crate::now_ms();
                        self.say(format!("Système · Demande d'appairage de {} — le code est dans le panneau Session (/pair), jamais dans le chat. Aucun agent admis tant que la preuve n'est pas faite.", safe(&name)));
                    }
                }
                Some(PairingLine::Refused(name, reason)) => self.say(format!("Système · Appairage de {} refusé ({}) — la demande reste en attente dans le panneau Session.", safe(&name), safe(&reason))),
                Some(PairingLine::Paired(name)) => {
                    self.pending_pairing = None;
                    self.pending_since_ms = 0;
                    self.say(format!("Système · {} admis (session active).", safe(&name)));
                }
                None => {}
            }
        }
        if self.live.agent_name.is_some() {
            self.pending_pairing = None;
            self.pending_since_ms = 0;
        } else if let Some(was) = self.pending_pairing.clone() {
            if pairing_expired(self.pending_since_ms, crate::now_ms()) {
                self.pending_pairing = None;
                self.pending_since_ms = 0;
                self.live.code = None;
                self.say(format!("Système · Demande d'appairage de {} expirée — relancez pair/begin côté agent.", safe(&was)));
            } else if self.live.code.is_none() {
                self.pending_pairing = None;
                self.pending_since_ms = 0;
                self.say(format!("Système · Demande d'appairage de {} terminée (annulée ou révoquée) ; aucun agent admis.", safe(&was)));
            }
        }
        let incoming = self.chat.lock().unwrap_or_else(|p| p.into_inner()).drain();
        for (from, text) in incoming { self.say(format!("{} · {}", from, text)); }
        let current: Vec<_> = self.live.feed.iter().map(|f| (f.at.clone(), f.kind.clone(), f.detail.clone())).collect();
        for row in &current {
            if !self.seen_feed.contains(row) { self.say(format!("Action · {} · {} · {}", row.0, row.1, row.2)); }
        }
        self.seen_feed = current;
        let host = self.live.host.lock().unwrap_or_else(|p| p.into_inner()).status();
        if !host["job"].is_null() {
            let job = &host["job"];
            let summary = format!("job={} état={} code={} annulé={} délai={} audit={}", job["id"], job["state"], job["code"], job["cancelled"], job["timed_out"], job["audit_completion"]);
            if summary != self.seen_host_job {
                self.say(format!("Exécution PC · {} · sorties disponibles par host status (non journalisées)", summary));
                self.seen_host_job = summary;
            }
        }
    }
    fn done(&self) -> bool { self.live.done }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn history_draft_completion_unicode() {
        let mut e = Editor::default();
        e.input = "/sta".into(); e.complete(); assert_eq!(e.input, "/status");
        assert_eq!(e.submit(), "/status");
        e.input = "écriture".into(); e.previous(); assert_eq!(e.input, "/status");
        e.next(); assert_eq!(e.input, "écriture"); e.input.pop(); assert_eq!(e.input, "écritur");
        assert_eq!(safe("a\x1b\r"), "a  ");
        for row in wrap("été 🦀 漢字", 4) { assert!(cells::width(&row) <= 4); }
    }

    #[test]
    fn pairing_lines_never_surface_the_code() {
        let asking = pairing_line("pairing: Agent Arena is asking. the code is PSA553F2RZV5");
        assert_eq!(asking, Some(PairingLine::Asking("Agent Arena".to_string())));
        // Neither the banner nor the status line may carry the code the line was parsed from.
        assert!(!pairing_banner("Agent Arena").contains("PSA553F2RZV5"));
        assert!(pairing_banner("Agent Arena").contains("/pair"));
        assert!(!pairing_status_line(Some("Agent Arena")).contains("PSA553F2RZV5"));
        assert!(pairing_status_line(Some("Agent Arena")).contains("Agent Arena"));
        assert!(pairing_status_line(None).contains("aucune demande"));
        assert_eq!(
            pairing_line("pairing: laptop was refused (px1.pair.cooldown)"),
            Some(PairingLine::Refused("laptop".to_string(), "px1.pair.cooldown".to_string()))
        );
        assert_eq!(
            pairing_line("paired: laptop"),
            Some(PairingLine::Paired("laptop".to_string()))
        );
        // Everything else on the printed-mode queue stays off the chat, code-shaped or not.
        assert_eq!(pairing_line("pairing: sound off"), None);
        assert_eq!(pairing_line("session: admitted"), None);
        assert_eq!(pairing_line("handoff: the note is below"), None);
        assert_eq!(pairing_line("tunnel: https://example.invalid"), None);
    }

    #[test]
    fn access_grants_and_setup_words_say_what_happens_next() {
        use my_jarvis_core::access::{Capability, Profile, Rule};
        let full = parse_access_grant(&["/access", "full", "900"]).unwrap();
        assert_eq!(full.profile, Profile::Full);
        assert_eq!(full.rule(Capability::Execute), Rule::Auto);
        // Supervised rules may arrive as several words; defaults ask for exec/observe/input and deny files.
        let supervised = parse_access_grant(&["/access", "supervised", "900", "exec=ask", "observe=auto"]).unwrap();
        assert_eq!(supervised.rule(Capability::Observe), Rule::Auto);
        assert_eq!(supervised.rule(Capability::Files), Rule::Deny);
        let defaulted = parse_access_grant(&["/access", "supervised", "900"]).unwrap();
        assert_eq!(defaulted.rule(Capability::Input), Rule::Ask);
        // The bracketed spelling from the /access help text, typed as one word or split by spaces, parses too.
        let bracketed = parse_access_grant(&["/access", "supervised", "900", "[exec=ask,", "observe=auto]"]).unwrap();
        assert_eq!(bracketed.rule(Capability::Observe), Rule::Auto);
        let bracketed_one = parse_access_grant(&["/access", "supervised", "900", "[exec=deny,input=ask]"]).unwrap();
        assert_eq!(bracketed_one.rule(Capability::Execute), Rule::Deny);
        assert!(parse_access_grant(&["/access", "full"]).unwrap_err().contains("durée"));
        assert!(parse_access_grant(&["/access", "full", "900", "exec=auto"]).unwrap_err().contains("aucune règle"));
        assert!(parse_access_grant(&["/access", "supervised", "900", "exec=ask,exec=auto"]).unwrap_err().contains("double"));
        // The refusal that cost a prepared profile its duration now names the order and promises it is kept.
        assert!(ADMISSION_FIRST.contains("/pair"));
        assert!(ADMISSION_FIRST.contains("conservée"));
        // Pairing is presented before choosing a profile, as a pause of the wizard rather than a cancellation.
        let welcome = setup_welcome("C:\\Mods", None);
        assert!(welcome.find("/pair").unwrap() < welcome.find("1, 2 ou 3").unwrap());
        assert!(welcome.contains("ne s'activent qu'après l'admission"));
        assert!(folder_setup_done(None).contains("/pair"));
        assert!(folder_setup_done(Some("Agent Arena")).contains("Agent Arena"));
    }

    #[test]
    fn back_keys_close_one_level_never_the_session() {
        // A note open in the panels closes first, then the dashboard, then the panels — the conversation itself
        // is never a "level" a back key can close, because there is nowhere further to go and no reason to drop
        // the tunnel getting there.
        assert_eq!(panel_close_level(true, true, true), Some(PanelClose::Note));
        assert_eq!(panel_close_level(false, true, true), Some(PanelClose::Dashboard));
        assert_eq!(panel_close_level(false, true, false), Some(PanelClose::Panels));
        assert_eq!(panel_close_level(false, false, false), None);
        // Ctrl-C clears the draft and keeps the history: a terminal habit, not a disconnect.
        let mut e = Editor::default();
        e.input = "/sta".into();
        e.complete();
        assert_eq!(e.submit(), "/status");
        e.input = "brouillon".into();
        e.previous();
        assert_eq!(e.input, "/status");
        e.clear();
        assert_eq!(e.input, "");
        e.previous();
        assert_eq!(e.input, "/status");
    }

    #[test]
    fn compact_and_context_survive_without_inventing_facts() {
        let lines: Vec<String> = [
            "Vous · /status",
            "Action · 21:00 · read.done · crates/app/src/live.rs",
            "Refus · durée requise : 1 seconde à 4 heures",
            "Agent · vu crates/core/src/access.rs et crates/app/src/live.rs",
            "Vous · /status",
            "Erreur · commande inconnue",
        ].iter().map(|s| s.to_string()).collect();
        let summary = summarize_history(&lines);
        let joined = summary.join("\n");
        assert!(joined.contains("/status"), "{joined}");
        assert!(joined.contains("crates/app/src/live.rs"), "{joined}");
        assert!(joined.contains("crates/core/src/access.rs"), "{joined}");
        assert!(joined.contains("Refus · durée requise"), "{joined}");
        assert!(joined.contains("refus/erreurs (2)"), "{joined}");
        // Duplicates collapse: /status and the live.rs path appear once each in the summary.
        assert_eq!(joined.matches("/status").count(), 1, "{joined}");
        assert_eq!(joined.matches("live.rs").count(), 1, "{joined}");
        // Full-auto shouts in the banner; a folder lease stays quiet. Both name the remaining seconds.
        let full = serde_json::json!({"profile":"full","remaining_seconds":900,"privilege":"standard-user","rules":{"exec":"auto","observe":"auto","input":"auto"}});
        let banner = authority_banner(&full);
        assert!(banner.contains("FULL AUTO"), "{banner}");
        assert!(banner.contains("Ctrl-R"), "{banner}");
        let folder = serde_json::json!({"profile":"folder","remaining_seconds":0,"privilege":"standard-user","rules":{"exec":"deny","observe":"deny","input":"deny"}});
        assert!(!authority_banner(&folder).contains("FULL AUTO"));
        // /mode speaks ladder words; /context counts what is actually held.
        let mode = mode_summary(&full);
        assert!(mode.contains("full auto"), "{mode}");
        assert!(mode.contains("exec=auto"), "{mode}");
        let context = context_summary(&lines, "487", 2, &mode);
        assert!(context.contains("6 lignes"), "{context}");
        assert!(context.contains("budget restant 487"), "{context}");
        assert!(context.contains("agents 2"), "{context}");
    }

    #[test]
    fn tab_cycles_matches_and_header_helpers_stay_honest() {
        // "/s" matches /setup, /status and /stop: Tab walks all three, then wraps, like a palette.
        let mut e = Editor::default();
        e.input = "/s".into();
        e.complete();
        let first = e.input.clone();
        assert!(["/setup", "/status", "/stop"].contains(&first.as_str()), "{first}");
        e.complete();
        let second = e.input.clone();
        assert_ne!(second, first);
        e.complete();
        let third = e.input.clone();
        assert!(third != first && third != second, "{third}");
        e.complete();
        assert_eq!(e.input, first, "the cycle wraps after every match");
        // Submitting breaks the cycle: the next Tab starts from an empty input, not mid-cycle.
        e.submit();
        e.complete();
        assert_eq!(e.input, COMMANDS[0], "a fresh cycle starts at the first command");
        // Clearing the draft breaks it too (Ctrl-C), and a typed character does as well.
        e.input = "/s".into();
        e.complete();
        e.clear();
        assert!(e.cycle.is_none());
        e.input = "/s".into();
        e.complete();
        e.cycle = None; // what the Character arm does before pushing the next letter
        e.input.push('x');
        e.complete();
        assert_eq!(e.input, "/setupx", "no match for the extended prefix: input kept, cycle dropped");
        assert!(e.cycle.is_none());
        // Header helpers: exact short modes per profile, spinner frames advance and wrap.
        let full = serde_json::json!({"profile": "full"});
        assert_eq!(mode_short(&full), "FULL AUTO");
        assert_eq!(mode_short(&serde_json::json!({"profile": "supervised"})), "SUPERVISÉ");
        assert_eq!(mode_short(&serde_json::json!({"profile": "folder"})), "DOSSIER");
        assert_eq!(mode_short(&serde_json::json!({})), "DOSSIER");
        assert_ne!(spinner(0), spinner(1));
        assert_eq!(spinner(10), spinner(0));
        assert_eq!(spinner(23), spinner(3));
    }

    #[test]
    fn cursor_edits_where_it_stands() {
        let mut e = Editor::default();
        for c in "héllo".chars() { e.insert(c); }
        assert_eq!(e.input, "héllo");
        assert_eq!(e.cursor, e.input.len());
        e.left(); e.left();
        e.insert('X');
        assert_eq!(e.input, "hélXlo");
        e.backspace();
        assert_eq!(e.input, "héllo");
        e.delete();
        assert_eq!(e.input, "hélo");
        e.home();
        assert_eq!(e.cursor, 0);
        e.delete();
        assert_eq!(e.input, "élo");
        e.end();
        e.kill_to_end();
        assert_eq!(e.input, "élo", "killing at the end removes nothing");
        e.home();
        e.right();
        e.kill_to_end();
        assert_eq!(e.input, "é");
        // Boundaries are no-ops, never panics, even on multi-byte text.
        e.home(); e.backspace(); e.left();
        assert_eq!(e.input, "é");
        e.end(); e.delete(); e.right();
        assert_eq!(e.input, "é");
        // History recall parks the cursor at the end; submitting resets it; Ctrl-U keeps the recall position.
        e.input = "brouillon".into(); e.cursor = e.input.len();
        assert_eq!(e.submit(), "brouillon");
        assert_eq!(e.cursor, 0);
        e.previous();
        assert_eq!(e.input, "brouillon");
        assert_eq!(e.cursor, e.input.len());
        e.clear_line();
        assert_eq!(e.input, "");
        assert_eq!(e.cursor, 0);
        e.next();
        assert_eq!(e.input, "", "still at the newest position: the draft Ctrl-U erased was empty anyway");
    }

    #[test]
    fn tasks_roles_and_presets_read_the_way_they_will_be_typed() {
        // Task board marks: done, in flight, refused — the journal kinds a person can audit.
        assert_eq!(task_state("read.done"), "✓ fait");
        assert_eq!(task_state("fs.write.done"), "✓ fait");
        assert_eq!(task_state("host.access.grant-intent"), "● en cours");
        assert_eq!(task_state("fs.delete.intent"), "● en cours");
        assert_eq!(task_state("pairing.refused"), "✕ refus");
        assert_eq!(task_state("session.emergency"), "•");
        // Roles come from the name the agent chose at pairing, by convention only.
        assert_eq!(agent_role("coord-arena"), "coordinateur");
        assert_eq!(agent_role("WORKER-2"), "exécutant");
        assert_eq!(agent_role("Agent Arena"), "agent");
        // Presets parse like supervised grants and expand to their named rules.
        use my_jarvis_core::access::{Capability, Profile, Rule};
        let coding = parse_access_grant(&["/access", "preset", "900", "coding"]).unwrap();
        assert_eq!(coding.profile, Profile::Supervised);
        assert_eq!(coding.rule(Capability::Observe), Rule::Auto);
        assert_eq!(coding.rule(Capability::Execute), Rule::Ask);
        let lecture = parse_access_grant(&["/access", "preset", "60", "lecture"]).unwrap();
        assert_eq!(lecture.rule(Capability::Execute), Rule::Deny);
        assert!(parse_access_grant(&["/access", "preset", "900", "nope"]).unwrap_err().contains("preset"));
        assert!(parse_access_grant(&["/access", "preset", "900"]).unwrap_err().contains("/toolsets"));
    }

    #[test]
    fn delete_word_rubs_out_the_word_behind_the_cursor() {
        let mut e = Editor::default();
        e.input = "ls crates/app".into();
        e.cursor = e.input.len();
        e.delete_word();
        assert_eq!(e.input, "ls ");
        e.delete_word();
        assert_eq!(e.input, "", "spaces first, then the word");
        // Mid-line, only what is behind the cursor goes.
        e.input = "ab cd ef".into();
        e.cursor = 3;
        e.delete_word();
        assert_eq!(e.input, "cd ef");
        assert_eq!(e.cursor, 0);
        // At the start it is a no-op.
        e.delete_word();
        assert_eq!(e.input, "cd ef");
    }

    #[test]
    fn pairing_expiry_uses_the_desk_ttl() {
        let since = 1_700_000_000_000u64;
        assert!(!pairing_expired(since, since + 300_000));
        assert!(pairing_expired(since, since + 300_001));
        assert!(!pairing_expired(0, since + 999_999_999));
    }
}
