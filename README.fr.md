# My Jarvis

**Un système d'exploitation personnel agentique, local d'abord, pour Windows.** Il lit vos fichiers, lance des
programmes, compile du code, pilote le bureau Windows par UI Automation, et écrit chaque action **avant** de
l'accomplir.

> **My Jarvis vit sur la machine, pas dans un onglet.** Tout est journalisé avant l'acte, chaque requête distante
> est signée en Ed25519, et rien ne s'exécute que vous n'ayez autorisé en lançant le programme.

[English README](README.md)

## Trois moments à montrer

1. **« Je parle, ça se fait »** — Maintenez une touche, dictez une tâche, et le **Compagnon** agit sur votre vrai
   bureau Windows (`Échap x2` pour l'arrêt d'urgence).
2. **« Mes agents ont travaillé pendant que je dormais »** — Le **Night Engine** propose des patchs dans des
   worktrees git isolés, lance les vérifications, et vous présente une revue guidée pas à pas. Il ne fusionne
   jamais seul dans la branche stable.
3. **« Ça coûte 0,007 $ »** — **TokenBrain** réduit les tokens dépensés par cache sémantique, compression du
   contexte UI et routage par bandit, avec cartes de session exportables en PNG.

## Démarrage rapide

Installateur Windows :

```powershell
irm https://raw.githubusercontent.com/MaxLananas/jarvis/main/scripts/install.ps1 | iex
```

Construire depuis les sources :

```bash
cd desktop
npm ci
npm run build
cd ..

cargo build --release -p my-jarvis        # application -> target/release/my-jarvis.exe
cargo build --release -p my-jarvis-cli    # CLI / tunnel -> target/release/my-jarvis-cli.exe
```

L'ordre compte : la fonctionnalité `custom-protocol` embarque `desktop/dist` dans l'exécutable, donc le frontend
d'abord.

Lancer les tests :

```bash
cargo test -p my-jarvis --lib
cargo test -p my-jarvis-cli
cargo test -p my-jarvis-core -p my-jarvis-server -p my-jarvis-harness
```

## Les trois niveaux de pouvoir

| niveau | ce que l'agent peut faire | comment l'obtenir |
|---|---|---|
| dossier | lire, écrire, chercher dans **un dossier** | ouvrir un dossier |
| compte | programmes, réseau, bureau, souris, clavier, capture | un tunnel avec le profil complet |
| administrateur | tout ce que le compte administrateur peut faire | lancer l'application en administrateur |

Le bouton **STOP** de la vue Agents coupe le tunnel, révoque le bail et arrête la commande en cours.

## Le tunnel en trois lignes

1. La fenêtre affiche une adresse et un code de douze caractères.
2. L'agent demande à entrer ; vous lisez le code à voix haute et il le prouve.
3. Chaque requête suivante est signée en Ed25519 et datée ; un nonce rejoué est refusé.

## Sécurité et garanties

- **Journal avant l'acte** : chaque action est écrite avant exécution ; un échec d'écriture bloque l'acte.
- **Aucune lecture silencieuse du presse-papiers** sous Windows par défaut (D-119).
- **Humain dans la boucle** : les actions destructrices demandent confirmation ; le Night Engine ne fusionne
  jamais automatiquement.
- **Protocole `px1` signé** : authentification Ed25519, bail court, révocation immédiate.
- **Clôture du dossier** : un chemin qui sort du dossier ouvert est refusé sous toutes ses écritures.
- **Secrets protégés** par DPAPI pour l'utilisateur Windows courant.

Voir [docs/SECURITY.md](docs/SECURITY.md), [docs/THREAT-MODEL.md](docs/THREAT-MODEL.md) et
[docs/PROTOCOL.md](docs/PROTOCOL.md).

## Carte du dépôt

| crate | rôle |
|---|---|
| `crates/jarvis` (`my-jarvis`) | application : coque Tauri, base SQLite, mémoire, notes, fournisseurs, Night Engine |
| `crates/app` (`my-jarvis-cli`) | ligne de commande, session tunnel, politique, approbations, mises à jour |
| `crates/core` | noyau sans plateforme : signature, sessions, clôture, politique, chaîne d'audit |
| `crates/server` | serveur HTTP et routage `/px1` |
| `crates/tunnel` | superviseur cloudflared et signatures de version |
| `crates/harness` | harnais autonome : outils, fournisseurs, planificateur, compétences, équipes, évaluations |
| `crates/fleet` | identité de nœud, découverte, routage, file hors ligne, pointeurs CRDT |
| `crates/platform` | seule crate autorisée à utiliser `unsafe` : Win32, objets job, contrôle du bureau |
| `crates/screen` | rendu terminal, une fonction pure par trame |
| `crates/tools` | un programme par outil approuvé (`px-find`, `px-edit`, `px-pwsh`, ...) |

## Où lire ensuite

| page | contenu |
|---|---|
| [VISION.md](VISION.md) | ce que le produit cherche à être, et ce qu'il refuse d'être |
| [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md) | les crates et leurs responsabilités |
| [docs/ADR-REBRAND.md](docs/ADR-REBRAND.md) | pourquoi le produit s'appelle My Jarvis, et ce qui reste compatible |
| [docs/STRATEGY-MY-JARVIS.md](docs/STRATEGY-MY-JARVIS.md) | différenciation, feuille de route et plan communautaire |
| [docs/TOOLS.md](docs/TOOLS.md) | les outils et ce qu'ils touchent |
| [docs/HOST-EXECUTION.md](docs/HOST-EXECUTION.md) | exécution hors dossier, bail et révocation |
| [docs/HARNESS.md](docs/HARNESS.md) | harnais d'agent autonome |
| [docs/VIRAL-REWORK.md](docs/VIRAL-REWORK.md) | les trois moments de démonstration et l'analyse de lancement |
| [docs/PROCESS-TESTS.md](docs/PROCESS-TESTS.md) | processus de vérification local |
| [docs/research/CARTE.md](docs/research/CARTE.md) | carte de recherche écosystème et sources |
| [CONTRIBUTING.md](CONTRIBUTING.md) | comment contribuer |

## Licences

MIT ou Apache-2.0, au choix. Voir [LICENSE-MIT](LICENSE-MIT) et [LICENSE-APACHE](LICENSE-APACHE).
