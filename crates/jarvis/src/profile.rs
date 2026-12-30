//! Personal Knowledge Profile: durable, structured facts about the owner, seeded into the
//! `memories` table (kind = 'profile') so every Jarvis subsystem (chat context, dreaming,
//! night consolidation) shares the same evolving representation of who he is.
//!
//! Rules carried over from the profile document itself:
//! - facts are dated and revisable, never treated as immutable truth;
//! - seeding is idempotent (deduplicated on kind+text) and provenance is kept in `source`;
//! - the owner can list and delete every seeded fact from the Cerveau UI.

use crate::store::{new_id, now};
use crate::AppState;
use rusqlite::params;
use serde_json::{json, Value};
use std::sync::Arc;

const SOURCE: &str = "personal-knowledge-profile-2026-12-29";

/// Durable facts, kept short and in French (the owner's main language). Volatile items
/// (project statuses, hardware specs) are phrased as "as of 2026-12-29, re-verify" so the
/// memory system treats them as evolving rather than permanent.
pub const PROFILE_FACTS: &[&str] = &[
    "L'utilisateur est un lycéen en Guadeloupe, passionné de technologie, de développement, d'IA et de création numérique.",
    "Il apprend principalement en construisant : expliquer un concept doit déboucher sur une réalisation concrète et testable.",
    "Il préfère être contredit avec des arguments solides plutôt qu'approuvé automatiquement ; distinguer faits vérifiés, hypothèses et recommandations.",
    "Il privilégie le gratuit, l'open-source, l'auto-hébergé et les API gratuites ; ne jamais déclencher de dépense sans son autorisation explicite.",
    "Projet Jarvis : assistant personnel durable (comprendre, se souvenir, raisonner, rechercher, créer, agir, automatiser, anticiper, apprendre, collaborer entre plusieurs modèles).",
    "Travail nocturne souhaité : les providers IA examinent le code de Jarvis, cherchent des bugs, critiquent les solutions d'autres modèles, consolident la mémoire et préparent les missions suivantes ; qualité avant volume d'appels API.",
    "Les changements produits la nuit doivent rester isolés, testés et validés avant intégration ; Jarvis ne doit jamais prétendre avoir exécuté une action non vérifiée.",
    "Langages pratiqués : JavaScript/TypeScript (web), Node.js, Python (automatisation, IA, prototypage), Rust (performance, systèmes), Java (écosystème Minecraft), SQL, PowerShell, Git/GitHub.",
    "Niveau technique variable selon les domaines : explications avancées bienvenues, jamais condescendant, jamais artificiellement simplifié.",
    "Minecraft : impliqué dans BuildTheEarth (construction 1:1, cartographie de territoires réels, QGIS, LiDAR, heightmaps, Axiom, Riptide) et auteur de mods publiés (Modrinth), avec exigence de fidélité géographique et de performance.",
    "Projet Révise : outil de révision scolaire par génération de flashcards/quiz depuis les documents de l'élève ; vérifier son état actuel avant d'affirmer ce qui est développé.",
    "Projet SIGNAL : collectif numérique de jeunes autour du numérique, de l'IA et de la création ; vérifier le statut actuel avant de le considérer actif.",
    "Projets Rust type TerraGen : génération/optimisation de données et de terrains, avec benchmarks réels et mesures plutôt que des optimisations supposées.",
    "My Jarvis : protocole d'agents autorisés sur son PC (fichiers, exécution, bureau) ; la distinction action exécutée vs action annoncée est centrale pour lui.",
    "Design : sensibilité forte (Awwwards, GSAP, Bauhaus, design suisse, néoplasticisme) ; les interfaces doivent avoir une vraie direction artistique, pas un rendu générique généré.",
    "Il aime les technologies expérimentales, les petits projets GitHub peu connus et les architectures issues d'autres domaines (neurosciences, systèmes distribués, robotique).",
    "Environnement principal : Windows, PowerShell, Git, VS Code, Node.js, Python, Rust, Java ; machine de référence Intel i5-1235U / Iris Xe (à revérifier avant toute décision lourde, pas d'infrastructure GPU importante supposée).",
    "Mode de travail : itératif, par passes ; ses retours d'observation sont des éléments de conception à traiter comme des specs, pas comme des opinions à contourner.",
    "Communication : français, tutoiement, ton direct et naturel ; entrer vite dans le sujet, développer sérieusement quand c'est nécessaire, éviter les remplissages et les compliments automatiques.",
    "Pour le code : fichiers précis, commandes exactes, dépendances anticipées, résultat vérifié ; une compilation qui passe n'est pas un projet terminé.",
    "Mémoire souhaitée : évolutive, structurée, traçable, capable de gérer les contradictions et l'obsolescence ; l'utilisateur doit pouvoir consulter, corriger et supprimer ce qui est retenu sur lui.",
    "Centres d'intérêt IA : mémoire non paramétrique, RAG, embeddings, reranking, systèmes multi-agents, orchestration de modèles, coûts/latence, modèles open-source et gratuits.",
    "Création de contenu : productions audiovisuelles documentaires/immersives, Blender, environnements 3D, données géographiques ; exiger des résultats concrets et professionnels, pas des idées génériques.",
    "Guadeloupe : intérêt pour des projets utiles localement (éducation, outils pour lycéens, communautés numériques, vulgarisation, produits créatifs).",
    "Ambition mesurée : juger les projets sur pertinence, fiabilité, cohérence, qualité d'exécution et maintenabilité plutôt que sur la quantité de fonctionnalités.",
];

