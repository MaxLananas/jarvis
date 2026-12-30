# Écosystème des agents IA — synthèse sourcée (décembre 2026)

> Date de collecte : 2026-12-30. Méthode : lectures croisées de dépôts, documentations officielles, analyses
> publiées et classements de croissance accessibles en ligne ce jour-là. Chaque affirmation factuelle est
> rattachée à une source. Les chiffres d'étoiles et de téléchargements sont **déclarés par les sources** ;
> ils n'ont pas été recomptés directement via l'API GitHub. Les hypothèses et recommandations sont séparées
> des faits.

## 1. Faits vérifiés

### 1.1 Dynamique du marché (90 jours, sources tierces)

Classement `opensourcestats.com` (relevé du 2026-09-01, consultation 2026-12) :

| Outil | Étoiles au relevé | Gain 90 j | Variation |
|---|---:|---:|---:|
| OpenCode (sst) | 233 581 | +30 709 | +15,1 % |
| OpenAI Codex CLI | 138 798 | +18 136 | +15,0 % |
| Claude Code | 159 469 | +15 805 | +11,0 % |
| OpenHands | 95 702 | +9 623 | +11,2 % |
| Zed | 97 042 | +7 098 | +7,9 % |

Source : <https://opensourcestats.com/findings>.

Autres faits de distribution :

- `toolstrends.com` : 41,7 % des étoiles gagnées sur son index vont à dix dépôts, tandis que la moitié
  basse en capte 11 %. La croissance est donc concentrée, et la santé des mainteneurs ne prédit pas la
  croissance des étoiles (r = 0,09, n = 100). <https://toolstrends.com/research/open-source-star-growth>
- Une analyse de 744 lancements d'outils développeurs (11 décembre 2026) rapporte une médiane de 413 K vues
  sur X et souligne l'ordre attendu : dépôt prêt d'abord, puis Hacker News (Show HN tenu par le créateur)
  et X le même jour. <https://doomers.ai/guides/devtool-launch-playbook>
- Studio1 documente deux cas : Memori jusqu'à 12 000+ étoiles et OpenLore de ~135 à 1 700+ en un mois, avec
  la même méthode : dépôt = page d'atterrissage, démo visuelle, installation en minutes, lancement
  coordonné, chaque retour transformé en correctif ou en documentation.
  <https://www.studio1hq.com/blog/how-to-get-github-stars-open-source-launch> et
  <https://www.studio1hq.com/case-studies/openlore>
- Le marketing d'un projet open source en 2026 insiste sur une règle : les étoiles achetées ou automatisées
  violent les règles GitHub et une étude ICSE 2026 montre un boost court suivi d'un dommage durable ; il
  faut mesurer visiteurs, clones, installations, issues et contributeurs de retour.
  <https://www.soloop.io/blog/how-to-market-an-open-source-project>
- Pour lancer un outil CLI/agent : Show HN sans inscription, subreddits développeurs, X, puis itération sur
  ce qui a bloqué les premiers essayeurs. <https://www.soloop.io/blog/how-to-market-an-open-source-project>

### 1.2 Ce que font réellement les harnais leaders (lus dans le code ou la doc)

- **OpenCode** : le cœur tourne dans un serveur HTTP de longue durée (`opencode service`) ; TUI, web,
  desktop, adaptateur ACP et SDK sont des clients qui appellent une API HTTP et s'abonnent à un flux SSE
  (heartbeat 15 s). Sessions dans SQLite. Le mode plan est un changement de permissions, pas un planificateur
  séparé. Les lectures (read, grep, glob) sont déléguées à un sous-agent qui rend un résumé ~200 tokens.
  Source : <https://robertz.co/knowledge/computer-science/ai-llm-engineering/pi-vs-hermes-vs-opencode-harness-architecture>
  (2026-12-09) et <https://nowucca.com/research/same-loop-four-harnesses> (2026-11-30).
