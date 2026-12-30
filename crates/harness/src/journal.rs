//! The journal: one append-only JSONL event stream per run.
//!
//! Everything the harness does — a tool's input and output, a provider call,
//! a skill invocation, a step being verified — is written here before it is
//! acted on further, in the same spirit as the Proxtrace word record
//! (`proxtrace-core::audit`) and the event stream of OpenHands (MIT/Apache:
//! idea only, clean reimplementation). The journal is the replay source: a
//! recorded session can be re-executed against the same tool registry and
//! its outputs compared (`tools::replay`).

use crate::clock::Clock;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::io::Write;
use std::path::Path;
use std::sync::Mutex;

/// One recorded fact of a run. `tool_call`/`tool_result` come in pairs: the
/// call is journaled before execution, the result after, so a crash in
/// between leaves a visible unpaired call instead of a silent hole.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum JournalEvent {
    RunStarted {
        run_id: String,
        goal: String,
        ts: i64,
    },
    ToolCall {
        run_id: String,
        call_id: String,
        tool: String,
        args: Value,
        ts: i64,
    },
    ToolResult {
        run_id: String,
        call_id: String,
        tool: String,
        ok: bool,
        output: Value,
        ms: u64,
        ts: i64,
    },
    ProviderCall {
        run_id: String,
        model: String,
        input_tokens: u64,
        output_tokens: u64,
        cost_cents_x1000: i64,
        ms: u64,
        ts: i64,
    },
    SkillInvoked {
        run_id: String,
        skill: String,
        ts: i64,
    },
    BlackboardPost {
        run_id: String,
        worker: String,
        note_kind: String,
        text: String,
        ts: i64,
    },
    StepVerified {
        run_id: String,
        step_id: String,
        ok: bool,
        detail: String,
        ts: i64,
    },
    RunFinished {
        run_id: String,
        ok: bool,
        detail: String,
        ts: i64,
    },
}

impl JournalEvent {
    pub(crate) fn run_id(&self) -> &str {
        match self {
            JournalEvent::RunStarted { run_id, .. }
            | JournalEvent::ToolCall { run_id, .. }
            | JournalEvent::ToolResult { run_id, .. }
            | JournalEvent::ProviderCall { run_id, .. }
            | JournalEvent::SkillInvoked { run_id, .. }
            | JournalEvent::BlackboardPost { run_id, .. }
            | JournalEvent::StepVerified { run_id, .. }
            | JournalEvent::RunFinished { run_id, .. } => run_id,
        }
    }
}

/// Append-only journal. In-memory always; mirrored to a JSONL file when a
/// path was given. Appends are flushed immediately (a record that only
/// exists in RAM is not a record).
pub struct Journal {
    path: Option<String>,
    events: Mutex<Vec<JournalEvent>>,
    secrets: Mutex<Vec<String>>,
    hook: Mutex<Option<std::sync::Arc<dyn Fn(&JournalEvent) + Send + Sync>>>,
    chained_hooks: Mutex<std::collections::HashSet<String>>,
}

fn empty_journal_bits() -> (Mutex<Vec<String>>, Mutex<Option<std::sync::Arc<dyn Fn(&JournalEvent) + Send + Sync>>>) {
    (Mutex::new(Vec::new()), Mutex::new(None))
}

impl Journal {
    pub fn in_memory() -> Journal {
        let (secrets, hook) = empty_journal_bits();
        Journal { path: None, events: Mutex::new(Vec::new()), secrets, hook, chained_hooks: Mutex::new(std::collections::HashSet::new()) }
    }

    /// Register a secret value that must never be persisted. Every event
    /// is scrubbed (exact value + generic shapes) before it is stored,
    /// written to the JSONL file, or handed to the hook.
    pub fn register_secret(&self, secret: impl Into<String>) {
        let secret = secret.into();
        if secret.len() >= 6 {
            self.secrets.lock().expect("journal secrets poisoned").push(secret);
        }
    }

    /// Observe every recorded event as it happens (the desktop bridge
    /// forwards these to the UI and mirrors them into the event store).
    pub fn set_hook(&self, hook: std::sync::Arc<dyn Fn(&JournalEvent) + Send + Sync>) {
        *self.hook.lock().expect("journal hook poisoned") = Some(hook);
    }

    /// Chain `hook` after any existing hook, at most once per `key` for
    /// this journal. The executor uses it to mirror (already scrubbed)
    /// events into the durable store; once-per-key prevents duplicate
    /// mirroring when several executors share one journal in-process.
    /// Returns false when the key was already chained.
    pub fn chain_hook_once(
        &self,
        key: &str,
        hook: std::sync::Arc<dyn Fn(&JournalEvent) + Send + Sync>,
    ) -> bool {
        {
            let mut chained = self.chained_hooks.lock().expect("chained hooks poisoned");
            if !chained.insert(key.to_string()) {
                return false;
            }
        }
        let previous = self.hook.lock().expect("journal hook poisoned").clone();
        let combined: std::sync::Arc<dyn Fn(&JournalEvent) + Send + Sync> = match previous {
            Some(prev) => std::sync::Arc::new(move |event| {
                prev(event);
                hook(event);
            }),
            None => hook,
        };
        *self.hook.lock().expect("journal hook poisoned") = Some(combined);
        true
    }

