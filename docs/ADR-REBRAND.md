# ADR — Identité My Jarvis (renommage depuis Proxtrace)

- Statut : adopté
- Date : 2026-12-30
- Portée : workspace Rust, binaires, dossiers Python, workflows CI, documentation, identifiant Tauri

## Contexte

Le produit portait deux noms : « Proxtrace » pour l'identité technique (crates, binaires, dossiers de données,
documentation) et « Jarvis » pour l'interface. Cette dualité rendait le dépôt difficile à présenter et laissait
des noms de crates et de binaires qui ne correspondaient plus au produit.

## Décision

Le produit s'appelle **My Jarvis**. Le préfixe technique est appliqué partout :

| avant | après |
|---|---|
| crates `proxtrace-*` | `my-jarvis` (application), `my-jarvis-cli` (CLI/tunnel), `my-jarvis-core`, `-platform`, `-server`, `-tunnel`, `-fleet`, `-harness`, `-tools`, `-screen` |
| binaire `proxtrace.exe` | `my-jarvis-cli.exe` |
| binaire `proxtrace-jarvis.exe` | `my-jarvis.exe` |
| variable `PROXTRACE_*` | `MY_JARVIS_*` |
| dossier `%APPDATA%\proxtrace` | `%APPDATA%\my-jarvis` |
| dossier `~/.proxtrace` | `~/.my-jarvis` |
| identifiant Tauri `com.proxtrace.jarvis` | `com.maxlananas.myjarvis` |
| dépôt `goldggs/Proxtrace` | `MaxLananas/jarvis` |
| clients `proxtrace_*.py` | `my_jarvis_*.py` |
| icône de l'application (ancien préfixe de marque) | `assets/my-jarvis.ico` |
| spécification historique (ancien préfixe de marque) | `spec/MY-JARVIS-SPEC.md` |

## Ce qui reste volontairement stable

- **Le protocole filaire `px1`** : chemins `/px1/*`, en-têtes `x-px-*`, chaîne `px1sig-v1`, codes d'erreur
  `px1.*`. Changer ces noms casserait les agents déjà appairés, les journaux signés existants et tous les clients
  publiés, sans bénéfice produit. `px1` est désormais défini comme le nom du protocole, pas comme une marque.
- **Les binaires d'outils `px-*`** (`px-find`, `px-edit`, `px-run`, `px-pwsh`, `px-shot`, `px-pull`, `px-push`) :
  ce sont des noms de commandes du protocole, approuvés par empreinte dans les installations existantes.

## Préservation des données

Le renommage ne doit perdre aucune donnée existante :

1. **Dossier de données** — au premier démarrage, `%APPDATA%\proxtrace` est renommé en `%APPDATA%\my-jarvis`
   (idem pour `~/.proxtrace` → `~/.my-jarvis`). Si l'ancienne version tient encore la base ouverte, le renommage
   échoue proprement et l'ancien dossier reste utilisé en place : aucune copie partielle, aucun fork de données.
2. **Variables d'environnement** — `MY_JARVIS_APP_DIR`, `MY_JARVIS_HOME` et `MY_JARVIS_CLOUDFLARED` sont lues en
   premier ; les anciennes variables restent lues en repli.
3. **Aide cloudflared** — l'ancien chemin `%APPDATA%\proxtrace\helper` reste un candidat après le nouveau.
4. **Réglage `my-jarvis.repo`** — la nouvelle clé est lue en premier, l'ancienne clé `proxtrace.repo` sert de repli.
5. **Trousse d'outils et secrets** — inchangés ; les signatures Ed25519 et le format des journaux ne changent pas.

## Conséquences

- Les scripts externes qui invoquent `proxtrace` doivent utiliser `my-jarvis-cli` (CLI) ou `my-jarvis` (application).
- Les tests, workflows CI et la documentation utilisent les nouveaux noms de crates.
- Les manifestes de mise à jour signés avec l'ancien préfixe de domaine doivent être re-signés (la version et la
  clé de publication ne changent pas).
- Les références historiques dans `notes/DECISION-RECORD.md` sont conservées pour la traçabilité, avec le nouveau
  nom de dépôt.