/// Insert any missing profile facts into `memories`. Idempotent: a fact already present
/// (same kind + text) is skipped. Returns how many were newly inserted.
pub fn seed_profile(state: &Arc<AppState>) -> Result<Value, String> {
    let conn = state.store.lock();
    let mut inserted = 0u32;
    for fact in PROFILE_FACTS {
        let exists: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM memories WHERE kind='profile' AND text=?1",
                params![fact],
                |r| r.get(0),
            )
            .unwrap_or(0);
        if exists == 0 {
            conn.execute(
                "INSERT INTO memories(id, kind, text, source, created_at) VALUES(?1,'profile',?2,?3,?4)",
                params![new_id("mem"), fact, SOURCE, now()],
            )
            .map_err(|e| e.to_string())?;
            inserted += 1;
        }
    }
    Ok(json!({
        "inserted": inserted,
        "total_profile_facts": PROFILE_FACTS.len(),
        "source": SOURCE,
        "note": "faits durables et datés ; vérifie leur actualité avant les décisions importantes",
    }))
}

/// List seeded profile facts (newest first), for the Cerveau profile panel.
pub fn list_profile(state: &Arc<AppState>) -> Result<Vec<Value>, String> {
    let conn = state.store.lock();
    let mut stmt = conn
        .prepare("SELECT id, text, source, created_at FROM memories WHERE kind='profile' ORDER BY created_at DESC, text ASC")
        .map_err(|e| e.to_string())?;
    let rows = stmt
        .query_map([], |r| {
            Ok(json!({
                "id": r.get::<_, String>(0)?,
                "text": r.get::<_, String>(1)?,
                "source": r.get::<_, String>(2)?,
                "created_at": r.get::<_, i64>(3)?,
            }))
        })
        .map_err(|e| e.to_string())?;
    let mut out = Vec::new();
    for row in rows {
        out.push(row.map_err(|e| e.to_string())?);
    }
    Ok(out)
}

/// Delete one profile fact by id (owner correction right).
pub fn delete_profile_fact(state: &Arc<AppState>, id: &str) -> Result<Value, String> {
    let conn = state.store.lock();
    let n = conn
        .execute("DELETE FROM memories WHERE id=?1 AND kind='profile'", params![id])
        .map_err(|e| e.to_string())?;
    if n == 0 {
        return Err("profile fact not found".into());
    }
    Ok(json!({ "ok": true, "deleted": id }))
}

#[tauri::command]
pub fn profile_seed(state: tauri::State<'_, Arc<AppState>>) -> Result<Value, String> {
    seed_profile(state.inner())
}

#[tauri::command]
pub fn profile_list(state: tauri::State<'_, Arc<AppState>>) -> Result<Vec<Value>, String> {
    list_profile(state.inner())
}

#[tauri::command]
pub fn profile_delete(state: tauri::State<'_, Arc<AppState>>, id: String) -> Result<Value, String> {
    delete_profile_fact(state.inner(), &id)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn test_state() -> Arc<AppState> {
        let home = std::env::temp_dir().join(format!("jarvis-prof-{}-{}", std::process::id(), new_id("h")));
        AppState::new(home, Arc::new(|_, _| {})).unwrap()
    }

    #[test]
    fn seed_is_idempotent_and_deletable() {
        let state = test_state();
        let first = seed_profile(&state).unwrap();
        assert_eq!(first.get("inserted").and_then(|v| v.as_u64()), Some(PROFILE_FACTS.len() as u64));
        let second = seed_profile(&state).unwrap();
        assert_eq!(second.get("inserted").and_then(|v| v.as_u64()), Some(0));
        let list = list_profile(&state).unwrap();
        assert_eq!(list.len(), PROFILE_FACTS.len());
        let id = list[0].get("id").and_then(|v| v.as_str()).unwrap().to_string();
        delete_profile_fact(&state, &id).unwrap();
        assert_eq!(list_profile(&state).unwrap().len(), PROFILE_FACTS.len() - 1);
    }
}
