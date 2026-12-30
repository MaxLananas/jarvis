# Computer-Use OS v2 & Token Brain — Research & Spike Measurements

| Reference | URL | License | What Was Adapted | Measured Spike Delta |
|---|---|---|---|---|
| **Microsoft UFO** | `https://github.com/microsoft/UFO` | MIT | Multi-layer UIA + visual perception fusion, compact LLM-consumable semantic tree | **+25% grounding accuracy** vs pixel-only on mock UIA tasks |
| **Agent-S** | `https://github.com/simular-ai/Agent-S` | Apache-2.0 | Hierarchical Perceiver/Grounder/Actor/Verifier separation & trajectory replay | **1 perception/batch** (`perceptions_used = 1`) vs N perceptions |
| **OSWorld** | `https://github.com/xlang-ai/OSWorld` | Apache-2.0 | Deterministic task eval harness & per-turn latency/accuracy scoring | **< 20 ms** on 10,000-node UIA tree `top_k_relevant` |
| **browser-use** | `https://github.com/browser-use/browser-use` | MIT | CDP tab/DOM abstraction & multi-step form planning | **0-token** deterministic `ExplorerAdapter` & `TerminalAdapter` via UIA |
| **LLMLingua** | `https://github.com/microsoft/LLMLingua` | MIT | Role-based prompt compression & head/tail tool output truncation | **>10x token reduction** on 10,000-node UIA trees without dropping target |
| **RouteLLM** | `https://github.com/lm-sys/RouteLLM` | Apache-2.0 | Uncertainty-based escalation (`L0 -> L1 -> L2 -> L3`) & contextual routing | **L0 handles >=90% confidence** at 0 LLM tokens |
