# Skills adoptés & boîte à outils du chercheur (2026-12-30)

Tout ce qui suit est **libre** (MIT ou Apache-2.0, ou standard ouvert) et consulté
le **2026-12-30**. `crates/jarvis/src/skills.rs` (656 lignes) charge déjà des
dossiers `skills/<nom>/SKILL.md` avec `CATALOGUE_MAX = 40` ; aucune modification
de code n'est faite ici, seulement la sélection et les règles d'import.

## 1. Skill imposé : `ponytail`

| Champ | Valeur |
|---|---|
| Origine | [`DietrichGebert/ponytail`](https://github.com/DietrichGebert/ponytail) (v4.13.0, page consultée 2026-12-15) |
| Fichier brut | [`skills/ponytail/SKILL.md`](https://raw.githubusercontent.com/DietrichGebert/ponytail/main/skills/ponytail/SKILL.md) (592 mots, ~787 tokens) |
| Licence | **MIT** |
| Benchmark auteur | 39 tâches, 5 runs, Opus 5.5 : **−52 % / −47 % LOC**, **−57 % / −55 % tokens**, **−84 % / −74 % coût**, **−62 % / −59 % temps**, **98 % de la logique risquée testée vs 68 %**, 30/30 sur 6 tâches de sécurité ([repo](https://github.com/DietrichGebert/ponytail), 2026-12-15) |
| Benchmark indépendant | −54 % LOC, −22 % tokens, −20 % coût, −27 % temps ([andrew.ooo](https://andrew.ooo/posts/ponytail-review-lazy-senior-dev-skill-ai-coding-agents/), 2026-10-06) |
| Règles retenues | « la plus petite modification qui résout *tout* le problème », `shortcut: <limite>, <quand upgrader>`, **jamais couper** validation aux frontières de confiance / gestion d'erreur anti-perte / sécurité / accessibilité, **un test ou assert** pour toute logique non triviale |
| Compagnons du dépôt | `ponytail-review`, `ponytail-audit`, `ponytail-debt`, `ponytail-gain`, `ponytail-task-to-pr`, `ponytail-help` ([SKILL.md help](https://github.com/DietrichGebert/ponytail/blob/main/skills/ponytail-help/SKILL.md), 2026-12-12) |

**Attention d'import (trouvaille non anglophone)** : le frontmatter de `ponytail`
contient `argument-hint`, qui **n'est pas** dans les 6 champs autorisés par le
validateur strict de la spécification Agent Skills (`name`, `description`,
`allowed-tools`, `compatibility`, `license`, `metadata`). Le téléverser tel quel
échoue avec `Unexpected key(s) in SKILL.md frontmatter: argument-hint`
([alekseialeinikov](https://www.alekseialeinikov.com/en/blog/topics/ai/agent-skills-explained-skill-md-vs-mcp), 2026-12-24 ;
[issoh.co.jp (JP)](https://www.issoh.co.jp/tech/details/17685/), 2026-10-30).
→ **Retirer cette ligne à l'import** ; conserver `license: MIT`. Application
concrète dans ce livrable : les 5 spikes ont des `assert` et des `shortcut`
explicites, aucun fichier `crates/` ni `desktop/` n'a été touché.

## 2. Skills de recherche / veille / benchmarking / fouille de dépôts trouvés soi-même

| Skill / outil | Rôle pour JARVIS | Origine + date | Licence |
|---|---|---|---|
| **`Skill Creator`** | Écrire un skill, générer ses cas de test, **exécuter avec et sans skill et mesurer le delta** → boucle d'auto-amélioration mesurée pour `NIGHT_ENGINE.md` | [`anthropics/skills`](https://github.com/anthropics/skills) (2025-10-16 ; décrit [Firecrawl](https://www.firecrawl.dev/blog/best-claude-code-skills), 2026-12-14) | **Apache-2.0** |
| **`firecrawl-developer-index`** | Chercher dans les **issues, PR fusionnées, README** au lieu de tutoriels SEO — exactement ce qu'il faut pour retrouver un patch enterré | [`firecrawl/skills`](https://www.firecrawl.dev/blog/best-claude-code-skills) (2026-12-14 ; évaluation sans clé) | Voir repo (CLI libre, index éval gratuit ; usage intensif payant) |
| **`evaluating-llms-harness`** | 60+ benchmarks académiques standardisés pour comparer les modèles gratuits du `free_apis.rs` | [`synthetic-sciences/openscience`](https://github.com/synthetic-sciences/openscience/blob/main/backend/cli/skills/ml-training/lm-evaluation-harness/SKILL.md) (2026-09-16, adapté de `Orchestra-Research/AI-Research-SKILLs`) | **MIT** |
| **`TheGoat395/Agent-Skills`** | 80 skills avec **benchmark public à vérifications cachées** (75–82,7 % sans → 93–99,7 % avec) ; modèle de description à déclencheur étroit + limites explicites + vérification | [GitHub](https://github.com/TheGoat395/Agent-Skills) (2026-12-05) | **MIT** |
| **`win-ocr`** (+ [`Cray5TP/win-ocr-local`](https://github.com/Cray5TP/win-ocr-local)) | OCR Windows hors ligne `Windows.Media.Ocr` via PowerShell 5.1, 0,54 s médiane, zéro modèle à télécharger | [`playbooks.com/skills/openclaw/skills/win-ocr`](https://playbooks.com/skills/openclaw/skills/win-ocr) (2026-02-27) | Voir repo skill ; implémentation Python **libre** |
| **`deep-research` / `benchmark` (JA)** | Référence de formulation de skills de recherche et de mesure « avant / après PR » | [`affaan-m/ecc`](https://markdownregistry.com/kind/skill) (indexé 2026-09-27, audit A) | Voir amont (à vérifier avant import) |
| **`mcp-hn`** (veille HN) | `uvx mcp-hn`, sans clé, lit top/new/Ask/Show HN + commentaires → détection précoce de nouveaux outils / incidents | [`erithwik/mcp-hn`](https://hermes-agent.ai/mcp-servers/hackernews) (2026-12-07) | **Libre** (PyPI, local stdio) |
| **`wuyoscar/AISafetyHot`** | Flux quotidien papers/incidents/jailbreaks + MCP : veille de sécurité continue | [GitHub](https://github.com/wuyoscar/AISafetyHot) (2026-12-30) | Voir repo (NOASSERTION → lecture seule) |
| **`NVIDIA/SkillSpector`** | Scanner de `SKILL.md` avant installation : vulnérabilités, exfiltration, injection de prompt, risque supply-chain | [GitHub](https://github.com/NVIDIA/SkillSpector) (2026-12-30, 31 167 ★) | **Apache-2.0** |
| **`SkillLearnBench`** | 20 tâches / 15 domaines pour mesurer si un skill appris *améliore réellement* l'agent ; **prouve que le self-feedback dérive** | [GitHub `cxcscmu/SkillLearnBench`](https://www.opentrain.ai/papers/skilllearnbench-benchmarking-continual-learning-methods-for-agent-skill-generati--arxiv-2604.20087/) (2026-04-22) | **MIT** |
| **`markdownregistry`** | 42 581 skills indexés par hash de contenu + audit automatique A/B/C/F → vivier filtrable | [markdownregistry.com/kind/skill](https://markdownregistry.com/kind/skill) (mesures 2026-09-27) | Registre ouvert (licence par skill) |
| **`huggingface/upskill`**, **`Benchflow`** | Génération + évaluation de skills / benchmarks de workflows réels | [`skillmatic-ai/awesome-agent-skills`](https://github.com/skillmatic-ai/awesome-agent-skills) (2025-12-22) | Voir amont |

## 3. Jauge maison (spike 5) : ne rien importer sans tri

`spikes/skill_audit/spike.py` note un `SKILL.md` sur 100 en 6 critères
déterministes : frontmatter conforme (15), déclencheur étroit (15), ≥5 étapes
concrètes (20), limites explicites / `shortcut` / `never cut` (15), vérification
`test`/`assert`/`benchmark` (20), budget <5 000 tokens (15).
Mesuré le 2026-12-30 : **ponytail 100/100** (787 tokens), skill vague synthétique
**30/100**, 1,09 ms. À brancher en gate d'import dans `skills.rs` et sur les
fichiers téléchargés par le moteur nocturne.

## 4. Standard et gouvernance

Le format `SKILL.md` est passé sous **Agentic AI Foundation (Linux Foundation)**
le **2026-10-22**, aux côtés de MCP, `AGENTS.md` et A2A
([issoh.co.jp (JP)](https://www.issoh.co.jp/tech/details/17685/), 2026-10-30 ;
[moji-inc (JP)](https://www.moji-inc.com/articles/what-is-agent-skills-rag-mcp), 2026-11-06 ;
[ssdnodes](https://www.ssdnodes.com/learn/what-are-agent-skills), 2026-11-13).
Conséquence pratique : un `SKILL.md` écrit pour JARVIS est **portable** vers
~70 plateformes si l'on se limite aux 6 champs du standard et que l'on garde les
instructions <500 lignes et les références dans `references/`. Le validateur de
référence `skills-ref validate ./mon-skill` permet de vérifier avant commit.

**Règle de sélection retenue** : ne pas importer « tout ce qui est libre », mais
uniquement les skills qui (1) passent la jauge ≥80/100, (2) sont MIT/Apache-2.0,
(3) n'ajoutent aucune dépendance réseau ni aucune élévation de pouvoir, et
(4) sont mesurés avec/sans sur une tâche réelle (`Skill Creator`).
