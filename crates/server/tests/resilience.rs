//! Tranche C + H : nonces persistants, tolérance d'horloge bornée, idempotence, correlation,
//! backpressure, compatibilité ascendante et charge 1 000 requêtes signées avec p50/p95 mesurés.

use my_jarvis_core::audit::{Chain, VecSink};
use my_jarvis_core::auth::{b64_encode, AgentKey, SignedRequest};
use my_jarvis_core::jail::Jail;
use my_jarvis_core::kernel::Kernel;
use my_jarvis_core::policy::{Cap, Policy};
use my_jarvis_core::session::State;
use my_jarvis_server::http1::Response;
use my_jarvis_server::pairing::PairingRoom;
use my_jarvis_server::tools::ToolHost;
use my_jarvis_server::Server;
use serde_json::{json, Value};

const SESSION: &str = "ses_resilience";
const NOW: u64 = 1_700_000_000_000;

fn envelope(key: &AgentKey, method: &str, target: &str, body: &[u8], ts: u64, nonce: &str, extra: &str) -> Vec<u8> {
    let mut req = SignedRequest::new(method, target, body, ts, nonce, SESSION);
    key.sign(&mut req);
    format!(
        "{} {} HTTP/1.1\r\nx-px-proto: px1\r\nx-px-agent: {}\r\nx-px-ts: {}\r\nx-px-nonce: {}\r\nx-px-sig: {}\r\nx-px-session: {}\r\nx-px-id: {}\r\n{}\r\ncontent-length: {}\r\n\r\n",
        method, target, b64_encode(&key.public_bytes()), req.ts_ms, req.nonce, req.sig, req.session_id,
        nonce, extra, body.len()
    ).into_bytes().pipe_with(body)
}

trait WithBody { fn pipe_with(self, body: &[u8]) -> Vec<u8>; }
impl WithBody for Vec<u8> {
    fn pipe_with(mut self, body: &[u8]) -> Vec<u8> { self.extend_from_slice(body); self }
}

struct NoTools;
impl ToolHost for NoTools {
    fn list(&self) -> Vec<my_jarvis_core::tool::Manifest> { vec![] }
    fn call(&mut self, _name: &str, _command: &str, _args: &serde_json::Map<String, Value>) -> Result<Value, my_jarvis_core::errors::ToolError> {
        Err(my_jarvis_core::errors::ToolError::new("px1.tool.unknown_tool", "no tools"))
    }
}

fn server(tag: &str) -> (Server, AgentKey, std::path::PathBuf) {
    let base = std::env::temp_dir().join(format!("px1-res-{}-{}", tag, std::process::id()));
    std::fs::remove_dir_all(&base).ok();
    server_in(&base, tag)
}

fn server_in(base: &std::path::Path, tag: &str) -> (Server, AgentKey, std::path::PathBuf) {
    std::fs::create_dir_all(base.join("ws")).unwrap();
    std::fs::write(base.join("ws/hello.txt"), b"hello").unwrap();
    let root = std::fs::canonicalize(base.join("ws")).unwrap().to_string_lossy().to_string();
    let key = AgentKey::from_seed(&[tag.len() as u8; 32]);
    let mut kernel = Kernel::new(Jail::new(&root, cfg!(windows)), Policy::deny_all().allowing(Cap::Read), Chain::new(Box::new(VecSink::default())), Box::new(my_jarvis_platform::ThisMachine), 10_000);
    kernel.set_state(State::Admitted);
    let room = PairingRoom::already_paired("resilient agent".to_string(), key.public_bytes());
    let (notices, _rx) = std::sync::mpsc::channel();
    (Server::new(kernel, room, SESSION, notices, Box::new(NoTools)), key, base.to_path_buf())
}

fn body_of(r: &Response) -> Value { serde_json::from_slice(&r.body).unwrap_or(json!({})) }

#[test]
fn a_replay_is_refused_after_a_restart_when_nonces_are_journaled() {
    let (_, key, base) = server("nonces");
    let journal = base.join("nonces.log");
    let req = envelope(&key, "GET", "/px1/self", b"", NOW, "N-ONCE", "");
    {
        let (mut srv, _, _) = server("nonces");
        srv = srv.with_nonce_journal(&journal);
        assert_eq!(srv.handle(&req, NOW).status, 200);
        assert_eq!(srv.handle(&req, NOW).status, 401);
    }
    let (mut srv2, _, _) = server_in(&base, "nonces");
    srv2 = srv2.with_nonce_journal(&journal);
    assert_eq!(srv2.handle(&req, NOW).status, 401, "a replay survived the restart");
    std::fs::remove_dir_all(&base).ok();
}

