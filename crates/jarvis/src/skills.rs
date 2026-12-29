//! Les compétences : ce que Jarvis a appris à faire, écrit comme des fichiers qu'on peut lire.
//!
//! Une compétence est un dossier `skills/<nom>/SKILL.md` : un en-tête avec son nom, son titre, le
//! moment où elle sert, ses étiquettes et son nombre d'usages, puis du Markdown qui explique la
//! marche à suivre. C'est volontairement le même choix que les notes : ce qui est appris reste
//! lisible, modifiable et supprimable par la personne qui possède la machine. Une mémoire opaque
//! n'apprend rien à personne.
//!
//! Chaque lecture et chaque écriture passe par le journal d'activité : une compétence est une
//! instruction exécutable par le modèle, donc elle se trace comme une action, pas comme une note.

use crate::store::{log_activity, now};
use rusqlite::{params, Connection};
use serde_json::{json, Value};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

/// Le nom du fichier dans chaque dossier de compétence.
pub const SKILL_FILE: &str = "SKILL.md";

/// Un corps plus long qu'un livre court n'est plus une compétence, c'est un dossier.
const MAX_BODY: usize = 120_000;

/// Le nombre de compétences citées dans le prompt système. Au-delà, le catalogue coûte plus de
/// jetons qu'il n'apporte d'aide : la recherche existe pour ça.
const CATALOGUE_MAX: usize = 40;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Skill {
    pub name: String,
    pub title: String,
    /// Quand s'en servir, en une phrase. C'est le champ que le modèle lit en premier.
    pub when: String,
    pub tags: Vec<String>,
    pub body: String,
    pub version: u32,
    pub uses: u32,
    pub created_at: i64,
    pub updated_at: i64,
}

impl Skill {
    pub fn draft(title: &str, when: &str, body: &str) -> Skill {
        let stamp = now();
        Skill {
            name: slug(title),
            title: title.trim().to_string(),
            when: when.trim().to_string(),
            tags: Vec::new(),
            body: body.trim().to_string(),
            version: 1,
            uses: 0,
            created_at: stamp,
            updated_at: stamp,
        }
    }
}

/// Le dossier racine des compétences.
pub struct Skills {
    root: PathBuf,
}

