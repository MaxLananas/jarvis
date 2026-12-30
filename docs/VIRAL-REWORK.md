# Opération Viralité — Analyse & Refonte JARVIS (`VIRAL-REWORK`)

> **Principe directeur** : En open-source, on ne star pas un outil, on star un **MOMENT**.
> JARVIS doit produire **3 moments** capturables en GIF en moins de 60 secondes :
> 1. **Moment 1 — « Je parle, ça se fait »** : maintien d'une touche, commande vocale, compagnon visuel qui agit sur le bureau Windows avec halo sur la cible et traînée.
> 2. **Moment 2 — « Mes agents ont travaillé pendant que je dormais »** : 3 agents ont ouvert des PRs, passé la CI, et il ne reste que la revue guidée pas à pas (Walkthrough) pour merger.
> 3. **Moment 3 — « Ça coûte 0,7 centime »** : compteurs en direct des tokens frontier économisés grâce au cache sémantique, à la compression de contexte et au routage cheap-first.

## 1. Anatomie des 7 Références

| Projet | URL | Ce qu'on adopte | Ce qu'on rejette |
|---|---|---|---|
| **Freefall** | `https://github.com/walidboulanouar/freefall` | Overlay compagnon toujours visible, wizard 1er lancement avec bouton Test + latence en ms, SHA256SUMS | Dépendance macOS-only |
| **bb** | `https://github.com/get-bb/bb` | Streaming en direct + steering / interrupt-redirect | UI CLI-only |
| **Hermes Agent** | `https://github.com/NousResearch/hermes-agent` | Installeur 1-ligne (`irm \| iex`), boucle de skills appris (0-token) | Absence de couche UIA Windows |
| **Moult** | `https://github.com/papaonlegs/moult` | Vue « Maintenant / Flotte » temps réel, mémoire avec provenance | Pas de journal-before-act |
| **Cheap Agent** | `https://github.com/muaaz9329/cheap-ag` | Compteurs « -63% tokens, $0.007/tâche » ultra-visibles | Pas de budget fail-closed |
| **Hex** | `https://github.com/anomalyco/hex` | Réglages en sections sidebar + Labs expérimental, Ctrl+K | Complexité multi-tenant |
| **OpenChamber** | `https://github.com/openchamber/openchamber` | Objectifs (Goals), Walkthrough de gros diffs, QR code éphémère Private Relay | Pas de bureau natif Windows |

## 2. JARVIS vs Les 7
- **Seul OS personnel agentique natif Windows** avec : Win32 UIA + CDP + `px1` signé Ed25519 + DPAPI + Night Engine sous revue humaine + Token Brain fail-closed.

## 3. Stratégie de Lancement
- **Show HN** : *Show HN: JARVIS – Local-first Windows agentic OS with UIA control, Night Engine PRs, and fail-closed token budgets*
- **r/rust** : *We built a stdlib-first Windows UIA + CDP + Ed25519 agentic OS in Rust (with deterministic Linux CI mocks)*
- **r/LocalLLaMA** : *Running autonomous desktop & coding agents for $0.007/task using contextual bandit routing and 10x UIA context compression*
- **Product Hunt & X** : Thread avec les 3 GIFs (Compagnon, Night Engine Walkthrough, Compteur Coûts).
