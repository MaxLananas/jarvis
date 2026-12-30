# My Jarvis

**An open-source, local-first personal agentic OS for Windows.** It reads your files, runs programs, compiles code,
controls the Windows desktop through UI Automation, and writes every action down *before* it happens.

[![License: MIT/Apache-2.0](https://img.shields.io/badge/license-MIT%2FApache--2.0-blue.svg)](LICENSE-MIT)
[![Platform: Windows 11](https://img.shields.io/badge/platform-Windows%2011-0078D6.svg)](#quickstart)
[![Rust](https://img.shields.io/badge/rust-1.92%2B-orange.svg)](Cargo.toml)

[Lire en français](README.fr.md)

> **My Jarvis lives on the machine, not in a browser tab.** Everything it does is journaled before the act, every
> remote request is signed with Ed25519, and nothing runs that you did not allow by starting the program.

---

## Three moments worth a star

1. **"I speak, it happens"** — Hold a key, speak a task, and watch the **Companion Overlay** act on your real
   Windows desktop (`Esc x2` emergency stop).
2. **"My agents worked while I slept"** — **Night Engine** proposes patches in isolated git worktrees, runs checks,
   and presents a guided walkthrough for your final approval. It never merges into stable on its own.
3. **"It costs $0.007"** — **TokenBrain** cuts token spend with semantic caching, UI-tree context compression and
   cheap-first bandit routing, with exportable session cards.

## Quickstart

Install script (Windows):

```powershell
irm https://raw.githubusercontent.com/MaxLananas/jarvis/main/scripts/install.ps1 | iex
```

Build from source:

```bash
cd desktop
npm ci
npm run build
cd ..

cargo build --release -p my-jarvis        # desktop app  -> target/release/my-jarvis.exe
cargo build --release -p my-jarvis-cli    # CLI / tunnel -> target/release/my-jarvis-cli.exe
```

The build order matters: the `custom-protocol` feature embeds `desktop/dist` into the executable, so the frontend
goes first.

Run the tests:

```bash
cargo test -p my-jarvis --lib
cargo test -p my-jarvis-cli
cargo test -p my-jarvis-core -p my-jarvis-server -p my-jarvis-harness
```

## The three levels of power

| level | what the agent can do | how you grant it |
|---|---|---|
| folder | read, write, search inside **one folder** | open a folder |
| account | run programs, network, desktop, mouse, keyboard, screen capture | start a tunnel with the full profile |
| administrator | everything the account can do | launch the app as administrator |

The **STOP** button in the Agents view cuts the tunnel, revokes the lease and stops the running command.

## The tunnel in three lines

1. The window shows an address and a twelve-character code.
2. The agent asks to enter; you read the code aloud and the agent proves it.
3. Every later request is signed with Ed25519 and timestamped; a replayed nonce is refused.

## Security and guarantees

- **Journal before act**: every action is recorded before execution; a failed journal write fails closed.
- **No silent clipboard reads** on Windows by default (D-119).
- **Human in the loop**: destructive actions ask for confirmation; the Night Engine never auto-merges.
- **Signed `px1` protocol**: Ed25519 authentication, short-lived lease, immediate revocation.
- **Workspace jail**: a path that leaves the open folder is refused in every spelling.
- **Secrets protected** with Windows DPAPI for the current user.

Read the full model in [docs/SECURITY.md](docs/SECURITY.md), [docs/THREAT-MODEL.md](docs/THREAT-MODEL.md) and
[docs/PROTOCOL.md](docs/PROTOCOL.md).

## Repository map

| crate | role |
|---|---|
| `crates/jarvis` (`my-jarvis`) | desktop application: Tauri shell, SQLite store, memory, notes, providers, Night Engine |
| `crates/app` (`my-jarvis-cli`) | command line, tunnel session, policy, approvals, updates |
| `crates/core` | platform-independent kernel: signing, sessions, jail, policy, audit chain |
| `crates/server` | HTTP server and `/px1` routing |
| `crates/tunnel` | cloudflared supervisor and release signatures |
| `crates/harness` | autonomous agent harness: tools, providers, planner, skills, teams, evals |
| `crates/fleet` | node identity, discovery, routing, offline queue, CRDT pointers |
| `crates/platform` | the only crate allowed `unsafe`: Win32 calls, job objects, computer use |
| `crates/screen` | terminal rendering, one pure function per frame |
| `crates/tools` | one program per approved tool (`px-find`, `px-edit`, `px-pwsh`, ...) |

## Where to read next

| page | content |
|---|---|
| [VISION.md](VISION.md) | what the product aims to be, and refuses to be |
| [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md) | crates and responsibilities |
| [docs/ADR-REBRAND.md](docs/ADR-REBRAND.md) | why the product is called My Jarvis, and what stayed compatible |
| [docs/STRATEGY-MY-JARVIS.md](docs/STRATEGY-MY-JARVIS.md) | differentiation, roadmap and community plan |
| [docs/TOOLS.md](docs/TOOLS.md) | tools and what they touch |
| [docs/HOST-EXECUTION.md](docs/HOST-EXECUTION.md) | out-of-folder execution, lease and revocation |
| [docs/HARNESS.md](docs/HARNESS.md) | autonomous agent harness |
| [docs/VIRAL-REWORK.md](docs/VIRAL-REWORK.md) | three demo moments and launch analysis |
| [docs/LAUNCH-KIT.md](docs/LAUNCH-KIT.md) | launch video script and post templates |
| [docs/PROCESS-TESTS.md](docs/PROCESS-TESTS.md) | local verification process |
| [docs/research/CARTE.md](docs/research/CARTE.md) | ecosystem research map and sources |
| [CONTRIBUTING.md](CONTRIBUTING.md) | how to contribute |

## Licence

MIT or Apache-2.0, at your choice. See [LICENSE-MIT](LICENSE-MIT) and [LICENSE-APACHE](LICENSE-APACHE).
