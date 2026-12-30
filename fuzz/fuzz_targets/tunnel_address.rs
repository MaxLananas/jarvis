#![no_main]
use libfuzzer_sys::fuzz_target;

fuzz_target!(|data: &[u8]| {
    let line = String::from_utf8_lossy(data);
    if let Some(url) = my_jarvis_tunnel::address::extract(&line) {
        assert!(url.starts_with("https://"));
        assert!(url.ends_with(my_jarvis_tunnel::address::HOST_SUFFIX));
        assert!(!url.contains('\n') && !url.contains('\r'));
    }
    let _ = my_jarvis_tunnel::address::host(&line);
});