- **Hermes Agent** (Nous Research) : une classe `AIAgent` unique orchestre sélection du fournisseur,
  prompt, outils, retries, fallback, compression et persistance ; en CLI classique elle tourne dans le
  processus, en TUI elle se connecte en WebSocket à un gateway qui possède sessions, agent et outils et
  survit à la fermeture de la TUI. Le gateway sert 21 intégrations de messagerie, un serveur API compatible
  OpenAI et un ordonnanceur cron (ticker 60 s). Registre central de 70+ outils (~28 toolsets) qui
  s'auto-enregistrent ; 6 backends de terminal (local, Docker, SSH, Daytona, Modal, Vercel Sandbox) plus
  plugins. Sources : <https://hermes-agent.nousresearch.com/docs/developer-guide/architecture?raw=1>,
  <https://robertz.co/knowledge/computer-science/ai-llm-engineering/pi-vs-hermes-vs-opencode-harness-architecture>,
  <https://arize.com/blog/how-hermes-implements-open-source-agent-harness-architecture> (2026-06-01).
- **Compression de contexte Hermes** : les vieux tours sont résumés par un modèle auxiliaire, tête et queue
  protégées par budget de tokens, sorties d'outils anciennes élaguées avant résumé, budget de résumé
  ~20 % du contenu compressé (plancher 2 000, plafond 12 000 tokens). La séparation
  enregistrement/exposition des outils permet de garder un large inventaire tout en n'exposant au modèle
  qu'un sous-ensemble selon la plateforme et la délégation. Source :
  <https://arize.com/blog/how-hermes-implements-open-source-agent-harness-architecture>.
- **OpenHands V1 (Software Agent SDK)** : architecture event-sourced : les composants (agents, outils, LLM)
  sont immuables et validés à la construction, un unique objet d'état de conversation porte tout le
  mutable, ce qui donne un replay déterministe et une reprise fiable. Isolation optionnelle (local par
  défaut, sandbox sur demande), serveur REST/WebSocket intégré, workspace enfichable local/Docker/distant,
  analyseur de sécurité et politique de confirmation dans la boucle, pilotage de CLI externes (Claude Code,
  Gemini CLI) comme agents ACP. Sources : <https://arxiv.org/html/2511.03690>,
  <https://docs.openhands.dev/sdk/arch/agent>,
  <https://github.com/mickeyyaya/evolve-loop/blob/main/docs/research/sources/2026-11-27-open-source-harness-architectures/notes/agent-platforms.md>.
- **SWE-agent / mini-swe-agent** : boucle unique étape = requête → exécution sur un journal append-only ;
  `DefaultAgent.step()` accepte soit le function calling natif (défaut), soit des parseurs textuels
  (`ThoughtActionParser`, `ActionOnlyParser`) pour les modèles sans tool calling. Source :
  <https://github.com/mickeyyaya/evolve-loop/blob/main/docs/research/sources/2026-11-27-open-source-harness-architectures/notes/agent-platforms.md>
  et <https://github.com/wenshao/codeagents/blob/main/docs/comparison/architecture-deep-dive.md>.
- **Pi** : terminal uniquement, pas de serveur, quatre outils (read, write, edit, bash), état de session en
  arbre JSONL append-only avec pointeurs id/parent : n'importe quel tour peut être forké comme une branche
  git. Compaction par résumé LLM des vieux tours (~20 K tokens récents verbatim), sortie d'outil tronquée
  aux 2 000 dernières lignes + chemin. Le « steering » injecte un message en cours d'exécution après les
  outils parallèles et avant l'appel suivant. Sources : <https://nowucca.com/research/same-loop-four-harnesses>,
  <https://robertz.co/knowledge/computer-science/ai-llm-engineering/pi-vs-hermes-vs-opencode-harness-architecture>.
- **Rig** (0xPlaygrounds) : bibliothèque Rust devenue aussi un agent de code terminal ; outils, commandes,
  sessions, connexion et vue terminal sont des plugins Bevy remplaçables à chaud (`/reload`). Source :
  <https://github.com/0xPlaygrounds/rig>. Rig est décrit comme le framework Rust qui a consolidé la
  catégorie (20+ fournisseurs, 18 intégrations de vecteurs, tracing OpenTelemetry GenAI, cœur portable
  wasm32), au prix d'un rythme de versions élevé (62 versions de `rig-core`). Source :
  <http://www.arewelearningyet.com/agents> (2026-11-30).
