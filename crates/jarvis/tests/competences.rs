//! Les compétences et les sous-agents, éprouvés par l'usage réel : on écrit par l'outil que le
//! modèle appelle, on relit, on cherche, et on vérifie que la trace existe.

use proxtrace_jarvis_lib::{tools, AppState};
use serde_json::json;
use std::sync::Arc;

fn state(name: &str) -> Arc<AppState> {
    let dir = std::env::temp_dir().join(format!("jarvis-appris-{}-{}", name, std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    AppState::new(dir, Arc::new(|_, _| {})).expect("state")
}

#[tokio::test]
async fn a_skill_written_by_the_tool_is_searchable_and_traced() {
    let state = state("search");
    let saved = tools::execute(
        &state,
        "skill_save",
        &json!({
            "title": "Déployer JARVIS sans fermer la fenêtre",
            "when": "quand l'exécutable est verrouillé par le processus en cours",
            "body": "1. Renommer l'ancien binaire.\n2. Copier le nouveau.\n3. Relancer.",
            "tags": ["windows", "build"]
        }),
    )
    .await
    .expect("la compétence doit s'écrire");
    assert_eq!(saved["name"], "deployer-jarvis-sans-fermer-la-fenetre");

    let hits = tools::execute(&state, "skill_search", &json!({"query": "renommer"}))
        .await
        .expect("la recherche doit répondre");
    assert_eq!(
        hits["hits"].as_array().map(|h| h.len()),
        Some(1),
        "la compétence écrite doit être trouvée par son contenu"
    );

    let read = tools::execute(&state, "skill_read", &json!({"name": saved["name"].as_str().unwrap()}))
        .await
        .expect("la lecture doit répondre");
    assert!(read["body"].as_str().unwrap().contains("Renommer"));
    assert_eq!(read["uses"], 1, "une lecture compte comme un usage");

    let traced: i64 = {
        let conn = state.store.lock();
        conn.query_row("SELECT COUNT(*) FROM activity WHERE kind='skill.read'", [], |row| row.get(0))
            .unwrap_or(0)
    };
    assert_eq!(traced, 1, "une lecture de compétence doit laisser une trace dans le journal");
}

#[tokio::test]
async fn saving_twice_keeps_the_history_and_the_count() {
    let state = state("version");
    let first = json!({"title": "Relancer le gardien", "when": "après une mise à jour", "body": "wscript lancer-gardien.vbs"});
    tools::execute(&state, "skill_save", &first).await.expect("première écriture");
    tools::execute(&state, "skill_read", &json!({"name": "relancer-le-gardien"}))
        .await
        .expect("lecture");
    tools::execute(&state, "skill_save", &json!({"title": "Relancer le gardien", "when": "après une mise à jour", "body": "wscript lancer-gardien.vbs\nvérifier pid"}))
        .await
        .expect("seconde écriture");

    let read = tools::execute(&state, "skill_read", &json!({"name": "relancer-le-gardien"}))
        .await
        .expect("lecture");
    assert_eq!(read["version"], 2, "deux écritures font la version 2, la lecture n'en ajoute pas");
    assert_eq!(read["uses"], 2, "la lecture d'avant et celle-ci comptent toutes deux");
    assert!(read["body"].as_str().unwrap().contains("vérifier pid"));
}

#[tokio::test]
async fn a_skill_name_cannot_point_outside_its_folder() {
    let state = state("jail");
    for bad in ["../../secret", "..", "/etc/passwd", "Majuscules"] {
        let attempt = tools::execute(&state, "skill_read", &json!({"name": bad})).await;
        assert!(attempt.is_err(), "le nom {bad} aurait dû être refusé");
    }
}

#[tokio::test]
async fn a_long_task_leaves_a_draft_to_relire() {
    let state = state("brouillon");
    {
        let conn = state.store.lock();
        conn.execute(
            "INSERT INTO messages(id, session_id, role, content, created_at) VALUES('m1','s1','user','réparer la mise à jour de JARVIS',1)",
            [],
        )
        .unwrap();
        for (i, tool) in ["fs_read", "shell_pwsh", "fs_write"].iter().enumerate() {
            conn.execute(
                "INSERT INTO messages(id, session_id, role, content, tool_name, created_at) VALUES(?1,'s1','assistant','',?2,?3)",
                rusqlite::params![format!("a{i}"), tool, 10 + i as i64],
            )
            .unwrap();
        }
    }
    let draft = {
        let conn = state.store.lock();
        state.skills.draft_from_session(&conn, "s1").expect("brouillon")
    };
    let draft = draft.expect("trois outils différents doivent produire un brouillon");
    assert!(draft.name.starts_with("_brouillons/"));
    assert!(state.skills.root().join(&draft.name).join("SKILL.md").exists());
    assert!(draft.body.contains("shell_pwsh"));

    // Une conversation qui n'a rien fait ne produit rien : on n'invente pas de compétence.
    let rien = {
        let conn = state.store.lock();
        state.skills.draft_from_session(&conn, "session-vide").expect("pas d'erreur")
    };
    assert!(rien.is_none());
}

#[tokio::test]
async fn subagents_refuse_bad_batches_and_record_nothing_for_them() {
    let state = state("sous-agents");
    assert!(tools::execute(&state, "subagents_run", &json!({"subagents": []})).await.is_err());
    let five: Vec<serde_json::Value> = (0..5).map(|_| json!({"task": "x"})).collect();
    assert!(tools::execute(&state, "subagents_run", &json!({"subagents": five})).await.is_err());
    assert!(tools::execute(&state, "subagents_run", &json!({"subagents": [{"task": "  "}]})).await.is_err());

    let history = tools::execute(&state, "subagents_status", &json!({"limit": 5}))
        .await
        .expect("l'historique doit répondre");
    assert_eq!(history["runs"].as_array().map(|r| r.len()), Some(0));
}
