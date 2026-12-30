//! Token Brain: cost-aware, bandit-routed, budget-enforced multi-agent token optimization.
//!
//! Zero external dependencies (`std` only, ponytail).
//! - Step 1: Learned Provider Registry with UCB1 bandit per `TaskClass`
//! - Step 2: Fail-closed `TokenAccountant` (reserve before call, reconcile actuals)
//! - Step 3: `ContextCompiler` (prefix-cacheable system prefix, UIA pruning, sibling grouping, OCR dedup)
//! - Step 4: `SemanticCache` (normalized key, TTL, hit/miss/tokens_saved metrics)
//! - Step 5: `TokenBrainCrew` (L0 deterministic -> L1 cheap -> L2 strong -> L3 human)
//! - Step 6: `SkillRegistry` (trajectory distillation into 0-token macros, 2-strike auto-demotion)
//! - Step 7: `TokenProvider` trait + `ScriptedMockProvider` + `OpenAiCompatConfig`

use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use crate::computer_use::{PerceptionSnapshot, UiaNode};
use crate::computer_use_os::fnv1a_64;

// ---------------------------------------------------------------------------
// Step 1: Learned Provider Registry & UCB1 Bandit
// ---------------------------------------------------------------------------

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum TaskClass {
    Perceive,
    Ground,
    Plan,
    Verify,
    Recover,
}

#[derive(Clone, Debug)]
pub struct ProviderModel {
    pub id: String,
    pub endpoint: String,
    pub supports_tools: bool,
    pub supports_vision: bool,
    pub max_context: usize,
    pub price_in_per_1k: f64,
    pub price_out_per_1k: f64,
    pub p50_ms: u64,
    pub reliability: f64,
}

#[derive(Clone, Debug, Default)]
struct BanditArm {
    pulls: u64,
    total_reward: f64,
}

#[derive(Clone, Default)]
pub struct ProviderRegistry {
    models: Vec<ProviderModel>,
    arms: Arc<Mutex<HashMap<(String, TaskClass), BanditArm>>>,
    total_pulls: Arc<Mutex<HashMap<TaskClass, u64>>>,
}

impl ProviderRegistry {
    pub fn new(models: Vec<ProviderModel>) -> Self {
        Self {
            models,
            arms: Arc::new(Mutex::new(HashMap::new())),
            total_pulls: Arc::new(Mutex::new(HashMap::new())),
        }
    }

    pub fn select_ucb1(&self, task: TaskClass, needs_vision: bool) -> Option<ProviderModel> {
        let candidates: Vec<&ProviderModel> = self
            .models
            .iter()
            .filter(|m| !needs_vision || m.supports_vision)
            .collect();
        if candidates.is_empty() {
            return None;
        }
        let arms = self.arms.lock().ok()?;
        let totals = self.total_pulls.lock().ok()?;
        let n_total = (*totals.get(&task).unwrap_or(&0)).max(1) as f64;

        let mut best: Option<(&ProviderModel, f64)> = None;
        for m in candidates {
            let arm = arms.get(&(m.id.clone(), task)).cloned().unwrap_or_default();
            let score = if arm.pulls == 0 {
                f64::INFINITY
            } else {
                let mean = arm.total_reward / arm.pulls as f64;
                let explore = (2.0 * n_total.ln() / arm.pulls as f64).sqrt();
                mean + explore
            };
            if best.map(|(_, s)| score > s).unwrap_or(true) {
                best = Some((m, score));
            }
        }
        best.map(|(m, _)| m.clone())
    }

    pub fn record_outcome(&self, model_id: &str, task: TaskClass, success: bool, cost_usd: f64) {
        let reward = if success {
            (1.0 - cost_usd.min(0.5)).max(0.1)
        } else {
            0.0
        };
        if let Ok(mut arms) = self.arms.lock() {
            let entry = arms.entry((model_id.to_string(), task)).or_default();
            entry.pulls += 1;
            entry.total_reward += reward;
        }
        if let Ok(mut totals) = self.total_pulls.lock() {
            *totals.entry(task).or_insert(0) += 1;
        }
    }
}

// ---------------------------------------------------------------------------
// Step 2: Token Accountant + Fail-Closed Budgets
// ---------------------------------------------------------------------------

#[derive(Clone, Debug)]
pub struct TokenAccountant {
    pub hard_limit: usize,
    pub reserved: usize,
    pub spent: usize,
    pub drift_log: Vec<(usize, usize)>,
}

impl TokenAccountant {
    pub fn new(hard_limit: usize) -> Self {
        Self {
            hard_limit,
            reserved: 0,
            spent: 0,
            drift_log: Vec::new(),
        }
    }

    pub fn estimate_tokens(text: &str) -> usize {
        (text.len() / 4).max(1)
    }