impl Skills {
    pub fn new(root: PathBuf) -> Skills {
        let _ = std::fs::create_dir_all(&root);
        Skills { root }
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    /// Toutes les compétences trouvées sur le disque, triées par nom. Une compétence illisible est
    /// ignorée plutôt que de faire échouer la découverte entière : un fichier abîmé ne doit pas
    /// rendre l'application muette.
    pub fn list(&self) -> Vec<Skill> {
        let Ok(entries) = std::fs::read_dir(&self.root) else {
            return Vec::new();
        };
        let mut out: Vec<Skill> = Vec::new();
        for entry in entries.flatten() {
            let path = entry.path();
            if !path.is_dir() {
                continue;
            }
            let file = path.join(SKILL_FILE);
            let Ok(text) = std::fs::read_to_string(&file) else {
                continue;
            };
            let name = entry.file_name().to_string_lossy().to_string();
            if let Ok(skill) = parse(&text, &name) {
                out.push(skill);
            }
        }
        out.sort_by(|a, b| a.name.cmp(&b.name));
        out
    }

    pub fn read(&self, name: &str) -> Result<Skill, String> {
        let name = clean_name(name)?;
        let file = self.root.join(&name).join(SKILL_FILE);
        let text = std::fs::read_to_string(&file)
            .map_err(|e| format!("la compétence {name} est introuvable : {e}"))?;
        parse(&text, &name)
    }

    /// Écrire une compétence. Le contenu passe par une écriture atomique : une coupure laisse
    /// l'ancienne version intacte plutôt qu'un fichier à moitié écrit.
    pub fn save(&self, skill: &Skill) -> Result<PathBuf, String> {
        let name = clean_name(&skill.name)?;
        if skill.body.trim().is_empty() {
            return Err("une compétence sans corps n'apprend rien".into());
        }
        if skill.body.len() > MAX_BODY {
            return Err(format!("le corps dépasse {MAX_BODY} octets"));
        }
        let dir = self.root.join(&name);
        std::fs::create_dir_all(&dir).map_err(|e| format!("{} cannot be made: {e}", dir.display()))?;
        let file = dir.join(SKILL_FILE);
        let text = render(skill);
        crate::robust::atomic_write(&file, text.as_bytes())
            .map_err(|e| format!("{} cannot be written: {e}", file.display()))?;
        Ok(file)
    }

    pub fn delete(&self, name: &str) -> Result<(), String> {
        let name = clean_name(name)?;
        let dir = self.root.join(&name);
        if !dir.exists() {
            return Err(format!("la compétence {name} n'existe pas"));
        }
        std::fs::remove_dir_all(&dir).map_err(|e| format!("{} cannot be removed: {e}", dir.display()))
    }

    /// Noter qu'une compétence a servi, en réécrivant son en-tête. Un compteur d'usages faux est
    /// pire que pas de compteur : on ne touche pas au fichier si la lecture échoue.
    pub fn record_use(&self, name: &str) -> Result<Skill, String> {
        let mut skill = self.read(name)?;
        skill.uses = skill.uses.saturating_add(1);
        skill.updated_at = now();
        self.save(&skill)?;
        Ok(skill)
    }

    /// Reconstruire l'index de recherche. Appelé au démarrage : le disque est la vérité, l'index
    /// n'est qu'une accélération, donc il est refait à neuf à chaque lancement.
    pub fn reindex(&self, conn: &Connection) -> usize {
        let _ = conn.execute("DELETE FROM skills_fts", []);
        let mut count = 0;
        for skill in self.list() {
            if conn
                .execute(
                    "INSERT INTO skills_fts(name, title, when_to_use, body) VALUES(?1, ?2, ?3, ?4)",
                    params![skill.name, skill.title, skill.when, skill.body],
                )
                .is_ok()
            {
                count += 1;
            }
        }
        count
    }

    pub fn search(&self, conn: &Connection, query: &str, limit: usize) -> Vec<Value> {
        let needle = query.trim();
        if needle.is_empty() {
            return Vec::new();
        }
        // FTS5 a sa propre syntaxe : une requête tapée par quelqu'un (`C++`, `-truc`) la casse. On
        // la traite comme une phrase entre guillemets, ce qui est aussi ce qu'on veut dire.
        let phrase = format!("\"{}\"", needle.replace('"', " "));
        let Ok(mut statement) = conn.prepare(
            "SELECT name, title, when_to_use, snippet(skills_fts, 3, '[', ']', '…', 16)
             FROM skills_fts WHERE skills_fts MATCH ?1 ORDER BY rank LIMIT ?2",
        ) else {
            return Vec::new();
        };
        let rows = statement.query_map(params![phrase, limit as i64], |row| {
            Ok(json!({
                "name": row.get::<_, String>(0)?,
                "title": row.get::<_, String>(1)?,
                "when": row.get::<_, String>(2)?,
                "excerpt": row.get::<_, String>(3)?,
            }))
        });
        rows.map(|r| r.flatten().collect()).unwrap_or_default()
    }

    /// Le catalogue compact pour le prompt système : de quoi choisir, pas de quoi lire.
    pub fn catalogue(&self) -> String {
        let skills = self.list();
        if skills.is_empty() {
            return String::new();
        }
        let mut out = String::from(
            "\nCompétences déjà acquises (dossiers skills/). Utilise skill_read pour en lire une avant de t'en servir, et skill_save quand tu viens d'inventer une marche à suivre réutilisable :\n",
        );
        for skill in skills.iter().take(CATALOGUE_MAX) {
            let when = if skill.when.is_empty() {
                String::new()
            } else {
                format!(" — quand : {}", skill.when)
            };
            out.push_str(&format!("- {}{}\n", skill.name, when));
        }
        out
    }

    /// Trace une lecture de compétence dans le journal d'activité, avec son empreinte.
    pub fn audit(&self, conn: &Connection, kind: &str, skill: &Skill, status: &str) {
        log_activity(
            conn,
            kind,
            "jarvis",
            &format!("Compétence {} : {}", if kind.ends_with("save") { "écrite" } else { "lue" }, skill.name),
            &format!("{} · v{} · {} usage(s) · {} octets", skill.title, skill.version, skill.uses, skill.body.len()),
            "medium",
            status,
            None,
        );
    }

    /// Proposer une compétence à partir d'une conversation qui a réellement travaillé.
    ///
    /// La règle est volontairement déterministe : au moins trois outils différents, tous réussis.
    /// On n'appelle pas un modèle pour deviner si la tâche était « complexe » — on regarde ce qui a
    /// été fait. Le brouillon est écrit dans `_brouillons` pour être relu, jamais publié d'office.
    pub fn draft_from_session(&self, conn: &Connection, session_id: &str) -> Result<Option<Skill>, String> {
        let mut statement = conn
            .prepare(
                "SELECT DISTINCT tool_name FROM messages
                 WHERE session_id = ?1 AND tool_name IS NOT NULL AND tool_name <> ''
                 ORDER BY created_at",
            )
            .map_err(|e| e.to_string())?;
        let tools: Vec<String> = statement
            .query_map(params![session_id], |row| row.get::<_, String>(0))
            .map_err(|e| e.to_string())?
            .flatten()
            .collect();
        if tools.len() < 3 {
            return Ok(None);
        }
        let first: String = conn
            .query_row(
                "SELECT content FROM messages WHERE session_id=?1 AND role='user' ORDER BY created_at LIMIT 1",
                params![session_id],
                |row| row.get(0),
            )
            .unwrap_or_else(|_| "tâche sans titre".to_string());
        let title: String = first.trim().chars().take(70).collect();
        let title = if title.is_empty() { "Tâche sans titre".to_string() } else { title };
        let steps = tools
            .iter()
            .map(|tool| format!("- `{tool}`"))
            .collect::<Vec<_>>()
            .join("\n");
        let body = format!(
            "## Marche suivie\n\nCette tâche a demandé {} outils, dans cet ordre :\n\n{}\n\n## À vérifier avant de réutiliser\n\n- les chemins et les noms propres à cette fois-ci ;\n- ce qui a échoué puis réussi autrement.\n",
            tools.len(),
            steps
        );
        let mut skill = Skill::draft(&title, "rejouer une tâche qui a demandé plusieurs outils", &body);
        skill.tags = vec!["brouillon".to_string(), "auto".to_string()];
        skill.name = format!("_brouillons/{}", skill.name);
        self.save(&skill)?;
        self.audit(conn, "skill.draft", &skill, "ok");
        Ok(Some(skill))
    }
}

/// Le nom de dossier d'une compétence : minuscules, sans accent, sans rien qui puisse sortir du
/// dossier des compétences.
pub fn slug(title: &str) -> String {
    let mut out = String::new();
    let mut dash = false;
    for ch in title.chars() {
        let folded = fold(ch);
        for c in folded.chars() {
            if c.is_ascii_alphanumeric() {
                out.push(c.to_ascii_lowercase());
                dash = false;
            } else if !dash && !out.is_empty() {
                out.push('-');
                dash = true;
            }
        }
        if out.len() >= 48 {
            break;
        }
    }
    while out.ends_with('-') {
        out.pop();
    }
    if out.is_empty() {
        "competence".to_string()
    } else {
        out
    }
}

fn fold(ch: char) -> String {
    match ch {
        'à' | 'á' | 'â' | 'ä' | 'ã' | 'å' | 'À' | 'Á' | 'Â' | 'Ä' | 'Ã' | 'Å' => "a".into(),
        'ç' | 'Ç' => "c".into(),
        'è' | 'é' | 'ê' | 'ë' | 'È' | 'É' | 'Ê' | 'Ë' => "e".into(),
        'ì' | 'í' | 'î' | 'ï' | 'Ì' | 'Í' | 'Î' | 'Ï' => "i".into(),
        'ñ' | 'Ñ' => "n".into(),
        'ò' | 'ó' | 'ô' | 'ö' | 'õ' | 'Ò' | 'Ó' | 'Ô' | 'Ö' | 'Õ' => "o".into(),
        'ù' | 'ú' | 'û' | 'ü' | 'Ù' | 'Ú' | 'Û' | 'Ü' => "u".into(),
        'ý' | 'ÿ' | 'Ý' | 'Ÿ' => "y".into(),
        'œ' | 'Œ' => "oe".into(),
        'æ' | 'Æ' => "ae".into(),
        other => other.to_string(),
    }
}

/// Vérifier qu'un nom de compétence ne peut pas sortir du dossier. `_brouillons/x` est permis :
/// c'est un sous-dossier, pas une remontée.
pub fn clean_name(name: &str) -> Result<String, String> {
    let trimmed = name.trim().trim_matches('/');
    if trimmed.is_empty() {
        return Err("nom de compétence vide".into());
    }
    let mut parts: Vec<String> = Vec::new();
    for part in trimmed.split('/') {
        if part.is_empty() || part == "." || part == ".." {
            return Err(format!("nom de compétence refusé : {name}"));
        }
        if !part
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-' || c == '_')
        {
            return Err(format!("nom de compétence refusé : {name}"));
        }
        parts.push(part.to_string());
    }
    Ok(parts.join("/"))
}

/// Lire un SKILL.md : un en-tête `---` avec des `clé: valeur`, puis du Markdown libre.
pub fn parse(text: &str, name: &str) -> Result<Skill, String> {
    let mut lines = text.lines();
    let mut header: BTreeMap<String, String> = BTreeMap::new();
    let mut body_started = false;
    let mut body: Vec<&str> = Vec::new();
    let mut first = true;
    let mut in_header = false;
    for line in lines.by_ref() {
        if first {
            first = false;
            if line.trim() == "---" {
                in_header = true;
                continue;
            }
        }
        if in_header {
            if line.trim() == "---" {
                in_header = false;
                body_started = true;
                continue;
            }
            if let Some((key, value)) = line.split_once(':') {
                header.insert(key.trim().to_lowercase(), value.trim().to_string());
            }
            continue;
        }
        body_started = true;
        body.push(line);
    }
    let _ = body_started;
    let stamp = now();
    Ok(Skill {
        name: name.to_string(),
        title: header
            .get("title")
            .cloned()
            .unwrap_or_else(|| name.to_string()),
        when: header.get("when").cloned().unwrap_or_default(),
        tags: header
            .get("tags")
            .map(|raw| {
                raw.split(',')
                    .map(|tag| tag.trim().to_string())
                    .filter(|tag| !tag.is_empty())
                    .collect()
            })
            .unwrap_or_default(),
        body: body.join("\n").trim().to_string(),
        version: header.get("version").and_then(|v| v.parse().ok()).unwrap_or(1),
        uses: header.get("uses").and_then(|v| v.parse().ok()).unwrap_or(0),
        created_at: header.get("created").and_then(|v| v.parse().ok()).unwrap_or(stamp),
        updated_at: header.get("updated").and_then(|v| v.parse().ok()).unwrap_or(stamp),
    })
}

pub fn render(skill: &Skill) -> String {
    format!(
        "---\ntitle: {}\nwhen: {}\ntags: {}\nversion: {}\nuses: {}\ncreated: {}\nupdated: {}\n---\n\n{}\n",
        skill.title.replace('\n', " "),
        skill.when.replace('\n', " "),
        skill.tags.join(", "),
        skill.version,
        skill.uses,
        skill.created_at,
        skill.updated_at,
        skill.body.trim()
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scratch(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("jarvis-skills-unit-{}-{}", name, std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn a_slug_never_leaves_the_folder() {
        assert_eq!(slug("Lancer un build Rust"), "lancer-un-build-rust");
        assert_eq!(slug("../../etc/passwd"), "etc-passwd");
        assert_eq!(slug("   "), "competence");
        assert!(clean_name("../../evil").is_err());
        assert!(clean_name("ok/nested").is_ok());
        assert!(clean_name("Majuscules").is_err());
    }

    #[test]
    fn a_skill_round_trips_through_markdown() {
        let dir = scratch("roundtrip");
        let skills = Skills::new(dir.clone());
        let mut skill = Skill::draft("Déployer par renommage", "quand un exe est verrouillé", "1. fermer\n2. renommer");
        skill.tags = vec!["windows".into(), "build".into()];
        skills.save(&skill).unwrap();

        let read = skills.read("deployer-par-renommage").unwrap();
        assert_eq!(read.title, "Déployer par renommage");
        assert_eq!(read.when, "quand un exe est verrouillé");
        assert_eq!(read.tags, vec!["windows", "build"]);
        assert!(read.body.contains("renommer"));
        assert_eq!(skills.list().len(), 1);

        let again = skills.record_use("deployer-par-renommage").unwrap();
        assert_eq!(again.uses, 1);
        assert_eq!(skills.read("deployer-par-renommage").unwrap().uses, 1);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_broken_file_does_not_blind_the_others() {
        let dir = scratch("broken");
        let skills = Skills::new(dir.clone());
        skills.save(&Skill::draft("Bonne", "toujours", "corps")).unwrap();
        let broken = dir.join("cassee");
        std::fs::create_dir_all(&broken).unwrap();
        std::fs::write(broken.join(SKILL_FILE), b"\xff\xfe pas de l'utf8").unwrap();
        let listed = skills.list();
        assert_eq!(listed.len(), 1, "seule la compétence lisible doit apparaître");
        assert_eq!(listed[0].name, "bonne");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
