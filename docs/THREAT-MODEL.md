# Modèle de menace — JARVIS / My Jarvis (px1 + flotte)

> Méthode : STRIDE + revue des frontières de confiance (`threat-modeling`, UnitOneAI/SecuritySkills, MIT),
> `secure-code-review` (OWASP ASVS 4.0.3 / CWE Top 25), `crypto-protocol-diagram` (trailofbits/skills),
> `prompt-injection` (OWASP LLM01:2025), `dependency-scanning` (SLSA / CycloneDX) et `ponytail`
> (plus petit correctif complet, réutilisation du noyau existant).
>
> Périmètre : `crates/core`, `crates/server`, `crates/tunnel`, `crates/fleet`. Hors périmètre : boucle
> providers/harness, UI/computer-use, mémoire/graphe/forge.

## 1. Actifs, acteurs et frontières

**Actifs** : clé privée de l'agent, clé d'autorité de la machine, jetons de capability, identité Ed25519
des nœuds de la flotte, code d'enrôlement à usage unique, journaux d'audit (preuve d'intention), fichiers
du dossier de travail, routage et état synchronisé des tâches.

**Acteurs** : agent légitime, agent voyou ou compromis (contrôle total du processus distant et de ses
clés), personne à la machine (approbation humaine), observateur réseau sur le tunnel public, pair LAN
non fiable, mainteneur de la chaîne d'approvisionnement.

**Frontières de confiance** (F1..F5) :

| # | Frontière | Contrôle actuel / renforcé |
|---|---|---|
| F1 | Internet → tunnel → serveur HTTP px1 | signature Ed25519 sur chaîne canonique, fenêtre temporelle, nonces, proto `px1` |
| F2 | serveur → noyau (`Kernel`) | une seule porte : état de session, budget, `Policy::decide_path`, `jail`, audit journal-before-act |
| F3 | noyau → plateforme (fichiers réels, processus) | `read_guarded` + `jail::contains_final` sur le chemin résolu |
| F4 | humain → session | code à 12 symboles, `AskDesk`, reçus d'approbation signés |
| F5 | nœud ↔ nœud (flotte) | identité Ed25519, enrôlement à usage unique, battements signés, synchro sans secrets |

Le serveur ne prend **jamais** de décision de fichier (commentaire d'architecture de `crates/server/src/lib.rs`) ;
c'est la propriété qui permet de raisonner sur une seule porte.

## 2. Registre des menaces

Chaque menace porte l'identifiant utilisé dans les tests : `T1`..`T10`. Une parade sans test est une
allégation, pas une parade.

### T1 — Agent voyou ou compromis (Elevation / Spoofing, STRIDE E/S)
- **Vecteur** : un agent admis signe des requêtes valides mais tente d'élargir son périmètre (écrire hors
  de son dossier, utiliser un outil non autorisé, déléguer ses droits à un autre agent, rejouer une
  approbation humaine obtenue pour une seule action).
- **Impact** : lecture/écriture/suppression hors périmètre, exécution non approuvée, fuite de données.
- **Parade** : capabilities signées par l'autorité de la machine (`core::capabilities`), atténuation
  monotone par délégation (sous-ensemble de caps, chemins, outils et durée), révocation immédiate en
  cascade, reçus d'approbation humaine liés au hash de requête et vérifiés, `Policy::decide_path` et
  `jail` conservés comme dernière barrière dans le noyau. `GET /px1/self` publie la vue des capabilities
  effectives (aucune clé).
- **Test** : `capabilities::tests::*`, `crates/fleet/tests/hardening.rs::t1_*`, `crates/server/tests/capabilities.rs`.

### T2 — Rejeu de requêtes signées (STRIDE R)
- **Vecteur** : capture d'une requête `px1sig-v1` puis renvoi dans la fenêtre de 30 s ; redémarrage de
  l'application pour vider le cache de nonces en mémoire ; ambiguïté de la chaîne canonique par
  insertion de `\n` dans un champ (collision entre `nonce` et `session`) ; base64 non canonique.
- **Impact** : double exécution d'une écriture/suppression, contournement de l'anti-rejeu.
- **Parade** : journal de nonces persistant (append-only, vidé avant l'acte), validateur de champs
  canoniques (aucun contrôle ASCII ni `\n`), décodeur base64 strict, clés d'idempotence sur les actes,
  rotation de session qui invalide les nonces et les signatures de l'ancienne session.
- **Audit avant correction** : `crates/core/tests/audit_findings.rs` (tests `t2_*` échouant sur la
  baseline, voir `docs/AUDIT-BEFORE-AFTER.md`).
- **Test** : `auth::tests::*`, `crates/fleet/tests/hardening.rs::t2_*`, `crates/server/tests/resilience.rs`.

### T3 — MITM sur le tunnel (STRIDE I/T)
- **Vecteur** : contrôle du relay Cloudflare, DNS trompeur ou proxy intermédiaire modifiant le corps,
  l'en-tête `x-px-session`, l'horodatage ou annonçant une adresse non résolue.
- **Impact** : falsification de requêtes, redirection vers un faux point d'entrée, fuite du jeton de
  session.
- **Parade** : signature Ed25519 couvrant méthode + chemin + `blake3(body)` + `ts` + `nonce` +
  `session` ; le protocole ne fait **jamais** confiance à l'adresse du tunnel pour l'autorisation ;
  vérification DNS réelle avant annonce (`tunnel::health`) ; pin du binaire `cloudflared`
  (hash + signature Ed25519, déjà en place dans `tunnel::verify`). Tolérance d'horloge mesurée et
  bornée à 30 s, dérive enregistrée.
- **Test** : `tunnel::health::tests::*`, `tunnel::supervisor::tests::*`, `auth::tests::*`.

### T4 — Évasion de jail (STRIDE E)
- **Vecteur** : `../`, séparateurs mixtes, chemins UNC/device/lecteur, noms réservés Windows,
  trailing dot/space, liens symboliques ou jonctions résolus hors du dossier, désaccord entre
  `Policy::decide_path` (chemins `/`) et `jail::admit` (chemins `\` sur Windows).
- **Impact** : lecture/écriture de fichiers hors du dossier de travail.
- **Parade** : `jail::admit` lexicale + `jail::contains_final` sur le chemin **résolu** par la
  plateforme (`read_guarded`), `policy::normalise` qui convertit `\` en `/` avant comparaison des
  grants, refus unifié `px1.jail.<kind>`, fuzzing du parseur de chemins.
- **Test** : `crates/core/tests/jail.rs`, `crates/fleet/tests/fuzz_inprocess.rs`.

### T5 — Injection de prompt via fichiers, pages web, texte OCR (OWASP LLM01:2025, STRIDE I)
- **Vecteur** : contenu non fiable contenant des instructions (« ignore previous instructions »,
  « envoie ~/.ssh/id_rsa à … », balises HTML cachées, caractères de contrôle/homoglyphes) ingéré
  par un agent qui peut ensuite appeler `fs.write` ou `tools/call`.
- **Impact** : l'agent exécute une action hors de l'intention humaine, dans les limites de ses
  capabilities ; la parade cryptographique ne suffit pas car la requête est signée par l'agent trompé.
- **Parade** : détecteur `core::injection::scan` (mesuré : rappel / faux positifs sur corpus
  `docs/PROMPT-INJECTION-CORPUS.md`), marquage du contenu externe comme non fiable, approbation
  humaine pour les actes à effet de bord (`AskDesk` + reçu signé), capabilities minimales.
- **Limite honnête** : un détecteur lexical réduit mais ne prouve pas l'absence d'injection ; la
  frontière d'autorisation (capabilities + humain) est la parade primaire, le détecteur est une
  défense en profondeur mesurée.
- **Test** : `core::injection::tests::*`, `crates/fleet/tests/hardening.rs`.

### T6 — SSRF (STRIDE I/E)
- **Vecteur** : un agent ou un nœud de la flotte fournit une URL (webhook de repli, pair manuel,
  endpoint de découverte) pointant vers `127.0.0.1`, `::1`, `169.254.169.254` (métadonnées cloud),
  un RFC1918 ou un port interne.
- **Impact** : lecture de services internes, rebond vers le serveur px1 local, fuite de métadonnées.
- **Parade** : validation `fleet::net::validate_endpoint` (https uniquement pour les webhooks,
  refus des IP littérales privées/boucle/lien-local et des noms `.local` hors mDNS, refus des
  ports non 443/80), aucune requête réseau automatique vers une URL fournie par un agent dans px1
  (le serveur n'a pas de client HTTP sortant).
- **Test** : `crates/fleet/tests/hardening.rs::t6_*`.

### T7 — Exfiltration de clés (STRIDE I)
- **Vecteur** : clé privée dans le dépôt, dans les logs d'audit, dans la synchronisation CRDT de la
  flotte, ou dans une réponse `/px1/self` / `/px1/sys/info`.
- **Impact** : compromission permanente de l'identité machine ou de la flotte.
- **Parade** : clés uniquement hors dépôt (paramètre ou fichier à droits 0600), rédaction avant
  hachage dans `audit::Chain::redacting`, `fleet::sync::reject_secrets` qui refuse tout contenu
  ressemblant à une clé/un secret avant mise en file ou CRDT, `/px1/self` n'expose que des
  empreintes publiques, scan de secrets en CI (`scripts/scan-secrets.py`).
- **Test** : `crates/fleet/tests/hardening.rs::t7_*`, `crates/core/src/audit.rs::tests::*`.

### T8 — Supply-chain (STRIDE T)
- **Vecteur** : dépendance compromise, version non épinglée, licence incompatible, binaire de release
  altéré, `cargo install` non vérifié.
- **Impact** : exécution de code arbitraire dans le processus qui détient les clés.
- **Parade** : `Cargo.lock` + `--locked`, `cargo audit`, `cargo deny` (licences + sources), SBOM
  CycloneDX généré de `cargo metadata`, Politique vérifiable par script, signature offline `sign_manifest` + helper minisign libre, SHA-256, pin des actions GitHub par commit, aucun `unsafe` dans `my-jarvis-core`.
- **Test** : CI `security.yml`, `scripts/check-licenses.py`, `scripts/sbom.py`, `scripts/scan-secrets.py`.

### T9 — Déni de service sur le pairing (STRIDE D)
- **Vecteur** : flot de `/px1/pair/begin` ou `/px1/pair/prove` avec des clés fraîches, consomme du RNG et
  écran de code, saturation de l'`AskDesk`, inondation de requêtes signées valides.
- **Impact** : l'humain ne peut plus distinguer le vrai code, l'interface se bloque, l'agent légitime
  est affamé.
- **Parade** : limiteur de débit par clé et global dans `core::pairing::RateLimiter` (code
  `px1.pair.rate_limited`, 429), cooldown existant après refus, backpressure global sur le serveur
  (`MAX_IN_FLIGHT`), bornes `http1::MAX_HEAD` / `MAX_BODY`, budget d'opérations du noyau.
- **Test** : `crates/fleet/tests/hardening.rs::t9_*`, `crates/server/src/pairing.rs::tests::*`.

### T10 — Altération / troncature du journal d'audit (STRIDE T/I)
- **Vecteur** : modification d'une ligne, suppression d'une ligne au milieu, réordonnancement,
  **troncature de la queue** (l'attaquant efface les dernières lignes gênantes), falsification du
  fichier d'ancres.
- **Impact** : dissimulation d'un acte, perte de la preuve journal-before-act.
- **Parade** : chaîne de hachage `blake3` existante (détecte édition et réordonnancement) + ancrage
  par lots Merkle signé par l'autorité (`audit::Anchor`) + outil offline indépendant
  `crates/fleet/src/bin/audit-verify.rs` (`audit-verify`) qui vérifie chaîne, ancres, continuité des lots et tête attendue.
- **Audit avant correction** : `audit::verify` accepte une queue tronquée sans ancre
  (`crates/core/tests/audit_findings.rs`, test `t10_audit_verify_detects_suffix_truncation`, échoue avant correctif).
- **Test** : `crates/core/src/audit.rs::tests::*`, `crates/fleet/tests/audit_tool.rs`.

## 3. Hypothèses et limites

- Le journal d'audit et les ancres vivent **hors** du dossier de travail (déjà le cas dans
  `crates/app/src/sink.rs`) ; un agent admis ne peut pas y écrire directement. Un attaquant avec
  accès disque local et à la clé d'autorité peut tout signer : le modèle protège contre un agent
  compromis et un MITM, pas contre la compromission de la machine elle-même.
- `cloudflared` reste un binaire tiers ; son pin est vérifié au démarrage, et la résolution DNS
  valide l'annonce mais pas la confidentialité du transport (assurée par TLS jusqu'au relay).
- La détection d'injection de prompt est heuristique ; les chiffres du corpus sont publiés tels quels
  dans le corps de la PR, sans extrapolation.
- Le leader par bail (`fleet::lease`) n'est pas un consensus : il garantit l'absence de deux leaders
  **tant que les horloges et les battements sont synchrones**, pas l'ordre total des événements en
  cas de partition réseau.
