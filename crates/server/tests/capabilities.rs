//! Tranche A : capabilities signées sur px1 (vue publique, atténuation, révocation, reçu humain).

use my_jarvis_core::auth::{b64_encode, AgentKey};
use my_jarvis_core::audit::{Chain, VecSink};
use my_jarvis_core::capabilities::Capability;
use my_jarvis_core::jail::Jail;
use my_jarvis_core::kernel::Kernel;
use my_jarvis_core::perm::ToolPerms;
use my_jarvis_core::policy::{Cap, Policy};
use my_jarvis_core::session::State;
use my_jarvis_server::ask::{Answer, AskDesk};
use my_jarvis_server::pairing::PairingRoom;
use my_jarvis_server::{Server, CAP_HEADER};
use serde_json::{json, Value};
use std::sync::{Arc, Mutex};

const SESSION: &str = "ses_cap_test";
const NOW: u64 = 1_700_000_000_000;

fn envelope(key: &AgentKey, method: &str, target: &str, body: &[u8], ts: u64, nonce: &str, cap: Option<&str>) -> Vec<u8> {
    use my_jarvis_core::auth::SignedRequest;
    let mut req = SignedRequest::new(method, target, body, ts, nonce, SESSION);
    key.sign(&mut req);
    let mut raw = format!(
        "{} {} HTTP/1.1\r\nx-px-proto: px1\r\nx-px-agent: {}\r\nx-px-ts: {}\r\nx-px-nonce: {}\r\nx-px-sig: {}\r\nx-px-session: {}\r\nx-px-id: req_cap\r\n",
        method, target,
        b64_encode(&key.public_bytes()), req.ts_ms, req.nonce, req.sig, req.session_id
    ).into_bytes();
    if let Some(c) = cap {
        raw.extend_from_slice(format!("{}: {}\r\n", CAP_HEADER, c).as_bytes());
    }
    raw.extend_from_slice(format!("content-length: {}\r\n\r\n", body.len()).as_bytes());
    raw.extend_from_slice(body);
    raw
}

fn server(tag: &str) -> (Server, AgentKey, std::path::PathBuf) {
    let base = std::env::temp_dir().join(format!("px1-cap-{}-{}", tag, std::process::id()));
    std::fs::remove_dir_all(&base).ok();
    std::fs::create_dir_all(base.join("ws")).unwrap();
    let root = std::fs::canonicalize(base.join("ws")).unwrap().to_string_lossy().to_string();
    let key = AgentKey::from_seed(&[tag.len() as u8; 32]);
    let mut policy = Policy::deny_all();
    for cap in Cap::all() { policy = policy.allowing(cap); }
    let mut kernel = Kernel::new(Jail::new(&root, cfg!(windows)), policy, Chain::new(Box::new(VecSink::default())), Box::new(TestMachine), 1000);
    kernel.set_state(State::Admitted);
    let room = PairingRoom::already_paired("cap agent".to_string(), key.public_bytes());
    let (notices, _inbox) = std::sync::mpsc::channel();
    let mut srv = Server::new(kernel, room, SESSION, notices, Box::new(NoTools));
    srv = srv.answering_to(AskDesk::always(Answer::Accept), Arc::new(Mutex::new(ToolPerms::new())));
    (srv, key, base)
}

struct NoTools;
impl my_jarvis_server::tools::ToolHost for NoTools {
    fn list(&self) -> Vec<my_jarvis_core::tool::Manifest> { vec![] }
    fn call(&mut self, _name: &str, _command: &str, _args: &serde_json::Map<String, Value>) -> Result<Value, my_jarvis_core::errors::ToolError> {
        Err(my_jarvis_core::errors::ToolError::new("px1.tool.unknown_tool", "no tools"))
    }
}

struct TestMachine;
impl my_jarvis_core::kernel::Platform for TestMachine {
    fn canonical(&self, absolute: &str) -> Result<String, String> {
        std::fs::canonicalize(absolute).map(|p| p.to_string_lossy().to_string()).map_err(|e| e.to_string())
    }
    fn read(&self, absolute: &str) -> Result<Vec<u8>, String> { std::fs::read(absolute).map_err(|e| e.to_string()) }
    fn write(&self, absolute: &str, bytes: &[u8]) -> Result<(), String> { std::fs::write(absolute, bytes).map_err(|e| e.to_string()) }
    fn list(&self, _absolute: &str) -> Result<Vec<String>, String> { Err("unused".into()) }
}

fn body_of(r: &my_jarvis_server::http1::Response) -> Value {
    serde_json::from_slice(&r.body).unwrap_or(json!({}))
}

#[test]
fn self_exposes_public_capability_view_without_any_secret() {
    let (mut srv, key, base) = server("self-view");
    let r = srv.handle(&envelope(&key, "GET", "/px1/self", b"", NOW, "c1", None), NOW);
    assert_eq!(r.status, 200);
    let view = &body_of(&r)["result"]["capabilities"];
    assert!(view["authority"].as_str().unwrap().starts_with("agt_"));
    assert!(view["tokens"].as_array().is_some());
    assert!(!r.body.windows(32).any(|w| w == &[3u8; 32]));
    std::fs::remove_dir_all(&base).ok();
}

#[test]
fn approval_mints_a_receipt_and_a_scoped_token_that_enforces_its_scope() {
    use my_jarvis_core::auth::b64_decode;
    let (mut srv, key, base) = server("approve");
    let req = json!({"tool":"fs.write","path":"notes.txt","cap":"write","ttl_ms":60_000}).to_string();
    let r = srv.handle(&envelope(&key, "POST", "/px1/capabilities/approve", req.as_bytes(), NOW, "c2", None), NOW);
    assert_eq!(r.status, 200, "{:?}", body_of(&r));
    let answer = body_of(&r)["result"].clone();
    let receipt = &answer["receipt"];
    assert!(receipt["sig"].as_str().is_some());
    let token_bytes = b64_decode(answer["token"].as_str().unwrap()).unwrap();
    let token: Capability = serde_json::from_slice(&token_bytes).unwrap();
    assert_eq!(token.paths, vec!["notes.txt".to_string()]);
    assert_eq!(token.caps, vec![Cap::Write]);

    let encoded = answer["token"].as_str().unwrap();
    let good = json!({"path":"notes.txt","text":"hello"}).to_string();
    let r = srv.handle(&envelope(&key, "POST", "/px1/fs/write", good.as_bytes(), NOW + 1, "c3", Some(encoded)), NOW + 1);
    assert_eq!(r.status, 200, "{:?}", body_of(&r));

    let outside = json!({"path":"other.txt","text":"hello"}).to_string();
    let r = srv.handle(&envelope(&key, "POST", "/px1/fs/write", outside.as_bytes(), NOW + 2, "c4", Some(encoded)), NOW + 2);
    assert_eq!(r.status, 403, "{:?}", body_of(&r));
    assert_eq!(body_of(&r)["error"]["code"], "px1.capability.denied");

    // Immediate revocation has effect at the gate on the very next request.
    assert_eq!(srv.capabilities_mut().revoke(&token.id), 1);
    let r = srv.handle(&envelope(&key, "POST", "/px1/fs/write", good.as_bytes(), NOW + 3, "c5", Some(encoded)), NOW + 3);
    assert_eq!(r.status, 403, "{:?}", body_of(&r));
    std::fs::remove_dir_all(&base).ok();
}