#[test]
fn clock_tolerance_is_bounded_and_measured() {
    let (mut srv, key, base) = server("skew");
    // A small offset is measured and absorbed.
    let ok = envelope(&key, "GET", "/px1/self", b"", NOW + 5_000, "N-SKEW-OK", "");
    assert_eq!(srv.handle(&ok, NOW).status, 200);
    assert!(srv.skew_tracker().skew_ms >= my_jarvis_core::auth::SkewTracker::MIN_SKEW_MS);
    // A large offset is never accepted, however many samples were observed.
    let far = envelope(&key, "GET", "/px1/self", b"", NOW + 600_000, "N-SKEW-FAR", "");
    assert_eq!(srv.handle(&far, NOW).status, 401);
    assert!(srv.skew_tracker().skew_ms <= my_jarvis_core::auth::DEFAULT_SKEW_MS);
    std::fs::remove_dir_all(&base).ok();
}

#[test]
fn idempotency_key_replays_the_same_act_and_refuses_a_different_one() {
    let (mut srv, key, base) = server("idem");
    let body = json!({"path":"hello.txt"}).to_string();
    let req = envelope(&key, "POST", "/px1/fs/read", body.as_bytes(), NOW, "N-IDEM-1", "x-px-idempotency: idem-key");
    let a = srv.handle(&req, NOW);
    assert_eq!(a.status, 200, "{:?}", body_of(&a));
    let replay = envelope(&key, "POST", "/px1/fs/read", body.as_bytes(), NOW, "N-IDEM-2", "x-px-idempotency: idem-key");
    // The signed nonce differs, so the request is new, but the idempotency key replays the answer.
    let b = srv.handle(&replay, NOW + 1);
    assert_eq!(b.status, 200);
    assert_eq!(body_of(&a)["result"], body_of(&b)["result"]);
    let conflict = envelope(&key, "POST", "/px1/fs/read", b"{\"path\":\"other.txt\"}", NOW, "N-IDEM-3", "x-px-idempotency: idem-key");
    assert_eq!(srv.handle(&conflict, NOW + 2).status, 409);
    std::fs::remove_dir_all(&base).ok();
}

#[test]
fn correlation_id_is_returned_sanitised_and_visible_in_the_encoded_wire_response() {
    let (mut srv, key, base) = server("corr");
    let req = envelope(&key, "GET", "/px1/self", b"", NOW, "N-CORR", "x-px-correlation-id: job_42/trace");
    let r = srv.handle(&req, NOW);
    assert_eq!(r.status, 200);
    let encoded = String::from_utf8_lossy(&r.encode()).to_string();
    assert!(encoded.contains("x-px-correlation-id: job_42_trace\r\n"), "{}", encoded);
    assert_eq!(r.correlation.as_deref(), Some("job_42_trace"));
    std::fs::remove_dir_all(&base).ok();
}

#[test]
fn backpressure_refuses_when_in_flight_is_saturated() {
    let (mut srv, key, base) = server("busy");
    let mut accepted = 0;
    for i in 0..80 {
        let req = envelope(&key, "GET", "/px1/self", b"", NOW, &format!("N-BUSY-{}", i), "");
        // No `answer()` call: simulate 64 requests waiting on a human question.
        if srv.precheck(&req, NOW).is_ok() { accepted += 1; }
    }
    assert_eq!(accepted, my_jarvis_core::jobs::MAX_IN_FLIGHT);
    let req = envelope(&key, "GET", "/px1/self", b"", NOW, "N-BUSY-OVER", "");
    let r = match srv.precheck(&req, NOW) { Ok(_) => panic!("backpressure did not fire"), Err(r) => r };
    assert_eq!(r.status, 429);
    std::fs::remove_dir_all(&base).ok();
}

#[test]
fn load_1000_signed_requests_reports_measured_p50_p95() {
    let (mut srv, key, base) = server("load");
    for i in 0..1_000 {
        let req = envelope(&key, "GET", "/px1/self", b"", NOW + i, &format!("N-LOAD-{}", i), "");
        let r = srv.handle(&req, NOW + i);
        assert_eq!(r.status, 200, "request {} refused", i);
    }
    assert_eq!(srv.metrics().counter("px1.handled"), 1_000);
    let metrics = envelope(&key, "GET", "/px1/metrics", b"", NOW + 1_001, "N-LOAD-METRICS", "");
    let r = srv.handle(&metrics, NOW + 1_001);
    assert_eq!(r.status, 200);
    assert_eq!(body_of(&r)["result"]["counters"]["px1.handled"], 1_000);
    assert_eq!(body_of(&r)["result"]["count"], 1_000);
    let p50 = srv.metrics().p50_us();
    let p95 = srv.metrics().p95_us();
    assert!(p95 >= p50, "p95 {} < p50 {}", p95, p50);
    eprintln!("LOAD 1000 signed requests: p50={}us p95={}us", p50, p95);
    std::fs::remove_dir_all(&base).ok();
}
