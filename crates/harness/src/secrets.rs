//! Secrets and redaction.
//!
//! API keys enter the harness from app settings or the environment and go
//! to providers over TLS — they must never land in the journal, the event
//! store, an eval cassette, or an error message that gets logged. `Secret`
//! is the type that carries a key (its `Debug`/`Display` print `***`), and
//! `redact` scrubs text/JSON values with two layers:
//!
//! 1. exact replacement of known secret values registered by the caller;
//! 2. generic shape-based patterns (`Bearer …`, `x-api-key: …`, `sk-…`,
//!     `ghp_…`, AKIA…, `api_key=…`) so a key the caller forgot to register
//!     still does not survive a journal write.
//!
//! The journal applies `redact` to every event before persisting it
//! (see `journal.rs`), and the durable store applies it to event payloads.

use serde_json::Value;

/// A secret value that refuses to print itself.
pub struct Secret(String);

impl Secret {
    pub fn new(value: impl Into<String>) -> Secret {
        Secret(value.into())
    }

    /// The only way back to plaintext — call sites are provider headers.
    pub fn expose(&self) -> &str {
        &self.0
    }

    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }
}

impl std::fmt::Debug for Secret {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "***")
    }
}

impl std::fmt::Display for Secret {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "***")
    }
}

impl PartialEq for Secret {
    fn eq(&self, other: &Secret) -> bool {
        self.0 == other.0
    }
}

const MARKERS: &[&str] = &[
    "Bearer ",
    "bearer ",
    "Authorization: ",
    "authorization: ",
    "x-api-key: ",
    "X-Api-Key: ",
    "api_key=",
    "api-key=",
    "apikey=",
];

fn looks_like_token(word: &str) -> bool {
    // Provider key shapes: sk-…, sk-ant-…, ghp_…, AKIA…, xai-…, gsk_…
    let prefixes = ["sk-", "ghp_", "AKIA", "xai-", "gsk_", "r8_"];
    if word.len() < 12 {
        return false;
    }
    if prefixes.iter().any(|p| word.starts_with(p)) {
        return true;
    }
    // Long opaque base64-ish token (>= 32 chars, no separators) after a '='
    // is handled by the markers pass; here only the known prefixes count.
    false
}

/// Scrub `input`: known secrets first (exact), then `Marker <token>` shapes,
/// then known key prefixes anywhere in the text.
pub fn redact(input: &str, known_secrets: &[String]) -> String {
    let mut out = input.to_string();
    for secret in known_secrets {
        if !secret.is_empty() && secret.len() >= 6 {
            out = out.replace(secret.as_str(), "***");
        }
    }
    for marker in MARKERS {
        out = redact_after_marker(&out, marker);
    }
    // Token pass: replace secret-shaped words, preserving everything else
    // byte for byte (char_indices keeps UTF-8 intact).
    let mut result = String::with_capacity(out.len());
    let mut word_start = 0usize;
    let mut last_end = out.len();
    for (i, ch) in out.char_indices() {
        if ch.is_whitespace() || "\"',;".contains(ch) {
            if i > word_start {
                let word = &out[word_start..i];
                if looks_like_token(word) {
                    result.push_str("***");
                } else {
                    result.push_str(word);
                }
            }
            result.push(ch);
            word_start = i + ch.len_utf8();
        }
        last_end = i + ch.len_utf8();
    }
    if last_end > word_start {
        let word = &out[word_start..last_end];
        if looks_like_token(word) {
            result.push_str("***");
        } else {
            result.push_str(word);
        }
    }
    result
}

fn redact_after_marker(input: &str, marker: &str) -> String {
    let mut out = String::with_capacity(input.len());
    let mut rest = input;
    while let Some(pos) = rest.find(marker) {
        out.push_str(&rest[..pos + marker.len()]);
        rest = &rest[pos + marker.len()..];
        let token_len = rest.find(|c: char| c.is_whitespace() || c == '"' || c == ',' || c == '}').unwrap_or(rest.len());
        // Only plausible secrets are scrubbed: "bearer of good news" is
        // prose, "Bearer <16-char token>" is a credential.
        if token_len >= 8 {
            out.push_str("***");
        } else {
            out.push_str(&rest[..token_len]);
        }
        rest = &rest[token_len..];
    }
    out.push_str(rest);
    out
}

/// Recursively redact every string inside a JSON value.
pub fn redact_value(value: &mut Value, known_secrets: &[String]) {
    match value {
        Value::String(s) => *s = redact(s, known_secrets),
        Value::Array(items) => {
            for item in items {
                redact_value(item, known_secrets);
            }
        }
        Value::Object(map) => {
            for (_, v) in map.iter_mut() {
                redact_value(v, known_secrets);
            }
        }
        _ => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn secret_never_prints() {
        let s = Secret::new("sk-test-1234567890");
        assert_eq!(format!("{s}"), "***");
        assert_eq!(format!("{s:?}"), "***");
        assert_eq!(s.expose(), "sk-test-1234567890");
    }

    #[test]
    fn known_secrets_and_generic_shapes_are_scrubbed() {
        let known = vec!["supersecretvalue42".to_string()];
        let text = "key=supersecretvalue42 and Bearer abcdefghijklmnop and x-api-key: zz1234567890tok end";
        let out = redact(text, &known);
        assert!(!out.contains("supersecretvalue42"), "{out}");
        assert!(!out.contains("abcdefghijklmnop"), "{out}");
        assert!(!out.contains("zz1234567890tok"), "{out}");
        assert!(out.contains("***"));
    }

    #[test]
    fn provider_key_prefixes_are_scrubbed_anywhere() {
        let out = redact("the key sk-ant-api03-abcdef123456 was used, token ghp_1234567890abcd too", &[]);
        assert!(!out.contains("sk-ant-api03"), "{out}");
        assert!(!out.contains("ghp_1234"), "{out}");
    }

    #[test]
    fn ordinary_text_survives() {
        let text = "the quick brown fox jumps over lazy dogs and writes bearer bonds weekly";
        assert_eq!(redact(text, &[]), text);
    }

    #[test]
    fn json_values_are_scrubbed_recursively() {
        let mut v = serde_json::json!({"a": ["Authorization: Bearer tok1234567890", {"b": "sk-1234567890abcdef"}]});
        redact_value(&mut v, &[]);
        let s = v.to_string();
        assert!(!s.contains("tok1234567890"), "{s}");
        assert!(!s.contains("sk-1234567890"), "{s}");
    }
}
