# Audit de sécurité : avant / après

Baseline : commit `6c92588` (`main`), `cargo test -p proxtrace-core -p proxtrace-server -p proxtrace-tunnel -p proxtrace-jarvis` → **253 tests verts**. Les preuves ci-dessous ont été écrites **avant** toute correction dans `crates/core/tests/audit_findings.rs` : **0 passé / 5 échoué** sur la baseline (commit `b6d5f8e`). Elles sont aujourd'hui **5 passé / 0 échoué** et couvrent les menaces T2, T9, T10 du `docs/THREAT-MODEL.md`.

| # | Menace | Faille réelle prouvée sur la baseline | Preuve avant correction | Parade | Après |
|---|---|---|---|---|---|
| 1 | T2 | Chaîne canonique ambiguë : `canonical` joignait les champs par `\n` sans échappement, donc `("a\nb","c")` et `("a","b\nc")` produisaient la même chaîne `px1sig-v1\nGET\n/px1/hello\naf1349…\n1000\na\nb\nc` | `t2_canonical_string_is_not_ambiguous_across_fields` échouait : une signature sur `nonce="a\nb"` était acceptée pour `session="b\nc"` | `escape_field` + `well_formed` refuse tout contrôle ASCII et `\|` dans les champs canoniques ; la signature échoue fail-closed | vert |
| 2 | T2 | `b64_decode` ignorait `=` n'importe où : `AA=AA===` décodait sans erreur, permettant des représentations non canoniques d'une même clé/signature | `t2_base64_decoder_rejects_misplaced_padding` échouait | décodage strict : longueur multiple de 4, padding uniquement en queue (≤2), bits de queue nuls | vert |
| 3 | T2 | `NonceCache` uniquement en mémoire : redémarrer le processus vidait l'anti-rejeu et rouvrait une requête signée dans sa fenêtre de 30 s | `t2_nonce_cache_does_not_survive_a_restart` échouait | `NonceCache::from_lines` / `journal_line` + `Server::with_nonce_journal` (journal append-only flushé avant l'acte), clés d'idempotence `x-px-idempotency` | vert (`resilience.rs::a_replay_is_refused_after_a_restart_when_nonces_are_journaled`) |
| 4 | T10 | `audit::verify` vérifiait uniquement les liens avant : tronquer les 2 dernières lignes d'un journal de 5 était accepté sans erreur | `t10_audit_verify_detects_suffix_truncation` échouait | ancres Merkle signées par lots (`audit::Anchor`, `anchor_batch`, `verify_with_anchors`) + outil offline indépendant `crates/fleet/src/bin/audit-verify.rs` | vert (`audit_tool.rs`) |
| 5 | T9 | `PairingDesk::issue` sans limiteur : 50 codes émis en 0,5 s tous acceptés, inondation du RNG et de l'écran d'approbation | `t9_pairing_has_no_rate_limit_on_begin` échouait | `pairing::RateLimiter` (seau à jetons sur horloge injectée, code `px1.pair.rate_limited`, HTTP 429 + `retry_after_ms`), backpressure `InFlight` (64) sur le serveur | vert (`resilience.rs::backpressure_refuses_when_in_flight_is_saturated`) |

## Vérification après correction

Commande hors-ligne (Rust 1.99.0, vendor `/home/user/research/vendor`) :

```
export PATH=/home/user/rust-local/bin:$PATH LD_LIBRARY_PATH=/home/user/rust-local/lib:$LD_LIBRARY_PATH
cargo --config 'source.crates-io.replace-with="vendored-sources"' \
      --config 'source.vendored-sources.directory="/home/user/research/vendor"' \
      test --offline -p proxtrace-core -p proxtrace-server -p proxtrace-tunnel -p proxtrace-fleet
```

- `crates/core/tests/audit_findings.rs` : **5/5 verts**.
- `crates/core/src/audit.rs` : édition, suppression, réordonnancement, troncature, ancre falsifiée et tête externe tous détectés ; `audit-verify` valide un journal propre et refuse troncature + falsification.
- `crates/server/tests/resilience.rs` : rejeu après redémarrage refusé, dérive horloge bornée (`15 000..=30 000 ms`), idempotence + conflit 409, correlation `x-px-correlation-id` sur la wire, backpressure 429, **1 000 requêtes signées : p50 ≈ 9,2 ms, p95 ≈ 9,7 ms** en build debug.
- `crates/fleet/tests/fuzz_inprocess.rs` : 2 000 entrées déterministes × 4 cibles, 0 panique.
- `core::injection::tests` : **12/12 injections détectées, 0/8 bénins marqués** (voir `docs/PROMPT-INJECTION-CORPUS.md`).
- `crates/server/tests/chaos.rs` : 500 étapes de pairing avec sauts d'horloge, 0 panique, invariant « au plus un pending » préservé.

## Limites honnêtes

- Ces chiffres sont mesurés en build `dev` sur la machine de développement ; la CI en release sera plus rapide mais doit republier ses propres p50/p95.
- Le détecteur d'injection est heuristique et lexical (aucune couverture Unicode/homoglyphes/OCR) ; il ne remplace pas la frontière d'autorisation.
- Le bail de leader (`fleet::lease`) n'est pas un consensus ; une partition avec dérive d'horloge supérieure au TTL peut produire deux leaders.
- `crates/jarvis` n'est pas dans la zone autorisée : son `announce_when_resolvable` conserve sa copie locale du contrôle DNS ; le mécanisme généralisé `tunnel::health` est prêt mais non encore branché dans la gateway.
