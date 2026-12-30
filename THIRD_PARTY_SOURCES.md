# Sources tierces, licences et attribution (ÉTAPE 1)

Toutes les recherches ont été clonées **hors du dépôt** dans `/home/user/research/libs`. Chaque `LICENSE` a été lue avant toute décision. Aucun code source copié-collé : les idées basse-couche ont été réimplémentées proprement et sobrement dans les zones autorisées (`crates/core`, `crates/server`, `crates/tunnel`, `crates/fleet`), avec la crypto exclusivement déléguée à `ed25519-dalek`, `blake3` et `getrandom` (déjà dans le lock). Les crates vendues dans `/home/user/research/vendor` conservent leurs en-têtes et licences d'origine (MIT / Apache-2.0 / BSD / ISC / Unicode-3.0 / Zlib).

| Source | Licence lue | Idée étudiée | Décision et usage dans JARVIS |
| --- | --- | --- | --- |
| n0-computer/iroh | Apache-2.0, MIT | Identité de nœud, connexions pair-à-pair authentifiées, relay fallback | Idée d'identité stable par clé : `fleet::identity` dérive `NodeId = blake3(public)` ; pas de copie de la pile QUIC |
| libp2p/rust-libp2p | MIT | Protocoles modulaires, arbitrage de transports, découverte | `tunnel::transport::plan` (priorité + repli webhook) et `fleet::discovery` (beacon + manuel), réimplémentés sans stack réseau |
| databendlabs/openraft | Apache-2.0, MIT | Élection et journal répliqué | **Non retenu** : trop lourd pour la flotte cible ; `fleet::lease` utilise un simple bail signé avec termes (limite split-brain documentée) |
| y-crdt/yrs | MIT | CRDT pour état distribué | `fleet::crdt` : LWW-Element-Set signé par nœud pour pointeurs de tâches (hashes uniquement, jamais de secrets en clair) |
| automerge/automerge-rs | MIT | Fusion convergente d'opérations | Propriétés de convergence testées dans `fleet::crdt` (ordre indifférent, idempotence) ; implémentation propre |
| mcginty/snow | Apache-2.0, MIT | Noise Protocol, handshake authentifié | Utilisé comme référence conceptuelle pour la liaison identité↔signature (`fleet::identity::sign_frame`) ; aucun handshake réimplémenté |
| rustls/rustls | Apache-2.0, ISC, MIT | TLS strict, vérification de certificats, refus fail-closed | Inspire le refus fail-closed de l'horloge et du nonce (`core::auth`) ; TLS reste délégué au système/CF tunnel |
| tailscale/tailscale | BSD-3-Clause | Détection de tailnet, nom stable, contrôle d'accès | `tunnel::transport::detect_tailnet` (indices d'environnement + binaire `tailscale`), sans dépendance au daemon |
| headscale | BSD-3-Clause | Serveur de coordination auto-hébergé | Même détection `HEADSCALE_HOST` ; aucune copie de code |
| syncthing/syncthing | MPL-2.0 | File hors-ligne, synchronisation de pairs | **MPL-2.0 : aucun code copié** ; l'idée store-and-forward est réimplémentée proprement dans `fleet::queue` (idempotence par id, refus de secrets) |
| rustsec/rustsec (cargo-audit) | Apache-2.0 OR MIT (déclaré dans les manifests ; pas de LICENSE à la racine) | Base d'avis et audit du lock | Intégré en CI via `cargo audit` (voir `deny.toml` et `.github/workflows/security.yml`) |
| EmbarkStudios/cargo-deny | Apache-2.0, MIT | Politique de licences, bannissements, sources | `deny.toml` + CI `cargo deny check`, `scripts/check-licenses.py` |
| sigstore/cosign | Apache-2.0 | Signature de releases et vérification | Inspire la signature de releases par `minisign` (libre) documentée dans `docs/SUPPLY-CHAIN.md` ; pas de code copié |
| open-telemetry/opentelemetry-rust | Apache-2.0 | Corrélation traces/requêtes, spans | `core::observe` produit des spans JSON compatibles OTLP sans dépendance SDK ; feature d'export optionnelle future |

## Traçabilité des adaptions

- `docs/THREAT-MODEL.md` : menaces et parades, dont les sources ci-dessus éclairent les designs.
- `crates/core/src/injection.rs` : détecteur maison (heuristiques auditable, aucune copie de corpus tiers).
- `crates/fleet/src/discovery.rs` : `ponytail: PX1MDNS1 sur un seul TXT, pas de DNS-SD complet ; à lever si découverte multi-services ou IPv6-only requise`.
- Les clones de recherche restent sous `/home/user/research/libs` et ne sont pas versionnés ; `Cargo.lock` et les crates vendues conservent leurs métadonnées de licence d'origine.
