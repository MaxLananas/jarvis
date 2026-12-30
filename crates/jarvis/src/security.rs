//! Secret scanning & redaction (#79, #78): hand-rolled, dependency-free
//! detection modelled on gitleaks rule sets — documented token prefixes
//! (structural, high confidence), keyword-assignment values, and a Shannon
//! entropy sweep for unknown-format credentials. Used to (a) redact every
//! activity log line at the `store::log_activity` choke point, (b) refuse
//! Forge PRs whose patch contains a credential, and (c) scrub memories at
//! `remember()` time. API keys at rest already use DPAPI via
//! `AppState::secret` — this module stops secrets from *propagating* into
//! logs, git history and the memory graph.

/// One detected credential-shaped string. `start..end` are byte offsets into
/// the scanned text; `kind` is a stable machine label.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SecretHit {
    pub kind: &'static str,
    pub start: usize,
    pub end: usize,
}

const BLOCK_MARKER: &str = "[SECRET DÉTECTÉ]";

/// (prefix, kind, minimum total length of the token). Order matters: longer
/// prefixes must be tested before their own prefixes (sk-ant- before sk-).
const PREFIX_RULES: &[(&str, &str, usize)] = &[
    ("sk-ant-", "anthropic-key", 24),
    ("sk-proj-", "openai-key", 24),
    ("sk-svcacct-", "openai-key", 24),
    ("sk-admin-", "openai-key", 20),
    ("github_pat_", "github-fine-pat", 30),
    ("ghp_", "github-pat", 30),
    ("gho_", "github-oauth", 30),
    ("ghu_", "github-user", 30),
    ("ghs_", "github-server", 30),
    ("ghr_", "github-refresh", 30),
    ("glpat-", "gitlab-pat", 24),
    ("xoxb-", "slack-bot", 12),
    ("xoxp-", "slack-user", 12),
    ("xoxa-", "slack-app", 12),
    ("xoxr-", "slack-refresh", 12),
    ("xwfp-", "slack-workflow", 12),
    ("xapp-", "slack-app-token", 12),
    ("sk_live_", "stripe-live-key", 24),
    ("rk_live_", "stripe-restricted", 24),
    ("AIza", "google-api-key", 39),
    ("AKIA", "aws-access-key", 20),
    ("ASIA", "aws-session-token", 20),
];

const KEYWORDS: &[&str] = &[
    "password", "passwd", "api_key", "apikey", "api-key", "secret", "token", "auth_key", "private_key", "access_key",
];

fn is_token_char(b: u8) -> bool {
    b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-' | b'.' | b'/' | b'+' | b'=')
}

/// Shannon entropy in bits per character (4.0 ≈ random base64-ish text,
/// English prose sits near 3.0-3.5 over token windows).
fn shannon(s: &str) -> f64 {
    if s.is_empty() {
        return 0.0;
    }
    let mut counts = [0usize; 128];
    let mut n = 0usize;
    for b in s.bytes() {
        if (b as usize) < 128 {
            counts[b as usize] += 1;
            n += 1;
        }
    }
    if n == 0 {
        return 0.0;
    }
    let n = n as f64;
    counts
        .iter()
        .filter(|&&c| c > 0)
        .map(|&c| {
            let p = c as f64 / n;
            -p * p.log2()
        })
        .sum()
}

fn placeholder(value: &str) -> bool {
    let low = value.to_lowercase();
    ["example", "changeme", "your-", "your_", "xxxx", "placeholder", "redacted", "todo", "none", "null", "true", "false"]
        .iter()
        .any(|p| low.contains(p))
        || value.chars().all(|c| c == value.chars().next().unwrap_or('x'))
}

fn classes(s: &str) -> usize {
    let (mut lo, mut up, mut di, mut sy) = (false, false, false, false);
    for c in s.chars() {
        match c {
            'a'..='z' => lo = true,
            'A'..='Z' => up = true,
            '0'..='9' => di = true,
            _ => sy = true,
        }
    }
    [lo, up, di, sy].iter().filter(|&&b| b).count()
}

