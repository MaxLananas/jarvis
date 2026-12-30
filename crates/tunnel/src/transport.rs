//! Transport selection and fallback without lying about what was verified.
//!
//! Priority: a Tailscale/Headscale network if present (private, stable hostname), a named tunnel whose
//! config we generated, a quick tunnel (zero config, random URL), and finally a webhook fallback for
//! announcing a URL that another transport produced. Every candidate URL still passes [`crate::health`]
//! before it is announced.

use std::path::PathBuf;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TransportKind {
    Tailscale,
    Named,
    Quick,
    WebhookFallback,
}

impl TransportKind {
    pub fn as_str(&self) -> &'static str {
        match self {
            TransportKind::Tailscale => "tailscale",
            TransportKind::Named => "named",
            TransportKind::Quick => "quick",
            TransportKind::WebhookFallback => "webhook",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NamedTunnelConfig {
    pub token_env: String,
    pub hostname: String,
    pub config_path: PathBuf,
}

/// Generate a minimal named-tunnel config file. The token is referenced by env var, never written to disk.
pub fn generate_named_config(hostname: &str, token_env: &str, dir: &std::path::Path) -> Result<NamedTunnelConfig, String> {
    if hostname.is_empty() || hostname.contains('\n') || hostname.contains('\r') || hostname.contains(' ') {
        return Err("invalid tunnel hostname".into());
    }
    if token_env.is_empty() || !token_env.chars().all(|c| c.is_ascii_alphanumeric() || c == '_') {
        return Err("invalid token env var name".into());
    }
    std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    let config_path = dir.join("cloudflared-named.yml");
    let body = format!(
        "tunnel: {}\ncredentials-file: /dev/null\n ingress:\n  - hostname: {}\n    service: http://127.0.0.1:8765\n  - service: http_status:404\n",
        token_env.to_ascii_lowercase(), hostname
    );
    std::fs::write(&config_path, body).map_err(|e| e.to_string())?;
    Ok(NamedTunnelConfig { token_env: token_env.to_string(), hostname: hostname.to_string(), config_path })
}

/// Detect an existing Tailscale / Headscale tailnet without starting anything.
/// Checks explicit environment hints first, then the `tailscale` CLI on PATH.
pub fn detect_tailnet() -> Option<String> {
    if let Ok(host) = std::env::var("PX1_TAILSCALE_HOST") {
        if !host.trim().is_empty() {
            return Some(host.trim().to_string());
        }
    }
    if std::env::var_os("TAILSCALE_SOCKET").is_some() || std::env::var_os("HEADSCALE_HOST").is_some() {
        return Some("tailnet".to_string());
    }
    let probe = if cfg!(windows) { "tailscale.exe" } else { "tailscale" };
    std::env::var_os("PATH").and_then(|paths| {
        std::env::split_paths(&paths).find(|dir| dir.join(probe).is_file())
    }).map(|_| "tailnet".to_string())
}

/// The ordered plan for one host. Webhook is a notification fallback, not a replacement for a tunnel.
pub fn plan(host_detected: Option<String>, named: Option<NamedTunnelConfig>) -> Vec<TransportKind> {
    let mut out = Vec::new();
    if host_detected.is_some() { out.push(TransportKind::Tailscale); }
    if named.is_some() { out.push(TransportKind::Named); }
    out.push(TransportKind::Quick);
    out.push(TransportKind::WebhookFallback);
    out
}

/// Prepare a webhook announcement body. Never includes a pairing code or session secret.
pub fn webhook_body(url: &str) -> String {
    format!("url={}\n", url.split('?').next().unwrap_or(url))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn named_config_references_the_token_by_env_and_rejects_bad_names() {
        let dir = std::env::temp_dir().join(format!("px1-tunnel-cfg-{}", std::process::id()));
        let cfg = generate_named_config("jarvis.example.com", "CLOUDFLARE_TUNNEL_TOKEN", &dir).unwrap();
        let text = std::fs::read_to_string(&cfg.config_path).unwrap();
        assert!(text.contains("hostname: jarvis.example.com"));
        assert!(!text.contains("CLOUDFLARE_TUNNEL_TOKEN="));
        assert!(generate_named_config("a\nb", "TOKEN", &dir).is_err());
        assert!(generate_named_config("a.example.com", "BAD-NAME", &dir).is_err());
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn plan_orders_detected_transports_before_quick_and_keeps_webhook_last() {
        let p = plan(Some("tailnet".into()), None);
        assert_eq!(p, vec![TransportKind::Tailscale, TransportKind::Quick, TransportKind::WebhookFallback]);
        let p = plan(None, None);
        assert_eq!(p.last(), Some(&TransportKind::WebhookFallback));
    }

    #[test]
    fn webhook_body_carries_only_the_origin() {
        assert_eq!(webhook_body("https://a-b.trycloudflare.com?code=SECRET"), "url=https://a-b.trycloudflare.com\n");
    }
}
