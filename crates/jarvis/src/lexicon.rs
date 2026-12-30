//! Les mots qui se disent mal et s'ecrivent de travers.
//!
//! Une dictee bute toujours sur trois familles : les noms propres techniques (« github »,
//! « javascript », « postgresql »), les sigles (« api », « ssh », « dns »), et les mots anglais
//! melanges a du francais. Un correcteur orthographique generaliste les « francise » : il ecrit
//! « Github » ou « Api », ce qui est faux.
//!
//! Ce module ne traduit rien et ne devine rien : il connait une liste de termes et retablit leur
//! ecriture exacte. Trois operations :
//!   - `apply`      : reecrit un texte, sigles espaces compris (« A P I » -> « API ») ;
//!   - `split_join` : recolle ce que la reconnaissance vocale a coupe (« cloud flare ») ;
//!   - `unknown`    : liste les mots inconnus qui reviennent, pour proposer de les ajouter.
//!
//! Regle : un mot anglais n'est **jamais** traduit ni accorde. On garde « deploy », « commit »,
//! « build » tels quels — c'est ainsi que la personne les a dits.

use std::collections::BTreeMap;

#[derive(Debug, Clone, Default)]
pub struct Lexicon {
    /// cle en minuscules -> ecriture exacte.
    terms: BTreeMap<String, String>,
    /// formes coupees par la reconnaissance vocale -> ecriture exacte.
    joins: BTreeMap<String, String>,
}

const CANONIQUES: &[(&str, &str)] = &[
    ("github", "GitHub"), ("gitlab", "GitLab"), ("git", "git"), ("javascript", "JavaScript"),
    ("typescript", "TypeScript"), ("nodejs", "Node.js"), ("node.js", "Node.js"),
    ("react", "React"), ("tauri", "Tauri"), ("rust", "Rust"), ("cargo", "cargo"),
    ("sqlite", "SQLite"), ("postgresql", "PostgreSQL"), ("postgres", "PostgreSQL"),
    ("mysql", "MySQL"), ("redis", "Redis"), ("docker", "Docker"), ("kubernetes", "Kubernetes"),
    ("powershell", "PowerShell"), ("cmd", "cmd"), ("bash", "bash"), ("python", "Python"),
    ("java", "Java"), ("kotlin", "Kotlin"), ("swift", "Swift"), ("flutter", "Flutter"),
    ("android", "Android"), ("ios", "iOS"), ("windows", "Windows"), ("linux", "Linux"),
    ("macos", "macOS"), ("cloudflare", "Cloudflare"), ("cloudflared", "cloudflared"),
    ("my-jarvis", "My Jarvis"), ("jarvis", "JARVIS"), ("mods", "Mods"), ("obs", "OBS"),
    ("api", "API"), ("cli", "CLI"), ("sdk", "SDK"), ("ssh", "SSH"), ("tls", "TLS"),
    ("ssl", "SSL"), ("dns", "DNS"), ("http", "HTTP"), ("https", "HTTPS"), ("json", "JSON"),
    ("yaml", "YAML"), ("toml", "TOML"), ("csv", "CSV"), ("html", "HTML"), ("css", "CSS"),
    ("sql", "SQL"), ("jwt", "JWT"), ("oauth", "OAuth"), ("uuid", "UUID"), ("url", "URL"),
    ("ui", "UI"), ("ux", "UX"), ("ipc", "IPC"), ("gpu", "GPU"), ("cpu", "CPU"), ("ram", "RAM"),
    ("ssd", "SSD"), ("usb", "USB"),
];

const MOTS_ANGLAIS: &[&str] = &[
    "deploy", "build", "commit", "push", "pull", "merge", "branch", "tag", "release", "backup",
    "backlog", "sprint", "todo", "done", "bug", "fix", "patch", "log", "logs", "token", "socket",
    "webhook", "endpoint", "payload", "cache", "queue", "job", "cron", "timeout", "retry",
    "fallback", "rollback", "sandbox", "prompt", "skill", "skills", "workflow", "pipeline",
    "cluster", "gateway", "tunnel", "proxy",
];

/// Mots trop courants pour meriter une place dans le lexique : les proposer noierait les vrais
/// candidats (noms de projets, d'outils, de personnes).
const COMMUNS: &[&str] = &[
    "module", "modules", "fichier", "fichiers", "projet", "projets", "dossier", "dossiers",
    "machine", "machines", "version", "versions", "systeme", "service", "services", "probleme",
    "solution", "idee", "idees", "temps", "moment", "journee", "semaine", "matin", "soir",
    "travail", "chose", "choses", "truc", "trucs", "partie", "parties", "note", "notes",
    "tache", "taches", "aujourd", "demain", "hier", "apres", "avant", "pendant", "encore",
];