/// Scan `text` for credential-shaped strings. Pure and allocation-light
/// enough to run on every activity-log write and memory save.
pub fn scan_secrets(text: &str) -> Vec<SecretHit> {
    let bytes = text.as_bytes();
    let mut hits: Vec<SecretHit> = Vec::new();
    // 1) PEM private keys: header line through the END marker when present.
    let mut from = 0usize;
    while let Some(rel) = text[from..].find("-----BEGIN") {
        let start = from + rel;
        let window: String = text[start..].chars().take(96).collect();
        if window.contains("PRIVATE KEY") {
            let end = text[start..]
                .find("-----END")
                .map(|e| start + e + "-----END".len())
                .unwrap_or_else(|| start + window.len());
            hits.push(SecretHit { kind: "private-key", start, end: end.min(text.len()) });
            from = start + 10;
        } else {
            from = start + 10;
        }
    }
    // 2) Documented token prefixes.
    for (prefix, kind, min_len) in PREFIX_RULES {
        let mut from = 0usize;
        while let Some(rel) = text[from..].find(prefix) {
            let start = from + rel;
            // Publishable/test Stripe keys are not secrets (gitleaks allowlists them too).
            if *prefix == "sk_live_" && text[start..].starts_with("sk_test_") {
                from = start + prefix.len();
                continue;
            }
            let mut end = start;
            while end < bytes.len() && is_token_char(bytes[end]) {
                end += 1;
            }
            let tok = &text[start..end];
            let is_aws = matches!(*kind, "aws-access-key" | "aws-session-token");
            let ok_len = if is_aws { end - start == *min_len } else { end - start >= *min_len };
            if ok_len && !tok.contains("EXAMPLE") {
                hits.push(SecretHit { kind, start, end });
            }
            from = start + prefix.len();
        }
    }
    // sk- legacy OpenAI shape (sk- + 48 alnum), tested after the specific sk- flavours.
    {
        let mut from = 0usize;
        while let Some(rel) = text[from..].find("sk-") {
            let start = from + rel;
            let mut end = start + 3;
            while end < bytes.len() && bytes[end].is_ascii_alphanumeric() {
                end += 1;
            }
            if end - start >= 32 && !hits.iter().any(|h| h.start <= start && start < h.end) {
                hits.push(SecretHit { kind: "openai-key", start, end });
            }
            from = start + 3;
        }
    }
    // Slack webhook URLs.
    if let Some(rel) = text.find("hooks.slack.com/services/") {
        let start = rel;
        let mut end = start;
        while end < bytes.len() && is_token_char(bytes[end]) {
            end += 1;
        }
        if end - start >= 30 {
            hits.push(SecretHit { kind: "slack-webhook", start, end });
        }
    }
    // 3) Keyword-assignment values: api_key = "…", password: …, token=…
    let low = text.to_lowercase();
    for kw in KEYWORDS {
        let mut from = 0usize;
        while let Some(rel) = low[from..].find(kw) {
            let at = from + rel;
            let after = at + kw.len();
            // Must look like an assignment nearby (= or : within 24 chars, quotes optional).
            let tail: String = low[after..].chars().take(28).collect();
            if let Some(eq) = tail.find(['=', ':']) {
                let vstart = after + tail[..eq].len() + 1;
                let rest = &low[vstart..];
                let trimmed = resttrim_start_len(rest);
                let v0 = vstart + trimmed;
                let mut v1 = v0;
                while v1 < low.len() && is_token_char(low.as_bytes()[v1]) {
                    v1 += 1;
                }
                if v1 - v0 >= 8 {
                    let val = &low[v0..v1];
                    if !placeholder(val) && shannon(val) >= 3.0 {
                        hits.push(SecretHit { kind: "credential-assignment", start: v0, end: v1 });
                    }
                }
            }
            from = after;
        }
    }
    // 4) Entropy sweep over token-shaped runs (unknown formats). Hex-only
    //    runs need a keyword nearby — bare hashes are usually build noise.
    {
        let mut i = 0usize;
        while i < bytes.len() {
            if is_token_char(bytes[i]) && !matches!(bytes[i], b'-' | b'_' | b'.' | b'/' | b'+' | b'=') {
                let start = i;
                while i < bytes.len() && is_token_char(bytes[i]) {
                    i += 1;
                }
                let tok = &text[start..i];
                // Stripe test keys (sk_test_/pk_test_) are published in every doc — not sweep flags.
                if tok.len() >= 24 && classes(tok) >= 3 && !tok.starts_with("sk_test_") && !tok.starts_with("pk_test_") && !hits.iter().any(|h| h.start <= start && start < h.end) {
                    let hexonly = tok.bytes().all(|b| b.is_ascii_hexdigit());
                    let ent = shannon(tok);
                    let near_kw = {
                        let mut s = start.saturating_sub(60).min(low.len());
                        while s > 1 && !low.is_char_boundary(s) {
                            s -= 1;
                        }
                        let mut e = start.min(low.len());
                        while e < low.len() && !low.is_char_boundary(e) {
                            e += 1;
                        }
                        let ctx = &low[s..e];
                        KEYWORDS.iter().any(|k| ctx.contains(k))
                    };
                    let flagged = if hexonly { ent >= 4.5 && near_kw } else { ent >= 4.2 };
                    if flagged && !placeholder(tok) {
                        hits.push(SecretHit { kind: "high-entropy", start, end: i });
                    }
                }
            } else {
                i += 1;
            }
        }
    }
    // Clamp every hit onto char boundaries of `text` (keyword-rule hits are
    // located in the lowercased copy, whose byte offsets can drift).
    for h in hits.iter_mut() {
        while h.start > 0 && !text.is_char_boundary(h.start) {
            h.start -= 1;
        }
        while h.end < text.len() && !text.is_char_boundary(h.end) {
            h.end += 1;
        }
        if h.end > text.len() {
            h.end = text.len();
        }
    }
    // Normalise: sort, drop overlaps (earliest start wins, longest at same start wins).
    hits.sort_by(|a, b| a.start.cmp(&b.start).then(b.end.cmp(&a.end)));
    let mut out: Vec<SecretHit> = Vec::new();
    for h in hits {
        if out.last().map(|l: &SecretHit| h.start < l.end).unwrap_or(false) {
            continue;
        }
        out.push(h);
    }
    out
}

