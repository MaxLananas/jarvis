//! Tranche B : l'outil indépendant `audit-verify` détecte l'altération, la suppression et la
//! troncature d'un journal réel écrit sur disque.

use ed25519_dalek::SigningKey;
use proxtrace_core::audit::{anchor_batch, Chain};
use std::process::Command;

#[derive(Clone, Default)]
struct Share(std::sync::Arc<std::sync::Mutex<Vec<String>>>);
impl proxtrace_core::audit::Sink for Share {
    fn append(&mut self, line: &str) -> Result<(), String> { self.0.lock().unwrap().push(line.to_string()); Ok(()) }
    fn flush(&mut self) -> Result<(), String> { Ok(()) }
}

#[test]
fn offline_verifier_accepts_a_clean_journal_and_refuses_tampering_and_truncation() {
    let dir = std::env::temp_dir().join(format!("px1-verify-{}", std::process::id()));
    std::fs::remove_dir_all(&dir).ok();
    std::fs::create_dir_all(&dir).unwrap();
    let journal = dir.join("journal.jsonl");
    let anchors_path = dir.join("anchors.json");
    let seed = [42u8; 32];
    let public = proxtrace_core::auth::b64_encode(&SigningKey::from_bytes(&seed).verifying_key().to_bytes());

    let share = Share::default();
    let mut chain = Chain::new(Box::new(share.clone()));
    for i in 0..6 { chain.begin(1_000 + i, "fs.write", &format!("file-{}.txt", i)).unwrap(); }
    let lines = share.0.lock().unwrap().clone();
    std::fs::write(&journal, lines.join("\n") + "\n").unwrap();
    let anchors = vec![anchor_batch(&lines, 0, 2, &seed).unwrap(), anchor_batch(&lines, 3, 5, &seed).unwrap()];
    std::fs::write(&anchors_path, serde_json::to_string(&anchors).unwrap()).unwrap();

    let run = || Command::new(env!("CARGO_BIN_EXE_audit-verify"))
        .args([journal.to_str().unwrap(), anchors_path.to_str().unwrap(), &public])
        .output().unwrap();
    let ok = run();
    assert!(ok.status.success(), "{}", String::from_utf8_lossy(&ok.stderr));
    assert!(String::from_utf8_lossy(&ok.stdout).contains("6 records"));

    // Suffix truncation is caught by the anchors.
    std::fs::write(&journal, lines[..4].join("\n") + "\n").unwrap();
    assert!(!run().status.success(), "truncation was accepted");

    // Restoring and editing one record's detail is also caught.
    std::fs::write(&journal, lines.join("\n") + "\n").unwrap();
    let mut edited: proxtrace_core::audit::Record = serde_json::from_str(&lines[2]).unwrap();
    edited.detail = "forged.txt".into();
    let mut tampered = lines.clone();
    tampered[2] = serde_json::to_string(&edited).unwrap();
    std::fs::write(&journal, tampered.join("\n") + "\n").unwrap();
    assert!(!run().status.success(), "tampering was accepted");
    std::fs::remove_dir_all(&dir).ok();
}
