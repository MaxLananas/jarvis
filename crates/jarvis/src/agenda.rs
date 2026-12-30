//! Le calendrier et l'emploi du temps : ce que les notes doivent pouvoir creer.
//!
//! Une note ne sert a rien si elle ne change pas la journee. « dentiste mardi 14h-15h » doit
//! produire un rendez-vous, un rappel une heure avant, et un trou visible dans l'emploi du temps.
//! Ce module fait le calcul, sans base de donnees ni horloge implicite : on lui donne des
//! evenements et une fenetre, il rend des occurrences, des conflits et des creneaux libres.
//!
//! Trois choix qui evitent les pieges classiques :
//!   - **Tout en millisecondes UTC**, avec un decalage local explicite. Un calendrier qui melange
//!     fuseaux et heures locales finit toujours par mentir d'une heure.
//!   - **La repetition est developpee, pas stockee** : on garde la regle, on calcule les
//!     occurrences dans la fenetre demandee. Une serie de dix ans reste une ligne.
//!   - **Aucune occurrence inventee hors regle** : une repetition qui ne tombe pas dans la fenetre
//!     ne produit rien, et une regle invalide est ignoree au lieu de faire exploser l'agenda.

use serde::{Deserialize, Serialize};

pub const MINUTE: i64 = 60_000;
pub const HOUR: i64 = 3_600_000;
pub const DAY: i64 = 86_400_000;
pub const WEEK: i64 = 7 * DAY;

// ------------------------------------------------------------------ structures

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Event {
    pub id: String,
    pub title: String,
    pub start: i64,
    pub end: i64,
    pub all_day: bool,
    pub location: String,
    pub note_id: Option<String>,
    pub project_id: Option<String>,
    pub tags: Vec<String>,
    /// « rdv », « perso », « travail », « bloc » : couleur et filtre dans la vue.
    pub kind: String,
    /// « note », « manuel », « import » : d'ou vient l'evenement, pour pouvoir le defaire.
    pub source: String,
    pub recurrence: Recurrence,
    pub lead_minutes: i64,
}

impl Event {
    pub fn new(id: &str, title: &str, start: i64, minutes: i64) -> Self {
        Event {
            id: id.into(),
            title: title.into(),
            start,
            end: start + minutes * MINUTE,
            all_day: false,
            location: String::new(),
            note_id: None,
            project_id: None,
            tags: Vec::new(),
            kind: "rdv".into(),
            source: "manuel".into(),
            recurrence: Recurrence::None,
            lead_minutes: 15,
        }
    }