fn resttrim_start_len(s: &str) -> usize {
    s.len() - s.trim_start_matches(|c: char| c.is_whitespace() || c == '"' || c == '\'').len()
}

/// Replace every detected credential with a `[SECRET DÉTECTÉ]` marker.
/// Used at the log_activity choke point so no secret can reach the
/// activity feed through any title or detail string.
pub fn redact_secrets(text: &str) -> String {
    let hits = scan_secrets(text);
    if hits.is_empty() {
        return text.to_string();
    }
    let mut out = String::with_capacity(text.len());
    let mut cur = 0usize;
    for h in &hits {
        out.push_str(text.get(cur..h.start).unwrap_or(""));
        out.push_str(BLOCK_MARKER);
        cur = h.end;
    }
    out.push_str(text.get(cur..).unwrap_or(""));
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn known_prefixes_are_detected_and_redacted() {
        let cases: &[(&str, &str)] = &[
            ("key = sk-ant-api03-abcdef0123456789abcdef0123 fini", "anthropic-key"),
            ("ghp_0123456789abcdefghijklmnopqrstuvwx", "github-pat"),
            ("AKIAIOSFODNN7EXAMPLX", "aws-access-key"), // 20 chars, not the docs example
            ("-----BEGIN RSA PRIVATE KEY-----\nMIIabc", "private-key"),
            ("AIza0123456789abcdefghijklmnopqrstuvwxy", "google-api-key"),
            ("glpat-0123456789abcdefghijklmnopqrst", "gitlab-pat"),
        ];
        for (text, kind) in cases {
            let hits = scan_secrets(text);
            assert!(hits.iter().any(|h| h.kind == *kind), "attendu {kind} dans {text:?}, eu {:?}", hits.iter().map(|h| h.kind).collect::<Vec<_>>());
            let red = redact_secrets(text);
            assert!(red.contains(BLOCK_MARKER), "redaction: {red}");
            assert!(!red.contains(&text[10..20]), "le secret ne doit plus fuiter: {red}");
        }
    }

    #[test]
    fn benign_text_is_not_flagged() {
        for text in [
            "le token d'accès au dépôt a été renouvelé",
            "password policy : 12 caractères minimum",
            "sk_test_4eC39HqLyjWDarjtT1zdp7dc", // publishable test key
            "AKIAIOSFODNN7EXAMPLE",            // AWS docs example
            "550e8400-e29b-41d4-a716-446655440000", // uuid
            "la fonction remember_tokenize_slice fait 42 lignes",
        ] {
            let hits = scan_secrets(text);
            assert!(hits.is_empty(), "faux positif sur {text:?}: {hits:?}");
        }
    }

    #[test]
    fn keyword_assignment_with_real_value_is_flagged() {
        let hits = scan_secrets("api_key = \"x9K2mQ7pL4wZ8rT3bN6vC1\"");
        assert!(hits.iter().any(|h| h.kind == "credential-assignment"), "{hits:?}");
    }
}
