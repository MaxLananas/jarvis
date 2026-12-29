//! #19 Proactive Context Engine: generates high-signal suggestions from local state.

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProactiveSuggestion {
    pub id: String,
    pub severity: String, // "info" | "warn" | "urgent"
    pub title: String,
    pub detail: String,
    pub suggested_action: String,
}

#[derive(Debug, Clone, Default)]
pub struct ContextSnapshot {
    pub local_hour: u32,
    pub failed_night_jobs: usize,
    pub rate_limited_providers: usize,
    pub pending_tasks: usize,
    pub unsaved_snapshots: usize,
}

pub fn evaluate(ctx: &ContextSnapshot) -> Vec<ProactiveSuggestion> {
    let mut out = Vec::new();
    if ctx.failed_night_jobs > 0 {
        out.push(ProactiveSuggestion {
            id: "pro_night_fail".into(),
            severity: "warn".into(),
            title: format!("{} tâche(s) nocturne(s) en échec", ctx.failed_night_jobs),
            detail: "Certaines tâches du worker de nuit nécessitent une revue ou un autre provider gratuit.".into(),
            suggested_action: "Relancer avec rotation automatique des providers".into(),
        });
    }
    if ctx.rate_limited_providers > 0 {
        out.push(ProactiveSuggestion {
            id: "pro_rate_limit".into(),
            severity: "info".into(),
            title: format!("{} provider(s) en cooldown", ctx.rate_limited_providers),
            detail: "La rotation automatique bascule vers le prochain fournisseur disponible.".into(),
            suggested_action: "Voir le statut des quotas".into(),
        });
    }
    if ctx.local_hour >= 23 || ctx.local_hour < 5 {
        out.push(ProactiveSuggestion {
            id: "pro_late_night".into(),
            severity: "info".into(),
            title: "Session tardive détectée".into(),
            detail: "Tu peux confier les tâches longues au worker nocturne pendant que le PC tourne.".into(),
            suggested_action: "Mettre les tâches en file nocturne".into(),
        });
    }
    if ctx.pending_tasks >= 10 {
        out.push(ProactiveSuggestion {
            id: "pro_task_backlog".into(),
            severity: "info".into(),
            title: format!("{} tâches en attente", ctx.pending_tasks),
            detail: "Veux-tu que Jarvis priorise et découpe le backlog en 3 objectifs clairs ?".into(),
            suggested_action: "Lancer la priorisation automatique".into(),
        });
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn evaluates_high_signal_alerts() {
        let out = evaluate(&ContextSnapshot {
            local_hour: 2,
            failed_night_jobs: 2,
            rate_limited_providers: 1,
            pending_tasks: 12,
            unsaved_snapshots: 0,
        });
        assert_eq!(out.len(), 4);
    }
}
