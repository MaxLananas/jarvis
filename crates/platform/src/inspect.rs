//! Safe, read-mostly inspection helpers for the desktop product: a process list and DPAPI secret
//! protection. Everything that needs a Win32 call lives in `sys::windows`; this module only shapes
//! the answers for callers that are not allowed to write `unsafe`.

/// One process in the machine's snapshot.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ProcessInfo {
    pub pid: u32,
    pub parent: u32,
    pub name: String,
}

/// Every process the current user can enumerate, sorted by pid. Empty on platforms with no
/// implementation, never an error: a missing list is visible as an empty one.
pub fn processes() -> Vec<ProcessInfo> {
    #[cfg(windows)]
    {
        let mut rows = crate::sys::process_list().unwrap_or_default();
        rows.sort_by_key(|row| row.pid);
        rows
    }
    #[cfg(not(windows))]
    {
        Vec::new()
    }
}

/// Protect a secret for the current Windows user with DPAPI. Returns the ciphertext, or an error
/// string on any platform that has no DPAPI.
pub fn protect_secret(plain: &str) -> Result<Vec<u8>, String> {
    #[cfg(windows)]
    {
        crate::sys::dpapi_protect(plain.as_bytes()).map_err(|error| error.code().to_string())
    }
    #[cfg(not(windows))]
    {
        let _ = plain;
        Err("DPAPI is only available on Windows".into())
    }
}

/// Recover a secret protected by [`protect_secret`]. `None` when the bytes are not a blob this
/// user made.
pub fn unprotect_secret(blob: &[u8]) -> Option<String> {
    #[cfg(windows)]
    {
        let bytes = crate::sys::dpapi_unprotect(blob).ok()?;
        String::from_utf8(bytes).ok()
    }
    #[cfg(not(windows))]
    {
        let _ = blob;
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_process_list_never_panics() {
        let list = processes();
        #[cfg(windows)]
        assert!(
            list.iter().any(|row| row.pid == std::process::id()),
            "the current process must be in the list"
        );
        #[cfg(not(windows))]
        assert!(list.is_empty());
    }

    #[cfg(windows)]
    #[test]
    fn a_secret_round_trips_through_dpapi_and_is_not_plaintext() {
        let secret = "groq-test-key-123";
        let blob = protect_secret(secret).expect("DPAPI must protect for the current user");
        assert!(!blob
            .windows(secret.len())
            .any(|window| window == secret.as_bytes()));
        assert_eq!(unprotect_secret(&blob).as_deref(), Some(secret));
        assert!(unprotect_secret(b"not a dpapi blob").is_none());
    }
}
