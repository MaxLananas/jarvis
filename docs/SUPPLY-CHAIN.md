# Chaîne d'approvisionnement et reproductibilité (tranche g)

## Politique vérifiable en CI

`.github/workflows/security.yml` exécute à chaque PR :

1. `scripts/scan-secrets.py` : aucune clé privée, token GitHub/AWS ni `PX1_AUTHORITY_SEED` littéral dans les fichiers suivis (les fixtures de test et détecteurs sont explicitement exemptés).
2. `scripts/check-licenses.py` : `THIRD_PARTY_SOURCES.md` doit documenter chaque source étudiée avec une licence de la liste autorisée ; MPL-2.0/GPL/AGPL ne sont jamais copiés.
3. `cargo audit --deny warnings` sur `Cargo.lock` et `cargo deny check advisories bans licenses sources` selon `deny.toml`.
4. `scripts/sbom.py` : SBOM CycloneDX 1.5 généré depuis `Cargo.lock`, publié en artefact de CI.

Toutes les actions GitHub sont épinglées à un SHA de commit, comme dans `ci.yml`.

## Releases signées (minisign)

`scripts/sign-release.sh <artifact>...` signe et revérifie chaque artefact avec `minisign` (Ed25519, licence ISC — libre). La clé secrète reste hors du dépôt (`MINISIGN_SECRET_KEY` en secret CI ou sur la machine du mainteneur) ; la clé publique est publiée avec la release pour vérification :

```
minisign -Vm jarvis-setup.exe -P <clé-publique>
```

`release.yml` conserve volontairement son flux existant : la machine CI **ne signe pas** et `cargo run --example sign_manifest` produit `latest.json` hors-ligne avec la clé de release, que `my-jarvis update` vérifie avant de télécharger l'exécutable. `scripts/sign-release.sh` est un complément libre optionnel pour signer aussi les artefacts externes avec minisign ; il n'introduit aucun secret dans le dépôt ni ne modifie le flux de release actuel (limite connue : la clé minisign doit être publiée manuellement avec la release).

## Reproductibilité

- `rust-toolchain.toml` épingle la version du compilateur ; `Cargo.lock` épingle toutes les dépendances.
- Le profil `release` désactive LTO (`lto = false`) pour des builds rapides mais **non bit-pour-bit reproductibles entre machines** : `SOURCE_DATE_EPOCH`, le chemin absolu de compilation et la version de `rustc` peuvent modifier l'artefact ; les notes de release doivent publier les empreintes SHA-256 réelles calculées sur l'artefact signé.
- Les dépendances sont vendées hors dépôt sous `/home/user/research/vendor` pour les tests hors-ligne ; la CI résout via crates.io avec `cargo audit`.