- **ADK-Rust** (zavora-ai) : 51 crates publiables ; graphe de workflows façon LangGraph (checkpointing
  mémoire/SQLite/delta, reprise durable, interruptions humaines, time travel), agents temps réel, navigateur,
  computer-use gouverné (approbations liées à un digest, un seul exécuteur de mutation, reçus d'évaluation
  infalsifiables), protocoles MCP, A2A, ACP, AWP. Source : <https://github.com/zavora-ai/adk-rust> et
  <https://adk-rust.com/en/framework>.
- **GOAT 2** (goat-si) : hôte Rust autonome qui exécute Claude Code, Codex, Cursor et d'autres sur la
  machine choisie ; on démarre sur le portable, on envoie les tests sur un serveur Linux, on relit depuis
  le téléphone ; les threads enfants se replient sous le parent et rapportent leur résultat, chaque thread
  conserve modèle et permissions sur la machine qui l'exécute. Source : <https://github.com/goat-si/goat>.
- **SpurCode** : orchestrateur TUI Rust au-dessus des agents existants (Claude Code, Codex, Gemini, Kimi,
  OpenCode, ACP) ; un worktree git isolé par worker, revue humaine avant intégration, ordre de merge
  topologique sur une branche de staging, reprise par rejeu d'événements, graphe de code tree-sitter,
  front Telegram optionnel. Source : <https://github.com/getspur/SpurCode>.
- **Maestro** (emdgroup) : application desktop qui pilote les agents du marché sur des tâches Kanban
  (raffinement, plan, implémentation, revue), un worktree par tâche, commentaires sur le diff, choix
  merge/push/PR ; ne fournit pas d'agent lui-même. Source : <https://github.com/emdgroup/maestro>.
- **jcode** : harnais Rust avec un daemon partagé qui héberge les sessions (les terminaux s'y attachent) ;
  mémoire sémantique par vecteurs et graphe de souvenirs, extraction périodique par un side-agent,
  consolidation ambiante (obsolescence, conflits), outils mémoire explicites et recherche de sessions ;
  l'auteur revendique 62 MiB pour dix sessions headless et 0,67 MiB par session supplémentaire
  (mesures publiées le 20 décembre 2026). Source : <https://github.com/1jehuang/jcode>,
  <https://linhgo.com/jcode-parallel-agents-hands-on> (2026-12-26 ; article tiers : « 24K stars », non
  revérifié).
- **cc-switch** : application desktop Rust de commutation de fournisseurs pour Claude Code/Codex : routage
  local avec conversion de formats, file de failover avec disjoncteur et santé, gestion MCP/Skills/Prompts/
  sessions, mode agrégation qui mélange plusieurs fournisseurs dans une session. Source :
  <https://osshunter.com/blog/runjam-cc-switch-desktop-apps-ai-coding-agents-2026-12> (2026-12-17).
- **Worktrunk** : CLI Rust de gestion de worktrees git pour agents en parallèle (`wt list/switch/remove`),
  hooks, caches de build copy-on-write, plugins par agent ; l'isolation worktree native n'existe que chez
  les CLI qui exposent les hooks de cycle de vie (Claude Code, OpenCode 2). Source :
  <https://worktrunk.dev/> et <https://worktrunk.dev/claude-code>.
- **Funes** (Hugging Face) : mémoire durable et cherchable des sessions passées de tous les agents ;
  pipeline déterministe (parsing en tours/blocs, chunks, dataset Lance local, embeddings avec modèle local
  épinglé, rappel hybride vecteur + BM25, rerank par cross-encoder) ; la mémoire est un dataset publiable
  sur le Hub. Source : <https://github.com/huggingface/funes>.
- **Monty** (Pydantic) : sandbox Python 3.15 écrite en Rust pour code généré par IA, sans latence et coût
  d'un conteneur, MIT en OSS + offre hébergée commerciale. Source : <https://pydantic.dev/docs/monty/get-started>.
- **Open Interpreter** : est devenu un fork d'OpenAI Codex, centré sur l'émulation du harnais qui donne les
  meilleurs résultats aux modèles bon marché (Kimi, GLM). Source :
  <https://github.com/openinterpreter/openinterpreter>.
- **Goose** (AAIF/Linux Foundation) : `oi-kit` fournit les composants Rust réutilisables (machine à états,
  operations, outils, fournisseurs, gestion de contexte) et `goose` est l'agent complet (desktop, CLI,
  backend ACP) ; tous les outils passent par MCP. Sources : <https://github.com/aaif-goose/goose> et
  <https://github.com/wenshao/codeagents/blob/main/docs/comparison/architecture-deep-dive.md>.
