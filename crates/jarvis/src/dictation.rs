//! La dictee : transformer une phrase parlee en note qui tient debout.
//!
//! Parler produit du texte brut, et du texte brut dans des notes, c'est du bruit : pas de
//! ponctuation, des « euh », des chiffres en toutes lettres, des paragraphes qui n'existent pas.
//! Ce module fait le nettoyage et la mise en forme, **sans modele de langage** : uniquement des
//! regles previsibles, donc verifiables par des tests. Un modele peut passer derriere pour la
//! ponctuation fine ; il ne doit jamais etre necessaire pour que la note soit lisible.
//!
//! La chaine complete, et qui fait quoi :
//!   1. `micro` (cote application)       : capture l'audio, detecte les silences ;
//!   2. `transcription` (fournisseur)    : rend du texte brut et des horodatages ;
//!   3. **ce module**                    : nettoie, coupe en phrases, reconnait les ordres,
//!                                          construit un Markdown propre (titres, listes, taches) ;
//!   4. `notes_graph` / `autoplan`       : la note devient plan, taches, rendez-vous.
//!
//! Regle de securite : une dictee **ne s'applique jamais toute seule** a une note existante. Elle
//! produit une note candidate (ou un ajout a la fin), que la personne valide. On ne remplace pas
//! le travail de quelqu'un avec une machine a ecouter.

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Segment {
    pub text: String,
    /// Debut du segment, en millisecondes depuis le debut de l'enregistrement.
    pub at: i64,
    /// Silence avant ce segment, en millisecondes : c'est ce qui donne les paragraphes.
    pub pause_before: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Dictation {
    /// Texte nettoye, en phrases completes.
    pub prose: String,
    /// Markdown pret a coller, avec les listes et les taches reconnues.
    pub markdown: String,
    pub title: Option<String>,
    pub tasks: Vec<String>,
    pub bullets: Vec<String>,
    /// Ce que la dictee demandait explicitement (« rappel », « rendez-vous »…).
    pub intents: Vec<Intent>,
    pub words: usize,
    pub duration_ms: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Intent {
    pub kind: String,
    pub detail: String,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Settings {
    /// En dessous, on ne coupe pas le paragraphe.
    pub paragraph_pause_ms: i64,
    /// Au dela, on considere un nouveau sujet.
    pub section_pause_ms: i64,
    /// Retirer les hesitations et les tics de langage.
    pub strip_fillers: bool,
    /// Mettre les majuscules en debut de phrase et les points finaux.
    pub restore_punctuation: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Settings {
            paragraph_pause_ms: 900,
            section_pause_ms: 3500,
            strip_fillers: true,
            restore_punctuation: true,
        }
    }
}

const FILLERS: [&str; 22] = [
    "euh", "heu", "hum", "hmm", "bah", "ben", "genre", "voilà", "voila", "enfin", "du coup",
    "tu vois", "en fait", "quoi", "bref", "donc voilà", "comment dire", "je veux dire",
    "en quelque sorte", "un peu", "vois-tu", "écoute",
];

const UNITS: [&str; 10] = ["zéro", "un", "deux", "trois", "quatre", "cinq", "six", "sept", "huit", "neuf"];
const TEENS: [&str; 10] = ["dix", "onze", "douze", "treize", "quatorze", "quinze", "seize", "dix-sept", "dix-huit", "dix-neuf"];
const TENS: [(&str, i64); 8] = [
    ("vingt", 20), ("trente", 30), ("quarante", 40), ("cinquante", 50), ("soixante", 60),
    ("soixante-dix", 70), ("quatre-vingt", 80), ("quatre-vingt-dix", 90),
];

/// Les petits nombres en chiffres : « trois tuiles » reste lisible, « 3 tuiles » se traite.
fn number_from_word(word: &str) -> Option<i64> {
    if let Some(index) = UNITS.iter().position(|unit| *unit == word) {
        return Some(index as i64);
    }
    if let Some(index) = TEENS.iter().position(|teen| *teen == word) {
        return Some(index as i64 + 10);
    }
    TENS.iter().find(|(name, _)| *name == word).map(|(_, value)| *value)
}

/// Convertit les nombres parles courants, sans toucher aux mots qui ressemblent (« un » article).
fn digits(text: &str) -> String {
    let mut out: Vec<String> = Vec::new();
    let words: Vec<&str> = text.split_whitespace().collect();
    let mut index = 0usize;
    while index < words.len() {
        let word = words[index];
        let lowered = word.to_lowercase();
        let bare = lowered.trim_matches(|c: char| !c.is_alphanumeric() && c != '-');
        // « un » n'est converti que s'il est seul devant un nom plausible : on reste prudent et on
        // ne convertit que deux et plus, sauf « une heure » traite plus loin par la capture.
        if let Some(value) = number_from_word(bare) {
            if value >= 2 {
                let trailing: String = word.chars().filter(|c| !c.is_alphanumeric() && *c != '-').collect();
                out.push(format!("{value}{trailing}"));
                index += 1;
                continue;
            }
        }
        out.push(word.to_string());
        index += 1;
    }
    out.join(" ")
}

fn strip_fillers(text: &str) -> String {
    let mut result = format!(" {text} ");
    for filler in FILLERS {
        // On ne retire que des mots entiers, jamais au milieu d'un mot.
        let patterns = [format!(" {filler},"), format!(" {filler} "), format!(", {filler} ")];
        for pattern in patterns {
            result = result.replace(&pattern, " ");
        }
    }
    result
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .replace(" ,", ",")
        .replace(" .", ".")
}

/// Met une majuscule au debut de chaque phrase et un point final si la phrase n'en a pas.
fn sentence_case(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut new_sentence = true;
    for ch in text.chars() {
        if new_sentence && ch.is_alphabetic() {
            out.extend(ch.to_uppercase());
            new_sentence = false;
            continue;
        }
        out.push(ch);
        if matches!(ch, '.' | '!' | '?') {
            new_sentence = true;
        }
    }
    let trimmed = out.trim_end().to_string();
    if trimmed.is_empty() || matches!(trimmed.chars().last(), Some('.' | '!' | '?' | ':')) {
        trimmed
    } else {
        format!("{trimmed}.")
    }
}

/// Reconnait les ordres dits a l'oral. Volontairement peu nombreux : un ordre mal reconnu coute
/// plus cher qu'un ordre manque.
fn intents_of(text: &str) -> Vec<Intent> {
    let lowered = text.to_lowercase();
    let mut out = Vec::new();
    for (kind, needles) in [
        ("rappel", vec!["rappelle-moi", "rappel", "n'oublie pas de me"]),
        ("rendez-vous", vec!["rendez-vous", "rendez vous", "rdv"]),
        ("tache", vec!["tâche", "tache", "à faire", "a faire", "note que je dois"]),
        ("idee", vec!["idée", "idee", "note l'idée", "note l'idee"]),
        ("urgence", vec!["urgent", "urgence", "tout de suite"]),
    ] {
        if needles.iter().any(|needle| lowered.contains(needle)) {
            out.push(Intent { kind: kind.into(), detail: text.to_string() });
        }
    }
    out
}

/// Vrai si le segment ouvre une enumeration : « premièrement », « ensuite », « enfin », « déjà ».
fn is_list_marker(text: &str) -> bool {
    let lowered = text.trim().to_lowercase();
    let marqueurs = [
        "premier point", "deuxième point", "deuxieme point", "troisième point", "troisieme point",
        "premièrement", "premierement", "deuxièmement", "deuxiemement", "ensuite", "puis",
        "enfin", "d'abord", "d abord", "autre point", "dernier point", "point suivant",
    ];
    marqueurs.iter().any(|marker| lowered.starts_with(marker))
}

/// Retire un prefixe en ignorant la casse. `trim_start_matches` de la bibliotheque standard
/// compare exactement : apres `sentence_case`, « tâche » est devenu « Tâche » et le prefixe ne
/// correspondait plus — la tache serait restee avec son mot d'annonce.
fn strip_prefix_ci(text: &str, prefixes: &[&str]) -> String {
    let lowered = text.to_lowercase();
    for prefix in prefixes {
        if lowered.starts_with(prefix) {
            let start = prefix.chars().count();
            let rest: String = text.chars().skip(start).collect();
            return rest.trim_start_matches(|c: char| c == ':' || c == ' ' || c == '-' || c == '—').trim().to_string();
        }
    }
    text.to_string()
}

/// Vrai si le segment est une tache dite a l'oral.
fn is_task_phrase(text: &str) -> bool {
    let lowered = text.trim().to_lowercase();
    lowered.starts_with("tâche")
        || lowered.starts_with("tache")
        || lowered.starts_with("à faire")
        || lowered.starts_with("a faire")
        || lowered.starts_with("je dois")
        || lowered.starts_with("il faut")
        || lowered.contains(" à faire")
}

/// Le titre vient d'une **annonce explicite** (« note sur… », « titre : … »), jamais d'une
/// phrase courte. Une premiere version prenait le premier segment de six mots ou moins : elle a
/// avale « tache appeler le notaire » et « commander trois tuiles » — c'est-a-dire le travail
/// lui-meme. Un titre devine se paie toujours en contenu perdu.
fn title_of(segments: &[Segment]) -> Option<String> {
    let first = segments.first()?;
    let lowered = first.text.trim().to_lowercase();
    let annonce = [
        "note sur", "note à propos", "note a propos", "nouvelle note", "titre :", "titre:",
        "sujet :", "sujet:", "j'ouvre une note sur", "nouvelle note sur",
    ];
    if annonce.iter().any(|needle| lowered.starts_with(needle)) {
        let cleaned = strip_fillers(&first.text);
        let cleaned = cleaned
            .trim_start_matches("titre :")
            .trim_start_matches("titre:")
            .trim_start_matches("sujet :")
            .trim_start_matches("sujet:")
            .trim_start_matches("j'ouvre une note sur")
            .trim_start_matches("nouvelle note sur")
            .trim_start_matches("note à propos")
            .trim_start_matches("note a propos")
            .trim_start_matches("nouvelle note")
            .trim_start_matches("note sur")
            .trim()
            .to_string();
        let cleaned = sentence_case(cleaned.trim());
        let cleaned = cleaned.trim_end_matches('.').to_string();
        if !cleaned.is_empty() {
            return Some(sentence_case(&cleaned));
        }
    }
    None
}

/// Le cœur : une liste de segments horodates devient une dictee structuree.
pub fn transcribe(segments: &[Segment], settings: Settings) -> Dictation {
    let mut prose_parts: Vec<String> = Vec::new();
    let mut tasks: Vec<String> = Vec::new();
    let mut bullets: Vec<String> = Vec::new();
    let mut intents: Vec<Intent> = Vec::new();
    let mut markdown = String::new();

    let title = title_of(segments);
    let skip_first = title.is_some() && !segments.is_empty();
    if let Some(value) = &title {
        markdown.push_str(&format!("# {value}\n\n"));
    }

    let mut in_list = false;
    let mut last_pause = 0i64;

    for (index, segment) in segments.iter().enumerate() {
        if skip_first && index == 0 {
            continue;
        }
        let mut text = segment.text.trim().to_string();
        if text.is_empty() {
            continue;
        }
        if settings.strip_fillers {
            text = strip_fillers(&text);
        }
        text = digits(&text);
        if text.trim().is_empty() {
            continue;
        }
        if settings.restore_punctuation {
            text = sentence_case(&text);
        }
        intents.extend(intents_of(&text));

        if is_task_phrase(&text) {
            let cleaned = strip_prefix_ci(
                &text,
                &["tâche", "tache", "à faire", "a faire", "je dois", "il faut", "note que je dois"],
            );
            let cleaned = sentence_case(&cleaned);
            markdown.push_str(&format!("- [ ] {cleaned}\n"));
            tasks.push(cleaned);
            in_list = false;
            last_pause = segment.pause_before;
            continue;
        }

        // Ordre des tests : une pause longue ouvre une section, une pause moyenne ouvre une liste.
        // Inverser ces deux cas transforme la dictee en une liste unique de plusieurs pages.
        if segment.pause_before >= settings.section_pause_ms && !is_list_marker(&text) {
            markdown.push_str("\n## Note\n\n");
            in_list = false;
            markdown.push_str(&text);
            markdown.push(' ');
            prose_parts.push(text);
        } else if is_list_marker(&text) || segment.pause_before >= settings.paragraph_pause_ms {
            if !in_list {
                markdown.push('\n');
                in_list = true;
            }
            markdown.push_str(&format!("- {text}\n"));
            bullets.push(text.clone());
            prose_parts.push(text);
        } else {
            if in_list {
                markdown.push('\n');
                in_list = false;
            }
            markdown.push_str(&text);
            markdown.push(' ');
            prose_parts.push(text);
        }
        last_pause = segment.pause_before;
    }

    let prose = prose_parts.join(" ").split_whitespace().collect::<Vec<_>>().join(" ");
    let duration_ms = segments
        .last()
        .map(|segment| segment.at + 4000)
        .unwrap_or(0)
        .max(last_pause);

    Dictation {
        words: prose.split_whitespace().count(),
        prose,
        markdown: markdown.trim_end().to_string(),
        title,
        tasks,
        bullets,
        intents,
        duration_ms,
    }
}

/// Un resume court pour l'interface : ce que la dictee va faire, avant de l'appliquer.
pub fn summary(dictation: &Dictation) -> String {
    let mut parts = vec![format!("{} mots", dictation.words)];
    if !dictation.tasks.is_empty() {
        parts.push(format!("{} tâche(s)", dictation.tasks.len()));
    }
    if !dictation.bullets.is_empty() {
        parts.push(format!("{} point(s)", dictation.bullets.len()));
    }
    for intent in &dictation.intents {
        parts.push(intent.kind.clone());
    }
    parts.join(" · ")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn seg(text: &str, at: i64, pause: i64) -> Segment {
        Segment { text: text.into(), at, pause_before: pause }
    }

    #[test]
    fn les_hesitations_disparaissent() {
        let dictation = transcribe(
            &[seg("euh je dois euh rappeler le couvreur, genre demain", 0, 0)],
            Settings::default(),
        );
        assert!(!dictation.markdown.to_lowercase().contains("euh"));
        assert!(!dictation.markdown.to_lowercase().contains("genre"));
        assert!(dictation.markdown.contains("couvreur"));
    }

    #[test]
    fn la_ponctuation_est_remise() {
        let dictation = transcribe(&[seg("le garage est plein de cartons", 0, 0)], Settings::default());
        assert!(dictation.markdown.contains("Le garage est plein de cartons."), "obtenu : {}", dictation.markdown);
    }

    #[test]
    fn il_faut_ouvre_une_tache_pas_une_phrase() {
        let dictation = transcribe(&[seg("il faut appeler le dentiste", 0, 0)], Settings::default());
        assert_eq!(dictation.tasks, vec!["Appeler le dentiste.".to_string()]);
        assert!(dictation.markdown.contains("- [ ] Appeler le dentiste."));
    }

    #[test]
    fn une_tache_dite_a_l_oral_devient_une_case() {
        let dictation = transcribe(
            &[seg("tâche appeler le notaire", 0, 0), seg("il faut commander les tuiles", 9000, 9000)],
            Settings::default(),
        );
        assert_eq!(dictation.tasks.len(), 2);
        assert!(dictation.markdown.contains("- [ ] Appeler le notaire."));
        assert!(dictation.markdown.contains("- [ ] Commander les tuiles."));
    }

    #[test]
    fn les_petits_nombres_passent_en_chiffres() {
        let dictation = transcribe(&[seg("commander trois tuiles et deux sacs", 0, 0)], Settings::default());
        assert!(dictation.markdown.contains("3 tuiles"));
        assert!(dictation.markdown.contains("2 sacs"));
    }

    #[test]
    fn le_un_reste_un_mot() {
        let dictation = transcribe(&[seg("un problème de toiture", 0, 0)], Settings::default());
        assert!(dictation.markdown.contains("Un problème"), "obtenu : {}", dictation.markdown);
    }

    #[test]
    fn une_pause_longue_ouvre_une_section() {
        let dictation = transcribe(
            &[seg("on a parlé de la toiture", 0, 0), seg("autre sujet le garage", 6000, 5000)],
            Settings::default(),
        );
        assert!(dictation.markdown.contains("## Note"));
    }

    #[test]
    fn une_enumeration_devient_une_liste() {
        let dictation = transcribe(
            &[
                seg("voilà ce qu'il faut", 0, 0),
                seg("premièrement le devis", 2000, 1000),
                seg("ensuite les tuiles", 4000, 1000),
                seg("enfin l'échafaudage", 6000, 1000),
            ],
            Settings::default(),
        );
        assert_eq!(dictation.bullets.len(), 3);
        assert!(dictation.markdown.contains("- Premièrement le devis."));
    }

    #[test]
    fn une_annonce_explicite_donne_le_titre_sans_l_avaler() {
        let dictation = transcribe(
            &[seg("note sur la toiture", 0, 0), seg("le couvreur passe lundi", 3000, 3000)],
            Settings::default(),
        );
        // L'annonce est retiree : le titre est le sujet, pas la formule d'introduction.
        assert_eq!(dictation.title.as_deref(), Some("La toiture."));
        assert!(dictation.markdown.starts_with("# La toiture."));
        assert!(dictation.prose.contains("couvreur"), "le corps ne doit rien perdre");
    }

    #[test]
    fn une_phrase_courte_n_est_jamais_prise_pour_un_titre() {
        let dictation = transcribe(
            &[seg("commander les tuiles", 0, 0), seg("et le ciment", 2000, 2000)],
            Settings::default(),
        );
        assert!(dictation.title.is_none());
        assert!(dictation.prose.contains("tuiles"));
    }

    #[test]
    fn les_ordres_sont_releves() {
        let dictation = transcribe(
            &[seg("rappelle-moi le rendez-vous chez le dentiste", 0, 0)],
            Settings::default(),
        );
        let kinds: Vec<&str> = dictation.intents.iter().map(|intent| intent.kind.as_str()).collect();
        assert!(kinds.contains(&"rappel"));
        assert!(kinds.contains(&"rendez-vous"));
    }

    #[test]
    fn une_dictee_vide_ne_produit_pas_de_markdown_fantome() {
        let dictation = transcribe(&[], Settings::default());
        assert_eq!(dictation.markdown, "");
        assert_eq!(dictation.words, 0);
        assert!(dictation.title.is_none());
    }

    #[test]
    fn le_resume_dit_ce_qui_va_se_passer() {
        let dictation = transcribe(
            &[seg("tâche appeler le notaire", 0, 0), seg("urgent pour le rendez-vous de lundi", 4000, 4000)],
            Settings::default(),
        );
        let text = summary(&dictation);
        assert!(text.contains("tâche"), "obtenu : {text}");
        assert!(text.contains("rendez-vous"), "obtenu : {text}");
    }

    #[test]
    fn desactiver_le_nettoyage_laisse_le_texte_brut() {
        let settings = Settings { strip_fillers: false, restore_punctuation: false, ..Settings::default() };
        let dictation = transcribe(&[seg("euh le garage", 0, 0)], settings);
        assert!(dictation.markdown.contains("euh"));
        assert!(!dictation.markdown.ends_with('.'));
    }
}
