//! Web fetch: bounded page retrieval with text extraction.
//!
//! Deliberately boring and bounded: http/https only, hard timeout,
//! hard byte cap read from the wire (not after), HTML reduced to text by
//! a small extractor (script/style dropped, headings and paragraphs kept
//! as lines, entities decoded). No general-purpose HTML parser dependency
//! — for search-result-grade pages this is enough, and failures are typed
//! errors, never panics.

use crate::context::compress_output;
use crate::provider::ProviderError;
use crate::tools::{obj_schema, Risk, Tool, ToolCtx};
use serde_json::{json, Value};
use std::io::Read;
use std::time::Duration;

const MAX_WIRE_BYTES: u64 = 1_048_576;
const DEFAULT_MAX_CHARS: usize = 24_000;

struct WebFetch;
impl Tool for WebFetch {
    fn name(&self) -> &str { "web_fetch" }
    fn description(&self) -> &str { "Fetch one http/https page and return its readable text (HTML reduced to text), bounded in size and time." }
    fn parameters(&self) -> Value {
        obj_schema(
            json!({
                "url": {"type": "string"},
                "max_chars": {"type": "integer", "minimum": 500, "maximum": 200_000}
            }),
            &["url"],
        )
    }
    fn risk(&self) -> Risk { Risk::Medium }
    fn run(&self, args: &Value, ctx: &ToolCtx) -> Result<Value, String> {
        if ctx.is_cancelled() {
            return Err("cancelled".into());
        }
        let url = args["url"].as_str().ok_or("missing url")?;
        let max = args.get("max_chars").and_then(Value::as_u64).unwrap_or(DEFAULT_MAX_CHARS as u64) as usize;
        let page = fetch_page(url, Duration::from_secs(20))?;
        Ok(json!({
            "url": url,
            "title": page.title,
            "truncated_wire": page.truncated,
            "text": compress_output(&page.text, max),
        }))
    }
}

pub struct FetchedPage {
    pub title: Option<String>,
    pub text: String,
    pub truncated: bool,
}

pub fn fetch_page(url: &str, timeout: Duration) -> Result<FetchedPage, String> {
    if !(url.starts_with("https://") || url.starts_with("http://")) {
        return Err(format!("only http/https URLs can be fetched: {url}"));
    }
    let client = reqwest::blocking::Client::builder()
        .timeout(timeout)
        .connect_timeout(Duration::from_secs(10))
        .user_agent("jarvis-harness/0.1 (+web_fetch)")
        .build()
        .map_err(|e| format!("cannot build HTTP client: {e}"))?;
    let resp = client.get(url).send().map_err(|e| {
        let pe: ProviderError = if e.is_timeout() {
            ProviderError::Timeout(e.to_string())
        } else if e.is_connect() {
            ProviderError::Transport(e.to_string())
        } else {
            ProviderError::Other(e.to_string())
        };
        pe.to_string()
    })?;
    if !resp.status().is_success() {
        return Err(format!("HTTP {} fetching {url}", resp.status().as_u16()));
    }
    let mut limited = resp.take(MAX_WIRE_BYTES);
    let mut bytes = Vec::new();
    limited.read_to_end(&mut bytes).map_err(|e| format!("read failed: {e}"))?;
    let truncated = bytes.len() as u64 >= MAX_WIRE_BYTES;
    let raw = String::from_utf8_lossy(&bytes);
    Ok(html_to_text(&raw, truncated))
}

/// Reduce HTML to readable text. Tolerant by contract: malformed markup
/// yields partial text, never an error or panic.
fn html_to_text(html: &str, truncated: bool) -> FetchedPage {
    let title = extract_between(html, "<title", "</title>").map(|t| decode_entities(&strip_tags(&t)).trim().to_string());
    let mut work = html.to_string();
    for tag in ["script", "style", "noscript", "svg"] {
        work = remove_block(&work, tag);
    }
    // Headings/paragraphs become line breaks before tag stripping. Tag matching is case-insensitive,
    // but the text between tags keeps its original case.
    let mut s = work;
    for (tag, md) in [("h1", "\n\n# "), ("h2", "\n\n## "), ("h3", "\n\n### "), ("h4", "\n\n#### "), ("h5", "\n\n#### "), ("h6", "\n\n#### ")] {
        s = replace_open_tag(&s, tag, md);
    }
    s = replace_ci(&s, "</p>", "\n\n");
    s = replace_ci(&s, "<br />", "\n");
    s = replace_ci(&s, "<br/>", "\n");
    s = replace_ci(&s, "<br>", "\n");
    s = replace_ci(&s, "</li>", "\n");
    s = replace_ci(&s, "<li>", "\n- ");
    let text = decode_entities(&strip_tags(&s));
    // Collapse 3+ blank lines and trailing spaces per line.
    let mut out_lines: Vec<String> = Vec::new();
    let mut blanks = 0;
    for line in text.lines() {
        let line = line.trim_end();
        if line.trim().is_empty() {
            blanks += 1;
            if blanks <= 1 {
                out_lines.push(String::new());
            }
            continue;
        }
        blanks = 0;
        out_lines.push(line.to_string());
    }
    FetchedPage { title, text: out_lines.join("\n").trim().to_string(), truncated }
}

/// ASCII lowercase copy with the same byte offsets, so index-based slicing stays valid on UTF-8.
fn ascii_lower(html: &str) -> String {
    html.to_ascii_lowercase()
}

fn find_ci(haystack: &str, needle: &str) -> Option<usize> {
    ascii_lower(haystack).find(&ascii_lower(needle))
}

