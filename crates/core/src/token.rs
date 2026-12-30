//! Capability tokens (px1 v2).
//!
//! A signed request proves *who* is calling and *that the call is fresh*. A capability
//! token answers the narrower question the host actually needs per call: may this session
//! invoke this tool, with which capability ceiling, until when? The token binds session,
//! tool, the tool's own caps (from the one catalogue in `caps`), an expiry and a nonce,
//! under the same Ed25519 discipline as `px1sig-v1` — and it is verified *before* any
//! claim inside it is trusted: signature first, parsing second, policy last.

use crate::auth::{b64_decode, b64_encode, DEFAULT_SKEW_MS};
use crate::policy::Cap;
use ed25519_dalek::{Signature, Signer, SigningKey, Verifier, VerifyingKey};

pub const TOKEN_SCHEME: &str = "px1cap-v1";

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Claims {
    pub session_id: String,
    pub tool: String,
    pub caps: Vec<String>,
    pub issued_ms: u64,
    pub expires_ms: u64,
    pub nonce: String,
}

pub fn cap_name(cap: &Cap) -> &'static str {
    match cap {
        Cap::Read => "read",
        Cap::Write => "write",
        Cap::Delete => "delete",
        Cap::Exec => "exec",
        Cap::Spawn => "spawn",
        Cap::Kill => "kill",
        Cap::Net => "net",
        Cap::Env => "env",
    }
}

/// The capability ceiling of a tool, straight from the single catalogue the wire and the
/// window both read. Unknown tool → no token, ever.
pub fn caps_for_tool(tool: &str) -> Option<Vec<String>> {
    crate::caps::BUILTIN
        .iter()
        .find(|b| b.name == tool)
        .map(|b| b.caps.iter().map(cap_name).map(str::to_string).collect())
}

fn payload(claims: &Claims) -> String {
    format!(
        "{TOKEN_SCHEME}\n{}\n{}\n{}\n{}\n{}\n{}",
        claims.session_id,
        claims.tool,
        claims.caps.join(","),
        claims.issued_ms,
        claims.expires_ms,
        claims.nonce
    )
}

fn parse_payload(text: &str) -> Option<Claims> {
    let lines: Vec<&str> = text.lines().collect();
    if lines.len() != 7 || lines[0] != TOKEN_SCHEME {
        return None;
    }
    Some(Claims {
        session_id: lines[1].to_string(),
        tool: lines[2].to_string(),
        caps: if lines[3].is_empty() {
            Vec::new()
        } else {
            lines[3].split(',').map(str::to_string).collect()
        },
        issued_ms: lines[4].parse().ok()?,
        expires_ms: lines[5].parse().ok()?,
        nonce: lines[6].to_string(),
    })
}

/// Mint a token for explicit claims. The issuer holds the seed; the seed never travels.
pub fn issue(seed: &[u8; 32], claims: &Claims) -> String {
    let key = SigningKey::from_bytes(seed);
    let text = payload(claims);
    let sig = key.sign(text.as_bytes());
    format!("{}.{}", b64_encode(text.as_bytes()), b64_encode(&sig.to_bytes()))
}

/// Mint a token scoped to one catalogue tool, with that tool's own caps.
pub fn issue_for_tool(
    seed: &[u8; 32],
    session_id: &str,
    tool: &str,
    at_ms: u64,
    ttl_ms: u64,
    nonce: &str,
) -> Option<String> {
    let caps = caps_for_tool(tool)?;
    Some(issue(
        seed,
        &Claims {
            session_id: session_id.to_string(),
            tool: tool.to_string(),
            caps,
            issued_ms: at_ms,
            expires_ms: at_ms.saturating_add(ttl_ms),
            nonce: nonce.to_string(),
        },
    ))
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum TokenError {
    Malformed,
    BadSignature,
    Expired,
    NotYetValid,
    WrongTool,
    WrongSession,
    MissingCap(String),
}

impl TokenError {
    /// Local audit wording. On the wire these collapse into one refusal, like auth errors.
    pub fn reason(&self) -> &'static str {
        match self {
            TokenError::Malformed => "malformed token",
            TokenError::BadSignature => "bad token signature",
            TokenError::Expired => "capability token expired",
            TokenError::NotYetValid => "capability token not yet valid",
            TokenError::WrongTool => "token scoped to another tool",
            TokenError::WrongSession => "token scoped to another session",
            TokenError::MissingCap(_) => "token lacks the required capability",
        }
    }
}

