//! Exécution courte déterministe des 4 cibles cargo-fuzz, sans libFuzzer (offline).
//! Les cibles `fuzz/fuzz_targets/*.rs` appellent exactement les mêmes invariants.

use proxtrace_core::auth::{b64_decode, canonical, well_formed, NonceCache, SignedRequest};
use proxtrace_core::jail::Jail;
use proxtrace_core::policy::{Cap, Policy};

fn bytes(seed: u64, len: usize) -> Vec<u8> {
    let mut x = seed | 1;
    let mut out = Vec::with_capacity(len);
    for _ in 0..len {
        x ^= x >> 12; x ^= x << 25; x ^= x >> 27;
        out.push((x.wrapping_mul(0x2545_F491_4F6C_DD1D) >> 32) as u8);
    }
    out
}

const ITERATIONS: u64 = 2_000;

#[test]
fn short_fuzz_run_covers_all_four_targets_without_panicking() {
    let jail = Jail::new("/tmp", cfg!(windows));
    let policy = Policy::deny_all().allowing(Cap::Read);
    let mut cache = NonceCache::new();
    for seed in 0..ITERATIONS {
        let data = bytes(seed ^ 0x9e37_79b9_7f4a_7c15, (seed as usize % 96) + 1);
        let text = String::from_utf8_lossy(&data);

        // canonical_parser
        let req = SignedRequest::new("POST", &text, &data, 1_700_000_000_000, "nonce", "ses_fuzz");
        let form = canonical(&req);
        assert!(!form.is_empty());
        let _ = well_formed(&req);
        let _ = b64_decode(&text);
        let _ = cache.seen("nonce", 1_700_000_000_000 + seed);
        let _ = proxtrace_core::injection::scan(&text);

        // tunnel_address
        if let Some(url) = proxtrace_tunnel::address::extract(&text) {
            assert!(url.starts_with("https://"));
            assert!(url.ends_with(proxtrace_tunnel::address::HOST_SUFFIX));
            assert!(!url.contains('\n') && !url.contains('\r'));
        }
        let _ = proxtrace_tunnel::address::host(&text);

        // http1_parse
        if let Ok(parsed) = proxtrace_server::http1::parse(&data) {
            assert!(parsed.body.len() <= 1024 * 1024);
        }

        // jail_paths
        let _ = jail.admit(&text);
        let _ = policy.decide_path(Cap::Read, &text);
        let _ = proxtrace_core::capabilities::request_hash("ses", "fs.read", &text, "read");
    }
    eprintln!("FUZZ short run: {} deterministic inputs x 4 targets, 0 panics", ITERATIONS);
}
