# ARGENT-ZERO — argent réel sous contraintes réelles (17 ans, 0 €, sans CB, sans pièce d'identité)

Statut : **partiel**. Une source officielle vérifiée (service-public.gouv.fr, 2025-11-17) + une source Banque de France (consultée 2026-09-15 via résultat de recherche). Les autres pistes restent NON VÉRIFIÉES jusqu'à leur page officielle et un test.

## 1. Ce qui est impossible sans représentant légal (dit noir sur blanc)

- **Ouvrir un compte bancaire seul, à 17 ans, sans parent** : impossible en pratique. Les banques demandent la présence et la pièce d'identité du représentant légal (`banque-france.fr`, « Compte bancaire individuel de l'enfant mineur », consulté 2026-09-15 : « Généralement, les banques exigent que l'enfant et le(s) parent(s) soient présents physiquement lors de l'ouverture »).
- **Carte bancaire liée au compte** : service-public.gouv.fr (vérifié 2025-11-17) : « À partir de 16 ans, votre enfant peut, dans la plupart des banques et avec votre autorisation, ouvrir un compte bancaire. Il pourra aussi bénéficier d'une carte bancaire ». **Donc : avec autorisation parentale, pas seul.**
- **Retirer, virer, percevoir de l'argent sur un compte de mineur** : les conventions de compte limitent les opérations seules (Banque de France : « les conventions de compte interdisent à un mineur de donner seul procuration »). Le représentant légal reste responsable.
- **Tout service qui encaisse de l'argent** (Stripe, PayPal, Shopify, marketplaces, plateformes de freelance) : exige en pratique un compte bancaire au nom d'un majeur ou une vérification d'identité. **Non vérifié ligne à ligne** dans cette session : à traiter comme impossible seul jusqu'à preuve contraire sur la page officielle du prestataire.

## 2. Ce qui demande 18+ ou une pièce d'identité (marqué MORT pour nous)

| Piste | Exige | Source | Verdict |
|---|---|---|---|
| Vendre des services / offres R1 (29 €/poste, 99 €, 490 €, 1 490 €, 349 €) | encaissement → compte bancaire + vérif. identité | ARGENT.md R1 (non sondé) | **MORT** |
| Abonnement 5 €/mois ou 19 €/mois (R1) | encaissement | ARGENT.md R1 | **MORT** |
| Windows 365 for Agents, Agent 365, Browserbase | abonnement payant, CB | sources R1 | **MORT** |
| agent-audit-logger-mcp palier payant (£199/mois) | CB | source R1 | **MORT** |
| Qwen OAuth gratuit | discontinué 2026-04-15 | source R1 | **MORT** (n'existe plus) |
| Pinggy `--allowed-mail` (vérif. e-mail + palier) | compte, peut-être CB | source R1 | **NON VÉRIFIÉ** (à sonder avant toute décision) |
| Puter User-Pays | compte Puter | source R1 | **NON VÉRIFIÉ** |

## 3. Ce qui fonctionne sans argent, sans CB, sans ID (preuve de lecture)

- **Lecture publique et téléchargement de paquets/modèles** : npm, PyPI, crates.io, HuggingFace (sondes datées dans `PROBES.md`). Coût 0 €, aucun compte pour la lecture.
- **Modèles open weights exécutés en local** : `protectai/deberta-v3-base-prompt-injection-v2` (Apache-2.0, 392 395 téléchargements, sonde fetch_page 2026-12-30). Coût 0 €, pas de CB.
- **Toolchain Rust** : `rustc 1.99.0` via npm `@toolchain-bin/*` (sonde curl 200, extraction locale, exécution vérifiée). Coût 0 €.
- **Compte GitHub gratuit** (token de lecture) : pas de CB, pas d'ID demandée pour le palier gratuit (affirmé par la doc GitHub ; **à confirmer** sur la page d'inscription avant usage). Sert à la recherche (quota 30/min).

**Valeur possible sans argent** : pas de revenu. Un outil personnel et publiable, pas de facturation. C'est le seul périmètre prouvé.

## 4. Voies « zéro argent maintenant, actif plus tard » — NON VÉRIFIÉES

- **Audience / publication** (GitHub, Hacker News, blog) : gratuit, sans CB (sondes HN/GitHub 200). Pas de monétisation prouvée.
- **Liste d'attente** : aucun formulaire testé. NON VÉRIFIÉ.
- **Pré-vente via parent** : possible *si* un représentant légal accepte de payer ou d'être titulaire ; c'est *son* compte, pas le nôtre. Hors périmètre sans son accord explicite. **Non recommandé** comme plan : c'est un paiement que le parent porte.
- **Vente de services en local** (petits services, cours) : pas de sonde ; dépend de la législation locale du travail pour mineur (Guadeloupe / France). **NON VÉRIFIÉ**.

## 5. Test 48 h (adapté aux contraintes)

1. Publier le dépôt JARVIS (lecture seule) et mesurer les vues GitHub à 48 h. Critère : ≥ 1 vue externe non-fondateur.
2. Sonder `pinggy.io`, `developer.puter.com/pricing/` et `freellmapi.co` : une requête chacun, statut daté, **en notant si un compte/CB/e-mail est exigé**. Critère : chaque piste passe en OK ou MORT avec preuve.
3. Demander, par un message au représentant légal, si une dépense de compte/pré-vente est acceptable. Critère : réponse écrite, sinon la piste reste MORTE.

## 6. Conclusion

Avec les contraintes réelles, **aucune piste de revenu n'est prouvée ouverte à un mineur de 17 ans seul**. Le round 1 était faux sur ce point : ses offres à 29 € / 99 € / 490 € / 5 € / 19 € supposent des encaissements qu'on ne peut pas faire seul. Ce qui reste : un outil gratuit, publié, utile, sans revenu, et une piste à décider avec le représentant légal.