/// Verify signature first, then time window, then scope. Nothing in the payload is
/// believed until the signature over it has checked out.
pub fn verify(
    public: &[u8; 32],
    token: &str,
    at_ms: u64,
    expected_tool: Option<&str>,
    expected_session: Option<&str>,
    required_cap: Option<&Cap>,
) -> Result<Claims, TokenError> {
    let (payload_b64, sig_b64) = token.split_once('.').ok_or(TokenError::Malformed)?;
    let payload_bytes = b64_decode(payload_b64).ok_or(TokenError::Malformed)?;
    let sig_bytes = b64_decode(sig_b64).ok_or(TokenError::Malformed)?;
    let sig_array: [u8; 64] = sig_bytes
        .as_slice()
        .try_into()
        .map_err(|_| TokenError::Malformed)?;
    let verifying = VerifyingKey::from_bytes(public).map_err(|_| TokenError::Malformed)?;
    let signature = Signature::from_bytes(&sig_array);
    verifying
        .verify(&payload_bytes, &signature)
        .map_err(|_| TokenError::BadSignature)?;
    let text = String::from_utf8(payload_bytes).map_err(|_| TokenError::Malformed)?;
    let claims = parse_payload(&text).ok_or(TokenError::Malformed)?;
    if claims.issued_ms > at_ms.saturating_add(DEFAULT_SKEW_MS) {
        return Err(TokenError::NotYetValid);
    }
    if at_ms > claims.expires_ms {
        return Err(TokenError::Expired);
    }
    if let Some(tool) = expected_tool {
        if claims.tool != tool {
            return Err(TokenError::WrongTool);
        }
    }
    if let Some(session) = expected_session {
        if claims.session_id != session {
            return Err(TokenError::WrongSession);
        }
    }
    if let Some(cap) = required_cap {
        let needed = cap_name(cap);
        if !claims.caps.iter().any(|c| c == needed) {
            return Err(TokenError::MissingCap(needed.to_string()));
        }
    }
    Ok(claims)
}

#[cfg(test)]
mod tests {
    use super::*;

    const SEED: [u8; 32] = [7u8; 32];

    fn public() -> [u8; 32] {
        SigningKey::from_bytes(&SEED).verifying_key().to_bytes()
    }

    #[test]
    fn tool_tokens_carry_the_catalogue_caps() {
        let token = issue_for_tool(&SEED, "sess-1", "fs.write", 1_000, 60_000, "n1")
            .expect("fs.write exists in the catalogue");
        assert!(issue_for_tool(&SEED, "sess-1", "outil.inexistant", 1_000, 60_000, "n1").is_none());
        let claims = verify(&public(), &token, 2_000, Some("fs.write"), Some("sess-1"), Some(&Cap::Write))
            .expect("valid token verifies");
        assert_eq!(claims.tool, "fs.write");
        assert!(claims.caps.iter().any(|c| c == "write"));
        assert_eq!(claims.expires_ms, 61_000);
    }

    #[test]
    fn tampering_and_wrong_keys_fail() {
        let token = issue_for_tool(&SEED, "sess-1", "fs.read", 1_000, 60_000, "n2").unwrap();
        let mut forged = token.clone();
        forged.replace_range(2..3, if token[2..3] == *"A" { "B" } else { "A" });
        assert_eq!(
            verify(&public(), &forged, 2_000, None, None, None),
            Err(TokenError::BadSignature)
        );
        let other = SigningKey::from_bytes(&[9u8; 32]).verifying_key().to_bytes();
        assert_eq!(
            verify(&other, &token, 2_000, None, None, None),
            Err(TokenError::BadSignature)
        );
        assert_eq!(verify(&public(), "pas-un-jeton", 2_000, None, None, None), Err(TokenError::Malformed));
    }

    #[test]
    fn window_and_scope_are_enforced() {
        let token = issue_for_tool(&SEED, "sess-1", "fs.read", 1_000, 10_000, "n3").unwrap();
        assert_eq!(verify(&public(), &token, 99_000, None, None, None), Err(TokenError::Expired));
        assert_eq!(
            verify(&public(), &token, 2_000, Some("fs.write"), None, None),
            Err(TokenError::WrongTool)
        );
        assert_eq!(
            verify(&public(), &token, 2_000, None, Some("sess-2"), None),
            Err(TokenError::WrongSession)
        );
        assert_eq!(
            verify(&public(), &token, 2_000, None, None, Some(&Cap::Delete)),
            Err(TokenError::MissingCap("delete".to_string()))
        );
        let future = issue_for_tool(&SEED, "sess-1", "fs.read", 10_000_000, 10_000, "n4").unwrap();
        assert_eq!(verify(&public(), &token, 2_000, None, None, None).is_ok(), true);
        assert_eq!(
            verify(&public(), &future, 2_000, None, None, None),
            Err(TokenError::NotYetValid)
        );
    }

    #[test]
    fn issuance_is_deterministic() {
        // Ed25519 is deterministic: the same claims always mint the same token,
        // which is what makes compliance vectors reproducible.
        let a = issue_for_tool(&SEED, "s", "fs.list", 42, 1_000, "nonce").unwrap();
        let b = issue_for_tool(&SEED, "s", "fs.list", 42, 1_000, "nonce").unwrap();
        assert_eq!(a, b);
        let c = issue_for_tool(&SEED, "s", "fs.list", 42, 1_000, "autre-nonce").unwrap();
        assert_ne!(a, c);
    }
}