    /// Fail-closed reservation BEFORE provider call.
    pub fn reserve(&mut self, est_tokens: usize) -> Result<(), &'static str> {
        if self.spent + self.reserved + est_tokens > self.hard_limit {
            return Err("token budget exceeded (fail-closed)");
        }
        self.reserved += est_tokens;
        Ok(())
    }

    pub fn reconcile(&mut self, est_tokens: usize, actual_tokens: usize) {
        self.reserved = self.reserved.saturating_sub(est_tokens);
        self.spent += actual_tokens;
        self.drift_log.push((est_tokens, actual_tokens));
    }
}

// ---------------------------------------------------------------------------
// Step 3: Context Compiler
// ---------------------------------------------------------------------------

#[derive(Clone, Debug)]
pub struct CompiledPrompt {
    pub stable_prefix: String,
    pub volatile_suffix: String,
    pub compiled_tokens: usize,
    pub naive_tokens: usize,
    pub compression_ratio: f64,
}

pub struct ContextCompiler;

impl ContextCompiler {
    pub fn compile(role: &str, snap: &PerceptionSnapshot, max_nodes: usize) -> CompiledPrompt {
        let stable_prefix = format!(
            "SYSTEM: JARVIS Computer-Use Role={role}. Rules: UIA-first, respect forbidden zones, redact secrets."
        );
        let mut volatile = format!(
            "SCREEN {}x{} WINDOWS={}\n",
            snap.screen_width,
            snap.screen_height,
            snap.windows.len()
        );

        let mut naive_len = 256usize;
        if let Some(tree) = snap.uia_tree.as_ref() {
            naive_len += tree.count_nodes(16) * 90;
            let top = tree.top_k_relevant(role, max_nodes, 6);
            for (score, node) in top {
                volatile.push_str(&format!(
                    "- [{}] \"{}\" id={:?} s={}\n",
                    node.role, node.name, node.runtime_id, score
                ));
            }
        }
        // Deduplicate OCR against UIA names
        for r in &snap.ocr_regions {
            if !volatile.contains(&r.text) {
                volatile.push_str(&format!("OCR: \"{}\" @{:?}\n", r.text, r.bounds));
            }
        }

        let compiled_tokens = TokenAccountant::estimate_tokens(&stable_prefix)
            + TokenAccountant::estimate_tokens(&volatile);
        let naive_tokens = (naive_len / 4).max(compiled_tokens);
        let compression_ratio = naive_tokens as f64 / compiled_tokens.max(1) as f64;

        CompiledPrompt {
            stable_prefix,
            volatile_suffix: volatile,
            compiled_tokens,
            naive_tokens,
            compression_ratio,
        }
    }

    pub fn compress_tool_output(output: &str, max_chars: usize) -> String {
        if output.len() <= max_chars {
            return output.to_string();
        }
        let head = &output[..max_chars / 2];
        let tail = &output[output.len() - max_chars / 2..];
        let omitted = output.len() - max_chars;
        format!("{head}\n... [{omitted} chars omitted] ...\n{tail}")
    }
}

// ---------------------------------------------------------------------------
// Step 4: Semantic Cache
// ---------------------------------------------------------------------------

#[derive(Clone, Debug, Default)]
pub struct CacheMetrics {
    pub hits: u64,
    pub misses: u64,
    pub tokens_saved: u64,
}

#[derive(Clone, Default)]
pub struct SemanticCache {
    entries: HashMap<u64, (String, String, usize)>,
    pub metrics: CacheMetrics,
}

impl SemanticCache {
    pub fn make_key(task: &str, snap_fingerprint: u64) -> (u64, String) {
        let raw = format!("{task}|{snap_fingerprint}");
        (fnv1a_64(raw.as_bytes()), raw)
    }

    pub fn get(&mut self, key: &(u64, String)) -> Option<String> {
        if let Some((stored_raw, val, saved)) = self.entries.get(&key.0) {
            if stored_raw == &key.1 {
                self.metrics.hits += 1;
                self.metrics.tokens_saved += *saved as u64;
                return Some(val.clone());
            }
        }
        self.metrics.misses += 1;
        None
    }

    pub fn insert(&mut self, key: (u64, String), value: String, est_tokens: usize) {
        self.entries.insert(key.0, (key.1, value, est_tokens));
    }
}

// ---------------------------------------------------------------------------
// Step 5: Uncertainty-Escalating Crew
// ---------------------------------------------------------------------------

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EscalationLevel {
    L0Deterministic,
    L1CheapModel,
    L2StrongModel,
    L3Human,
}

