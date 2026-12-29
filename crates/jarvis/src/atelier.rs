//! Les commandes de l'Atelier : une couche mince, sans etat, au-dessus du moteur.
//!
//! Toutes ces commandes sont **pures** : on leur donne du texte et un instant, elles rendent une
//! structure. Aucune n'ecrit sur le disque ni dans la base. C'est deliberé : le moteur doit pouvoir
//! etre essaye depuis l'interface (« voila ce que je propose ») avant de produire le moindre effet.
//! L'ecriture reste dans `commands.rs`, la ou elle est deja auditee.

use crate::{agenda, autoplan, capture, dictation, notes_graph};
use serde_json::{json, Value};

fn events_from(values: &[Value]) -> Vec<agenda::Event> {
    values
        .iter()
        .filter_map(|value| serde_json::from_value::<agenda::Event>(value.clone()).ok())
        .collect()
}

fn notes_from(values: &[Value]) -> Vec<notes_graph::NoteInput> {
    values
        .iter()
        .filter_map(|value| {
            Some(notes_graph::NoteInput {
                id: value.get("id")?.as_str()?.to_string(),
                title: value.get("title").and_then(Value::as_str).unwrap_or("").to_string(),
                body: value.get("body").and_then(Value::as_str).unwrap_or("").to_string(),
            })
        })
        .collect()
}

/// Le plan, les taches, les etiquettes, les liens et les durees d'une note.
#[tauri::command]
pub fn atelier_parse_note(id: String, body: String) -> Value {
    let parsed = notes_graph::parse(&id, &body);
    json!(parsed)
}

/// La carte : noeuds, aretes, groupes, disposition, trous et suggestions.
#[tauri::command]
pub fn atelier_graph(notes: Vec<Value>) -> Value {
    let inputs = notes_from(&notes);
    let graph = notes_graph::build_graph(&inputs);
    let clusters = notes_graph::clusters(&graph);
    let placed = notes_graph::radial_layout(&graph, 1000.0, 620.0);
    let ideas = notes_graph::suggestions(&graph, 20);
    let orphans = notes_graph::orphans(&graph);
    let orphan_nodes: Vec<Value> = orphans.iter().map(|id| json!(id)).collect();
    json!({
        "nodes": graph.nodes,
        "edges": graph.edges,
        "clusters": clusters,
        "placed": placed,
        "suggestions": ideas,
        "orphans": orphan_nodes,
        "broken": graph.nodes.iter().filter(|node| node.kind == "vide").count(),
    })
}

/// Ce que la note demande de faire : rendez-vous, rappels, taches, projets, liens casses.
#[tauri::command]
pub fn atelier_plan(note_id: String, body: String, now: i64, offset_minutes: i64) -> Value {
    let parsed = notes_graph::parse(&note_id, &body);
    let plan = autoplan::plan_note(&parsed, &note_id, now, offset_minutes);
    json!(plan)
}

/// La saisie en une ligne, interpretee.
#[tauri::command]
pub fn atelier_capture(text: String, now: i64, offset_minutes: i64) -> Value {
    let parsed = capture::parse(&text, now, offset_minutes);
    let rebuilt = capture::format(&parsed);
    json!({
        "capture": parsed,
        "format": rebuilt,
        "due_label": parsed.due_label,
    })
}

/// Une dictee : segments horodates en Markdown propre, avec taches et intentions.
#[tauri::command]
pub fn atelier_dictation(segments: Vec<Value>, now: i64, offset_minutes: i64) -> Value {
    let parsed: Vec<dictation::Segment> = segments
        .iter()
        .filter_map(|value| serde_json::from_value(value.clone()).ok())
        .collect();
    let result = dictation::transcribe(&parsed, dictation::Settings::default());
    // Les dates dites a l'oral sont resolues ici, contre l'horloge reelle : la dictee reste
    // testable en pur, et l'application lui donne le « maintenant » qui compte.
    let spoken = capture::parse(&result.prose, now, offset_minutes);
    json!({
        "dictation": result,
        "summary": dictation::summary(&result),
        "due": spoken.due,
        "due_label": spoken.due_label,
        "tags": spoken.tags,
        "project": spoken.project,
    })
}

/// La semaine : occurrences, conflits, creneaux libres, colonnes de mise en page.
#[tauri::command]
pub fn atelier_week(events: Vec<Value>, anchor: i64, offset_minutes: i64) -> Value {
    let parsed = events_from(&events);
    let (from, to) = agenda::week_window(anchor, offset_minutes);
    let occurrences = agenda::expand_all(&parsed, from, to, offset_minutes);
    let slots = agenda::free_slots(&occurrences, from, to, offset_minutes, 8 * 60, 20 * 60, 30);
    let conflicts = agenda::conflicts(&occurrences);
    let days: Vec<Value> = (0..7)
        .map(|index| {
            let day = agenda::day_of(from, offset_minutes) + index;
            json!({
                "day": day,
                "items": agenda::layout_day(&occurrences, day, offset_minutes),
            })
        })
        .collect();
    let reminders = agenda::reminders(&occurrences, from, to);
    json!({
        "from": from,
        "to": to,
        "occurrences": occurrences,
        "conflicts": conflicts,
        "slots": slots,
        "days": days,
        "reminders": reminders,
    })
}

/// Un export iCalendar de la fenetre demandee.
#[tauri::command]
pub fn atelier_ics(events: Vec<Value>, from: i64, to: i64, offset_minutes: i64) -> String {
    let parsed = events_from(&events);
    let occurrences = agenda::expand_all(&parsed, from, to, offset_minutes);
    agenda::to_ics(&occurrences)
}
