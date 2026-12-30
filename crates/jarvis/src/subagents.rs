//! Les sous-agents : plusieurs exécutions isolées, en parallèle, avec leur propre modèle et leurs
//! propres limites.
//!
//! La délégation existait déjà, une à la fois. Ce module la rend multiple et la borne : quatre au
//! plus en même temps, une tâche par sous-agent, un plafond de durée, et chaque exécution écrite
//! dans la base avec son modèle, sa durée et son issue. Un sous-agent ne voit pas la conversation
//! qui l'a lancé : il reçoit une tâche autonome et rend une réponse. C'est ce qui garantit qu'une
//! exécution parallèle ne peut pas contaminer le fil principal.

use crate::providers::{complete_once_with_target, ProviderTarget};
use crate::store::now;
use crate::AppState;
use rusqlite::params;
use serde_json::{json, Value};
use std::sync::Arc;
use std::time::{Duration, Instant};

/// Combien de sous-agents tournent réellement en même temps.
pub const MAX_PARALLEL: usize = 4;

/// Combien on en accepte dans une seule demande. Au-delà, c'est un lot de travail, pas un appel.
pub const MAX_SPECS: usize = 4;

/// Une tâche plus longue que ça n'est plus une tâche, c'est un fichier mal joint.
const MAX_TASK: usize = 8_000;

/// Bornes de durée : en dessous de dix secondes aucun modèle ne répond, au-delà de cinq minutes on
/// ne parallélise plus, on attend.
const MIN_SECONDS: u64 = 10;
const MAX_SECONDS: u64 = 300;
const DEFAULT_SECONDS: u64 = 90;

const SYSTEM: &str = "Tu es un sous-agent de Jarvis, exécuté sur la machine Windows de son \
propriétaire. Tu reçois une tâche autonome et tu y réponds directement, dans la langue de la tâche. \
Tu n'as pas d'outils : produis le résultat lui-même, pas un plan pour l'obtenir. Sois concret et \
court. Si la tâche demande une information que tu n'as pas, dis-le en une phrase au lieu d'inventer.";

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Spec {
    pub name: String,
    pub task: String,
    pub model: Option<String>,
    pub preset: Option<String>,
    pub max_seconds: u64,
    /// Prompt système dédié (un rôle d'équipe, par ex.). `None` = le prompt sous-agent générique.
    pub system: Option<String>,
}

#[derive(Clone, Debug)]
pub struct Outcome {
    pub name: String,
    pub model: String,
    pub preset: String,
    pub answer: String,
    pub error: Option<String>,
    pub ms: u64,
}

impl Outcome {
    fn failed(spec: &Spec, error: String, ms: u64) -> Outcome {
        Outcome {
            name: spec.name.clone(),
            model: spec.model.clone().unwrap_or_default(),
            preset: spec.preset.clone().unwrap_or_default(),
            answer: String::new(),
            error: Some(error),
            ms,
        }
    }

    pub fn to_json(&self) -> Value {
        json!({
            "name": self.name,
            "model": self.model,
            "preset": self.preset,
            "answer": self.answer,
            "error": self.error,
            "ms": self.ms,
        })
    }
}

/// Lire les sous-agents demandés par le modèle. Refuser tôt et clairement vaut mieux que lancer
/// trois tâches vides et rendre trois erreurs de fournisseur.
pub fn parse_specs(args: &Value) -> Result<Vec<Spec>, String> {
    let raw = args
        .get("subagents")
        .and_then(Value::as_array)
        .ok_or_else(|| "subagents_run attend une liste « subagents »".to_string())?;
    if raw.is_empty() {
        return Err("aucun sous-agent demandé".into());
    }
    if raw.len() > MAX_SPECS {
        return Err(format!("{MAX_SPECS} sous-agents au maximum par appel, {} demandés", raw.len()));
    }
    let mut out = Vec::new();
    for (index, item) in raw.iter().enumerate() {
        let task = item
            .get("task")
            .and_then(Value::as_str)
            .unwrap_or("")
            .trim()
            .to_string();
        if task.is_empty() {
            return Err(format!("le sous-agent {} n'a pas de tâche", index + 1));
        }
        if task.len() > MAX_TASK {
            return Err(format!(
                "la tâche du sous-agent {} dépasse {MAX_TASK} octets : découpe-la",
                index + 1
            ));
        }
        let name = item
            .get("name")
            .and_then(Value::as_str)
            .map(|n| n.trim().to_string())
            .filter(|n| !n.is_empty())
            .unwrap_or_else(|| format!("sous-agent-{}", index + 1));
        let seconds = item
            .get("max_seconds")
            .and_then(Value::as_u64)
            .unwrap_or(DEFAULT_SECONDS)
            .clamp(MIN_SECONDS, MAX_SECONDS);
        out.push(Spec {
            name,
            task,
            model: item
                .get("model")
                .and_then(Value::as_str)
                .map(|m| m.trim().to_string())
                .filter(|m| !m.is_empty()),
            preset: item
                .get("preset")
                .and_then(Value::as_str)
                .map(|p| p.trim().to_string())
                .filter(|p| !p.is_empty()),
            max_seconds: seconds,
            system: item
                .get("system")
                .and_then(Value::as_str)
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty()),
        });
    }
    Ok(out)
}

