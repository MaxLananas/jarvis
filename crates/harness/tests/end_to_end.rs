//! End-to-end: decompose with a fake model, execute with verification,
//! journal everything, replay the journal, and account the cost — the
//! whole harness in one offline test.

use proxtrace_harness::clock::FakeClock;
use proxtrace_harness::journal::{Journal, JournalEvent};
use proxtrace_harness::planner::{decompose, Executor};
use proxtrace_harness::provider::{CostLedger, FakeProvider, ModelPrice, ModelRouter};
use proxtrace_harness::tools::{builtin_registry, replay};
use std::sync::atomic::AtomicBool;
use std::sync::Arc;

#[test]
fn full_run_decompose_execute_journal_replay_account() {
    let dir = std::env::temp_dir().join(format!(
        "harness-e2e-{}-{}",
        std::process::id(),
        std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos()
    ));
    std::fs::create_dir_all(&dir).unwrap();

    let plan_json = r#"{"goal":"greeting file","steps":[
        {"id":"w","title":"write","tool":{"name":"fs_write","args":{"path":"g.txt","text":"hi there"}},"verify":{"kind":"file_contains","path":"g.txt","needle":"hi"}},
        {"id":"r","title":"read back","tool":{"name":"fs_read","args":{"path":"g.txt"}},"verify":{"kind":"output_contains","needle":"hi there"}}
    ]}"#;
    let provider = Arc::new(FakeProvider::new(vec![proxtrace_harness::provider::CompletionResponse::text_only(
        plan_json, "big",
    )]));
    let router = ModelRouter::new("big", "small");
    let mut reg = builtin_registry(&dir).unwrap();
    let journal = Arc::new(Journal::in_memory());
    let ledger = Arc::new(
        CostLedger::new().price(
            "big",
            ModelPrice { input_millicents_per_1m: 150_000, output_millicents_per_1m: 600_000 },
        ),
    );
    reg = reg.with_journal(journal.clone());
    let plan = decompose(provider.as_ref(), &router, "greeting file", &reg.schemas_json()).unwrap();

    let ex = Executor::new(reg, journal.clone(), Arc::new(FakeClock::new(0)));
    // Register the ledger-facing executor with the same provider so any
    // prompt step would be accounted; this plan is tool-only.
    let ex = ex.with_model(provider.clone(), router.clone(), ledger.clone());
    let cancel = Arc::new(AtomicBool::new(false));
    let report = ex.run(&plan, "e2e", &proxtrace_harness::planner::Budget::default(), &cancel, None, &dir);
    assert!(report.ok, "{}", report.detail);
    assert_eq!(std::fs::read_to_string(dir.join("g.txt")).unwrap(), "hi there");

    // Journal integrity: started, 2 calls + 2 results + 2 verifications + finished.
    let events = journal.events_for("e2e");
    let kinds: Vec<&str> = events
        .iter()
        .map(|e| match e {
            JournalEvent::RunStarted { .. } => "start",
            JournalEvent::ToolCall { .. } => "call",
            JournalEvent::ToolResult { .. } => "result",
            JournalEvent::ProviderCall { .. } => "provider",
            JournalEvent::SkillInvoked { .. } => "skill",
            JournalEvent::StepVerified { .. } => "verified",
            JournalEvent::BlackboardPost { .. } => "blackboard",
            JournalEvent::RunFinished { .. } => "finished",
        })
        .collect();
    assert_eq!(kinds.first(), Some(&"start"));
    assert_eq!(kinds.last(), Some(&"finished"));
    assert_eq!(kinds.iter().filter(|k| **k == "call").count(), 2);
    assert_eq!(kinds.iter().filter(|k| **k == "verified").count(), 2);

    // Replay the recorded tool calls in a fresh registry: outputs must match.
    let mut reg2 = builtin_registry(&dir).unwrap();
    let journal2 = Arc::new(Journal::in_memory());
    reg2 = reg2.with_journal(journal2);
    let (total, matched, mismatches) = replay(&events, &reg2, &dir, "e2e-replay");
    assert_eq!(total, 2);
    assert_eq!(matched, 2, "{mismatches:?}");

    let _ = std::fs::remove_dir_all(&dir);
}
