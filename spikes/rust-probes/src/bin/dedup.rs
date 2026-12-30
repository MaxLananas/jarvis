//! Reads a file of candidate keys (one per line) and prints real dedup stats
//! as JSON: total, unique, dropped, and top-level counts by first character.
use rust_probes::{count_by, dedup_lines};
use std::env;
use std::fs;

fn main() {
    let path = env::args().nth(1).expect("usage: dedup <file>");
    let text = fs::read_to_string(&path).expect("read input");
    let total = text.lines().filter(|l| !l.trim().is_empty()).count();
    let (kept, dropped) = dedup_lines(text.lines());
    let by_first = count_by(kept.iter().map(|k| &k[..1]));
    let body: Vec<String> = by_first.iter().map(|(k, v)| format!("\"{}\":{}", k, v)).collect();
    println!(
        "{{\"file\":\"{}\",\"total\":{},\"unique\":{},\"dropped\":{},\"unique_by_first_char\":{{{}}}}}",
        path, total, kept.len(), dropped, body.join(",")
    );
}
