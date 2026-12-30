//! Reject secrets before anything enters the offline queue or a CRDT pointer.
//! Defence in depth: the CRDT already stores only hashes, but an operator might try to queue a
//! config blob; this gate refuses anything that looks like a key or an authorization header.

const MARKERS: [&str; 8] = [
    "-----BEGIN",
    "PRIVATE KEY",
    "x-px-sig:",
    "x-px-agent:",
    "authorization:",
    "PX1_AUTHORITY_SEED",
    "ghp_",
    "AKIA",
];

pub fn reject_secrets(payload: &[u8]) -> bool {
    let text = String::from_utf8_lossy(payload).to_ascii_lowercase();
    !MARKERS.iter().any(|m| text.contains(&m.to_ascii_lowercase()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keys_and_session_headers_are_refused_but_task_text_passes() {
        assert!(reject_secrets(b"task pointer hash only"));
        assert!(!reject_secrets(b"-----BEGIN PRIVATE KEY-----"));
        assert!(!reject_secrets(b"x-px-sig: abc"));
        assert!(!reject_secrets(b"PX1_AUTHORITY_SEED=0000"));
    }
}
