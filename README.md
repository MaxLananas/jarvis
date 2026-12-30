# JARVIS — Personal Agentic OS for Windows

[![License: MIT/Apache-2.0](https://img.shields.io/badge/license-MIT%2FApache--2.0-blue.svg)](LICENSE-MIT)
[![Platform: Windows](https://img.shields.io/badge/platform-Windows%2011-0078D6.svg)](#quickstart-60-seconds)
[![Rust](https://img.shields.io/badge/rust-1.92%2B-orange.svg)](Cargo.toml)

> **An open-source, local-first personal agentic OS for Windows**: native UIA desktop control, autonomous Night Engine PRs under human review, `px1` Ed25519 remote pairing, and fail-closed **TokenBrain** cost optimization.

---

## 3 Moments Worth Starring

1. **« I speak, it happens »** — Hold a key, speak a task, and watch the **Companion Overlay** highlight targets and act on your real Windows desktop (`Esc x2` emergency STOP).
2. **« My agents worked while I slept »** — **Night Engine** opens PRs, runs CI, and presents a step-by-step **Guided Walkthrough** for your final merge approval.
3. **« It costs $0.007 »** — **TokenBrain** cuts frontier token spend via semantic caching, 10x UIA context compression, and cheap-first bandit routing, with exportable PNG session cards.

---

## Quickstart (60 Seconds on Windows)

```powershell
irm https://raw.githubusercontent.com/MaxLananas/jarvis/main/scripts/install.ps1 | iex
```

Or build from source:
```bash
cargo build --workspace
cd desktop && npm ci && npm run build
```

---

## Security & Guarantees
- **Journal-before-act**: every desktop action is recorded before execution; journal write failure is fail-closed.
- **No silent clipboard reads**: raw clipboard content is never read on Windows by default (D-119).
- **Human-in-the-loop**: destructive actions require explicit confirmation; Night Engine never auto-merges without human approval.
- **Signed `px1` protocol**: Ed25519-authenticated remote control with ephemeral QR pairing.

See [`docs/VIRAL-REWORK.md`](docs/VIRAL-REWORK.md), [`docs/LAUNCH-KIT.md`](docs/LAUNCH-KIT.md), and [`docs/PROCESS-TESTS.md`](docs/PROCESS-TESTS.md).