    fn scrub(&self, event: &JournalEvent) -> JournalEvent {
        let known = self.secrets.lock().expect("journal secrets poisoned").clone();
        let mut value = serde_json::to_value(event).unwrap_or(Value::Null);
        crate::secrets::redact_value(&mut value, &known);
        serde_json::from_value(value).unwrap_or_else(|_| event.clone())
    }

    /// Open (creating if needed) the JSONL file at `path`. Existing events
    /// are loaded so a crashed run can be inspected and resumed.
    pub fn open(path: &Path) -> Result<Journal, String> {
        let mut events = Vec::new();
        if path.exists() {
            let text = std::fs::read_to_string(path).map_err(|e| format!("{} unreadable: {e}", path.display()))?;
            for (i, line) in text.lines().enumerate() {
                let line = line.trim();
                if line.is_empty() {
                    continue;
                }
                let ev: JournalEvent =
                    serde_json::from_str(line).map_err(|e| format!("journal line {}: {e}", i + 1))?;
                events.push(ev);
            }
        }
        let (secrets, hook) = empty_journal_bits();
        Ok(Journal {
            path: Some(path.to_string_lossy().to_string()),
            events: Mutex::new(events),
            secrets,
            hook,
            chained_hooks: Mutex::new(std::collections::HashSet::new()),
        })
    }

    pub fn record(&self, event: JournalEvent) {
        let event = self.scrub(&event);
        self.events.lock().expect("journal poisoned").push(event.clone());
        if let Some(path) = &self.path {
            if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(path) {
                let _ = writeln!(f, "{}", serde_json::to_string(&event).unwrap_or_default());
                let _ = f.flush();
            }
        }
        let hook = self.hook.lock().expect("journal hook poisoned").clone();
        if let Some(hook) = hook {
            hook(&event);
        }
    }

    pub fn events(&self) -> Vec<JournalEvent> {
        self.events.lock().expect("journal poisoned").clone()
    }

    pub fn events_for(&self, run_id: &str) -> Vec<JournalEvent> {
        self.events()
            .into_iter()
            .filter(|e| e.run_id() == run_id)
            .collect()
    }

    pub fn len(&self) -> usize {
        self.events.lock().expect("journal poisoned").len()
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }
}

/// Stamp helper so call sites stay one-liners.
pub fn stamp(clock: &dyn Clock) -> i64 {
    clock.now_ms()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::clock::FakeClock;
    use serde_json::json;

    #[test]
    fn events_round_trip_through_jsonl_file() {
        let dir = std::env::temp_dir().join(format!("harness-journal-{}", std::process::id()));
        let path = dir.join("run.jsonl");
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let clock = FakeClock::new(42);
        let j = Journal::open(&path).unwrap();
        j.record(JournalEvent::RunStarted { run_id: "r1".into(), goal: "g".into(), ts: stamp(&clock) });
        j.record(JournalEvent::ToolCall {
            run_id: "r1".into(),
            call_id: "c1".into(),
            tool: "fs_read".into(),
            args: json!({"path": "a.txt"}),
            ts: stamp(&clock),
        });
        drop(j);

        let reopened = Journal::open(&path).unwrap();
        assert_eq!(reopened.len(), 2);
        let evs = reopened.events_for("r1");
        assert_eq!(evs.len(), 2);
        match &evs[1] {
            JournalEvent::ToolCall { tool, args, .. } => {
                assert_eq!(tool, "fs_read");
                assert_eq!(args["path"], "a.txt");
            }
            other => panic!("expected ToolCall, got {other:?}"),
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn corrupt_line_is_an_error_not_a_silent_skip() {
        let dir = std::env::temp_dir().join(format!("harness-journal-corrupt-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("bad.jsonl");
        std::fs::write(&path, "not json\n").unwrap();
        assert!(Journal::open(&path).is_err());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn secrets_are_scrubbed_before_journaling() {
        use crate::secrets::Secret;
        let j = Journal::in_memory();
        j.register_secret("sk-ant-api03-secretsecret");
        let seen2: std::sync::Arc<std::sync::Mutex<Vec<String>>> = std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
        let seen3 = seen2.clone();
        j.set_hook(std::sync::Arc::new(move |ev| {
            seen3.lock().unwrap().push(format!("{ev:?}"));
        }));
        j.record(JournalEvent::ToolCall {
            run_id: "r".into(),
            call_id: "c".into(),
            tool: "http".into(),
            args: serde_json::json!({"auth": "Bearer abcdefghijklmnop", "key": "sk-ant-api03-secretsecret"}),
            ts: 1,
        });
        let stored = format!("{:?}", j.events());
        assert!(!stored.contains("abcdefghijklmnop"), "{stored}");
        assert!(!stored.contains("secretsecret"), "{stored}");
        let hooked = seen2.lock().unwrap().join(" ");
        assert!(!hooked.contains("secretsecret"), "{hooked}");
        // The Secret type itself never prints.
        assert_eq!(format!("{}", Secret::new("sk-ant-api03-secretsecret")), "***");
    }
}
