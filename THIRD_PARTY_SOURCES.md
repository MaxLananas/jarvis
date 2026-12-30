# Third-Party Sources & Attributions

This document lists open-source projects studied during the design and implementation of JARVIS Computer Use (`crates/platform/src/computer_use.rs`, `crates/server/src/desktop.rs`, and `desktop/src/views/ComputerUse.tsx`).

All code in this repository is original Rust/TypeScript implementation; no source files were copied verbatim. Ideas, architectural patterns, and protocol conventions were adapted under the terms of their respective licenses:

| Project | Repository | License | Concepts Adapted |
|---|---|---|---|
| **Microsoft UFO** | `https://github.com/microsoft/UFO` | MIT | Multi-layer Windows UIA + visual perception fusion, compact LLM-consumable semantic control tree, application-specific UIA grounding. |
| **browser-use** | `https://github.com/browser-use/browser-use` | MIT | Chromium DevTools Protocol (CDP) tab/DOM abstraction and multi-step form automation patterns. |
| **Agent-S** | `https://github.com/simular-ai/Agent-S` | Apache-2.0 | Hierarchical perception-action loop, trajectory recording/replay, and grounding separation (semantic UIA vs pixel coordinates). |
| **OSWorld** | `https://github.com/xlang-ai/OSWorld` | Apache-2.0 | Simulated OS task evaluation harness, deterministic environment reset/replay, and per-turn latency & grounding accuracy metrics. |