    pub fn duration_minutes(&self) -> i64 {
        ((self.end - self.start).max(0)) / MINUTE
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub enum Recurrence {
    None,
    Daily { every: i64, until: Option<i64> },
    /// `days` : 0 = lundi … 6 = dimanche. `every` compte en semaines.
    Weekly { every: i64, days: Vec<u8>, until: Option<i64> },
    Monthly { every: i64, day: u8, until: Option<i64> },
    Yearly { until: Option<i64> },
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Occurrence {
    pub event_id: String,
    pub title: String,
    pub start: i64,
    pub end: i64,
    pub all_day: bool,
    pub kind: String,
    pub location: String,
    pub note_id: Option<String>,
    pub lead_minutes: i64,
    /// L'occurrence a-t-elle la meme date que le debut de la serie ?
    pub first: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Conflict {
    pub left: String,
    pub right: String,
    pub start: i64,
    pub end: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Slot {
    pub start: i64,
    pub end: i64,
    pub minutes: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Reminder {
    pub event_id: String,
    pub at: i64,
    pub title: String,
    pub start: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct PlacedEvent {
    pub occurrence: Occurrence,
    /// Colonne dans la vue semaine, pour que deux evenements simultanes ne se superposent pas.
    pub lane: usize,
    pub lanes: usize,
    pub top_minutes: i64,
    pub height_minutes: i64,
}

// ------------------------------------------------------------------ calendrier de base

/// 0 = lundi. Saltz-style, sans dependance.
pub fn weekday(days_since_epoch: i64) -> i64 {
    ((days_since_epoch % 7) + 7 + 3) % 7
}

pub fn days_from_civil(year: i64, month: i64, day: i64) -> i64 {
    let year = if month <= 2 { year - 1 } else { year };
    let era = if year >= 0 { year } else { year - 399 } / 400;
    let yoe = year - era * 400;
    let mp = if month > 2 { month - 3 } else { month + 9 };
    let doy = (153 * mp + 2) / 5 + day - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

pub fn civil_from_days(days: i64) -> (i64, i64, i64) {
    let z = days + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let year = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    (if month <= 2 { year + 1 } else { year }, month, day)
}

pub fn day_start(day: i64, offset_minutes: i64) -> i64 {
    day * DAY - offset_minutes * MINUTE
}

pub fn day_of(ms: i64, offset_minutes: i64) -> i64 {
    (ms + offset_minutes * MINUTE).div_euclid(DAY)
}

/// La semaine (lundi 00:00 → lundi suivant 00:00) qui contient l'instant donne.
pub fn week_window(ms: i64, offset_minutes: i64) -> (i64, i64) {
    let day = day_of(ms, offset_minutes);
    let monday = day - weekday(day);
    (day_start(monday, offset_minutes), day_start(monday + 7, offset_minutes))
}

pub fn month_window(ms: i64, offset_minutes: i64) -> (i64, i64) {
    let day = day_of(ms, offset_minutes);
    let (year, month, _) = civil_from_days(day);
    let first = days_from_civil(year, month, 1);
    let (next_year, next_month) = if month == 12 { (year + 1, 1) } else { (year, month + 1) };
    (day_start(first, offset_minutes), day_start(days_from_civil(next_year, next_month, 1), offset_minutes))
}

// ------------------------------------------------------------------ repetition

/// Developpe les occurrences d'un evenement dans une fenetre. Le resultat est trie.
pub fn expand(event: &Event, from: i64, to: i64, offset_minutes: i64) -> Vec<Occurrence> {
    let mut out = Vec::new();
    let make = |start: i64, first: bool| Occurrence {
        event_id: event.id.clone(),
        title: event.title.clone(),
        start,
        end: start + (event.end - event.start).max(0),
        all_day: event.all_day,
        kind: event.kind.clone(),
        location: event.location.clone(),
        note_id: event.note_id.clone(),
        lead_minutes: event.lead_minutes,
        first,
    };

    if matches!(event.recurrence, Recurrence::None) {
        if event.start < to && event.end > from {
            out.push(make(event.start, true));
        }
        return out;
    }

    let first_day = day_of(event.start, offset_minutes);
    let hour = (event.start - day_start(first_day, offset_minutes)) / HOUR;
    let minute = ((event.start - day_start(first_day, offset_minutes)) % HOUR) / MINUTE;
    let last_day = day_of(to, offset_minutes);

    // Bornes raisonnables : une regle folle ne doit pas produire un million d'occurrences.
    let guard = 4000usize;
    let mut produced = 0usize;

    match &event.recurrence {
        Recurrence::None => {}
        Recurrence::Daily { every, until } => {
            let step = (*every).max(1);
            let mut day = first_day;
            while day <= last_day && produced < guard {
                if let Some(limit) = until {
                    if day_start(day, offset_minutes) > *limit {
                        break;
                    }
                }
                let start = day_start(day, offset_minutes) + hour * HOUR + minute * MINUTE;
                if start >= from && start < to {
                    out.push(make(start, day == first_day));
                    produced += 1;
                }
                day += step;
            }
        }
        Recurrence::Weekly { every, days, until } => {
            let step = (*every).max(1) * 7;
            let mut week_start = first_day - weekday(first_day);
            while week_start <= last_day && produced < guard {
                for target in days {
                    let candidate = week_start + (*target as i64 % 7);
                    if let Some(limit) = until {
                        if day_start(candidate, offset_minutes) > *limit {
                            continue;
                        }
                    }
                    let start = day_start(candidate, offset_minutes) + hour * HOUR + minute * MINUTE;
                    if start >= from && start < to {
                        out.push(make(start, candidate == first_day));
                    }
                }
                week_start += step;
            }
        }
        Recurrence::Monthly { every, day, until } => {
            let step = (*every).max(1);
            let (mut year, mut month, _) = civil_from_days(first_day);
            let mut rounds = 0;
            while rounds < guard {
                let dim = days_in_month(year, month);
                if (*day as i64) <= dim {
                    let candidate = days_from_civil(year, month, *day as i64);
                    if let Some(limit) = until {
                        if day_start(candidate, offset_minutes) > *limit {
                            break;
                        }
                    }
                    let start = day_start(candidate, offset_minutes) + hour * HOUR + minute * MINUTE;
                    if candidate > last_day {
                        break;
                    }
                    if start >= from && start < to {
                        out.push(make(start, candidate == first_day));
                    }
                }
                month += step;
                while month > 12 {
                    month -= 12;
                    year += 1;
                }
                rounds += 1;
            }
        }
        Recurrence::Yearly { until } => {
            let (start_year, month, day) = civil_from_days(first_day);
            for index in 0..40 {
                let year = start_year + index;
                let candidate = days_from_civil(year, month, day);
                if let Some(limit) = until {
                    if day_start(candidate, offset_minutes) > *limit {
                        break;
                    }
                }
                if candidate > last_day {
                    break;
                }
                let start = day_start(candidate, offset_minutes) + hour * HOUR + minute * MINUTE;
                if start >= from && start < to {
                    out.push(make(start, year == start_year));
                }
            }
        }
    }

    out.sort_by(|a, b| a.start.cmp(&b.start));
    out
}

pub fn days_in_month(year: i64, month: i64) -> i64 {
    match month {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 => {
            let leap = (year % 4 == 0 && year % 100 != 0) || year % 400 == 0;
            if leap { 29 } else { 28 }
        }
        _ => 30,
    }
}

pub fn expand_all(events: &[Event], from: i64, to: i64, offset_minutes: i64) -> Vec<Occurrence> {
    let mut out = Vec::new();
    for event in events {
        out.extend(expand(event, from, to, offset_minutes));
    }
    out.sort_by(|a, b| a.start.cmp(&b.start).then(a.event_id.cmp(&b.event_id)));
    out
}

// ------------------------------------------------------------------ conflits et creneaux libres

pub fn conflicts(occurrences: &[Occurrence]) -> Vec<Conflict> {
    let mut out = Vec::new();
    for left in 0..occurrences.len() {
        for right in (left + 1)..occurrences.len() {
            let a = &occurrences[left];
            let b = &occurrences[right];
            let start = a.start.max(b.start);
            let end = a.end.min(b.end);
            if start < end {
                out.push(Conflict {
                    left: a.event_id.clone(),
                    right: b.event_id.clone(),
                    start,
                    end,
                });
            }
        }
    }
    out
}

/// Les trous de l'emploi du temps, entre `day_from` et `day_to`, en respectant les horaires de
/// travail (`work_start` / `work_end` en minutes depuis minuit) et les marges.
pub fn free_slots(
    occurrences: &[Occurrence],
    from: i64,
    to: i64,
    offset_minutes: i64,
    work_start_minutes: i64,
    work_end_minutes: i64,
    min_minutes: i64,
) -> Vec<Slot> {
    let mut out = Vec::new();
    let mut day = day_of(from, offset_minutes);
    let last = day_of(to - 1, offset_minutes);
    while day <= last {
        let begin = day_start(day, offset_minutes) + work_start_minutes * MINUTE;
        let finish = day_start(day, offset_minutes) + work_end_minutes * MINUTE;
        let mut busy: Vec<(i64, i64)> = occurrences
            .iter()
            .filter(|item| item.start < finish && item.end > begin && !item.all_day)
            .map(|item| (item.start.max(begin), item.end.min(finish)))
            .collect();
        busy.sort();
        let mut cursor = begin;
        for (start, end) in busy {
            if start - cursor >= min_minutes * MINUTE {
                out.push(Slot { start: cursor, end: start, minutes: (start - cursor) / MINUTE });
            }
            cursor = cursor.max(end);
        }
        if finish - cursor >= min_minutes * MINUTE {
            out.push(Slot { start: cursor, end: finish, minutes: (finish - cursor) / MINUTE });
        }
        day += 1;
    }
    out
}

/// Place les occurrences sur une grille de journee, avec des colonnes pour les chevauchements.
pub fn layout_day(occurrences: &[Occurrence], day: i64, offset_minutes: i64) -> Vec<PlacedEvent> {
    let base = day_start(day, offset_minutes);
    let mut items: Vec<&Occurrence> = occurrences
        .iter()
        .filter(|item| day_of(item.start, offset_minutes) == day || (item.start < base + DAY && item.end > base))
        .collect();
    items.sort_by(|a, b| a.start.cmp(&b.start).then(a.end.cmp(&b.end)));

    let mut placed: Vec<PlacedEvent> = Vec::new();
    let mut cluster: Vec<&Occurrence> = Vec::new();
    let mut cluster_end = i64::MIN;

    let flush = |cluster: &mut Vec<&Occurrence>, placed: &mut Vec<PlacedEvent>| {
        if cluster.is_empty() {
            return;
        }
        let columns = cluster.len();
        for (lane, item) in cluster.iter().enumerate() {
            placed.push(PlacedEvent {
                occurrence: (*item).clone(),
                lane,
                lanes: columns,
                top_minutes: (item.start - base).max(0) / MINUTE,
                height_minutes: ((item.end - item.start).max(MINUTE)) / MINUTE,
            });
        }
        cluster.clear();
    };

    for item in items {
        if cluster.is_empty() || item.start < cluster_end {
            cluster.push(item);
            cluster_end = cluster_end.max(item.end);
        } else {
            flush(&mut cluster, &mut placed);
            cluster.push(item);
            cluster_end = item.end;
        }
    }
    flush(&mut cluster, &mut placed);
    placed
}

// ------------------------------------------------------------------ rappels

/// Les rappels a declencher dans la fenetre. Un rappel par occurrence, a `start - lead`.
pub fn reminders(occurrences: &[Occurrence], from: i64, to: i64) -> Vec<Reminder> {
    let mut out: Vec<Reminder> = occurrences
        .iter()
        .filter(|item| !item.all_day)
        .map(|item| Reminder {
            event_id: item.event_id.clone(),
            at: item.start - item.lead_minutes * MINUTE,
            title: item.title.clone(),
            start: item.start,
        })
        .filter(|item| item.at >= from && item.at < to)
        .collect();
    out.sort_by(|a, b| a.at.cmp(&b.at));
    out
}

// ------------------------------------------------------------------ export

fn stamp(ms: i64) -> String {
    let total_minutes = ms.div_euclid(MINUTE);
    let days = total_minutes.div_euclid(1440);
    let rest = total_minutes.rem_euclid(1440);
    let (year, month, day) = civil_from_days(days);
    format!("{year:04}{month:02}{day:02}T{:02}{:02}00Z", rest / 60, rest % 60)
}

fn escape_ics(value: &str) -> String {
    value
        .replace('\\', "\\\\")
        .replace(';', "\\;")
        .replace(',', "\\,")
        .replace('\n', "\\n")
}

/// Un fichier iCalendar minimal mais valide : de quoi poser l'emploi du temps dans un vrai
/// calendrier, sans dependre d'un service.
pub fn to_ics(occurrences: &[Occurrence]) -> String {
    let mut out = String::from(
        "BEGIN:VCALENDAR\r\nVERSION:2.0\r\nPRODID:-//My Jarvis//JARVIS//FR\r\nCALSCALE:GREGORIAN\r\n",
    );
    for item in occurrences {
        out.push_str("BEGIN:VEVENT\r\n");
        out.push_str(&format!("UID:{}@jarvis\r\n", item.event_id));
        out.push_str(&format!("DTSTAMP:{}\r\n", stamp(item.start)));
        out.push_str(&format!("DTSTART:{}\r\n", stamp(item.start)));
        out.push_str(&format!("DTEND:{}\r\n", stamp(item.end)));
        out.push_str(&format!("SUMMARY:{}\r\n", escape_ics(&item.title)));
        if !item.location.is_empty() {
            out.push_str(&format!("LOCATION:{}\r\n", escape_ics(&item.location)));
        }
        out.push_str(&format!("CATEGORIES:{}\r\n", escape_ics(&item.kind)));
        out.push_str("END:VEVENT\r\n");
    }
    out.push_str("END:VCALENDAR\r\n");
    out
}

// ------------------------------------------------------------------ tests

#[cfg(test)]
mod tests {
    use super::*;

    // 26 decembre 2026 = un samedi. Midday heure de Guadeloupe (UTC-4).
    const OFFSET: i64 = -240;

    fn at(year: i64, month: i64, day: i64, hour: i64, minute: i64) -> i64 {
        days_from_civil(year, month, day) * DAY + hour * HOUR + minute * MINUTE - OFFSET * MINUTE
    }

    #[test]
    fn le_26_de_decembre_2026_est_un_samedi() {
        assert_eq!(weekday(days_from_civil(2026, 12, 26)), 5);
        assert_eq!(civil_from_days(days_from_civil(2026, 12, 26)), (2026, 12, 26));
    }

    #[test]
    fn la_semaine_commence_le_lundi() {
        let (from, to) = week_window(at(2026, 12, 26, 12, 0), OFFSET);
        assert_eq!(to - from, WEEK);
        let (y, m, d) = civil_from_days(day_of(from, OFFSET));
        assert_eq!((y, m, d), (2026, 12, 21));
    }

    #[test]
    fn un_evenement_simple_tombe_dans_sa_fenetre() {
        let event = Event::new("e1", "Dentiste", at(2026, 12, 28, 14, 0), 60);
        let found = expand(&event, at(2026, 12, 28, 0, 0), at(2026, 12, 29, 0, 0), OFFSET);
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].title, "Dentiste");
        assert_eq!(found[0].end - found[0].start, HOUR);
        assert!(found[0].first);
    }

    #[test]
    fn un_evenement_hors_fenetre_ne_produit_rien() {
        let event = Event::new("e1", "Dentiste", at(2026, 12, 28, 14, 0), 60);
        let found = expand(&event, at(2027, 1, 2, 0, 0), at(2027, 1, 9, 0, 0), OFFSET);
        assert!(found.is_empty());
    }

    #[test]
    fn la_repetition_hebdomadaire_se_developpe() {
        let mut event = Event::new("e1", "Sport", at(2026, 12, 21, 18, 0), 90);
        event.recurrence = Recurrence::Weekly { every: 1, days: vec![0, 3], until: None };
        let found = expand(&event, at(2026, 12, 21, 0, 0), at(2027, 1, 4, 0, 0), OFFSET);
        // lundi 21, jeudi 24, lundi 28, jeudi 31 : la fenetre s'arrete au 4 janvier minuit.
        assert_eq!(found.len(), 4);
        assert!(found[0].first);
        assert!(!found[1].first);
    }

    #[test]
    fn la_repetition_s_arrete_a_la_limite() {
        let mut event = Event::new("e1", "Sport", at(2026, 12, 21, 18, 0), 60);
        event.recurrence = Recurrence::Daily { every: 1, until: Some(at(2026, 12, 23, 23, 59)) };
        let found = expand(&event, at(2026, 12, 20, 0, 0), at(2027, 1, 1, 0, 0), OFFSET);
        assert_eq!(found.len(), 3);
    }

    #[test]
    fn le_31_du_mois_est_ignore_en_fevrier() {
        let mut event = Event::new("e1", "Loyer", at(2026, 1, 31, 9, 0), 30);
        event.recurrence = Recurrence::Monthly { every: 1, day: 31, until: None };
        let found = expand(&event, at(2026, 2, 1, 0, 0), at(2026, 3, 1, 0, 0), OFFSET);
        assert!(found.is_empty(), "fevrier n'a pas de 31 : aucune occurrence inventee");
        assert_eq!(days_in_month(2028, 2), 29);
    }

    #[test]
    fn deux_evenements_simultanes_sont_un_conflit() {
        let a = Occurrence {
            event_id: "a".into(), title: "A".into(),
            start: at(2026, 12, 28, 10, 0), end: at(2026, 12, 28, 11, 0),
            all_day: false, kind: "rdv".into(), location: String::new(),
            note_id: None, lead_minutes: 15, first: true,
        };
        let b = Occurrence { event_id: "b".into(), title: "B".into(),
            start: at(2026, 12, 28, 10, 30), end: at(2026, 12, 28, 11, 30), ..a.clone() };
        let found = conflicts(&[a, b]);
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].end - found[0].start, 30 * MINUTE);
    }

    #[test]
    fn les_creneaux_libres_respectent_les_horaires_de_travail() {
        let event = Event::new("e1", "Reunion", at(2026, 12, 28, 10, 0), 60);
        let occurrences = expand(&event, at(2026, 12, 28, 0, 0), at(2026, 12, 29, 0, 0), OFFSET);
        let slots = free_slots(&occurrences, at(2026, 12, 28, 0, 0), at(2026, 12, 29, 0, 0), OFFSET, 9 * 60, 18 * 60, 30);
        assert_eq!(slots.len(), 2);
        assert_eq!(slots[0].minutes, 60);
        assert_eq!(slots[1].minutes, 7 * 60);
    }

    #[test]
    fn la_mise_en_page_separe_les_chevauchements() {
        let a = Occurrence {
            event_id: "a".into(), title: "A".into(),
            start: at(2026, 12, 28, 10, 0), end: at(2026, 12, 28, 11, 0),
            all_day: false, kind: "rdv".into(), location: String::new(),
            note_id: None, lead_minutes: 15, first: true,
        };
        let b = Occurrence { event_id: "b".into(), title: "B".into(),
            start: at(2026, 12, 28, 10, 15), end: at(2026, 12, 28, 10, 45), ..a.clone() };
        let c = Occurrence { event_id: "c".into(), title: "C".into(),
            start: at(2026, 12, 28, 14, 0), end: at(2026, 12, 28, 15, 0), ..a.clone() };
        let placed = layout_day(&[a, b, c], days_from_civil(2026, 12, 28), OFFSET);
        assert_eq!(placed.len(), 3);
        assert_eq!(placed[0].lanes, 2);
        assert_eq!(placed[1].lanes, 2);
        assert_eq!(placed[2].lanes, 1);
        assert_eq!(placed[2].top_minutes, 14 * 60);
    }

    #[test]
    fn les_rappels_tombent_avant_le_debut() {
        let event = Event::new("e1", "Dentiste", at(2026, 12, 28, 14, 0), 60);
        let occurrences = expand(&event, at(2026, 12, 28, 0, 0), at(2026, 12, 29, 0, 0), OFFSET);
        let items = reminders(&occurrences, at(2026, 12, 28, 0, 0), at(2026, 12, 29, 0, 0));
        assert_eq!(items.len(), 1);
        assert_eq!(items[0].at, at(2026, 12, 28, 13, 45));
    }

    #[test]
    fn l_export_ics_est_valide_et_echappe_les_virgules() {
        let event = Event::new("e1", "Dentiste, puis pharmacie", at(2026, 12, 28, 14, 0), 60);
        let occurrences = expand(&event, at(2026, 12, 28, 0, 0), at(2026, 12, 29, 0, 0), OFFSET);
        let ics = to_ics(&occurrences);
        assert!(ics.starts_with("BEGIN:VCALENDAR"));
        assert!(ics.trim_end().ends_with("END:VCALENDAR"));
        assert!(ics.contains("SUMMARY:Dentiste\\, puis pharmacie"));
        assert_eq!(ics.matches("BEGIN:VEVENT").count(), 1);
    }

    #[test]
    fn une_repetition_folle_ne_produit_pas_un_million_d_occurrences() {
        let mut event = Event::new("e1", "Tic", at(2026, 12, 21, 8, 0), 5);
        event.recurrence = Recurrence::Daily { every: 1, until: None };
        let found = expand(&event, at(2026, 12, 21, 0, 0), at(2036, 12, 21, 0, 0), OFFSET);
        assert!(found.len() <= 4000, "garde-fou depasse : {}", found.len());
    }
}
