#![no_main]
use libfuzzer_sys::fuzz_target;
use my_jarvis_core::auth::{b64_decode, canonical, well_formed, NonceCache, SignedRequest};

fuzz_target!(|data: &[u8]| {
    let text = String::from_utf8_lossy(data);
    let req = SignedRequest::new("POST", &text, data, 1_700_000_000_000, "nonce", "ses_fuzz");
    let _ = canonical(&req);
    let _ = well_formed(&req);
    let mut cache = NonceCache::new();
    let _ = cache.seen("nonce", 1_700_000_000_000);
    let _ = b64_decode(&text);
    let _ = my_jarvis_core::injection::scan(&text);
});
