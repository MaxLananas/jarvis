//! Real HTTP status probe. Reads URLs from stdin (one per line), calls curl
//! (HEAD-less GET, 20 s timeout), prints one JSON line per URL with UTC timestamp,
//! status and verdict. Exit code is 0 even on failures: failures ARE the data.
use rust_probes::{classify, Verdict};
use std::io::{self, BufRead};
use std::process::Command;

fn utc_now() -> String {
    let out = Command::new("date").args(["-u", "+%Y-%m-%dT%H:%M:%SZ"]).output();
    match out {
        Ok(o) => String::from_utf8_lossy(&o.stdout).trim().to_string(),
        Err(_) => "unknown".into(),
    }
}

fn main() {
    let stdin = io::stdin();
    for line in stdin.lock().lines() {
        let url = match line {
            Ok(l) => l.trim().to_string(),
            Err(_) => continue,
        };
        if url.is_empty() {
            continue;
        }
        let out = Command::new("curl")
            .args(["-sS", "-o", "/dev/null", "-w", "%{http_code}", "--max-time", "20",
                   "-H", "User-Agent: jarvis-r2-probe/0.2", &url])
            .output();
        let (status, err) = match out {
            Ok(o) if o.status.success() => (
                String::from_utf8_lossy(&o.stdout).trim().parse::<u16>().unwrap_or(0),
                String::new(),
            ),
            Ok(o) => (0u16, String::from_utf8_lossy(&o.stderr).trim().replace('"', "'")),
            Err(e) => (0u16, format!("spawn: {e}")),
        };
        let v = match classify(status) {
            Verdict::Reachable => "reachable",
            Verdict::RateLimited => "rate_limited",
            Verdict::Refused => "refused",
            Verdict::Absent => "absent",
            Verdict::Failed => "failed",
        };
        println!(
            "{{\"ts\":\"{}\",\"url\":\"{}\",\"http_status\":{},\"verdict\":\"{}\",\"curl_err\":\"{}\",\"probe\":\"rust-probes/probe\"}}",
            utc_now(), url, status, v, err
        );
    }
}