- **Frameworks d'orchestration (comparatif décembre 2026)** : LangGraph (Python/TS, MIT, graphe d'états,
  exécution durable, human-in-the-loop), OpenAI Agents SDK (MIT, handoffs), Claude Agent SDK (boucle de
  Claude Code, hooks, subagents, Claude uniquement), Google ADK (Apache-2.0, agents + workflows graphe),
  CrewAI (MIT, crews + flows), Pydantic AI (MIT, boucle typée, sorties validées, ~50 fournisseurs,
  durabilité via Temporal/DBOS/Prefect/Restate), Microsoft Agent Framework (MIT, agents + workflows),
  Mastra (TS). Sources : <https://llmopsguide.com/articles/ai-agent-frameworks> (2026-12-29) et
  <https://arize.com/ai-agents/agent-frameworks> (2026-07-30).
- **Aider** : RepoMap par PageRank + tree-sitter pour sélectionner le contexte, LiteLLM pour 100+ modèles,
  formats d'édition multiples et boucle de réflexion lint → test → retry. Source :
  <https://github.com/wenshao/codeagents/blob/main/docs/comparison/architecture-deep-dive.md> (analyse
  tierce, recoupée partiellement ; traiter les détails internes comme non revérifiés).
- **Codex CLI / Claude Code** : Codex est un CLI Rust avec approbation et bac à sable par plateforme
  (Seatbelt, bwrap, jeton Windows) ; Claude Code dispose d'une permission Allow/Deny/Ask persistée, de
  sous-agents via l'outil Task, d'un client MCP complet, de sessions reprises/forkées et de plusieurs
  stratégies de compaction. Sources tierces :
  <https://github.com/wenshao/codeagents/blob/main/docs/comparison/architecture-deep-dive.md>,
  <https://zhuchengliang.com/%E4%B8%BB%E6%B5%81-ai-agent-%E6%9E%B6%E6%9E%84%E6%A8%A1%E5%BC%8F>
  (2026-09-17). Claude Code n'est pas open source ; son SDK Python l'est sous termes Anthropic.

### 1.3 Mémoire, protocoles, observabilité

- **MCP** : le registre officiel listait 107 763 serveurs au 27 décembre 2026 (+32 011, +42 % en 30 jours),
  73 % en points d'accès HTTP distants ; le SDK TypeScript a été téléchargé 144,2 M de fois sur la semaine
  close au 26 décembre (+2 197 % sur un an), le SDK Python 105,7 M (+850 %). A2A suit avec 7,2 M de
  téléchargements npm. Source : <https://gravity.fast/data/mcp-adoption-statistics> (2026-10-04, chiffres
  mis à jour au 27-12-2026 ; données déclarées, non recalculées).
