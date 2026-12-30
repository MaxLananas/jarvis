# Stratégie My Jarvis — différenciation, roadmap, communauté

> Objectif : faire de My Jarvis la référence open source des agents personnels natifs Windows en Rust.
> 10 000 étoiles est une cible stratégique, pas une promesse : elle se gagne par un produit démontrable, une
> installation immédiate et une communauté qui peut contribuer sans lire tout le dépôt.

## 1. Proposition de valeur

**Un agent qui vit sur la machine, prouve chaque acte et ne peut pas s'échapper tout seul.**

La plupart des agents sont soit des CLI de code (OpenCode, Aider, Codex), soit des frameworks d'orchestration
(LangGraph, CrewAI, PydanticAI), soit des agents de bureau propriétaires. My Jarvis réunit dans un seul produit
local-first :

| pilier | ce qui existe déjà dans le dépôt | ce qui manque encore |
|---|---|---|
| Runtime d'agent | `crates/harness` : planificateur-exécuteur durable, registre d'outils validé, providers streaming, skills, équipes parallèles en worktrees, évaluations hors ligne | brancher `record_trace` dans la boucle d'exécution des outils (voir `NIGHT_ENGINE.md`) |
| Mémoire cognitive | `crates/jarvis/src/memory.rs` : FTS5 + trigrammes + vecteurs hachés ; `graph.rs` : graphe bi-temporel ; propositions de rêve validées par l'humain | ingestion documentaire/web avec provenance, graphe de symboles du dépôt |
| Night Engine | file durable SQLite, reprise après crash, quotas par fournisseur, cross-critique par un modèle d'un autre fournisseur, vérification en worktree isolé, aucune fusion automatique | brancher le cross-critique multi-moteurs et les tests de non-fuite dans la CI |
| Contrôle système | UIA + OCR Tesseract + CDP, bus de perception, identité stable, set-of-marks, DSL vérifié, journal avant acte | règles UIPI documentées, modes de capture plus rapides |
| Infrastructure IA | multi-fournisseurs, TokenBrain (routeur bandit UCB1, comptabilité fail-closed, cache sémantique, compression de contexte, skills appris) | mode « tout local » documenté et testé hors ligne |

## 2. Ce qui nous rend difficiles à copier

1. **La preuve d'acte** : chaîne d'audit chaînée par blake3, ancres Merkle signées Ed25519, vérification hors
   ligne. Peu d'agents peuvent montrer ce qu'ils ont fait sans faire confiance à leur propre journal.
2. **Le noyau de sécurité séparé** : l'IA ne peut pas s'accorder de permission. La politique, la clôture de
   dossier, les baux, les approbations humaines vivent dans `my-jarvis-core` et `my-jarvis-server`, pas dans le
   prompt.
3. **Le Night Engine sous validation humaine** : travail autonome en worktrees isolés, tests réels, patchs
   proposés, revue pas à pas, jamais de fusion silencieuse.
4. **Windows natif** : UI Automation, objets job Win32, DPAPI, `SendInput` — pas une couche de navigateur.
5. **Rust, sans dépendance à un runtime lourd** : un heartbeats SQLite, un superviseur cloudflared, des binaires
   distincts par outil approuvé.

## 3. Première expérience en moins de 5 minutes

1. `irm https://raw.githubusercontent.com/MaxLananas/jarvis/main/scripts/install.ps1 | iex` (ou build source).
2. Ouvrir un dossier, lancer le tunnel, lire le code à 12 caractères.
3. Coller le brief affiché dans un agent : il se connecte, signe, demande une action, l'écran montre la preuve.
4. Lancer une session Night Engine sur un petite tâche : voir la proposition, le niveau de vérification, la revue.

La démo vit dans [docs/VIRAL-REWORK.md](VIRAL-REWORK.md) et [docs/LAUNCH-KIT.md](LAUNCH-KIT.md) : trois moments
capturables en GIF — le compagnon vocal, les agents de nuit, le compteur de coût.

## 4. Roadmap par étapes vérifiables

### Étape 1 — Crédibilité (fait dans cette branche)
- Identité unique **My Jarvis**, crates et binaires renommés, migration des données existantes sans perte.
- Workspace réparé : manifeste, lockfile, API `getrandom`/`windows-sys`, harnais aligné sur `rusqlite 0.44`.
- README bilingue et décision d'architecture `docs/ADR-REBRAND.md`.

### Étape 2 — Produit démontrable
- Brancher `record_trace` dans la boucle d'outils et exposer les compétences apprises dans l'UI.
- Vérifier sur une machine Windows : build release `my-jarvis`, test UIA réel, premier lancement, migration d'un
  dossier `%APPDATA%\proxtrace` existant.
- Publier une release de prévisualisation avec la démo vidéo.

### Étape 3 — Ouverture à la communauté
- Étiquettes `good first issue` par crate (chaque crate a un propriétaire fonctionnel clair).
- Trois exemples exécutables : outil personnalisé, skill `SKILL.md`, serveur MCP.
- CI fiable vert sur Windows et Linux (mocks), fraîcheur des sondes légales de fournisseurs gratuits.
- Guide contributeur court : « ajouter une commande » et « ajouter un fournisseur » dans
  [CONTRIBUTING.md](../CONTRIBUTING.md).

### Étape 4 — Croissance
- Publications mesurées : Show HN, r/rust, r/LocalLLaMA, Product Hunt, vidéos courtes.
- Veille continue : `docs/research/VEILLE.md` non présent à ce jour — à créer à partir des sources existantes.
- Aucune fausse popularité, aucun achat d'étoiles, aucun spam.

## 5. Ce qui est vérifié et ce qui ne l'est pas

**Faits vérifiés dans ce dépôt au 2026-12-30**
- `cargo check --workspace` et `cargo metadata` passent après réparation du manifeste et alignement des dépendances.
- `npm run typecheck` passe dans `desktop/`.
- Les 260 fichiers texte mentionnant l'ancien nom ont été migrés (hors code de compatibilité explicite).

**Hypothèses à valider**
- Les chiffres de la démonstration (`$0.007/tâche`, `-63 % de tokens`) viennent des documents de travail
  [docs/VIRAL-REWORK.md](VIRAL-REWORK.md) et [notes/DECISION-RECORD.md](../notes/DECISION-RECORD.md) ; ils doivent
  être re-mesurés sur une machine cible avant d'être présentés comme résultats.
- Le classement fournisseurs gratuits de `NIGHT_ENGINE.md` date du 2026-12-29 et reste à re-sonder.

**Non vérifié pendant cette session**
- L'accès Internet des outils de recherche était indisponible : aucune nouvelle étoile ou croissance de dépôt
  n'a été vérifiée en direct. Les sources déjà collectées sont dans [docs/research/CARTE.md](research/CARTE.md),
  [docs/research/10-TROUVAILLES.md](research/10-TROUVAILLES.md) et [docs/research/JOURNAL.md](research/JOURNAL.md).
- L'application desktop n'a pas été lancée ni regardée dans cette session ; seul le typage TypeScript et la
  compilation Rust du workspace ont été vérifiés.
