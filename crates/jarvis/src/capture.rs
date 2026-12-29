//! La saisie rapide : une seule ligne, tout dedans.
//!
//! « rappeler le couvreur demain 15h #maison +Toiture 45m !! » doit devenir une tache avec une
//! echeance absolue, une etiquette, un projet, une estimation et une priorite. C'est la seule
//! facon d'ecrire vraiment : si capturer une idee coute trois clics et deux champs, l'idee est
//! perdue avant d'etre notee.
//!
//! Regles, volontairement petites et previsibles :
//!   +Projet          affecte a un projet (le nom peut contenir des espaces si on l'entoure de guillemets)
//!   #etiquette       ajoute une etiquette (plusieurs possibles)
//!   @<date>          echeance : @2026-01-04, @04/01, @demain, @lundi, @ce-soir, avec heure eventuelle
//!   <duree>          estimation : 45m, 2h, 1h30 (ou entre parentheses)
//!   ! !! !!!         priorite 1, 2, 3
//!   /refs            laisse tel quel (pour ne pas avaler un chemin)
//!
//! Aucune dependance a l'horloge : l'instant de reference est un parametre, donc les tests sont
//! deterministes et la fonction reste utilisable depuis le serveur comme depuis les tests.

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Capture {
    pub title: String,
    pub project: Option<String>,
    pub tags: Vec<String>,
    pub due: Option<i64>,
    pub due_label: Option<String>,
    pub estimate_minutes: Option<i64>,
    pub priority: i64,
    pub recurring: Option<String>,
    pub leftovers: Vec<String>,
}

// ------------------------------------------------------------------ calendrier sans dependance

const DAY_MS: i64 = 86_400_000;

/// Jours depuis l'epoque pour une date civile (algorithme de Howard Hinnant, domaine public).
fn days_from_civil(year: i64, month: i64, day: i64) -> i64 {
    let year = if month <= 2 { year - 1 } else { year };
    let era = if year >= 0 { year } else { year - 399 } / 400;
    let year_of_era = year - era * 400;
    let month_index = if month > 2 { month - 3 } else { month + 9 };
    let day_of_year = (153 * month_index + 2) / 5 + day - 1;
    let day_of_era = year_of_era * 365 + year_of_era / 4 - year_of_era / 100 + day_of_year;
    era * 146_097 + day_of_era - 719_468
}

