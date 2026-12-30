#![no_main]
use libfuzzer_sys::fuzz_target;
use my_jarvis_core::jail::Jail;
use my_jarvis_core::policy::{Cap, Policy};

fuzz_target!(|data: &[u8]| {
    let path = String::from_utf8_lossy(data);
    let jail = Jail::new("/tmp", cfg!(windows));
    let policy = Policy::deny_all().allowing(Cap::Read);
    let _ = jail.admit(&path);
    let _ = policy.decide_path(Cap::Read, &path);
    let _ = my_jarvis_core::capabilities::request_hash("ses", "fs.read", &path, "read");
});