/// Lancer plusieurs sous-agents et rendre leurs réponses dans l'ordre où elles arrivent.
///
/// Chacun est borné par sa propre durée : un fournisseur lent ne bloque pas les autres, et un
/// sous-agent qui dépasse son plafond est rendu en échec au lieu d'être attendu indéfiniment.
pub async fn run_many(state: &Arc<AppState>, specs: Vec<Spec>) -> Vec<Outcome> {
    let total = specs.len();
    let (tx, mut rx) = tokio::sync::mpsc::channel::<Outcome>(total.max(1));
    let gate = Arc::new(tokio::sync::Semaphore::new(MAX_PARALLEL));
    let mut handles = Vec::new();
    for spec in specs {
        let state = state.clone();
        let tx = tx.clone();
        let gate = gate.clone();
        handles.push(tokio::spawn(async move {
            let permit = gate.acquire_owned().await;
            let outcome = run_one(&state, &spec).await;
            drop(permit);
            let _ = tx.send(outcome).await;
        }));
    }
    drop(tx);
    let mut outcomes = Vec::with_capacity(total);
    while let Some(outcome) = rx.recv().await {
        outcomes.push(outcome);
    }
    for handle in handles {
        let _ = handle.await;
    }
    outcomes
}

async fn run_one(state: &Arc<AppState>, spec: &Spec) -> Outcome {
    let started = Instant::now();
    let target = match spec.preset.as_deref() {
        Some(preset) => ProviderTarget::from_preset(state, preset, spec.model.as_deref()),
        None => Ok(ProviderTarget::from_state(state)),
    };
    let target = match target {
        Ok(target) => target,
        Err(error) => return Outcome::failed(spec, error, started.elapsed().as_millis() as u64),
    };
    let answer = tokio::time::timeout(
        Duration::from_secs(spec.max_seconds),
        complete_once_with_target(state, &target, &spec.task, Some(spec.system.as_deref().unwrap_or(SYSTEM)), spec.model.as_deref()),
    )
    .await;
    let ms = started.elapsed().as_millis() as u64;
    match answer {
        Ok(Ok(text)) => Outcome {
            name: spec.name.clone(),
            model: if target.model.is_empty() {
                spec.model.clone().unwrap_or_default()
            } else {
                target.model.clone()
            },
            preset: target.preset.clone(),
            answer: text,
            error: None,
            ms,
        },
        Ok(Err(error)) => Outcome::failed(spec, error, ms),
        Err(_) => Outcome::failed(
            spec,
            format!("dépassement du plafond de {} secondes", spec.max_seconds),
            ms,
        ),
    }
}

/// Écrire une exécution dans la base : ce qui a été demandé, par quel modèle, en combien de temps,
/// et ce qui en est sorti. Sans cette trace, un sous-agent est une dépense invisible.
pub fn record(state: &Arc<AppState>, spec: &Spec, outcome: &Outcome) {
    let conn = state.store.lock();
    let _ = conn.execute(
        "INSERT INTO subagent_runs(id, name, task, model, preset, status, answer, error, started_at, ended_at, ms)
         VALUES(?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?9, ?10)",
        params![
            crate::store::new_id("sub"),
            outcome.name,
            spec.task,
            outcome.model,
            outcome.preset,
            if outcome.error.is_some() { "failed" } else { "ok" },
            outcome.answer,
            outcome.error,
            now(),
            outcome.ms as i64
        ],
    );
}

pub fn history(state: &Arc<AppState>, limit: usize) -> Vec<Value> {
    let conn = state.store.lock();
    let Ok(mut statement) = conn.prepare(
        "SELECT name, model, preset, status, error, ms, ended_at FROM subagent_runs
         ORDER BY ended_at DESC LIMIT ?1",
    ) else {
        return Vec::new();
    };
    let rows = statement.query_map(params![limit as i64], |row| {
        Ok(json!({
            "name": row.get::<_, String>(0)?,
            "model": row.get::<_, Option<String>>(1)?,
            "preset": row.get::<_, Option<String>>(2)?,
            "status": row.get::<_, String>(3)?,
            "error": row.get::<_, Option<String>>(4)?,
            "ms": row.get::<_, Option<i64>>(5)?,
            "at": row.get::<_, Option<i64>>(6)?,
        }))
    });
    rows.map(|r| r.flatten().collect()).unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn limits_are_applied_before_anything_runs() {
        let args = json!({"subagents": [
            {"task": "résume ce fichier", "max_seconds": 5000},
            {"task": "compare ces deux approches", "model": "un-autre-modele"}
        ]});
        let specs = parse_specs(&args).unwrap();
        assert_eq!(specs.len(), 2);
        assert_eq!(specs[0].max_seconds, MAX_SECONDS, "un plafond trop haut est ramené au maximum");
        assert_eq!(specs[0].name, "sous-agent-1");
        assert_eq!(specs[1].model.as_deref(), Some("un-autre-modele"));
        assert_eq!(specs[1].max_seconds, DEFAULT_SECONDS);
    }

    #[test]
    fn bad_batches_are_refused_with_a_reason() {
        assert!(parse_specs(&json!({})).is_err(), "liste absente");
        assert!(parse_specs(&json!({"subagents": []})).is_err(), "liste vide");
        assert!(parse_specs(&json!({"subagents": [{"task": "   "}]})).is_err(), "tâche vide");
        let too_many: Vec<Value> = (0..5).map(|_| json!({"task": "x"})).collect();
        let refused = parse_specs(&json!({"subagents": too_many}));
        assert!(refused.is_err(), "cinq sous-agents dépassent le plafond");
        let huge = "a".repeat(MAX_TASK + 1);
        assert!(parse_specs(&json!({"subagents": [{"task": huge}]})).is_err(), "tâche trop longue");
    }

    #[test]
    fn a_floor_is_put_under_the_duration() {
        let specs = parse_specs(&json!({"subagents": [{"task": "x", "max_seconds": 1}]})).unwrap();
        assert_eq!(specs[0].max_seconds, MIN_SECONDS);
    }
}