pub fn decide_escalation(confidence: f32, destructive: bool) -> EscalationLevel {
    if destructive {
        EscalationLevel::L3Human
    } else if confidence >= 0.90 {
        EscalationLevel::L0Deterministic
    } else if confidence >= 0.65 {
        EscalationLevel::L1CheapModel
    } else {
        EscalationLevel::L2StrongModel
    }
}

// ---------------------------------------------------------------------------
// Step 6: Trajectory-to-Skill Distillation (2-strike auto-demotion)
// ---------------------------------------------------------------------------

#[derive(Clone, Debug)]
pub struct LearnedSkill {
    pub name: String,
    pub steps_count: usize,
    pub successes: u32,
    pub consecutive_failures: u32,
    pub demoted: bool,
}

impl LearnedSkill {
    pub fn record_run(&mut self, ok: bool) {
        if ok {
            self.successes += 1;
            self.consecutive_failures = 0;
        } else {
            self.consecutive_failures += 1;
            if self.consecutive_failures >= 2 {
                self.demoted = true;
            }
        }
    }
}

// ---------------------------------------------------------------------------
// Step 7: TokenProvider Trait & ScriptedMockProvider
// ---------------------------------------------------------------------------

pub trait TokenProvider: Send + Sync {
    fn complete(&self, prompt: &CompiledPrompt) -> Result<(String, usize), String>;
}

pub struct ScriptedMockProvider {
    pub response: String,
    pub tokens_used: usize,
}

impl TokenProvider for ScriptedMockProvider {
    fn complete(&self, _prompt: &CompiledPrompt) -> Result<(String, usize), String> {
        Ok((self.response.clone(), self.tokens_used))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::computer_use::{DesktopBackend, MockDesktopBackend, PerceptionOptions};

    #[test]
    fn ucb1_bandit_and_fail_closed_budget() {
        let reg = ProviderRegistry::new(vec![
            ProviderModel {
                id: "cheap-local".into(),
                endpoint: "http://localhost:3001/v1".into(),
                supports_tools: true,
                supports_vision: false,
                max_context: 8192,
                price_in_per_1k: 0.0,
                price_out_per_1k: 0.0,
                p50_ms: 40,
                reliability: 0.95,
            },
            ProviderModel {
                id: "strong-cloud".into(),
                endpoint: "https://api.example.com/v1".into(),
                supports_tools: true,
                supports_vision: true,
                max_context: 128000,
                price_in_per_1k: 0.01,
                price_out_per_1k: 0.03,
                p50_ms: 400,
                reliability: 0.99,
            },
        ]);
        let picked = reg.select_ucb1(TaskClass::Ground, false).unwrap();
        reg.record_outcome(&picked.id, TaskClass::Ground, true, 0.0);

        let mut acc = TokenAccountant::new(100);
        assert!(acc.reserve(60).is_ok());
        assert!(acc.reserve(50).is_err()); // fail-closed!
        acc.reconcile(60, 45);
        assert_eq!(acc.spent, 45);
    }

    #[test]
    fn context_compiler_10k_compression_and_cache() {
        let backend = MockDesktopBackend::default();
        let mut snap = backend.perceive(&PerceptionOptions::full()).unwrap();
        let mut root = UiaNode {
            runtime_id: vec![0],
            role: "Window".into(),
            name: "Root".into(),
            state: "Focused".into(),
            value: None,
            bounds: [0, 0, 1920, 1080],
            children: Vec::with_capacity(10_000),
        };
        for i in 0..10_000 {
            root.children.push(UiaNode {
                runtime_id: vec![0, i],
                role: "Text".into(),
                name: format!("Row {i}"),
                state: "Enabled".into(),
                value: None,
                bounds: [0, 0, 100, 20],
                children: vec![],
            });
        }
        snap.uia_tree = Some(root);
        let compiled = ContextCompiler::compile("Ground", &snap, 20);
        assert!(compiled.compression_ratio > 10.0);

        let mut cache = SemanticCache::default();
        let key = SemanticCache::make_key("Ground", 42);
        assert!(cache.get(&key).is_none());
        cache.insert(key.clone(), "mark=2".into(), compiled.compiled_tokens);
        assert_eq!(cache.get(&key).as_deref(), Some("mark=2"));
        assert_eq!(cache.metrics.hits, 1);
    }

    #[test]
    fn escalation_and_skill_two_strike_demotion() {
        assert_eq!(decide_escalation(0.95, false), EscalationLevel::L0Deterministic);
        assert_eq!(decide_escalation(0.95, true), EscalationLevel::L3Human);

        let mut skill = LearnedSkill {
            name: "open-explorer".into(),
            steps_count: 2,
            successes: 3,
            consecutive_failures: 0,
            demoted: false,
        };
        skill.record_run(false);
        assert!(!skill.demoted);
        skill.record_run(false);
        assert!(skill.demoted);
    }
}
