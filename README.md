# Proxtrace Jarvis

**Un assistant qui vit sur la machine, pas dans un onglet.** Il lit les fichiers, lance les programmes, compile
le logiciel, bouge la souris, et écrit chacun de ses actes avant de le commettre.

La vision est dans [VISION.md](VISION.md). Les cinquante chantiers en cours sont dans
[notes/ROADMAP-50.md](notes/ROADMAP-50.md).

## Ce que c'est

Un programme Windows en Rust (interface Tauri 2 + React) qui ouvre un poste de travail à un agent : une fenêtre,
un carnet de notes, un gestionnaire de tâches, un chat multi-fournisseurs, et un tunnel qui permet à un agent
extérieur de travailler sur cette machine.

Rien n'est simulé : quand Jarvis dit qu'il a compilé, un `cargo` a tourné et la sortie est dans le journal.

## Les trois niveaux de pouvoir

| niveau | ce que l'agent peut faire | comment on l'obtient |
|---|---|---|
| dossier | lire, écrire, supprimer, chercher dans **un dossier** | ouvrir un dossier |
| compte | exécuter des programmes, le réseau, l'environnement, le bureau, la souris, le clavier | un tunnel avec le profil complet |
| administrateur | tout ce que le compte administrateur peut faire | lancer l'application en administrateur |

Le niveau « compte » s'obtient en démarrant un tunnel : l'application construit alors une politique qui autorise
les huit capacités et prend un bail de quatre heures, renouvelable en relançant le tunnel. Le bouton **STOP** de la
vue Agents coupe le tunnel, révoque le bail et arrête la commande en cours.

## Le tunnel en trois lignes

1. La fenêtre affiche une adresse et un code de douze caractères.
2. L'agent demande à entrer ; vous lisez le code à voix haute, il le prouve.
3. Chaque requête suivante est signée en Ed25519 et datée ; un nonce rejoué est refusé.

Le code ne traverse jamais le réseau, change à chaque démarrage, et n'admet personne d'autre que la clé qui a
demandé.

## Le chat

- sélecteur de fournisseur et de modèle, avec détection de la liste réelle du fournisseur ;
- **mode multi** : plusieurs fournisseurs interrogés en parallèle sur la même question, réponses côte à côte ;
- historique borné à vingt tours, pour que la mémoire ne coûte pas plus cher que la question.

## Les notes

Collez un bloc en vrac, cliquez **Organiser** : le fournisseur choisi rend des notes nettoyées, des tâches
datées, des étiquettes et les liens entre les sujets, avec une carte mentale. **Rien n'est écrit avant que vous
ayez relu et validé.**

## Construire

```bat
cd desktop
npm run build
cd ..

cargo build --release -p proxtrace-jarvis
cargo test  -p proxtrace-jarvis --lib
cargo test  -p proxtrace-server
```

L'ordre compte : la fonctionnalité `custom-protocol` embarque `desktop/dist` dans l'exécutable, donc le frontend
d'abord. Le binaire produit est `target\release\proxtrace-jarvis.exe`.

## Ce que le programme promet, et ce qu'il ne promet pas

Il promet : un journal écrit avant l'acte, un refus qui porte les mots de la personne, un bail qui expire, une
révocation immédiate, et aucun pouvoir que vous n'ayez donné en démarrant le programme.

Il ne promet pas : l'absence de trace, l'invulnérabilité, ni une autonomie permanente — il n'existe que quand la
session est ouverte.

## Où lire quoi

| page | ce qu'elle contient |
|---|---|
| [VISION.md](VISION.md) | ce que le produit cherche à être, et ce qu'il refuse d'être |
| [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md) | les crates et ce dont chacun répond |
| [docs/PROTOCOL.md](docs/PROTOCOL.md) | le fil, les en-têtes, les codes de refus |
| [docs/JAIL.md](docs/JAIL.md) | comment un chemin qui sort du dossier est refusé |
| [docs/TOOLS.md](docs/TOOLS.md) | les outils et ce qu'ils touchent |
| [docs/HOST-EXECUTION.md](docs/HOST-EXECUTION.md) | exécution hors dossier, bail et révocation |
| [docs/SECURITY.md](docs/SECURITY.md) | le modèle de menace, dit franchement |
| [docs/PRIVACY.md](docs/PRIVACY.md) | ce qui est écrit, et où |
| [docs/TRUST.md](docs/TRUST.md) | ce qui tourne, en cinq lignes |
| [notes/ROADMAP-50.md](notes/ROADMAP-50.md) | les cinquante chantiers, avec leur état |
| [notes/OPEN-ISSUES.md](notes/OPEN-ISSUES.md) | les défauts connus, un par un |

## Licences

MIT ou Apache-2.0, au choix. Voir [LICENSE-MIT](LICENSE-MIT) et [LICENSE-APACHE](LICENSE-APACHE).