fn civil_from_days(days: i64) -> (i64, i64, i64) {
    let z = days + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let day_of_era = z - era * 146_097;
    let year_of_era =
        (day_of_era - day_of_era / 1460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
    let year = year_of_era + era * 400;
    let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let month_index = (5 * day_of_year + 2) / 153;
    let day = day_of_year - (153 * month_index + 2) / 5 + 1;
    let month = if month_index < 10 { month_index + 3 } else { month_index - 9 };
    (if month <= 2 { year + 1 } else { year }, month, day)
}

/// Jour de la semaine : 0 = lundi.
fn weekday(days: i64) -> i64 {
    ((days % 7) + 7 + 3) % 7
}

fn local_days(now_ms: i64, offset_minutes: i64) -> i64 {
    (now_ms + offset_minutes * 60_000).div_euclid(DAY_MS)
}

fn start_of_day_ms(days: i64, offset_minutes: i64) -> i64 {
    days * DAY_MS - offset_minutes * 60_000
}

fn human_date(days: i64, hour: i64, minute: i64) -> String {
    let (year, month, day) = civil_from_days(days);
    if hour == 0 && minute == 0 {
        format!("{day:02}/{month:02}/{year}")
    } else {
        format!("{day:02}/{month:02}/{year} {hour:02}:{minute:02}")
    }
}

/// Resout un jeton de date. Renvoie (epoch ms, libelle), ou None si ce n'est pas une date.
pub fn resolve_date(token: &str, now_ms: i64, offset_minutes: i64) -> Option<(i64, String)> {
    let raw = token.trim().to_lowercase();
    if raw.is_empty() {
        return None;
    }
    // Heure accolee : `demain15h`, `demain 15h30`, `lundi-9h` …
    let mut base = raw.clone();
    let mut hour: i64 = 0;
    let mut minute: i64 = 0;
    if let Some(position) = base.find('h') {
        let (left, right) = base.split_at(position);
        let digits: String = left.chars().rev().take_while(|c| c.is_ascii_digit()).collect::<String>().chars().rev().collect();
        if !digits.is_empty() {
            hour = digits.parse().ok()?;
            let tail: String = right.chars().skip(1).take_while(|c| c.is_ascii_digit()).collect();
            if !tail.is_empty() {
                minute = tail.parse().ok()?;
            }
            let mut trimmed = left.len() - digits.len();
            base.truncate(trimmed.max(0));
            trimmed = base.trim_end_matches(['-', ':', ' ', '_']).len();
            base.truncate(trimmed);
        }
    }

    let today = local_days(now_ms, offset_minutes);
    let day = match base.as_str() {
        "aujourdhui" | "aujourd'hui" | "cejour" | "today" => today,
        "demain" | "tomorrow" => today + 1,
        "apres-demain" | "apresdemain" => today + 2,
        "hier" => today - 1,
        "ce-soir" | "cesoir" | "soir" => {
            if hour == 0 {
                hour = 19;
            }
            today
        }
        "cette-nuit" | "nuit" => {
            if hour == 0 {
                hour = 22;
            }
            today
        }
        "semaine-prochaine" | "semaineprochaine" => today + 7,
        "mois-prochain" | "moisprochain" => today + 30,
        "lundi" | "mardi" | "mercredi" | "jeudi" | "vendredi" | "samedi" | "dimanche" => {
            let target = match base.as_str() {
                "lundi" => 0,
                "mardi" => 1,
                "mercredi" => 2,
                "jeudi" => 3,
                "vendredi" => 4,
                "samedi" => 5,
                _ => 6,
            };
            let current = weekday(today);
            let mut delta = (target - current + 7) % 7;
            if delta == 0 {
                delta = 7;
            }
            today + delta
        }
        _ => {
            // `2026-01-04` ou `04/01` ou `04/01/2026` ou `04-01`
            let cleaned: String = base.chars().map(|c| if c == '/' || c == '.' { '-' } else { c }).collect();
            let parts: Vec<&str> = cleaned.split('-').filter(|part| !part.is_empty()).collect();
            match parts.as_slice() {
                [year, month, day] if year.len() == 4 => {
                    let (year, month, day): (i64, i64, i64) =
                        (year.parse().ok()?, month.parse().ok()?, day.parse().ok()?);
                    days_from_civil(year, month, day)
                }
                [day, month] => {
                    let (current_year, _, _) = civil_from_days(today);
                    let (day, month): (i64, i64) = (day.parse().ok()?, month.parse().ok()?);
                    let candidate = days_from_civil(current_year, month, day);
                    // Une date sans annee deja passee appartient a l'annee suivante : c'est ce que
                    // veut dire « le 4 janvier » quand on est le 26 decembre.
                    if candidate < today {
                        days_from_civil(current_year + 1, month, day)
                    } else {
                        candidate
                    }
                }
                [day, month, year] => {
                    let (day, month, year): (i64, i64, i64) =
                        (day.parse().ok()?, month.parse().ok()?, year.parse().ok()?);
                    days_from_civil(year, month, day)
                }
                _ => return None,
            }
        }
    };
    if !(0..=23).contains(&hour) || !(0..=59).contains(&minute) {
        return None;
    }
    Some((start_of_day_ms(day, offset_minutes) + hour * 3_600_000 + minute * 60_000, human_date(day, hour, minute)))
}

fn read_duration(rest: &str) -> Option<(i64, usize)> {
    let chars: Vec<char> = rest.chars().collect();
    let mut index = 0;
    let mut number = String::new();
    while index < chars.len() && chars[index].is_ascii_digit() {
        number.push(chars[index]);
        index += 1;
    }
    if number.is_empty() {
        return None;
    }
    let mut minutes: i64 = number.parse().ok()?;
    let mut used = index;
    let mut unit = false;
    if index < chars.len() {
        match chars[index] {
            'h' | 'H' => {
                minutes *= 60;
                used += 1;
                unit = true;
                let mut cursor = used;
                let mut extra = String::new();
                while cursor < chars.len() && chars[cursor].is_ascii_digit() {
                    extra.push(chars[cursor]);
                    cursor += 1;
                }
                if let Ok(part) = extra.parse::<i64>() {
                    if part < 60 {
                        minutes += part;
                        used = cursor;
                    }
                }
            }
            'm' | 'M' => {
                used += 1;
                unit = true;
            }
            _ => {}
        }
    }
    if !unit {
        return None;
    }
    Some((minutes.clamp(1, 24 * 60), used))
}


/// Une heure seule : `15h`, `15h30`, `9:30`, `9h`.
fn read_time_only(token: &str) -> Option<(i64, i64)> {
    let lowered = token.to_lowercase();
    let cleaned = lowered.replace(':', "h");
    let (left, right) = cleaned.split_once('h')?;
    if left.is_empty() || !left.chars().all(|c| c.is_ascii_digit()) || left.len() > 2 {
        return None;
    }
    let hour: i64 = left.parse().ok()?;
    let minute: i64 = if right.is_empty() {
        0
    } else if right.chars().all(|c| c.is_ascii_digit()) && right.len() <= 2 {
        right.parse().ok()?
    } else {
        return None;
    };
    if !(0..=23).contains(&hour) || !(0..=59).contains(&minute) {
        return None;
    }
    Some((hour, minute))
}

/// Un jeton ressemble-t-il a une date ecrite, meme sans arobase ?
/// On reste strict : uniquement les mots-cles connus et les formes numeriques.
fn looks_like_date(token: &str) -> bool {
    let lowered = token.to_lowercase();
    const MOTS: [&str; 18] = [
        "aujourdhui", "aujourd'hui", "cejour", "today", "demain", "tomorrow", "apres-demain",
        "apresdemain", "hier", "ce-soir", "cesoir", "soir", "cette-nuit", "nuit",
        "semaine-prochaine", "semaineprochaine", "mois-prochain", "moisprochain",
    ];
    if MOTS.contains(&lowered.as_str()) {
        return true;
    }
    if ["lundi", "mardi", "mercredi", "jeudi", "vendredi", "samedi", "dimanche"].contains(&lowered.as_str()) {
        return true;
    }
    let cleaned: String = lowered.chars().map(|c| if c == '/' || c == '.' { '-' } else { c }).collect();
    let parts: Vec<&str> = cleaned.split('-').filter(|part| !part.is_empty()).collect();
    match parts.as_slice() {
        [year, month, day] => {
            year.len() == 4
                && year.chars().all(|c| c.is_ascii_digit())
                && *month <= "12"
                && *day <= "31"
                && month.len() <= 2
                && day.len() <= 2
        }
        [day, month] => {
            day.len() <= 2 && month.len() <= 2 && day.chars().all(|c| c.is_ascii_digit()) && month.chars().all(|c| c.is_ascii_digit())
        }
        _ => false,
    }
}

/// Analyse une ligne de saisie, jeton par jeton. `now_ms` est l'instant courant,
/// `offset_minutes` le decalage local en minutes (+60 pour Paris en hiver, -240 pour la Guadeloupe).
pub fn parse(input: &str, now_ms: i64, offset_minutes: i64) -> Capture {
    let mut title: Vec<String> = Vec::new();
    let mut project: Option<String> = None;
    let mut tags: Vec<String> = Vec::new();
    let mut due: Option<i64> = None;
    let mut due_label: Option<String> = None;
    let mut estimate: Option<i64> = None;
    let mut priority = 0i64;
    let mut recurring: Option<String> = None;
    let mut leftovers: Vec<String> = Vec::new();

    // Decoupage en jetons, en respectant les guillemets : `+"Projet Toiture"` est un seul jeton.
    let mut tokens: Vec<String> = Vec::new();
    let mut current = String::new();
    let mut quoted = false;
    for ch in input.chars() {
        if ch == '"' {
            quoted = !quoted;
            current.push(ch);
            continue;
        }
        if ch.is_whitespace() && !quoted {
            if !current.is_empty() {
                tokens.push(std::mem::take(&mut current));
            }
            continue;
        }
        current.push(ch);
    }
    if !current.is_empty() {
        tokens.push(current);
    }

    let mut index = 0usize;
    while index < tokens.len() {
        let token = tokens[index].clone();
        let mut used = 1usize;

        if let Some(rest) = token.strip_prefix('+') {
            let value = rest.trim_matches('"').trim().to_string();
            if !value.is_empty() {
                project = Some(value);
            } else {
                title.push(token.clone());
            }
        } else if let Some(rest) = token.strip_prefix('#') {
            let tag = rest.trim_matches('"').trim().to_lowercase();
            if !tag.is_empty() {
                if !tags.contains(&tag) {
                    tags.push(tag);
                }
            } else {
                title.push(token.clone());
            }
        } else if token.starts_with("**") && token.ends_with("**") && token.len() > 4 {
            recurring = Some(token.trim_matches('*').to_string());
        } else if token.chars().all(|c| c == '!') && !token.is_empty() {
            priority = priority.max(token.chars().count().min(3) as i64);
        } else if let Some(inner) = token.strip_prefix('(').and_then(|rest| rest.strip_suffix(')')) {
            match read_duration(inner) {
                Some((minutes, consumed)) if consumed == inner.chars().count() => {
                    if estimate.is_none() {
                        estimate = Some(minutes);
                    }
                }
                _ => title.push(token.clone()),
            }
        } else if let Some((minutes, consumed)) = read_duration(&token) {
            // Un jeton entierement consomme est une duree ; sinon c'est un mot qui commence par un
            // chiffre (« 3 tuiles ») et il reste dans le titre.
            if consumed == token.chars().count() {
                if estimate.is_none() {
                    estimate = Some(minutes);
                }
            } else {
                title.push(token.clone());
            }
        } else if token == "/" || (token.starts_with('/') && token.len() > 1) {
            title.push(token.clone());
        } else {
            // Date : avec ou sans arobase, et eventuellement suivie d'une heure seule.
            let brute = token.trim_start_matches('@');
            if looks_like_date(brute) || token.starts_with('@') {
                // « demain 15h » : deux jetons pour une seule echeance. On resout le jour, puis on
                // ajoute l'heure — surtout pas en collant les deux textes, « 2027-03-158h30 » ne
                // veut rien dire.
                let heure = tokens.get(index + 1).and_then(|next| read_time_only(next));
                match resolve_date(brute, now_ms, offset_minutes) {
                    Some((stamp, label)) => {
                        match heure {
                            Some((hour, minute)) => {
                                let jour = local_days(stamp, offset_minutes);
                                due = Some(stamp + hour * 3_600_000 + minute * 60_000);
                                due_label = Some(human_date(jour, hour, minute));
                                used += 1;
                            }
                            None => {
                                due = Some(stamp);
                                due_label = Some(label);
                            }
                        }
                    }
                    None => {
                        if token.starts_with('@') {
                            // Une mention (« @marie ») : on la garde visible, on ne l'avale pas.
                            leftovers.push(token.clone());
                        } else {
                            title.push(token.clone());
                        }
                    }
                }
            } else {
                title.push(token.clone());
            }
        }

        index += used;
    }

    let title = title
        .join(" ")
        .trim_matches(|c: char| c == ',' || c == '-' || c == ':' || c.is_whitespace())
        .to_string();

    Capture {
        title,
        project,
        tags,
        due,
        due_label,
        estimate_minutes: estimate,
        priority,
        recurring,
        leftovers,
    }
}

/// Represente une tache existante sous forme de ligne de saisie : sert au collage Markdown et a la
/// duplication. Le round-trip est teste.
pub fn format(capture: &Capture) -> String {
    let mut out = capture.title.clone();
    if let Some(project) = &capture.project {
        if project.contains(' ') {
            out.push_str(&format!(" +\"{project}\""));
        } else {
            out.push_str(&format!(" +{project}"));
        }
    }
    for tag in &capture.tags {
        out.push_str(&format!(" #{tag}"));
    }
    if let Some(label) = &capture.due_label {
        if let Some((date, time)) = label.split_once(' ') {
            let short = date.split('/').take(2).collect::<Vec<_>>().join("/");
            out.push_str(&format!(" @{short} {}", time.replace(':', "h")));
        } else {
            let short = label.split('/').take(2).collect::<Vec<_>>().join("/");
            out.push_str(&format!(" @{short}"));
        }
    }
    if let Some(minutes) = capture.estimate_minutes {
        if minutes % 60 == 0 {
            out.push_str(&format!(" {}h", minutes / 60));
        } else {
            out.push_str(&format!(" {minutes}m"));
        }
    }
    if capture.priority > 0 {
        out.push(' ');
        for _ in 0..capture.priority {
            out.push('!');
        }
    }
    if let Some(rule) = &capture.recurring {
        out.push_str(&format!(" **{rule}**"));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    // 26 decembre 2026, 10:00 heure de Guadeloupe (UTC-4).
    const NOW: i64 = 1_798_288_800_000;
    const OFFSET: i64 = -240;

    fn once(input: &str) -> Capture {
        parse(input, NOW, OFFSET)
    }

    #[test]
    fn capture_minimale() {
        let result = once("appeler le couvreur");
        assert_eq!(result.title, "appeler le couvreur");
        assert_eq!(result.project, None);
        assert!(result.tags.is_empty());
        assert_eq!(result.priority, 0);
    }

    #[test]
    fn capture_complete() {
        let result = once("rappeler le couvreur demain 15h #maison +Toiture 45m !!");
        assert_eq!(result.title, "rappeler le couvreur");
        assert_eq!(result.project.as_deref(), Some("Toiture"));
        assert_eq!(result.tags, vec!["maison".to_string()]);
        assert_eq!(result.estimate_minutes, Some(45));
        assert_eq!(result.priority, 2);
        assert!(result.due.is_some());
        assert_eq!(result.due_label.as_deref(), Some("27/12/2026 15:00"));
    }

    #[test]
    fn les_jours_de_la_semaine_vont_vers_l_avant() {
        // Le 26/12/2026 est un samedi : « lundi » doit tomber le 28.
        let result = once("point lundi 9h");
        assert_eq!(result.due_label.as_deref(), Some("28/12/2026 09:00"));
    }

    #[test]
    fn une_date_sans_annee_deja_passee_saut_a_l_annee_suivante() {
        let result = once("bilan 04/01");
        assert_eq!(result.due_label.as_deref(), Some("04/01/2027"));
    }

    #[test]
    fn une_date_explicite_est_respectee() {
        let result = once("audit 2027-03-15 8h30");
        assert_eq!(result.due_label.as_deref(), Some("15/03/2027 08:30"));
    }

    #[test]
    fn plusieurs_etiquettes_et_ordre_conserve() {
        let result = once("course #maison #urgent #maison");
        assert_eq!(result.tags, vec!["maison".to_string(), "urgent".to_string()]);
    }

    #[test]
    fn les_durees_sont_lues_et_retirees_du_titre() {
        let result = once("relire le dossier 2h");
        assert_eq!(result.title, "relire le dossier");
        assert_eq!(result.estimate_minutes, Some(120));
        let result = once("relire (1h30)");
        assert_eq!(result.title, "relire");
        assert_eq!(result.estimate_minutes, Some(90));
    }

    #[test]
    fn une_mention_inconnue_est_conservee() {
        let result = once("demander @marie son avis");
        assert_eq!(result.title, "demander son avis");
        assert_eq!(result.leftovers, vec!["@marie".to_string()]);
        assert!(result.due.is_none());
    }

    #[test]
    fn les_chemins_ne_sont_pas_manges() {
        let result = once("ouvrir /src/main.rs 10m");
        assert_eq!(result.title, "ouvrir /src/main.rs");
        assert_eq!(result.estimate_minutes, Some(10));
    }

    #[test]
    fn un_projet_entre_guillemets_garde_ses_espaces() {
        let result = once("relire +\"Projet Toiture\" #maison");
        assert_eq!(result.project.as_deref(), Some("Projet Toiture"));
        assert_eq!(result.title, "relire");
    }

    #[test]
    fn la_recurrence_est_conservee() {
        let result = once("sortir les poubelles **chaque-lundi**");
        assert_eq!(result.recurring.as_deref(), Some("chaque-lundi"));
        assert_eq!(result.title, "sortir les poubelles");
    }

    #[test]
    fn le_format_ressemble_a_la_saisie() {
        let capture = once("rappeler le couvreur demain 15h #maison 45m !");
        let text = format(&capture);
        assert!(text.contains("#maison"));
        assert!(text.contains("45m"));
        assert!(text.ends_with('!'));
        let again = once(&text);
        assert_eq!(again.title, capture.title);
        assert_eq!(again.tags, capture.tags);
        assert_eq!(again.estimate_minutes, capture.estimate_minutes);
        assert_eq!(again.priority, capture.priority);
    }

    #[test]
    fn ce_soir_met_une_heure_par_defaut() {
        let result = once("ranger l atelier ce-soir");
        assert_eq!(result.due_label.as_deref(), Some("26/12/2026 19:00"));
    }

    #[test]
    fn une_chaine_vide_ne_panique_pas() {
        let result = once("   ");
        assert_eq!(result.title, "");
        assert_eq!(result.priority, 0);
    }
}