impl Lexicon {
    pub fn builtin() -> Self {
        let mut terms = BTreeMap::new();
        for &(key, exact) in CANONIQUES {
            terms.insert(key.to_string(), exact.to_string());
        }
        for &mot in MOTS_ANGLAIS {
            terms.insert(mot.to_string(), mot.to_string());
        }
        let mut joins = BTreeMap::new();
        for (coupe, exact) in [
            ("git hub", "GitHub"), ("git lab", "GitLab"), ("cloud flare", "Cloudflare"),
            ("cloud flared", "cloudflared"), ("post gre", "PostgreSQL"), ("post gres", "PostgreSQL"),
            ("type script", "TypeScript"), ("java script", "JavaScript"), ("node js", "Node.js"),
            ("power shell", "PowerShell"), ("my sequel", "MySQL"), ("kuber netes", "Kubernetes"),
            ("dockeur", "Docker"), ("jarvis", "JARVIS"), ("prox trace", "My Jarvis"),
            ("obs studio", "OBS Studio"), ("no code", "no-code"),
        ] {
            joins.insert(coupe.to_string(), exact.to_string());
        }
        Lexicon { terms, joins }
    }

    /// Ecriture exacte d'un mot connu, ou `None`.
    pub fn canonical(&self, word: &str) -> Option<String> {
        let key = word.trim().to_lowercase();
        self.terms.get(&key).cloned()
    }

    pub fn knows(&self, word: &str) -> bool {
        self.canonical(word).is_some()
    }

    /// Ajoute un terme appris (par exemple un nom de projet).
    pub fn remember(&mut self, word: &str) {
        let trimmed = word.trim();
        if trimmed.chars().count() < 2 {
            return;
        }
        self.terms.insert(trimmed.to_lowercase(), trimmed.to_string());
    }

    /// Recopie le vocabulaire d'un corpus : les mots qui apparaissent au moins deux fois avec une
    /// majuscule interne ou un point (« My Jarvis », « Node.js ») sont retenus.
    pub fn learn(&mut self, corpus: &[String]) {
        let mut counts: BTreeMap<String, (usize, String)> = BTreeMap::new();
        for text in corpus {
            for raw in text.split(|c: char| c.is_whitespace() || c == ',' || c == '.' || c == ';') {
                let word: String = raw.chars().filter(|c| c.is_alphanumeric() || *c == '.' || *c == '-').collect();
                if word.chars().count() < 3 {
                    continue;
                }
                let has_inner_upper = word.chars().skip(1).any(|c| c.is_uppercase());
                let has_dot = word.contains('.') && word.chars().next().map(|c| c.is_alphabetic()).unwrap_or(false);
                if !has_inner_upper && !has_dot {
                    continue;
                }
                let entry = counts.entry(word.to_lowercase()).or_insert((0, word.clone()));
                entry.0 += 1;
                if word.chars().filter(|c| c.is_uppercase()).count() > entry.1.chars().filter(|c| c.is_uppercase()).count() {
                    entry.1 = word;
                }
            }
        }
        for (key, (count, exact)) in counts {
            if count >= 2 && !self.terms.contains_key(&key) {
                self.terms.insert(key, exact);
            }
        }
    }

    /// Reecrit un texte : recolle les mots coupes, retablit les sigles espaces, corrige la casse.
    pub fn apply(&self, text: &str) -> String {
        let mut lowered = format!(" {} ", text.to_lowercase());
        for (coupe, exact) in &self.joins {
            lowered = lowered.replace(&format!(" {coupe} "), &format!(" {} ", exact.to_lowercase()));
        }
        let mut out: Vec<String> = Vec::new();
        for word in lowered.split_whitespace() {
            // Sigle epelle : « a p i » -> « API ». On exige trois lettres seules au moins.
            out.push(word.to_string());
        }

        // Les sigles espaces se traitent avant le mot a mot, sinon « a », « p », « i » sont separes.
        let mut rebuilt: Vec<String> = Vec::new();
        let mut index = 0usize;
        while index < out.len() {
            let mut taken = 1usize;
            for size in (2..=5).rev() {
                if index + size > out.len() {
                    continue;
                }
                let candidate: String = out[index..index + size].join("");
                if let Some(exact) = self.terms.get(&candidate) {
                    if exact.chars().all(|c| c.is_uppercase() || c.is_ascii_digit()) && candidate.chars().count() >= 2 {
                        rebuilt.push(exact.clone());
                        taken = size;
                        break;
                    }
                }
            }
            if taken == 1 {
                let word = &out[index];
                let stripped: String = word.chars().filter(|c| c.is_alphanumeric() || *c == '.' || *c == '-').collect();
                let prefix: String = word.chars().take_while(|c| !c.is_alphanumeric()).collect();
                let suffix_len = word.chars().rev().take_while(|c| !c.is_alphanumeric()).count();
                let suffix: String = word.chars().skip(word.chars().count() - suffix_len).collect();
                match self.canonical(&stripped) {
                    Some(exact) => rebuilt.push(format!("{prefix}{exact}{suffix}")),
                    None => rebuilt.push(word.clone()),
                }
            }
            index += taken;
        }
        rebuilt.join(" ")
    }

