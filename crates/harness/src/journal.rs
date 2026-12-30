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
    fn run_id(&self) -> &str {
        match self {
            JournalEvent::RunStarted { run_id, .. }
            | JournalEvent::ToolCall { run_id, .. }
            | JournalEvent::ToolResult { run_id, .. }
            | JournalEvent::ProviderCall { run_id, .. }
            | JournalEvent::SkillInvoked { run_id, .. }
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
}

impl Journal {
    pub fn in_memory() -> Journal {
        Journal { path: None, events: Mutex::new(Vec::new()) }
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
        Ok(Journal {
            path: Some(path.to_string_lossy().to_string()),
            events: Mutex::new(events),
        })
    }

    pub fn record(&self, event: JournalEvent) {
        self.events.lock().expect("journal poisoned").push(event.clone());
        if let Some(path) = &self.path {
            if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(path) {
                let _ = writeln!(f, "{}", serde_json::to_string(&event).unwrap_or_default());
                let _ = f.flush();
            }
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
}
