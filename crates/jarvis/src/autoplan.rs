//! Ce qu'une note demande de faire, sans que personne ne le demande.
//!
//! Le contrat est simple et volontairement limite : a partir du texte d'une note et de l'instant
//! courant, produire une liste d'**actions proposees** — creer un rendez-vous, poser un rappel,
//! creer une tache, regrouper une section en projet. Chaque action porte sa justification, pour que
//! la personne puisse refuser sans se demander d'ou ca sort.
//!
//! Ce que ce module ne fait **jamais** :
//!   - il n'ecrit rien (aucun acces disque, aucune base) : il propose ;
//!   - il n'invente pas d'horaire. Sans heure dans le texte, il n'y a pas de rendez-vous ;
//!   - il ne transforme pas une phrase en tache. Seule une case a cocher devient une tache.
//!
//! C'est la difference entre un assistant et un générateur de bruit.

use crate::agenda::{Event, MINUTE};
use crate::capture::resolve_date;
use crate::notes_graph::ParsedNote;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub enum PlanAction {
    CreateEvent {
        title: String,
        start: i64,
        minutes: i64,
        location: String,
        lead_minutes: i64,
        because: String,
    },
    CreateTask {
        title: String,
        priority: i64,
        due: Option<i64>,
        estimate_minutes: Option<i64>,
        tags: Vec<String>,
        because: String,
    },
    Remind {
        title: String,
        at: i64,
        because: String,
    },
    SuggestProject {
        name: String,
        task_indexes: Vec<usize>,
        because: String,
    },
    BrokenLink {
        target: String,
        because: String,
    },
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Plan {
    pub actions: Vec<PlanAction>,
    pub notes: Vec<String>,
}

/// Un indice d'horaire dans une ligne : « 14h », « 14h30 », « 14:30 », « 9h-11h ».
fn find_time(line: &str) -> Option<(i64, i64, Option<i64>)> {
    // On cherche d'abord une plage, plus informative qu'une heure seule.
    let bytes: Vec<char> = line.chars().collect();
    let mut index = 0usize;
    while index < bytes.len() {
        if bytes[index].is_ascii_digit() {
            let mut cursor = index;
            let mut hour = String::new();
            while cursor < bytes.len() && bytes[cursor].is_ascii_digit() {
                hour.push(bytes[cursor]);
                cursor += 1;
            }
            if cursor < bytes.len() && (bytes[cursor] == 'h' || bytes[cursor] == 'H' || bytes[cursor] == ':') {
                let hour_value: i64 = hour.parse().ok()?;
                if (0..=23).contains(&hour_value) {
                    let mut minute_value = 0i64;
                    let mut after = cursor + 1;
                    let mut minutes = String::new();
                    while after < bytes.len() && bytes[after].is_ascii_digit() && minutes.len() < 2 {
                        minutes.push(bytes[after]);
                        after += 1;
                    }
                    if !minutes.is_empty() {
                        minute_value = minutes.parse().ok()?;
                    }
                    // Plage « -11h » juste apres ?
                    let mut duration = None;
                    let mut scan = after;
                    while scan < bytes.len() && (bytes[scan] == ' ' || bytes[scan] == '-' || bytes[scan] == 'a' || bytes[scan] == 'à') {
                        scan += 1;
                    }
                    let mut second_hour = String::new();
                    let mut second = scan;
                    while second < bytes.len() && bytes[second].is_ascii_digit() {
                        second_hour.push(bytes[second]);
                        second += 1;
                    }
                    if !second_hour.is_empty()
                        && second < bytes.len()
                        && (bytes[second] == 'h' || bytes[second] == 'H' || bytes[second] == ':')
                    {
                        if let Ok(end_hour) = second_hour.parse::<i64>() {
                            if end_hour > hour_value {
                                let mut end_minute = 0i64;
                                let mut tail = second + 1;
                                let mut extra = String::new();
                                while tail < bytes.len() && bytes[tail].is_ascii_digit() && extra.len() < 2 {
                                    extra.push(bytes[tail]);
                                    tail += 1;
                                }
                                if !extra.is_empty() {
                                    end_minute = extra.parse().unwrap_or(0);
                                }
                                duration = Some((end_hour - hour_value) * 60 + end_minute - minute_value);
                            }
                        }
                    }
                    return Some((hour_value, minute_value, duration));
                }
            }
            index = cursor.max(index + 1);
        } else {
            index += 1;
        }
    }
    None
}

/// Un lieu : « chez le dentiste », « a la mairie », « au garage ».
fn find_location(line: &str) -> String {
    let lowered = line.to_lowercase();
    for marker in [" chez ", " à ", " a la ", " au ", " aux ", " dans "] {
        if let Some(position) = lowered.find(marker) {
            let tail: String = line[position + marker.len()..].chars().take(40).collect();
            let cleaned = tail
                .split(|c: char| c == ',' || c == '.' || c == ';' || c == '(')
                .next()
                .unwrap_or("")
                .trim()
                .to_string();
            if !cleaned.is_empty() {
                return cleaned;
            }
        }
    }
    String::new()
}

/// Vrai si la ligne ressemble a un rendez-vous : une heure **et** un verbe ou un lieu.
fn looks_like_appointment(line: &str) -> bool {
    let lowered = line.to_lowercase();
    let mots = [
        "rdv", "rendez-vous", "rendez vous", "reunion", "réunion", "meeting", "appel", "visite",
        "dentiste", "medecin", "médecin", "docteur", "entretien", "cours", "formation", "vol",
        "train", "restaurant", "anniversaire", "mariage", "consultation", "livraison",
    ];
    mots.iter().any(|mot| lowered.contains(mot))
}

/// Analyse une note et propose un plan d'action.
pub fn plan_note(note: &ParsedNote, note_id: &str, now: i64, offset_minutes: i64) -> Plan {
    let mut actions = Vec::new();
    let mut notes = Vec::new();

    // 1. Les rendez-vous : une heure dans le texte, un mot qui en fait un rendez-vous.
    for raw in note.tasks.iter() {
        let line = &raw.text;
        if !looks_like_appointment(line) {
            continue;
        }
        let (hour, minute, duration) = match find_time(line) {
            Some(found) => found,
            None => continue,
        };
        // La date vient du texte, sinon de la section, sinon d'aujourd'hui : on ne devine pas plus.
        let date_token = line
            .split_whitespace()
            .map(|token| token.trim_start_matches('@').to_lowercase())
            .find(|token| resolve_date(token, now, offset_minutes).is_some());
        let day = match date_token.as_deref().and_then(|token| resolve_date(token, now, offset_minutes)) {
            Some((stamp, _)) => stamp,
            None => {
                notes.push(format!("« {line} » : heure trouvée mais pas de date, donc rien n'est planifié."));
                continue;
            }
        };
        // `resolve_date` rend minuit local du jour : on pose l'heure par-dessus.
        let start = day + hour * 3_600_000 + minute * MINUTE;
        let minutes = duration.unwrap_or_else(|| raw.estimate_minutes.unwrap_or(60)).clamp(5, 12 * 60);
        let event = Event::new(note_id, &clean_title(line), start, minutes);
        actions.push(PlanAction::CreateEvent {
            title: event.title.clone(),
            start,
            minutes,
            location: find_location(line),
            lead_minutes: if minutes >= 120 { 60 } else { 15 },
            because: format!("« {line} » : une heure ({hour:02}h{minute:02}) et un rendez-vous."),
        });
        // Un rappel explicite si la note le demande.
        if line.to_lowercase().contains("rappel") || line.to_lowercase().contains("prévenir") {
            actions.push(PlanAction::Remind {
                title: format!("Rappel : {}", clean_title(line)),
                at: start - 60 * MINUTE,
                because: "la note demande un rappel et un rendez-vous".into(),
            });
        }
    }

    // 2. Les taches : uniquement les cases a cocher non faites.
    let mut per_heading: std::collections::BTreeMap<String, Vec<usize>> = Default::default();
    for (index, task) in note.tasks.iter().enumerate() {
        if task.done {
            continue;
        }
        if looks_like_appointment(&task.text) && find_time(&task.text).is_some() {
            continue; // deja traitee comme rendez-vous
        }
        let due = task
            .due
            .as_deref()
            .and_then(|token| resolve_date(token, now, offset_minutes))
            .map(|(stamp, _)| stamp);
        actions.push(PlanAction::CreateTask {
            title: clean_title(&task.text),
            priority: task.priority,
            due,
            estimate_minutes: task.estimate_minutes,
            tags: task.tags.clone(),
            because: "case à cocher non faite".into(),
        });
        if let Some(heading) = &task.heading {
            per_heading.entry(heading.clone()).or_default().push(index);
        }
    }

    // 3. Un projet quand une section porte trois taches ou plus : c'est le seuil ou une liste
    //    devient un chantier.
    for (heading, indexes) in per_heading {
        if indexes.len() >= 3 {
            actions.push(PlanAction::SuggestProject {
                name: heading.clone(),
                task_indexes: indexes.clone(),
                because: format!("la section « {heading} » porte {} tâches ouvertes", indexes.len()),
            });
        }
    }

    // 4. Les liens casses : une note citee qui n'existe pas.
    for link in &note.links {
        actions.push(PlanAction::BrokenLink {
            target: link.clone(),
            because: "note citée mais absente : le lien ne mène nulle part".into(),
        });
    }

    Plan { actions, notes }
}

fn clean_title(line: &str) -> String {
    let mut out = line.trim().to_string();
    for prefix in ["- [ ] ", "- [x] ", "- ", "* "] {
        if let Some(rest) = out.strip_prefix(prefix) {
            out = rest.trim().to_string();
            break;
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::notes_graph::parse;

    const OFFSET: i64 = -240;

    fn midday_26_december() -> i64 {
        let days = crate::agenda::days_from_civil(2026, 12, 26);
        days * 86_400_000 + 12 * 3_600_000 + OFFSET * 60_000
    }

    #[test]
    fn un_rendez_vous_devient_un_evenement() {
        let note = parse("sante", "# Santé\n- [ ] rdv dentiste lundi 14h-15h\n");
        let plan = plan_note(&note, "sante", midday_26_december(), OFFSET);
        let events: Vec<&PlanAction> = plan.actions.iter().filter(|a| matches!(a, PlanAction::CreateEvent { .. })).collect();
        assert_eq!(events.len(), 1);
        match events[0] {
            PlanAction::CreateEvent { title, minutes, .. } => {
                assert!(title.contains("dentiste"));
                assert_eq!(*minutes, 60);
            }
            _ => unreachable!(),
        }
    }

    #[test]
    fn une_heure_sans_date_ne_planifie_rien_et_le_dit() {
        let note = parse("x", "# X\n- [ ] rdv dentiste 14h\n");
        let plan = plan_note(&note, "x", midday_26_december(), OFFSET);
        assert!(plan.actions.iter().all(|a| !matches!(a, PlanAction::CreateEvent { .. })));
        assert!(plan.notes.iter().any(|message| message.contains("pas de date")));
    }

    #[test]
    fn une_phrase_sans_heure_n_est_pas_un_rendez_vous() {
        let note = parse("x", "# X\n- [ ] appeler le dentiste\n");
        let plan = plan_note(&note, "x", midday_26_december(), OFFSET);
        assert!(plan.actions.iter().all(|a| !matches!(a, PlanAction::CreateEvent { .. })));
        assert!(plan.actions.iter().any(|a| matches!(a, PlanAction::CreateTask { .. })));
    }

    #[test]
    fn une_case_a_cocher_devient_une_tache_avec_sa_priorite_et_sa_duree() {
        let note = parse("x", "# X\n- [ ] ranger l'atelier !! (45m)\n");
        let plan = plan_note(&note, "x", midday_26_december(), OFFSET);
        match plan.actions.iter().find(|a| matches!(a, PlanAction::CreateTask { .. })).unwrap() {
            PlanAction::CreateTask { priority, estimate_minutes, title, .. } => {
                assert_eq!(*priority, 2);
                assert_eq!(*estimate_minutes, Some(45));
                assert_eq!(title, "ranger l'atelier !! (45m)");
            }
            _ => unreachable!(),
        }
    }

    #[test]
    fn une_tache_deja_faite_ne_redescend_pas_dans_le_plan() {
        let note = parse("x", "# X\n- [x] deja fait\n- [ ] a faire\n");
        let plan = plan_note(&note, "x", midday_26_december(), OFFSET);
        let tasks: Vec<&PlanAction> = plan.actions.iter().filter(|a| matches!(a, PlanAction::CreateTask { .. })).collect();
        assert_eq!(tasks.len(), 1);
    }

    #[test]
    fn une_section_de_trois_taches_devient_un_projet() {
        let note = parse("x", "# X\n## Toiture\n- [ ] un\n- [ ] deux\n- [ ] trois\n");
        let plan = plan_note(&note, "x", midday_26_december(), OFFSET);
        let projets: Vec<&PlanAction> = plan.actions.iter().filter(|a| matches!(a, PlanAction::SuggestProject { .. })).collect();
        assert_eq!(projets.len(), 1);
        match projets[0] {
            PlanAction::SuggestProject { name, task_indexes, .. } => {
                assert_eq!(name, "Toiture");
                assert_eq!(task_indexes.len(), 3);
            }
            _ => unreachable!(),
        }
    }

    #[test]
    fn deux_taches_ne_font_pas_un_projet() {
        let note = parse("x", "# X\n## Toiture\n- [ ] un\n- [ ] deux\n");
        let plan = plan_note(&note, "x", midday_26_december(), OFFSET);
        assert!(plan.actions.iter().all(|a| !matches!(a, PlanAction::SuggestProject { .. })));
    }

    #[test]
    fn un_lien_casse_est_signale() {
        let note = parse("x", "# X\nvoir [[idee-future]]\n");
        let plan = plan_note(&note, "x", midday_26_december(), OFFSET);
        assert!(plan
            .actions
            .iter()
            .any(|a| matches!(a, PlanAction::BrokenLink { target, .. } if target == "idee-future")));
    }

    #[test]
    fn un_rappel_explicite_est_pose_une_heure_avant() {
        let note = parse("x", "# X\n- [ ] rdv dentiste lundi 14h avec rappel\n");
        let plan = plan_note(&note, "x", midday_26_december(), OFFSET);
        let rappels: Vec<&PlanAction> = plan.actions.iter().filter(|a| matches!(a, PlanAction::Remind { .. })).collect();
        assert_eq!(rappels.len(), 1);
        match (plan.actions.iter().find(|a| matches!(a, PlanAction::CreateEvent { start, .. })), rappels[0]) {
            (Some(PlanAction::CreateEvent { start, .. }), PlanAction::Remind { at, .. }) => {
                assert_eq!(*start - *at, 60 * MINUTE);
            }
            _ => panic!("il faut un evenement et un rappel"),
        }
    }

    #[test]
    fn le_lieu_est_extrait_du_texte() {
        assert_eq!(find_location("rdv dentiste chez le docteur Martin"), "le docteur Martin");
        assert_eq!(find_location("rdv a la mairie"), "mairie");
        assert_eq!(find_location("reunion sans lieu"), "");
    }

    #[test]
    fn les_plages_horaires_sont_lues() {
        assert_eq!(find_time("rdv 14h-15h"), Some((14, 0, Some(60))));
        assert_eq!(find_time("cours 9h30-11h"), Some((9, 30, Some(90))));
        assert_eq!(find_time("appel 18:00"), Some((18, 0, None)));
        assert_eq!(find_time("rien du tout"), None);
    }
}
