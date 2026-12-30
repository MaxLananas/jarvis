# JARVIS Computer-Use OS — Roadmap (2026-12-30)

## Delivered & Tested (PR #4)
- **Perception Bus** (`crates/platform/src/computer_use_os.rs`): versioned snapshots, per-source deadlines, explicit `SourceStatus`, sensitive clipboard redaction.
- **Stable Element Identity & Set-of-Marks**: `ElementFingerprint` (FNV-1a hash), staleness detection, `build_set_of_marks()` for vision models.
- **Verified Action DSL**: `VerifiedStep::Act` / `AssertVisible` with bounded retries and rollback hooks.
- **Hardened Security**: intersection-based forbidden zones (`rects_intersect`), single-use expiring `ConfirmationToken`, fail-closed `ActionJournal`.
- **Eval Factory & Benchmarks**: 10,000-node UIA tree `top_k_relevant` + `build_set_of_marks` (`< 20 ms`), batch 1-perception optimization.
- **Mission Control UI** (`desktop/src/views/ComputerUse.tsx`): `tsc --noEmit` + `vite build` green.

## Next Milestones (Dated)
- **2027-01**: Wire `Windows.Media.Ocr` WinRT binding behind `OcrEngineStatus` (currently `Stub`).
- **2027-01**: Live Chromium DevTools Protocol (CDP) WebSocket client for `BrowserCdpAdapter` (currently `SimulatedPlan`).
- **2027-02**: Live UIA event listeners (`IUIAutomationFocusChangedEventHandler`) and `#[cfg(windows)]` `VsCodeAdapter` / `LibreOfficeAdapter` UIA patterns.