- **Mémoire** : sur un benchmark public reproductible (85 souvenirs, 75 questions, même modèle
  d'embeddings), GoodMem obtient 57,6 % de rappel (configuration éditeur), Letta 0.11.7 52,2 %, Mem0 2.1.0
  50,0 %, LangMem 45,7 %, Zep/Graphiti 37,0 % ; Mem0 a la recherche la plus rapide (38 ms p50) et Letta le
  rappel adversarial refusé à 92,9 %. Source : <https://github.com/hamza-dev-tech/agent-memory-bench>
  (2026-09-23). Un autre benchmark (7 outils, 85 souvenirs) trouve 88–95 % de rappel top-5 avec embeddings
  contre 71–75 % en mots-clés seuls, et identifie la mise à jour de faits (« newest first ») comme la
  difficulté majeure. Source : <https://www.xerj.org/compare/ai-agent-memory-benchmark> (2026-12-04).
- **Graphiti** : graphe de contexte temporel : les faits changent dans le temps (`valid_at`/`invalid_at`),
  la provenance vers les données sources est conservée, ontologie prescrite ou apprise.
  <https://github.com/getzep/graphiti>
- **Letta** évalue en production deux axes : usage de la mémoire (adhérence, récupération) et génération de
  mémoire (généralisation, hygiène : éditer sans casser précision, portée, navigabilité).
  <https://www.letta.com/blog/evaluating-memory-in-production-agents> (2026-07-28)
- **STATE-Bench** (Microsoft) mesure si les agents s'améliorent avec l'expérience sur des tâches
  réalistes ; sans mémoire, GPT-5.1 échoue à la majorité des 450 tâches et ne réussit ~30 % des tâches de
  voyage sur 5 essais consécutifs. <https://opensource.microsoft.com/blog/2026/05/19/introducing-state-bench-a-benchmark-for-ai-agent-memory>
- **Observabilité** : les conventions sémantiques OpenTelemetry GenAI définissent les spans
  `invoke_agent`, `chat`, `execute_tool`, `retrieval`, `plan`, `create_memory`, `search_memory`, etc., et
  les métriques de tokens/latence ; un backend OTLP quelconque peut les consommer. Sources :
  <https://opentelemetry.io/blog/2026/genai-observability> (2026-05-14) et
  <https://ctxflow.sh/blog/opentelemetry-for-ai-agents> (2026-12-20).

## 2. Panorama : 50 projets classés (avec la leçon utile à My Jarvis)

| # | Projet | Catégorie | Leçon / limite | Source |
|---:|---|---|---|---|
| 1 | OpenCode | Agent de code, serveur | Runtime découplé des clients par HTTP+SSE ; sessions SQLite | robertz.co (2026-12-09) |
| 2 | Hermes Agent | Agent général + gateway | Une boucle, sessions = infra, gateway multi-canal | hermes-agent docs ; arize (2026-06-01) |
| 3 | OpenHands | SDK agent + GUI | Event sourcing, replay déterministe, sandbox optionnelle | arxiv 2511.03690 |
| 4 | OpenAI Codex CLI | Agent de code | Sandbox OS par défaut, approbation explicite | wenshao/codeagents (analyse tierce) |
| 5 | Claude Code | Agent de code propriétaire | Permission Allow/Deny/Ask, compaction, sous-agents, MCP | zhuchengliang (analyse tierce) |
| 6 | Goose | Agent + kit Rust | Séparation kit réutilisable / produit ; outils via MCP | github.com/aaif-goose/goose |
| 7 | Aider | Pair programming | RepoMap PageRank+tree-sitter ; boucle lint/test | wenshao/codeagents (analyse tierce) |
| 8 | SWE-agent / mini | Agent de code minimal | Boucle unique sur journal append-only ; parseurs texte | evolve-loop notes (2026-11-27) |
| 9 | Open Interpreter | Agent de code | Fork de Codex ; optimisé modèles bas coût | github.com/openinterpreter/openinterpreter |
| 10 | Pi | Agent terminal | Arbre JSONL forkable ; 4 outils ; steering en cours de tour | nowucca.com (2026-11-30) |
| 10b | OpenClaw | Agent personnel | Gateway multi-canal, skills, sandbox ; comparé par nowucca | nowucca.com (2026-11-30) |
| 11 | OpenCode forks/écosystème | Forks | Les forks utiles packagent le cœur comme service réutilisable | robertz.co (2026-12-09) |
| 12 | LangGraph | Orchestration | Graphe d'états, checkpoints, durabilité, HITL | llmopsguide (2026-12-29) |
| 13 | Pydantic AI | Framework typé | Sorties/outils validés par types, ~50 fournisseurs | pydantic.dev ; arize (2026-07-30) |
| 14 | Letta | Mémoire/agents à état | Mémoire = contexte géré, benchmark génération/hygiène | letta.com (2026-07-28) |
| 15 | CrewAI | Multi-agents | Rôles + flows événementiels | llmopsguide (2026-12-29) |
| 16 | Microsoft Agent Framework | Orchestration | Agents + workflows typés, .NET/Python/Go | llmopsguide (2026-12-29) |
| 17 | Google ADK | Kit agent | Workflows graphe + A2A + multimodal | llmopsguide ; arize |
| 18 | OpenAI Agents SDK | SDK léger | Handoffs et agents-as-tools | llmopsguide (2026-12-29) |
| 19 | Claude Agent SDK | SDK propriétaire | Boucle Claude Code exposée avec hooks | llmopsguide (2026-12-29) |
| 20 | Mastra | Framework TS | Agents + workflows, écosystème TS | llmopsguide (2026-12-29) |
| 21 | Rig | Bibliothèque + agent Rust | Plugins Bevy remplaçables à chaud ; churn de versions | github.com/0xPlaygrounds/rig ; arewelearningyet (2026-11-30) |
| 22 | ADK-Rust | Kit agent Rust | Graphe durable, computer-use gouverné, MCP/A2A/ACP | github.com/zavora-ai/adk-rust |
| 23 | jcode | Agent Rust | Daemon partagé, mémoire graphe+vecteurs, basse RAM | github.com/1jehuang/jcode |
| 24 | ragent | Agent Rust | Harness d'étude, multi-fournisseurs, client/serveur | github.com/thawkins/ragent |
| 26 | Monty | Sandbox Python Rust | Sandbox sans conteneur pour code LLM ; OSS + hébergé | pydantic.dev/docs/monty |
| 27 | Funes | Mémoire Rust | Mémoire partagée entre agents, hybride BM25+vecteur | github.com/huggingface/funes |
| 28 | Worktrunk | Worktrees | Worktrees = branches ; hooks et caches CoW | worktrunk.dev |
| 29 | cc-switch | Configuration agents | Routage local, failover avec disjoncteur, agrégation | osshunter.com (2026-12-17) |
| 30 | agent-hud-open | HUD/observabilité | (cité dans la recherche écosystème ; peu de documentation publique retrouvée) | — |
| 31 | SpurCode | Orchestrateur TUI Rust | Worktree par worker, revue humaine, rejeu d'événements | github.com/getspur/SpurCode |
| 32 | Maestro | Desktop multi-agents | Kanban + worktrees + revue de diff, sans agent propre | github.com/emdgroup/maestro |
| 33 | GOAT 2 | Hôte distant Rust | Agents sur la machine choisie, contrôle depuis mobile | github.com/goat-si/goat |
| 34 | Strands Harness (Rust) | Harness + SDK | 94 000 essais de benchmark coût/précision | strandsagents.com (2026-11-30) |
| 35 | genai-agents | Framework Rust | Runner typed tools, evals pass@k, MCP via rmcp | github.com/genai-rs/genai-agents |
| 36 | Graphiti (Zep) | Graphe temporel | Bi-temporalité, provenance, ontologie | github.com/getzep/graphiti |
| 37 | Mem0 | Mémoire | Recherche rapide (38 ms) ; rappel moyen 50 % sur benchmark tiers | agent-memory-bench |
| 38 | LangMem | Mémoire | Souvenirs gérés comme des prompts ; lent à l'ingestion | agent-memory-bench |
| 39 | GoodMem | Mémoire | Meilleur rappel du benchmark tiers (57,6 %) | agent-memory-bench |
| 40 | XERJ | Mémoire | Poids de récence pour les faits modifiés | xerj.org (2026-12-04) |
| 41 | ReMe | Mémoire hybride | 93,3 % top-5 ; écritures rapides | xerj.org (2026-12-04) |
| 42 | mcp-memory-service | Mémoire MCP | Mémoire accessible par protocole MCP | xerj.org (2026-12-04) |
| 43 | STATE-Bench | Benchmark | Mesure le gain avec expérience, pas seulement le rappel | microsoft (2026-05-19) |
| 44 | OpenTelemetry GenAI | Observabilité | Spans standard agents/outils/mémoire | opentelemetry.io (2026-05-14) |
| 45 | MCP Registry | Protocole | 107k+ serveurs, majoritairement HTTP distant | gravity.fast (2026-12) |
| 46 | A2A | Protocole | Alternative inter-agents en forte croissance | gravity.fast (2026-12) |
| 47 | Open SWE (LangChain) | Agent de code interne | Compose sur Deep Agents plutôt que de forker | langchain.com (2026-03-17) |
| 48 | Claude Code forks / Ramp Inspect | Fork/usage | Harnais réutilisé comme bibliothèque dans l'entreprise | modal.com (cité par langchain) |
| 49 | Deep Agents (LangChain) | Cadre d'agent | Base composable pour agents de code | github.com/langchain-ai/deepagents |
| 50 | Zed | Éditeur avec agent | Croissance forte ; l'agent s'intègre à l'outil quotidien | opensourcestats.com |

> Douze analyses approfondies retenues au §1.2 : OpenCode, Hermes Agent, OpenHands V1, Sweet-agent/mini,
> Pi, Rig, ADK-Rust, jcode, GOAT, SpurCode, Funes, Hermes/cc-switch (routage), plus les frameworks du §1.3.
> Les projets sans source directe au moment de la collecte (agent-hud-open) sont laissés en « à vérifier »
> plutôt que décrits de mémoire.

## 3. Hypothèses (à tester, non prouvées)

1. **H1 — Le différenciateur gagnant n'est pas « un agent de plus ».** Le marché est saturé de harnais de
   code (OpenCode, Codex, Claude Code, Pi, OpenHands). Un nouvel entrant généraliste ne gagne que par une
   proposition transverse : agents sur *la machine personnelle*, mémoire durable *entre* agents/projets,
   et missions longues qui survivent aux interruptions. Les faits §1.2 (jcode daemon + mémoire, GOAT
   distant, Funes mémoire partagée) soutiennent l'intérêt, sans prouver la demande.
2. **H2 — La démo qui convainc montre un résultat système, pas un bench.** Les lancements réussis cités
   montrent le produit en train de résoudre une tâche réelle de bout en bout ; pour My Jarvis, la démo
   devrait montrer : demande en langage naturel → inspection de l'ordinateur Windows → actions tracées →
   mémoire réutilisée dans une seconde session.
3. **H3 — La confiance est un argument de vente mesurable.** Sandbox/approbations (Codex, Hermes, ADK-Rust,
   OpenHands) deviennent des attentes de base. Un journal d'audit exportable et une politique de permissions
   non modifiable par le modèle constituent un différenciateur crédible pour un agent qui agit sur le PC
   personnel.
4. **H4 — L'installation et le « premier succès en < 5 min » dominent la conversion.** Le README et un
   installeur multi-plateforme (comme le `install.ps1` ajouté) conditionnent le taux d'essai ; les cas
   Studio1/OpenLore le suggèrent fortement mais restent des observations commerciales.
5. **H5 — Les chiffres d'étoiles cités par des tiers ne sont pas fiables au chiffre près** et ne doivent
   jamais être repris comme métrique interne. Ils servent uniquement de tendance.

## 4. Recommandations pour My Jarvis (priorisées)

### P0 — Différenciateur produit réel
1. **Mémoire procédurale branchée et démontrable** : c'est fait dans cette itération pour la boucle
   d'outils (`record_trace` alimenté par les appels réussis, seuil 3, candidats gatés par le propriétaire).
   Prochaine étape : exposer les candidats dans l'UI et permettre leur promotion en skill avec preuve
   d'utilisation.
2. **Mémoire inter-agents façon Funes, locale d'abord** : indexer les sessions de tous les agents
   (y compris CLI externes) dans un index local hybride (BM25 + vecteurs), avec provenance et horodatage.
   C'est le pilier COGNITIVE MEMORY le plus visible et le plus difficile à copier vite.
3. **Reprise après interruption** : généraliser le modèle « événements + état » (OpenHands, LangGraph,
   SpurCode) aux missions Night Engine et aux tâches de l'Agent Loop, avec un test de reprise.
4. **Politique de sécurité lisible** : documenter la matrice risque/approbation et vérifier qu'aucun
   chemin du modèle ne peut élargir une permission (tests adversariaux). Le noyau de sécurité reste hors
   de portée du modèle.
5. **Démo vidéo de 90 s + « quickstart 5 minutes »** : un seul scénario Windows réel, scripté dans
   `examples/` et reproductible ; aucun montage simulant une capacité absente.

### P1 — Infrastructure d'intelligence
6. **Routage avec failover et disjoncteur** (inspiré cc-switch) : déjà partiellement là (fallback
   provider) ; ajouter la santé persistée et le tableau de coûts.
7. **Cache sémantique local** mesuré (taux de hit, tokens économisés) avant toute promesse de coût.
8. **Span OTel GenAI minimal** : `invoke_agent`, `execute_tool`, `create_memory` exposés derrière une
   option (respect de la vie privée : contenu off par défaut, comme la spec OTel).
9. **MCP gouverné** : serveurs autorisés par liste, scopes par outil, journal d'audit ; ne pas exposer
   tous les outils MCP au modèle par défaut (leçon Hermes : registre large, exposition étroite).

### P2 — Écosystème et communauté
10. **SKILLS.md + catalogue de skills signés** avec tests d'installation et procédure de contribution
    (< 30 min pour ajouter une skill).
11. **Worktrees et concurrence** pour le Night Engine : un worktree isolé par job d'implémentation, merge
    uniquement après vérification et validation humaine.
12. **Lancement réaliste** : README = page d'atterrissage (déjà refait), Show HN tenu par le mainteneur,
    X/Reddit ciblés, Product Hunt ; jamais d'étoiles achetées. Mesurer clones, installs, issues, délai de
    première réponse et contributeurs de retour (règle : réponse < 48 h).
13. **Roadmap publique et issues « good first issue »** limitées à des modules vraiment indépendants :
    memory, providers, tools, UI components, docs.

## 5. Anti-recommandations (ce qu'il ne faut pas faire)

- Reconstruire un clone d'OpenCode ou de Claude Code : le marché est déjà concentré sur ces harnais (§1.1).
- Empiler des agents et des couches « orchestrateur » sans besoin démontré : la complexité nuit à la
  contribution externe et à la fiabilité.
- Vendre des benchmarks ou des chiffres d'étoiles non vérifiés ; assimiler le succès aux stars plutôt
  qu'à l'activation réelle.
- Donner au modèle le contrôle de ses propres permissions ou d'un mode « approuver pour toujours » par
  défaut.

## 6. Sources principales

- <https://opensourcestats.com/findings>
- <https://toolstrends.com/research/open-source-star-growth>
- <https://www.studio1hq.com/blog/how-to-get-github-stars-open-source-launch>
- <https://www.soloop.io/blog/how-to-market-an-open-source-project>
- <https://doomers.ai/guides/devtool-launch-playbook>
- <https://robertz.co/knowledge/computer-science/ai-llm-engineering/pi-vs-hermes-vs-opencode-harness-architecture>
- <https://nowucca.com/research/same-loop-four-harnesses>
- <https://hermes-agent.nousresearch.com/docs/developer-guide/architecture?raw=1>
- <https://arize.com/blog/how-hermes-implements-open-source-agent-harness-architecture>
- <https://arxiv.org/html/2511.03690>
- <https://docs.openhands.dev/sdk/arch/agent>
- <https://github.com/mickeyyaya/evolve-loop/blob/main/docs/research/sources/2026-11-27-open-source-harness-architectures/notes/agent-platforms.md>
- <https://github.com/0xPlaygrounds/rig>
- <http://www.arewelearningyet.com/agents>
- <https://github.com/zavora-ai/adk-rust>
- <https://github.com/1jehuang/jcode>
- <https://github.com/goat-si/goat>
- <https://github.com/getspur/SpurCode>
- <https://github.com/emdgroup/maestro>
- <https://github.com/huggingface/funes>
- <https://pydantic.dev/docs/monty/get-started>
- <https://github.com/aaif-goose/goose>
- <https://github.com/openinterpreter/openinterpreter>
- <https://worktrunk.dev/>
- <https://osshunter.com/blog/runjam-cc-switch-desktop-apps-ai-coding-agents-2026-12>
- <https://github.com/langchain-ai/langgraph>
- <https://llmopsguide.com/articles/ai-agent-frameworks>
- <https://arize.com/ai-agents/agent-frameworks>
- <https://github.com/wenshao/codeagents/blob/main/docs/comparison/architecture-deep-dive.md>
- <https://github.com/getzep/graphiti>
- <https://github.com/hamza-dev-tech/agent-memory-bench>
- <https://www.xerj.org/compare/ai-agent-memory-benchmark>
- <https://www.letta.com/blog/evaluating-memory-in-production-agents>
- <https://opensource.microsoft.com/blog/2026/05/19/introducing-state-bench-a-benchmark-for-ai-agent-memory>
- <https://opentelemetry.io/blog/2026/genai-observability>
- <https://ctxflow.sh/blog/opentelemetry-for-ai-agents>
- <https://gravity.fast/data/mcp-adoption-statistics>
- <https://strandsagents.com/blog/strands-agents-rust-harness-sdk>
- <https://github.com/genai-rs/genai-agents>
- <https://github.com/thawkins/ragent>
