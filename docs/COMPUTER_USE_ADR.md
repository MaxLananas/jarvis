# ADR-001: Modular Computer-Use OS & Token Brain Architecture

## Context
JARVIS needs universal, safe, journaled computer control on Windows (`#[cfg(windows)]`) with deterministic Linux/CI testability and minimal token spend.

## Decision
1. **Zero external dependencies (`std` only, ponytail)**: `computer_use.rs`, `computer_use_os.rs`, and `token_brain.rs` in `crates/platform` use only `std` and existing `crate::desktop` types, ensuring instant compilation and zero lockfile churn.
2. **Trait-abstracted backend (`DesktopBackend`)**: `WindowsDesktopBackend` (`#[cfg(windows)]`) delegates to Win32 GDI/SendInput; `MockDesktopBackend` provides deterministic multi-window + UIA + OCR + clipboard simulation on Linux/CI.
3. **Fail-closed safety & accounting**: `ActionJournal::try_record_before_act` and `TokenAccountant::reserve` both fail closed before any side effect or provider call.
4. **Collision-resistant semantic cache**: `SemanticCache` stores the full normalized key `(task, snapshot_fingerprint)` alongside the double-hash so hash collisions never return stale/wrong-screen decisions.

## Alternatives Rejected
- Adding heavy external OCR/CDP/HTTP crates without `crates.io` verification in CI.
- Mixing agentic harness logic (`crates/harness`) into `crates/platform`.
