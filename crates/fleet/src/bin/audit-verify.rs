//! Independent offline audit verifier. Lives in `crates/fleet` so it shares no runtime state with
//! the server that produced the journal.
//!
//! Usage: audit-verify <journal.jsonl> <anchors.json> <public-key-b64> [expected-head]

use proxtrace_core::audit::{verify_with_anchors, Anchor};

fn main() {
    let mut args = std::env::args().skip(1);
    let (Some(journal), Some(anchors_path), Some(key_b64)) = (args.next(), args.next(), args.next()) else {
        eprintln!("usage: audit-verify <journal.jsonl> <anchors.json> <public-key-b64> [expected-head]");
        std::process::exit(2);
    };
    let expected_head = args.next();
    let lines: Vec<String> = std::fs::read_to_string(&journal)
        .unwrap_or_else(|e| { eprintln!("cannot read journal: {}", e); std::process::exit(2) })
        .lines().map(str::to_string).collect();
    let anchors: Vec<Anchor> = serde_json::from_str(&std::fs::read_to_string(&anchors_path)
        .unwrap_or_else(|e| { eprintln!("cannot read anchors: {}", e); std::process::exit(2) }))
        .unwrap_or_else(|e| { eprintln!("cannot parse anchors: {}", e); std::process::exit(2) });
    let bytes = proxtrace_core::auth::b64_decode(&key_b64).unwrap_or_default();
    let Ok(public): Result<[u8; 32], _> = bytes.as_slice().try_into() else {
        eprintln!("public key must decode to 32 bytes");
        std::process::exit(2);
    };
    match verify_with_anchors(&lines, &anchors, &public, expected_head.as_deref()) {
        Ok(()) => println!("OK {} records, {} anchors", lines.len(), anchors.len()),
        Err(error) => {
            eprintln!("AUDIT VERIFICATION FAILED: {:?}", error);
            std::process::exit(1);
        }
    }
}
