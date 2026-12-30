#![no_main]
use libfuzzer_sys::fuzz_target;

fuzz_target!(|data: &[u8]| {
    if let Ok(parsed) = my_jarvis_server::http1::parse(data) {
        assert!(parsed.body.len() <= 1024 * 1024);
        let _ = parsed.header("x-px-id");
    }
});
