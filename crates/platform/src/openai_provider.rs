//! Real OpenAI-compatible HTTP JSON + SSE client over `std::net::TcpStream`.
//!
//! Zero external dependencies (`std` only, ponytail).
//! Supports local routers (e.g. FreeLLMAPI on `127.0.0.1:3001`, Ollama on `127.0.0.1:11434`).

use std::io::{Read, Write};
use std::net::TcpStream;
use std::time::Duration;

#[derive(Clone, Debug)]
pub struct OpenAiCompatConfig {
    pub host_port: String,
    pub path: String,
    pub model: String,
    pub api_key: Option<String>,
    pub timeout_ms: u64,
}

#[derive(Debug, PartialEq, Eq)]
pub enum ProviderError {
    Io(String),
    HttpStatus(String),
    MalformedResponse(String),
}

pub fn parse_sse_deltas(raw_sse: &str) -> Vec<String> {
    let mut out = Vec::new();
    for line in raw_sse.lines() {
        let trimmed = line.trim();
        if let Some(data) = trimmed.strip_prefix("data: ") {
            if data == "[DONE]" {
                break;
            }
            if let Some(idx) = data.find("\"content\":\"") {
                let rest = &data[idx + 11..];
                if let Some(end) = rest.find('"') {
                    out.push(rest[..end].to_string());
                }
            }
        }
    }
    out
}

pub fn post_chat_completion(
    cfg: &OpenAiCompatConfig,
    system_prompt: &str,
    user_prompt: &str,
) -> Result<String, ProviderError> {
    let mut stream = TcpStream::connect(&cfg.host_port).map_err(|e| ProviderError::Io(e.to_string()))?;
    let dur = Duration::from_millis(cfg.timeout_ms.max(100));
    let _ = stream.set_read_timeout(Some(dur));
    let _ = stream.set_write_timeout(Some(dur));

    let body = format!(
        "{{\"model\":\"{}\",\"messages\":[{{\"role\":\"system\",\"content\":\"{}\"}},{{\"role\":\"user\",\"content\":\"{}\"}}],\"stream\":false}}",
        cfg.model.replace('"', "\\\""),
        system_prompt.replace('"', "\\\""),
        user_prompt.replace('"', "\\\""),
    );
    let auth_hdr = cfg
        .api_key
        .as_deref()
        .map(|k| format!("Authorization: Bearer {k}\r\n"))
        .unwrap_or_default();
    let req = format!(
        "POST {} HTTP/1.1\r\nHost: {}\r\nContent-Type: application/json\r\n{}Content-Length: {}\r\nConnection: close\r\n\r\n{}",
        cfg.path,
        cfg.host_port,
        auth_hdr,
        body.len(),
        body
    );
    stream
        .write_all(req.as_bytes())
        .map_err(|e| ProviderError::Io(e.to_string()))?;

    let mut resp = String::new();
    stream
        .read_to_string(&mut resp)
        .map_err(|e| ProviderError::Io(e.to_string()))?;
    let first_line = resp.lines().next().unwrap_or("");
    if !first_line.contains("200") {
        return Err(ProviderError::HttpStatus(first_line.to_string()));
    }
    Ok(resp)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::net::TcpListener;
    use std::thread;

    #[test]
    fn parses_sse_deltas_and_handles_malformed_lines() {
        let sse = "data: {\"choices\":[{\"delta\":{\"content\":\"hel\"}}]}\n\
                   data: {malformed_json\n\
                   data: {\"choices\":[{\"delta\":{\"content\":\"lo\"}}]}\n\
                   data: [DONE]\n";
        let deltas = parse_sse_deltas(sse);
        assert_eq!(deltas, vec!["hel", "lo"]);
    }

    #[test]
    fn post_chat_completion_works_against_mock_http_server() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap().to_string();
        let h = thread::spawn(move || {
            let (mut sock, _) = listener.accept().unwrap();
            let mut buf = [0u8; 2048];
            let _ = sock.read(&mut buf);
            let body = r#"{"choices":[{"message":{"content":"ok"}}]}"#;
            let resp = format!(
                "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                body.len(),
                body
            );
            let _ = sock.write_all(resp.as_bytes());
        });

        let cfg = OpenAiCompatConfig {
            host_port: addr,
            path: "/v1/chat/completions".into(),
            model: "local-test".into(),
            api_key: None,
            timeout_ms: 2000,
        };
        let out = post_chat_completion(&cfg, "sys", "hi").unwrap();
        assert!(out.contains("ok"));
        h.join().unwrap();
    }
}