fn replace_ci(haystack: &str, needle: &str, replacement: &str) -> String {
    let lower = ascii_lower(haystack);
    let needle = ascii_lower(needle);
    let mut out = String::with_capacity(haystack.len());
    let mut last = 0;
    while let Some(rel) = lower[last..].find(&needle) {
        let i = last + rel;
        out.push_str(&haystack[last..i]);
        out.push_str(replacement);
        last = i + needle.len();
    }
    out.push_str(&haystack[last..]);
    out
}

/// Replace an opening tag such as `<h1>` or `<h1 class="x">` with `marker`, keeping the text after it.
fn replace_open_tag(html: &str, tag: &str, marker: &str) -> String {
    let lower = ascii_lower(html);
    let needle = format!("<{tag}");
    let mut out = String::with_capacity(html.len());
    let mut last = 0;
    while let Some(rel) = lower[last..].find(&needle) {
        let i = last + rel;
        let after = i + needle.len();
        let boundary = lower[after..].chars().next();
        if matches!(boundary, Some('>') | Some(' ') | Some('\t') | Some('\n') | Some('\r')) {
            if let Some(gt) = lower[after..].find('>') {
                out.push_str(&html[last..i]);
                out.push_str(marker);
                last = after + gt + 1;
                continue;
            }
        }
        out.push_str(&html[last..after]);
        last = after;
    }
    out.push_str(&html[last..]);
    out
}

fn extract_between(html: &str, open: &str, close: &str) -> Option<String> {
    let lower = ascii_lower(html);
    let start = lower.find(&ascii_lower(open))?;
    let gt = lower[start..].find('>')? + start + 1;
    let end = lower[gt..].find(&ascii_lower(close))? + gt;
    Some(html[gt..end].to_string())
}

fn remove_block(html: &str, tag: &str) -> String {
    let mut out = String::with_capacity(html.len());
    let mut rest = html;
    let open = format!("<{tag}");
    let close = format!("</{tag}>");
    loop {
        match find_ci(rest, &open) {
            None => {
                out.push_str(rest);
                break;
            }
            Some(i) => {
                out.push_str(&rest[..i]);
                match find_ci(&rest[i..], &close) {
                    Some(j) => rest = &rest[i + j + close.len()..],
                    None => break, // unterminated block: drop the rest
                }
            }
        }
    }
    out
}

fn strip_tags(html: &str) -> String {
    let mut out = String::with_capacity(html.len());
    let mut in_tag = false;
    for ch in html.chars() {
        match ch {
            '<' => in_tag = true,
            '>' => {
                in_tag = false;
                out.push(' ');
            }
            _ if !in_tag => out.push(ch),
            _ => {}
        }
    }
    out
}

fn decode_entities(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(i) = rest.find('&') {
        out.push_str(&rest[..i]);
        let tail = &rest[i..];
        let Some(semi) = tail.find(';') else {
            out.push_str(tail);
            rest = "";
            break;
        };
        let entity = &tail[1..semi];
        let decoded: Option<String> = match entity {
            "amp" => Some("&".into()),
            "lt" => Some("<".into()),
            "gt" => Some(">".into()),
            "quot" => Some("\"".into()),
            "apos" => Some("'".into()),
            "nbsp" => Some(" ".into()),
            _ => {
                if let Some(num) = entity.strip_prefix("#x").or_else(|| entity.strip_prefix("#X")) {
                    u32::from_str_radix(num, 16).ok().and_then(char::from_u32).map(|c| c.to_string())
                } else if let Some(num) = entity.strip_prefix('#') {
                    num.parse::<u32>().ok().and_then(char::from_u32).map(|c| c.to_string())
                } else {
                    None
                }
            }
        };
        match decoded {
            Some(d) => {
                out.push_str(&d);
                rest = &tail[semi + 1..];
            }
            None => {
                out.push('&');
                rest = &tail[1..];
            }
        }
    }
    out.push_str(rest);
    out
}

pub fn register_web_tool(registry: &mut crate::tools::Registry) -> Result<(), String> {
    registry.register(std::sync::Arc::new(WebFetch))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn html_reduces_to_text_without_scripts() {
        let html = "<html><head><title>My Page</title><style>body{color:red}</style></head>
        <body><h1>Heading</h1><p>First &amp; foremost.</p><script>alert('x < y')</script><p>Second&nbsp;line &#65;.</p></body></html>";
        let page = html_to_text(html, false);
        assert_eq!(page.title.as_deref(), Some("My Page"));
        assert!(page.text.contains("# Heading"), "{}", page.text);
        assert!(page.text.contains("First & foremost."), "{}", page.text);
        assert!(page.text.contains("Second line A."), "{}", page.text);
        assert!(!page.text.contains("alert"), "{}", page.text);
        assert!(!page.text.contains("color:red"), "{}", page.text);
    }

    #[test]
    fn malformed_html_never_panics() {
        let page = html_to_text("<p>unclosed <b>bold", true);
        assert!(page.text.contains("unclosed"));
        assert!(page.truncated);
        let empty = html_to_text("", false);
        assert!(empty.text.is_empty());
    }

    #[test]
    fn non_http_urls_are_refused_before_any_request() {
        assert!(fetch_page("file:///etc/passwd", Duration::from_secs(1)).is_err());
        assert!(fetch_page("ftp://x/y", Duration::from_secs(1)).is_err());
    }

    #[test]
    fn entity_decoding_handles_numeric_and_unknown() {
        assert_eq!(decode_entities("&#x41;&#66; &unknown; &amp;"), "AB &unknown; &");
    }
}