    /// Les mots qui ne sont pas connus et qui reviennent : a proposer pour le lexique.
    pub fn unknown(&self, text: &str, minimum: usize) -> Vec<String> {
        let mut counts: BTreeMap<String, (usize, String)> = BTreeMap::new();
        for raw in text.split_whitespace() {
            let word: String = raw.chars().filter(|c| c.is_alphanumeric() || *c == '.' || *c == '-').collect();
            if word.chars().count() < minimum || self.knows(&word) {
                continue;
            }
            if COMMUNS.contains(&word.to_lowercase().as_str()) {
                continue;
            }
            let entry = counts.entry(word.to_lowercase()).or_insert((0, word.clone()));
            entry.0 += 1;
        }
        let mut out: Vec<(usize, String)> = counts.into_values().collect();
        out.sort_by(|a, b| b.0.cmp(&a.0).then(a.1.cmp(&b.1)));
        out.into_iter().map(|(_, word)| word).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn les_noms_techniques_retrouvent_leur_casse() {
        let lexicon = Lexicon::builtin();
        assert_eq!(lexicon.apply("ouvre github et javascript").contains("GitHub"), true);
        assert!(lexicon.apply("ouvre github et javascript").contains("JavaScript"));
        assert!(lexicon.apply("postgresql").contains("PostgreSQL"));
    }

    #[test]
    fn un_sigle_epelle_est_recollé() {
        let lexicon = Lexicon::builtin();
        assert_eq!(lexicon.apply("appelle l a p i"), "appelle l API");
        assert_eq!(lexicon.apply("le s s h est tombe"), "le SSH est tombe");
    }

    #[test]
    fn les_mots_coupes_sont_recolles() {
        let lexicon = Lexicon::builtin();
        assert!(lexicon.apply("cloud flare est tombe").contains("Cloudflare"));
        assert!(lexicon.apply("git hub et git lab").contains("GitHub"));
        assert!(lexicon.apply("power shell").contains("PowerShell"));
    }

    #[test]
    fn les_mots_anglais_ne_sont_pas_traduits_ni_accordes() {
        let lexicon = Lexicon::builtin();
        let out = lexicon.apply("fais un commit puis un deploy et un rollback");
        assert!(out.contains("commit"));
        assert!(out.contains("deploy"));
        assert!(out.contains("rollback"));
        assert!(!out.contains("deploiement"));
    }

    #[test]
    fn le_francais_courant_traverse_intact() {
        let lexicon = Lexicon::builtin();
        assert_eq!(lexicon.apply("il faut appeler le couvreur"), "il faut appeler le couvreur");
    }

    #[test]
    fn un_terme_connu_garde_sa_ponctuation() {
        let lexicon = Lexicon::builtin();
        assert_eq!(lexicon.apply("(api)"), "(API)");
        assert_eq!(lexicon.apply("api,"), "API,");
    }

    #[test]
    fn la_ponctuation_separee_ne_casse_rien() {
        let lexicon = Lexicon::builtin();
        assert_eq!(lexicon.apply("le dns, le tls et le https"), "le DNS, le TLS et le HTTPS");
    }

    #[test]
    fn le_vocabulaire_des_notes_est_appris() {
        let mut lexicon = Lexicon::builtin();
        let corpus = vec![
            "on travaille sur ChevalDeTroie aujourd'hui".to_string(),
            "ChevalDeTroie est un projet interne".to_string(),
        ];
        lexicon.learn(&corpus);
        assert_eq!(lexicon.canonical("chevaldetroie").as_deref(), Some("ChevalDeTroie"));
        assert!(lexicon.apply("ouvre chevaldetroie").contains("ChevalDeTroie"));
    }

    #[test]
    fn un_mot_vu_une_seule_fois_n_est_pas_appris() {
        let mut lexicon = Lexicon::builtin();
        lexicon.learn(&vec!["une fois Seulement".to_string()]);
        assert!(!lexicon.knows("seulement"));
    }

    #[test]
    fn les_inconnus_revenants_sont_listes() {
        let lexicon = Lexicon::builtin();
        let text = "le module zorblax et encore zorblax puis kryptonite";
        let unknown = lexicon.unknown(text, 6);
        assert_eq!(unknown.first().map(String::as_str), Some("zorblax"));
        assert!(unknown.contains(&"kryptonite".to_string()));
        assert!(!unknown.contains(&"module".to_string()));
    }

    #[test]
    fn un_mot_rappele_a_la_main_est_reconnu() {
        let mut lexicon = Lexicon::builtin();
        lexicon.remember("Zorblax");
        assert_eq!(lexicon.apply("le module zorblax"), "le module Zorblax");
    }
}
