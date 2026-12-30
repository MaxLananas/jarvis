//! Live probe (manual): real providers collaborating on one night cycle, temp DB only.
use std::sync::Arc;
use proxtrace_jarvis_lib::nightengine::{enqueue, list_queue, run_cycle, detect_disagreement, FakeVerifier, LiveModel, Model, Role};
use proxtrace_jarvis_lib::AppState;

fn trunc(s: &str, n: usize) -> String { s.chars().take(n).collect::<String>().replace('\n', " ") }

#[tokio::main]
async fn main() {
    let home = std::env::temp_dir().join(format!("jarvis-nightprobe-{}-{}", std::process::id(), std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0)));
    let state = AppState::new(home.clone(), Arc::new(|_, _| {})).expect("state");
    let live = LiveModel { state: state.clone() };

    println!("== DIRECT architect call ==");
    match live.ask(Role::Architect, "Reply in ONE short sentence: name a common cause of deadlocks in Rust programs using std Mutex.", &[]).await {
        Ok((t, p, _u)) => println!("DIRECT provider={} text={}", p, trunc(&t, 300)),
        Err(e) => println!("DIRECT_ERR {}", trunc(&e, 400)),
    }

    println!("== FULL NIGHT CYCLE (real primary + critic + orchestrator) ==");
    {
        let conn = state.store.lock();
        enqueue(&conn, "Probe nocturne en direct", "quality", "Propose one concrete, safe, minimal improvement for error handling in a Rust desktop app. Answer in at most 3 sentences.", 9, None).expect("enqueue");
    }
    let verifier = FakeVerifier { passed: true, method: "probe-fake".into() };
    match run_cycle(&state, &live, &verifier).await {
        Ok(c) => {
            println!("CYCLE jobs_done={} disagreements={} remaining={}", c.jobs_done, c.disagreements, c.remaining);
            println!("CYCLE summary={}", trunc(&c.summary, 500));
        }
        Err(e) => println!("CYCLE_ERR {}", trunc(&e, 400)),
    }

    println!("== QUEUE AFTER CYCLE ==");
    {
        let conn = state.store.lock();
        match list_queue(&conn, 6) {
            Ok(jobs) => for j in &jobs {
                println!("JOB title={} status={} attempts={} provider_used={:?} critic_provider={:?} validation={:?} patch={}",
                    trunc(&j.title, 60), j.status, j.attempts, j.provider_used, j.critic_provider, j.validation,
                    trunc(j.proposed_patch.as_deref().unwrap_or(""), 200));
            },
            Err(e) => println!("QUEUE_ERR {}", e),
        }
    }
    println!("== disagreement detector sanity: {}", detect_disagreement("add bounds check to parser", "REJECT: missing overflow test"));
    let _ = std::fs::remove_dir_all(&home);
    println!("PROBE_DONE");
}
