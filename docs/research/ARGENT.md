# ARGENT — paris rapides et mesurables pour rendre JARVIS rentable

Date : **2026-12-30**. Zéro promesse magique, zéro projection de marché à 2035.
Chaque piste : modèle, clients, prix, pourquoi ça marcherait, **test en 48 h**,
métrique de succès, **critère d'abandon**. Les prix de référence sont sourcés
et datés ; les revenus éventuels sont des *hypothèses à tester*, pas des faits.

## Le positionnement (le seul qui tienne)

Les benchmarks publics montrent que l'agent GUI généraliste ne se vend pas sur
sa capacité : **Windows Agent Arena 19,5 % vs 74,5 % humain**
([arXiv:2409.08264](https://hypepaper.app/papers/1ceaab05-3db7-45fc-8d7a-14f744518958), 2024-09-12),
**WindowsWorld <21 % sur tâches multi-applications**
([ACL 2026](https://aclanthology.org/2026.findings-acl.750.pdf), 2026-07).
En revanche, JARVIS possède déjà ce que les autres n'ont pas : **un acte signé
Ed25519, un CAS blake3, une approbation humaine, un journal hors du dossier**
(`AGENTS.md`, `docs/TOOLS.md`, 2026-12-30), et des briques gratuites pour
tourner à coût marginal quasi nul. On vend **la preuve et la maîtrise**, pas
« un agent qui clique mieux ».

Repères de prix vérifiés le 2026-12-30 :
- `agent-audit-logger-mcp` : gratuit 1 000 entrées/j, **£199/mois** pour
  attestations signées ([PyPI](https://pypi.org/project/agent-audit-logger-mcp/), 2026-06-27) ;
- **Agent 365** : **$15/utilisateur/mois** ([IT-Connect (FR)](https://www.it-connect.tech/microsoft-ignite-2026-ai-agents-are-coming-to-windows-pcs/), 2026-12-08) ;
- **Windows 365 for Agents** : **$0,40/h**, 50 h gratuites/tenant ([Zylos](https://zylos.ai/zh/research/2026-06-24-windows-ai-agent-platform-build-2026/), 2026-06-24 ; [Topedia](https://blog.topedia.com/posts/a-new-pay-as-you-go-meter-for-windows-365-for-agents), 2026-10-15) ;
- **Browserbase** : $20 / $99 par mois ([Omid Saffari](https://omidsaffari.com/blog/best-browsers-for-ai-agents), 2026-11-16) ; **Simular Sai** : $50 / $500 par mois ([Simular](https://www.simular.ai/alternatives/browserbase-alternatives), 2026-12-01) ;
- **Puter.js User-Pays** : $0 côté développeur, l'utilisateur paie sa propre
  consommation ([developer.puter.com/pricing](https://developer.puter.com/pricing/), 2026-12-30).

---

## Piste 1 — « Coffre-fort d'attestation » (abonnement PME/ETI européenne)

- **Modèle** : abonnement mensuel par poste ou par équipe, **sans cloud propriétaire
  obligatoire** : une attestation signée + chaîne de hashes + ancre Merkle
  quotidienne que l'entreprise conserve et vérifie elle-même (`openssl`/outil
  hors ligne). Option « ancre OpenTimestamps » (horodatage Bitcoin,
  [`aamacmillan/agent-audit-anchor`](https://github.com/aamacmillan/agent-audit-anchor), 2026-12-10)
  pour les contexts contentieux.
- **Clients** : PME/ETI de 10–200 salariés en France / Belgique / Suisse / Antilles
  qui font déjà traiter des fichiers sensibles par des agents (comptabilité, RH,
  devis, contrats) et ont un DPO ou un auditeur, **sans** Microsoft 365 E7 à
  $99/user/mois.
- **Prix** : **29 € / poste / mois** (offre « Preuve »), **199 € / mois / équipe
  jusqu'à 10 postes + export auditeur PDF/JSONL** (aligné sur £199/mois du
  marché observé), **99 € / mission** d'audit ponctuel de 20 actes avec rapport
  de vérification indépendant.
- **Pourquoi ça marcherait** : EU AI Act art. 12 impose la journalisation
  automatique, art. 19 et 26(6) ≥ 6 mois de rétention, art. 99(4)(e) jusqu'à
  15 M€ ou 3 % du CA ([datapace.ai](https://datapace.ai/blog/eu-ai-act-ai-agent-logging-requirements), 2026-08-05 ;
  [gravity.fast](https://gravity.fast/blog/ai-agent-audit-trails/), 2026-10-26) ;
  mais l'échéance Annexe III est au **2027-12-02** ([HEFLO](https://www.heflo.com/guides/agentic-ai-governance/deployment/ai-agent-audit-trail), 2026-12-01)
  → le vrai moteur d'achat aujourd'hui n'est pas la contrainte légale, c'est
  **la preuve en cas d'incident** (cf. brèche Mistral Vibe,
  [SecurityWeek](https://www.securityweek.com/mistral-ai-discloses-security-breach-affecting-vibe-users/), 2026-12-28 ;
  attaque Vimm's Lair, [Kotaku](https://kotaku.com/29-year-old-video-game-rom-site-gets-taken-offline-by-ai-malware-attack-2001012935), 2026-12-23).
- **Test en 48 h** : (H0–H6) exécuter `spikes/px1_attestation/spike.py`, produire
  un rapport PDF d'attestation lisible par un non-développeur ; (H6–H24)
  contacter **15 cabinets comptables / DPO indépendants FR** avec une démo de 3
  minutes montrant « je modifie 1 ligne → la vérification casse » ; (H24–H48)
  proposer 3 missions payantes à 99 € avec livraison en 24 h.
- **Métrique de succès** : **≥2 réponses qualifiées sur 15** et **≥1 paiement
  de 99 €** ou engagement écrit à 29 €/poste/mois sous 48 h.
- **Critère d'abandon** : 0 réponse qualifiée sur 15 après deux relances et
  aucune demande de rapport d'audit → le besoin est perçu comme « futur »,
  basculer sur la piste 2 (vente par événement, pas par abonnement).

## Piste 2 — « Audit d'incident agent » (prestation à la carte, ticket moyen élevé)

- **Modèle** : prestation fixe facturée à l'acte : on reprend le journal d'actes
  (ou on le reconstitue depuis les logs Windows / historiques fournisseurs), on
  produit une **chronologie horodatée et vérifiable** : quel acte, quelle
  approbation, quelle sortie d'outil contenait quelle instruction hostile.
- **Clients** : PME/startups qui viennent de subir une fuite de secrets ou un
  agent qui a exécuté une action non voulue ; cabinets d'avocats / cyber qui
  veulent l'export pour leur client.
- **Prix** : **490 €** pour un poste, **1 490 €** jusqu'à 5 postes, **+300 €**
  pour une attestation ancrée OpenTimestamps + dépôt d'audit.
- **Pourquoi ça marcherait** : la demande existe *après* l'incident, donc pas
  besoin d'éduquer le marché ; les concurrents (`aulite`, `OrgKernel`) vendent
  un logiciel à installer *avant*, pas une expertise *après*
  ([aulite](https://github.com/aulite-ai/aulite), 2026-12-30 ;
  [OrgKernel](https://github.com/MetapriseAI/OrgKernel), 2026-07-06).
- **Test en 48 h** : publier une page d'offre claire + contacter **10 prestataires
  cyber / avocats IT** avec un échantillon anonymisé du rapport généré par
  `spikes/provenance_firewall` + `spikes/px1_attestation`.
- **Métrique de succès** : **≥2 demandes de devis** et **≥1 signature à ≥490 €**
  en 48 h.
- **Critère d'abandon** : 0 devis sur 10 → pas de marché immédiat suffisant,
  ne pas investir de temps produit dans le format de rapport.

## Piste 3 — « Relais signé sans serveur » (User-Pays, abonnement OTP)

- **Modèle** : JARVIS fournit l'accès distant à l'agent de la machine de
  l'utilisateur via un tunnel **protégé par OTP email** (`cloudflared
  --allowed-mail`, [Pinggy](https://pinggy.io/blog/best_cloudflare_tunnel_alternatives/), 2026-11-18),
  ou un relais User-Pays à la [Puter.js](https://developer.puter.com/pricing/)
  (2026-12-30) : **$0 d'infrastructure à la charge de l'éditeur**, chaque
  utilisateur règle sa propre consommation AI / stockage. Abonnement **5 €/mois**
  pour le nom stable + OTP multi-adresses + export d'audit (le tunnel reste
  optionnel et coupable à tout moment).
- **Clients** : indépendants et très petites équipes qui veulent piloter leur PC
  Windows depuis leur téléphone sans ouvrir de port, sans compte Cloudflare,
  sans payer un VPS.
- **Prix** : **5 €/mois** ou **49 €/an** ; complément « IP fixe / domaine dédié
  via frp sur VPS client » à **15 €/mois** (coût réel VPS ~3–5 €).
- **Pourquoi ça marcherait** : Pinggy demande **$2,50–3/mois** pour un simple
  sous-domaine persistant ([Pinggy](https://pinggy.io/blog/best_cloudflare_tunnel_alternatives/), 2026-11-18),
  Browserbase **$20/mois** pour un navigateur ([Omid Saffari](https://omidsaffari.com/blog/best-browsers-for-ai-agents), 2026-11-16) ;
  le relais **signé + approuvé + journalisé** se place au-dessus sans concurrencer
  l'infrastructure.
- **Test en 48 h** : (H0–H4) tester `--allowed-mail` sur une machine Windows
  réelle et mesurer latence + robustesse ; (H4–H24) mesurer 20 sessions
  consécutives avec coupures réseau ; (H24–H48) proposer l'offre à 20
  utilisateurs de la communauté / contacts existants.
- **Métrique de succès** : **≥3 activations réelles** et **≥1 paiement de 5 €**
  en 48 h, **0 incident de session non authentifiée**.
- **Critère d'abandon** : si `--allowed-mail` échoue sur le poste cible ou si
  >1 session sur 20 expose un endpoint non protégé → **bloquer la distribution**
  (la promesse « il ne peut pas s'échapper » vaut plus que 5 €).
  Ne jamais brancher de webhook de paiement sur un quick tunnel (200 requêtes en
  vol, pas de SSE, pas de SLA).

## Piste 4 — « Usine à skills vérifiés » (produit d'équipe, abonnement faible)

- **Modèle** : pack de `SKILL.md` audités (jauge `spikes/skill_audit` ≥80/100,
  MIT/Apache-2.0, sans effets de bord réseau) + service qui **mesure le delta
  avec/sans skill** à chaque PR (`Skill Creator`,
  [Firecrawl](https://www.firecrawl.dev/blog/best-claude-code-skills), 2026-12-14).
- **Clients** : petites équipes produit qui ont 5–15 agentscoding/IDE et perdent
  du temps à réécrire les mêmes règles (cf. Microsoft : **30 skills** nécessaires
  sur sa réécriture Photos, [Tech Insights Week 53](https://www.techbyjohan.com/tech-insights-2026-week-53/), 2026-12-28).
- **Prix** : **19 €/mois par équipe** (pack ~20 skills + gate CI), **349 €**
  pour un audit sur mesure de leurs `AGENTS.md` / `SKILL.md`.
- **Pourquoi ça marcherait** : `ponytail` a un benchmark public −84 % de coût
  ([repo](https://github.com/DietrichGebert/ponytail), 2026-12-15) ;
  `TheGoat395/Agent-Skills` montre +15 à +22 pts sur 15 catégories
  ([GitHub](https://github.com/TheGoat395/Agent-Skills), 2026-12-05) ;
  `SkillLearnBench` prouve que sans feedback externe les skills appris dérivent
  ([COLM'26](https://www.opentrain.ai/papers/skilllearnbench-benchmarking-continual-learning-methods-for-agent-skill-generati--arxiv-2604.20087/), 2026-04-22). Le tri et la mesure sont la valeur, pas les fichiers.
- **Test en 48 h** : importer `ponytail` + 10 skills MIT filtrés, exécuter la
  jauge + un before/after sur 3 tâches réelles, publier le tableau chiffré et
  proposer à 10 équipes.
- **Métrique de succès** : **≥1 audit à 349 €** ou **≥2 abonnements à 19 €**.
- **Critère d'abandon** : si le delta mesuré avec/sans skills est <5 % sur les
  3 tâches réelles, ne pas vendre de promesse d'efficacité.

## Piste 5 — « Zéro coût d'inférence » (économie interne, pas facturation directe)

- **Modèle** : pas un produit, un **levier de marge** : le routeur gratuit +
  barrière de confidentialité (`spikes/free_provider_failover`) alimente
  `NIGHT_ENGINE.md` et les tâches non confidentielles ; les tâches
  confidentielles restent sur OVHcloud anonyme / Ollama local.
- **Clients** : JARVIS lui-même (et tout utilisateur qui ne veut pas payer
  d'API à l'inférence).
- **Prix** : **0 €** d'abonnement ; valeur = réduction du coût par mission
  nocturne.
- **Pourquoi ça marcherait** : 61 fournisseurs permanents sans carte
  ([`awesome-free-llm-apis`](https://github.com/amardeeplakshkar/awesome-free-llm-apis), 2026-12-26) ;
  Qwen3.8 Flash à $0,15/$0,47 par 1M tokens ([Puter tutorials](https://developer.puter.com/tutorials/qwen-api-pricing/), 2026-12-14)
  comme plancher payant de secours. Le spike prouve 60/60 bascules sous pannes.
- **Test en 48 h** : exécuter le sondage live depuis Windows sur 10 endpoints
  (`/v1/models` + 1 complétion courte chacun), mesurer succès, latence,
  confidentialité ; branches le routeur sur le moteur nocturne.
- **Métrique de succès** : **≥4 fournisseurs publics joignables** + **≥1 fournisseur
  anonyme « non-store » joignable** + **0 prompt confidentiel envoyé à un
  fournisseur bénévole** sur 50 missions.
- **Critère d'abandon** : si <2 fournisseurs sont joignables de façon durable
  → ne pas bâtir de produit dépendant du gratuit ; garder BYOK / User-Pays.

## Ordre de lancement recommandé

1. **Piste 5** (0 €, 4 h, débloque toutes les autres).
2. **Piste 1** (le produit différenciant, 48 h de test terrain).
3. **Piste 3** (revenu récurrent faible, mais **gate de sécurité bloquant**).
4. **Piste 2** si un incident survient (réactif, ticket élevé).
5. **Piste 4** en dernier (marché plus concurrentiel).

**Limite honnête** : aucun de ces prix n'a été validé par un paiement réel ; les
tests ci-dessus sont conçus précisément pour transformer ces paris en faits ou
en abandons sous 48 h.
