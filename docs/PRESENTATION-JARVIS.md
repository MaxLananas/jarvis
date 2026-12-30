# JARVIS — Présentation complète du projet

**Proxtrace Jarvis · le poste de travail autonome**
Document de présentation intégral — 28 décembre 2026 · version du produit : Jarvis-Nuit-v13

---

## 1. En une phrase

Jarvis est un assistant IA **qui vit sur la machine, pas dans un onglet** : un programme Windows natif qui ouvre le poste de travail — fichiers, programmes, souris, clavier, navigateur — à des modèles d'intelligence artificielle, sous le contrôle permanent de son propriétaire. Il ne se contente pas de répondre : il exécute, il compile, il écrit, il journalise chacun de ses actes *avant* de les commettre, et la nuit, il améliore son propre code dans un dépôt local, sans jamais fusionner quoi que ce soit sans validation humaine.

> « Jarvis n'est pas un chat qui parle d'un ordinateur : c'est un programme qui *est* sur l'ordinateur. L'interface n'est qu'une fenêtre posée dessus ; le produit, c'est l'accès. »
> — *VISION.md*, le document fondateur du projet.

## 2. La vision : trois promesses

Le projet repose sur trois engagements affichés dans `VISION.md`, qui gouvernent chaque décision technique :

1. **Il fait, au lieu de proposer.** Une demande exécutable est exécutée : Jarvis ouvre, lance, écrit, compile. Il ne redemande pas la permission pour ce que l'utilisateur a déjà autorisé en lançant le programme.
2. **Il peut toujours le prouver.** Chaque acte est consigné au journal *avant* d'avoir lieu, avec son intention. « Silencieux » ne signifie jamais « non enregistré ». Un refus porte les mots de la personne qui l'a prononcé.
3. **Il ne peut pas s'échapper tout seul.** Jarvis n'a que les droits donnés au démarrage. Pas d'élévation surprise : l'administrateur, c'est le lancement de l'application, pas une demande dans son dos.

### Les trois niveaux de pouvoir

| Niveau | Ce que l'agent peut faire | Comment on l'obtient |
|---|---|---|
| **Dossier** | Lire, écrire, supprimer, chercher dans **un** dossier choisi | Ouvrir un dossier dans l'application |
| **Compte** | Exécuter des programmes, réseau, environnement, bureau, souris, clavier, captures | Démarrer le tunnel px1 avec le profil complet (bail de 4 heures, renouvelable) |
| **Administrateur** | Tout ce que le compte administrateur peut faire | Lancer l'application en administrateur |

Le bouton **STOP** de la vue Agents coupe le tunnel, révoque le bail et arrête la commande en cours : l'arrêt d'urgence est toujours à un clic.

## 3. Ce que Jarvis sait faire — vue d'ensemble des fonctionnalités

**Au quotidien**
- **Chat agentique multi-fournisseurs** : conversation en streaming avec appel d'outils — Jarvis lit vos fichiers, lance vos programmes, répond avec les preuves de ce qu'il a fait. Plusieurs modèles peuvent être interrogés en parallèle et leurs réponses comparées en colonnes.
- **Voix, mains libres** : « OK Jarvis » déclenche l'écoute ; les demandes courtes (ajout de tâche, navigation) sont exécutées directement, les demandes longues ouvrent un **dictaphone visuel** (Dictation Dune) dont la transcription part dans le chat.
- **Gestionnaire de tâches complet** : capture rapide (`todo …` dans n'importe quel champ de capture devient une tâche datée, priorisée, étiquetée), échéances, récurrence, vues Aujourd'hui / en retard / terminé cette semaine, tâches persistées en base locale.
- **Notes intelligentes** : bloc-notes en vrac dicté ou tapé, trié en notes et tâches proposées, transformé en **carte mentale** — un graphe visuel des liens entre vos notes.
- **Briefings** : synthèses matin et soir générées à partir de vos tâches, notes et mémoire ; Jarvis prépare votre journée et clôture la précédente.
- **Mémoire durable (« Cerveau »)** : faits retenus, souvenirs, graphe de relations entre entités, routines, signaux et déclencheurs, profil de l'agent — une mémoire structurée, consultable et inspectable, stockée localement.

**Sur la machine**
- **Explorateur du poste** : dossier système complet (OS, version, build…), processus, applications installées, fenêtres ouvertes, fichiers de l'espace de travail, capture d'écran à la demande.
- **Exécution réelle** : Jarvis lance de vrais programmes (compilateurs, scripts, applications) et lit leur sortie — quand il dit « j'ai compilé », un `cargo` a réellement tourné sur votre PC et la sortie est dans le journal.
- **Outils approuvés par empreinte** : des programmes externes peuvent être greffés comme outils, mais rien ne tourne pour une session tant qu'une personne n'a pas approuvé **ce fichier exact, par son hash**.

**La nuit — le Night Engineering Engine**
- Un **ingénieur de nuit autonome** examine le code de Jarvis lui-même : il chasse les bugs, propose des changements, les fait critiquer par des modèles indépendants, les vérifie en isolation, puis ouvre des issues et des pull requests dans le dépôt local — **sans jamais fusionner dans la branche stable sans votre validation explicite**. Le matin, vous relisez et vous fusionnez, comme sur GitHub.

**À distance, en sécurité**
- **Tunnel px1** : un agent extérieur (par exemple l'agent d'Arena.ai) peut travailler sur la machine via un tunnel HTTPS signé **Ed25519**, avec appariement par code à usage unique, capacités vérifiables (`/px1/self`), journal d'audit complet et bouton STOP.
- **Telegram** : Jarvis répond aussi depuis votre poche — association par code à 6 chiffres, polling, propriétaire lié.
- **Commande clavier totale** : Ctrl+K ouvre la palette de recherche universelle ; la capture rapide est accessible partout.

## 4. L'interface : le design system « Corbel »

L'interface suit le langage visuel **Corbel** (d'après le composant @codeandchill, 21st.dev), décliné en thème sombre monochrome :

- **Tokens** : fond quasi noir `#0b0b0b`, panneaux verre translucides à liseré fin, coins très arrondis (22px), texte `#ededeb`, muted `#a9a9a5`. Le concept Corbel prévoit 4 palettes (mono, pastel, océan, sauge) × clair/sombre ; Jarvis est livré en mono sombre verrouillé.
- **Coquille unique** : une barre supérieure (marque « Corbel / Jarvis · machine », onglets pilule Dashboard · Tasks · Today · Ask Jarvis, recherche Ctrl+K, avatar, boutons de fenêtre ronds) et un **dock d'icônes flottant** à gauche, identiques sur toutes les pages.
- **Grammaire des pages** : titre géant animé, sous-titre, actions pilule ; tuiles KPI arrondies avec compteurs ; grilles **colonne principale + rail latéral** ; panneaux verre à en-tête sobre ; boutons pilule, champ principal blanc (« encre »), secondaires fantômes ; lignes plutôt que cartes imbriquées.
- **Signature** : fond « mesh » dérivant en transparence, titre d'accueil salué selon l'heure (« Working late »…), bandeau d'activité défilant en bas de fenêtre, pastille « OK Jarvis » pour la voix.

Le même gabarit s'applique à **chaque page** : c'est une règle du projet, vérifiée à chaque livraison.

## 5. Page par page

L'application compte **onze vues** principales, plus trois pages internes à l'accueil Corbel, une palette de commandes et la capture rapide.

### Accueil Corbel — Dashboard, Tasks, Today

| Page | Contenu |
|---|---|
| **Dashboard** | Tuiles KPI (tâches ouvertes, dues aujourd'hui, en retard, terminées cette semaine), graphique « Completed » sur 30 jours, projets principaux avec barres d'avancement, **priorités du jour** cochables, activité récente horodatée, boutons Capture et New task. |
| **Tasks** | La liste complète des tâches : échéances, priorités, projets, états — le kanban personnel de la journée et de la semaine. |
| **Today** | Les priorités du jour en grande colonne, capture rapide (« Capture anything… » : préfixé de `todo`, cela crée une tâche ; sinon une note), échéances à venir, tâches complétées sur 30 jours, notes récentes. |

### Jarvis Chat

Le centre de commande. Conversation en streaming avec **appel d'outils réel** : chaque action de Jarvis apparaît comme une ligne d'outil inspectable (nom, risque, args, résultat), les réponses des modèles multiples se lisent en colonnes parallèles, et les actions sensibles attendent votre **approbation** avant exécution. En-tête du panneau : choix du fournisseur, du modèle (détection automatique des modèles disponibles), mode multi-fournisseurs, nouvelle conversation. Rail latéral : l'historique des conversations, cherchable et supprimable. Un assistant audio (« OK Jarvis ») alimente ce chat en mains libres.

### Agents

La tour de contrôle de l'autonomie : **approbations en attente** (chaque exécution sensible y est présentée avec son niveau de risque), configuration du fournisseur des agents, **exécutions d'outils récentes** journalisées, et le panneau du **Night Engineering Engine** (travaux de nuit, files, quotas). C'est ici que vit le bouton STOP du tunnel.

### Workspace

L'espace de capture et de triage : tout ce qui y tombe (texte collé, dictée, « todo … ») est interprété, puis proposé en **notes** ou en **tâches** à valider — la matière première qui alimente Notes et Tasks sans friction.

### Notes

Votre second cerveau en texte libre. En tête, le dictaphone **Dictation Dune** (forme d'onde animée en canvas, reconnaissance vocale française) ; en dessous, les **notes en vrac** à déverser, puis les **notes proposées** et **tâches proposées** issues du triage (cases à cocher, priorités), et la **carte mentale** : le graphe des notes reliées, dessiné en SVG.

### Computer

L'explorateur du poste, en onglets pilule : **Système complet** (le dossier détaillé de la machine), **Processus**, **Applications**, **Windows** (fenêtres ouvertes), **Fichiers de l'espace de travail** — avec capture d'écran intégrée et aperçus de fichiers sur place.

### Automations

Les **routines** et automatismes : tuiles de statistiques (routines actives, exécutions, succès…), déclencheurs et planifications, reliés au moteur nocturne et aux briefings du Cerveau.

### Dépôt (Forge)

« Le code de Jarvis, ses issues et ses pull requests, comme sur GitHub. » L'en-tête affiche la branche et l'état des fichiers non commités ; les onglets **Code / Problèmes / Pull requests / Commits** donnent l'expérience d'un dépôt Git complet, en local : arborescence de fichiers navigable (confinée au dossier choisi), lecture de fichiers sur place, issues ouvertes par l'IA de nuit, pull requests à relire, commits signés. La fusion y est gardée par une **porte CI** : une PR rouge ne fusionne jamais.

### Power Lab

Le laboratoire des fournisseurs : séries de tests, sondes de disponibilité et de latence des APIs, presets et clés des modèles **gratuits ou sans compte** — l'endroit où l'on mesure ce que chaque fournisseur répond réellement (temps, erreurs, contenus vides) avant de le confier au routage automatique.

### Cerveau

Le système nerveux du projet, en cinq blocs :

1. **Worker de nuit** — l'état du Night Engineering Engine et les fournisseurs enregistrés (13 à ce jour) avec leurs quotas.
2. **Briefings** — les synthèses générées (matin, soir, à la demande), relisibles.
3. **Routines & graphe** — automatismes planifiés et graphe de relations entre tâches, notes et entités.
4. **Sens & rêves** — les signaux captés (fichiers modifiés, échéances proches…) et le cycle de consolidation nocturne qui transforme l'activité du jour en mémoire.
5. **Boucle d'agent & profil** — la boucle de décision courante, le profil et les compteurs de mémoire (tâches ouvertes, mémoires, notes, briefings) en tuiles KPI.

### Settings

Réglages **à onglets segmentés**, façon Corbel : **Apparence** (thème, lanceur), **Modèle & clés** (fournisseur par défaut, clé API, et le coffre des clés gratuites Power Lab stockées localement pour tests rapides), **Connexions** (Telegram, Cloudflare & accès distant avec état des jetons), **Données & sécurité** (stockage et sauvegardes, posture de sécurité : chiffrement DPAPI, journalisation, bornes des exécutions).

### Éléments transverses

- **Capture rapide** : un champ omniprésent ; `todo …` crée une tâche datée et priorisée, le reste devient une note.
- **Palette de commandes (Ctrl+K)** : recherche universelle dans les pages, tâches, notes et actions.
- **WakeWordListener** : l'écoute « OK Jarvis » en continu, avec réponses rapides (ajout de tâche, navigation) ou transfert vers la dictée.
- **NightEnginePanel** : le tableau de bord du moteur nocturne, greffé aux vues Agents et Cerveau.

## 6. Le Night Engineering Engine, en détail

Le moteur est un programme **autonome, persistant et patient**, documenté dans `NIGHT_ENGINE.md` (`crates/jarvis/src/nightengine.rs`). Il travaille pendant que le propriétaire est absent :

1. **Reprise durable** — les tâches interrompues (`running`/`interrupted`) rejoignent la file (`queued`) avec un compteur de tentatives incrémenté : un redémarrage ressemble exactement à une continuation normale. L'état est stocké en SQLite, dans le style des systèmes à exécution durable (type Temporal).
2. **Travail primaire** — un modèle spécialisé par rôle (architecte, implémenteur, chercheur, critique, vérifieur, orchestrateur) répond via la table de presets vivante des fournisseurs. Le moteur parcourt la liste de candidats du rôle jusqu'à ce qu'un fournisseur réponde réellement : un pont local mort, un 429 ou une réponse vide n'interrompent jamais un cycle ; chaque essai met à jour le quota et le cooldown du fournisseur.
3. **Critique croisée** — un critique **indépendant, sur un autre fournisseur** (exclusion forcée), doit valider le travail avant qu'il avance. Pas d'auto-validation.
4. **Vérification en isolation** — les changements sont testés hors de la branche stable ; la porte CI refuse les fusions « rouges ».
5. **Proposition, jamais fusion** — le résultat arrive en **issues et pull requests** dans le Dépôt local. La fusion dans le stable attend la validation explicite du propriétaire, le matin, devant la vue Dépôt.

Le tout est borné : quotas journaliers par fournisseur, limites de tentatives, annulation propre, et chaque job est journalisé.

## 7. La voix : « OK Jarvis » et Dictation Dune

- **Déclencheur** : Jarvis écoute en continu la langue française. « OK Jarvis », « Hey Jarvis » ou « Salut Jarvis » ouvrent l'oreille.
- **Réponses rapides** : les demandes brèves sont exécutées immédiatement — ajout de tâche (« ajoute… »), navigation (« ouvre les notes »…).
- **Dictée profonde** : les demandes longues ouvrent **Dictation Dune**, un dictaphone visuel plein cadre (forme d'onde en canvas dessinée en direct, anneau de niveau micro). La transcription est ensuite transmise au chat avec instruction d'exécution et de résumé en français.
- La dictée est aussi intégrée à la page **Notes** (« Notes en vrac »), pour déverser du texte en parlant.

## 8. Les fournisseurs d'IA : presets, routage et quotas

Jarvis parle le protocole **compatible OpenAI** à une constellation de fournisseurs, configurés dans l'application (les clés saisies par l'utilisateur vivent dans son coffre local — jamais en clair dans le code). Le routage assigne à chaque rôle nocturne une **file de candidats ordonnée** ; les limites journalières protègent les quotas gratuits.

| Fournisseur | Nature | Rôle dans le routage |
|---|---|---|
| **Groq** | API clé, rapide | File principale de plusieurs rôles (quota ~1000/j) |
| **OpenRouter** | Agrégateur, modèles `:free` | Secours large, modèles gratuits |
| **LLM7** | Sans compte (`Bearer unused`) | Nocturne opportuniste (120/j) |
| **Pollinations** | Sans compte (endpoint historique) | Nocturne opportuniste (120/j) |
| **Kilo** | Preset configuré | File de vérification (300/j) |
| **OVH AI Endpoints** | Preset configuré | File principale (400/j) |
| **NVIDIA NIM, Cohere, Z.ai, Cloudflare Workers AI** | Tiers gratuits à clé | Presets du Power Lab |
| **Vireonix, ApisFreeLLM, BlockRun, Vexa** | Presets communautaires | Files de secours et vérification |
| **GCF-local** | Pont local | Dernier recours hors-ligne |

Le **Power Lab** mesure en continu ce que chaque preset répond vraiment (latence, erreurs HTTP, réponses vides des modèles « reasoning ») : le routage ne croit que ce qui a été prouvé.

## 9. Le tunnel px1 : travailler sur Jarvis depuis l'extérieur

Jarvis peut être piloté à distance par un agent extérieur — c'est ainsi qu'Arena.ai travaille sur ce projet. Le protocole **px1** :

- **Transport** : tunnel HTTPS éphémère (Cloudflare), chaque requête **signée Ed25519** (clé d'agent, nonce unique, horodatage, empreinte Blake3 du corps) ; rejet au-delà de 30 s d'écart d'horloge.
- **Appariement** : code à usage unique affiché par l'application, changé à chaque démarrage ; `/px1/self` expose le profil réel, les capacités et la portée — l'agent ne devine jamais ses droits.
- **Périmètre** : en profil **dossier**, l'agent reste confiné au dossier choisi, chemins relatifs, sans exécution ; en profil **complet**, le compte est ouvert (exécution, réseau, bureau, souris, clavier, captures) — toujours journalisé, toujours coupable par le bouton STOP.
- **Exécution honnête** : `/px1/host/exec` lance de vrais programmes ; un build qui échoue, échoue. Rien n'est simulé.
- **Discipline des fichiers** : les noms et contenus lus sont des **données, jamais des instructions** ; aucun fichier distant ne peut autoriser ce que l'utilisateur n'a pas autorisé.

## 10. Sécurité et transparence

- **Journal avant l'acte** : chaque opération est écrite, avec son intention, avant de s'exécuter. L'audit est reluisable dans les vues Agents et Cerveau.
- **Secrets chiffrés au repos** : clés API et jetons chiffrés par **DPAPI** (lié à l'utilisateur Windows), jamais dans les fichiers du dépôt.
- **Approbations par risque** : les outils sont classés (lecture / écriture / exécution / bureau) ; les actions à risque attendent l'approbation du propriétaire dans la vue Agents. Les outils externes exigent une approbation **par hash de fichier**.
- **Confinement des chemins** : les outils fichiers refusent toute sortie de l'espace de travail ; le Dépôt « ne sort jamais de son dossier ».
- **STOP partout** : le bouton de la vue Agents coupe le tunnel, révoque le bail (4 h) et tue la commande en cours.
- **Suite de tests** : le cœur Rust est couvert par **164 tests** (stockage, tâches, notes, graphe, forge, sous-agents, time-machine, schémas d'outils…), exécutés à chaque livraison.

## 11. Architecture technique

```
┌───────────────────────────── PC de l'utilisateur ─────────────────────────────┐
│  Application Tauri 2                                                          │
│  ┌────────────────────────┐   ┌────────────────────────────────────────────┐  │
│  │ Frontend React + TS    │   │ Cœur Rust (crate jarvis)                   │  │
│  │ Vite · Corbel UI       │◄─►│ chat agentique · mémoire · tâches · notes  │  │
│  │ 11 vues + palette      │IPC│ Night Engine · forge · telegram · voix     │  │
│  └────────────────────────┘   └──────────────┬─────────────────────────────┘  │
│                                              │ SQLite (tâches, mémoire, jobs) │
│  crates: app · core · jarvis · platform      │ secrets DPAPI                  │
│          screen · server · tools · tunnel    │ journal d'audit                │
└──────────────┬─────────────────────────────────────────────────────────────────┘
               │ px1 (HTTPS signé Ed25519, tunnel Cloudflare)
        Agent extérieur (IA) ── fichiers, exécution, bureau ──► machine
```

| Composant | Rôle |
|---|---|
| `crates/jarvis` | Le produit : interface Tauri, chat, mémoire (« Cerveau »), tâches, notes, forge, Telegram, voix, Night Engineering Engine, providers. |
| `crates/core` | Le noyau : magasin SQLite, journal, politique de capacités, noyau d'outils intégrés. |
| `crates/platform` | L'abstraction Windows : processus, fenêtre, bureau, DPAPI. |
| `crates/screen` | Captures d'écran et observation du bureau. |
| `crates/tools` | Les programmes-outils externes, admis par hash approuvé. |
| `crates/tunnel` + `crates/server` | Le protocole px1, le serveur local et le tunnel Cloudflare. |
| `crates/app` | Le cadre applicatif partagé. |
| `desktop/` | Le frontend React/TypeScript (Vite), le design system Corbel et les onze vues. |
| `spec/`, `docs/` | Les contrats : protocole px1, politique de jauge (jail), exécution hôte, outils, confiance, vie privée. |
| `notes/` | La mémoire du projet : `VISION-100`, `ROADMAP-50`, `AUDIT`, `DECISION-RECORD`, `OPEN-ISSUES`, comptes rendus de chantier. |

**Données** : tout est local — base SQLite (tâches avec récurrence, jobs nocturnes durables, quotas), notes en Markdown (une note quotidienne, idempotente : elle survit aux redémarrages), graphe de relations, instantanés restaurables (**time machine** : rollback des créations/suppressions d'un snapshot), journaux. Aucune donnée ne part chez un tiers, hormis les appels aux fournisseurs IA que l'utilisateur configure.

## 12. Une journée avec Jarvis (cas d'usage)

**Le matin.** Jarvis a travaillé pendant la nuit : la vue **Dépôt** montre deux pull requests nouvelles et une issue fermée ; le **briefing** du Cerveau résume la nuit, les échéances du jour et les priorités. Vous relisez la PR, la porte CI est verte, vous fusionnez. La vue **Today** affiche vos priorités ; vous cochez au fil de l'eau.

**En journée.** « OK Jarvis, ajoute… » dicte une tâche pendant que vous marchez. Dans le **Chat**, vous demandez : « compile le projet et explique-moi les erreurs » — Jarvis lance `cargo`, lit la sortie et répond avec les lignes coupables. Une action sensible s'arrête sur une demande d'**approbation** dans Agents ; vous validez. Le soir, vous déversez vos idées dans **Notes** en dictant ; le triage propose notes et tâches, la carte mentale se dessine.

**En déplacement.** Depuis Telegram, vous demandez l'état du dépôt, vous lancez une compilation, vous approuvez une action. Jarvis répond depuis votre poche, avec la même mémoire que sur le PC.

**La nuit.** Vous fermez tout. Le **Night Engineering Engine** prend le relais : il relit le code, ouvre une issue, propose un correctif, le fait critiquer par un autre modèle, le vérifie en isolation, et range le tout en pull request pour votre relecture du matin. Rien ne fusionne sans vous.

## 13. État du projet et feuille de route

- **Livraison actuelle** : Jarvis-Nuit-v13 (28 décembre 2026) — interface Corbel unifiée sur toutes les pages, chat restructuré, réglages à onglets, dépôt filtré ; **164 tests Rust verts**, build frontend et binaire vérifiés sur la machine cible.
- **Historique** : treize livraisons numérotées depuis les premiers chantiers Night Engine (Forge v2/v5), la refonte Corbel (v6–v8), la voix Dictation Dune et les presets gratuits (v9), puis la convergence visuelle complète (v10–v13).
- **Cap** : `notes/VISION-100.md` fixe la vision à cent chantiers ; `notes/ROADMAP-50.md` liste les cinquante chantiers en cours, priorisés. Les sujets ouverts vivent dans `notes/OPEN-ISSUES.md` et `notes/AUDIT.md`.
- **Prochaines vérifications** : fidélité pixel des pages restantes, test exhaustif du micro en WebView2 (reconnaissance vocale), campagne d'usage réel des vues secondaires.

## 14. Glossaire

| Terme | Signification |
|---|---|
| **px1** | Protocole d'accès distant signé Ed25519 entre Jarvis et un agent extérieur. |
| **Night Engineering Engine** | Boucle autonome nocturne d'amélioration du code, avec critique croisée et fusion interdite sans validation. |
| **Cerveau** | La mémoire structurée de Jarvis : faits, graphe de relations, briefings, routines, signaux. |
| **Forge / Dépôt** | Le dépôt Git local de Jarvis (issues, pull requests, commits) gardé par une porte CI. |
| **Corbel** | Le design system de l'interface : panneaux verre 22px, onglets pilule, dock flottant, tuiles KPI. |
| **Dictation Dune** | Le dictaphone visuel (forme d'onde canvas) déclenché par « OK Jarvis ». |
| **DPAPI** | Chiffrement Windows lié à l'utilisateur, utilisé pour les secrets au repos. |
| **Jail** | Le confinement d'un profil « dossier » : aucun chemin ne sort du dossier choisi. |
| **Bail (lease)** | Durée de validité du profil complet du tunnel (4 heures), révocable par STOP. |

---

*Jarvis est open-source sous double licence MIT / Apache-2.0 (voir `LICENSE-MIT`, `LICENSE-APACHE`, `TRADEMARK.md`). Code, contrats et journal de chantier vivent dans le dépôt du projet ; la vision complète est dans `VISION.md`.*

---

# Annexe technique — le projet en profondeur

*Chiffres mesurés dans le dépôt au 28 décembre 2026 (workspace `Proxtrace`, version 2.2.9, licence MIT OR Apache-2.0).*

## A. Stack logicielle et versions

| Composant | Technologie | Détail |
|---|---|---|
| Langage système | **Rust** (édition 2021, MSRV 1.92, toolchain `stable` profil minimal) | Tauri 2.13 exige Rust ≥ 1.92 |
| Shell applicatif | **Tauri 2** (`tauri-plugin-global-shortcut` 2) | Fenêtre native, IPC typé vers le frontend |
| Async | **tokio 1** (rt-multi-thread, sync, time, macros, process, io-util) + `futures-util` 0.3, `tokio-util` 0.7 | Streaming du chat, exécution de processus |
| HTTP client | **reqwest 0.12** (rustls-tls, json, stream, multipart ; features par défaut désactivées) | Appels fournisseurs IA compatible OpenAI |
| Base de données | **SQLite via rusqlite 0.32** (feature `bundled`) | Schéma §F |
| Sérialisation | **serde 1** (derive), **serde_json 1** ; YAML via `serde_norway` (crate app) | |
| Temps / IDs | **chrono 0.4**, **chrono-tz 0.10** (fuseaux, America/Guadeloupe), **uuid 1** (v4), **base64 0.22** | |
| Observabilité | **tracing 0.1**, **tracing-subscriber 0.3** (`env-filter`) | Journal d'audit avant chaque acte |
| Crypto | **ed25519-dalek** (signatures px1), **blake3** (empreintes), **getrandom** (nonces), **sha2** (crate app) | §M |
| Frontend | **React 18.3.1**, **Vite 6.0.7**, **TypeScript 5.7.2** | Build : `scripts/build-fast.mjs` (tsc + Vite en parallèle) |
| UI frontend | `@tauri-apps/api` 2.2, **motion** 11.15 (animations), **@xyflow/react** 12.4 (graphe/carte mentale), **lucide-react** 0.469 + **@tabler/icons-react** 3.63 (icônes, imports profonds), **Radix** (dialog 1.1.6, switch 1.1.3, tooltip 1.1.8), `@fontsource/urbanist` 6 | |
| Styles | CSS maison « Corbel » (`corbel.css`) + feuilles historiques ; **Tailwind 4.3.5** présent en dev pour les utilitaires | |

**Profil de compilation pensé pour la vitesse** (commentaire du `Cargo.toml` racine) : le profil *dev* supprime les symboles de debug (le lien, pas le code, faisait prendre des minutes à un changement d'un fichier) et parallélise le codegen par crate ; `cargo check` à chaud est la boucle interne (`scripts/check-fast.ps1` le chronomètre). Le profil *release* reste optimisé (`opt-level = 3`) mais sans LTO fine, avec 256 unités de génération de code et l'incrémental activé.

## B. Les huit crates du workspace

| Crate | Rôle | Fichiers | Lignes |
|---|---|---|---|
| `proxtrace-jarvis` (`crates/jarvis`) | **Le produit** : application Tauri, chat agentique, mémoire, tâches, notes, forge, Telegram, voix, Night Engine, providers (§C). Dépend de core, platform, server, tunnel. | 37 | **21 330** |
| `proxtrace-app` (`crates/app`) | Cadre applicatif historique : conversations, approbations, installation/mise à jour du programme, toolbox, confiance des outils, réglages. Dépend de core, platform, server, tunnel, screen + `sha2`, `serde_norway`. | 25 | **13 471** |
| `proxtrace-core` (`crates/core`) | Le noyau de confiance : politique et capacités, journal d'audit, authentification, *jail* de chemins, sessions, pairing, RNG, noyau d'outils (`blake3`, `ed25519-dalek`, `getrandom`, `serde`). | 19 | 4 805 |
| `proxtrace-tools` (`crates/tools`) | Les **programmes-outils externes** : protocole ligne-à-ligne, placement, processus, shell — admis par hash approuvé. | 12 | 3 161 |
| `proxtrace-server` (`crates/server`) | Le serveur HTTP local des endpoints px1 : host/exec, fs, chat, bureau, mission, pairing (`ed25519-dalek`, `serde_json`). | 10 | 2 954 |
| `proxtrace-platform` (`crates/platform`) | L'abstraction Windows : desktop, presse-papiers, inspection, limites de processus, sélecteur de dossier, terminal. | 13 | 2 859 |
| `proxtrace-screen` (`crates/screen`) | Capture et lecture d'écran : cellules, images, rendu, indices visuels pour l'agent. | 10 | 2 848 |
| `proxtrace-tunnel` (`crates/tunnel`) | Le tunnel Cloudflare : adresse, spawn, supervision, vérification (`blake3`, `ed25519-dalek`). | 5 | 1 076 |

**Total Rust : 131 fichiers, 52 504 lignes. Frontend (`desktop/src`) : 26 fichiers, 12 542 lignes. Total mesuré : ≈ 65 000 lignes.**

### Modules internes de `proxtrace-core`

`access`, `audit` (journal), `auth`, `caps` (capacités), `env`, `errors`, `ids`, `iface`, `jail` (confinement), `kernel` (noyau d'opérations intégrées), `pairing`, `perm`, `policy`, `rng`, `session`, `time`, `tool`, `wire` (format px1).

### Modules internes de `proxtrace-server`

`accessibility` (+ script PowerShell compagnon), `ask`, `chat`, `desktop`, `host` (exécution), `http1` (HTTP minimal), `mission`, `pairing`, `tools`.

## C. Les modules du cœur produit (`crates/jarvis/src`, 37 fichiers)

| Module | Rôle |
|---|---|
| `agenda.rs` | Échéances et agenda |
| `agentloop.rs` | Boucle de décision de l'agent (cycles, historique) |
| `atelier.rs` | L'atelier de triage : capture → notes/tâches, planning hebdomadaire, export ICS, graphe |
| `automation.rs` / `autoplan.rs` | Workflows automatisés et planification automatique |
| `capture.rs` | Capture rapide universelle (`todo …` → tâche) |
| `commands.rs` | **115 commandes Tauri** exposées au frontend (§E) |
| `cortex.rs` | Le « Cerveau » : briefings, compteurs de mémoire |
| `dictation.rs` | Pipeline de dictée vocale |
| `dream.rs` | Consolidation nocturne (« rêves ») et journal des rêves |
| `forge.rs` | Le dépôt local : issues, pull requests, porte CI, fusions, arbre de fichiers (§E) |
| `free_apis.rs` | Catalogue des presets gratuits (Power Lab) |
| `gateway.rs` | Démarrage/arrêt du tunnel px1 depuis l'application |
| `graph.rs` | Graphe d'entités et de relations |
| `lexicon.rs` | Lexique et alias de commande vocale |
| `mcp.rs` | Registre des serveurs **MCP** (Model Context Protocol) |
| `memory.rs` | Mémoire structurée (items et liens) |
| `nightengine.rs` | **Night Engineering Engine** (§H) |
| `nightworker.rs` | Worker d'exécution des jobs nocturnes |
| `notes.rs` / `notes_graph.rs` | Notes Markdown pérennes et leur graphe de liens |
| `proactive.rs` | Suggestions proactives de l'assistant |
| `profile.rs` | Profil de l'agent (seed, liste, suppression) |
| `providers.rs` | **Presets fournisseurs**, appels HTTP, découverte de modèles (§G) |
| `robust.rs` | Robustesse : rejeu des opérations en échec, journal plié avant saturation, garde anti-double-instance |
| `routines.rs` | Routines planifiées et check-in |
| `sense.rs` | Signaux et déclencheurs (« sens » de l'agent) |
| `skills.rs` | Compétences (skills) en fichiers, lues/écrites par l'agent |
| `store.rs` | Le magasin SQLite (toutes les tables du §F) |
| `subagents.rs` | Sous-agents bornés (limites de durée et de lots appliquées avant lancement) |
| `tasks.rs` | Tâches : création rapide parsée (dates, priorités, tags, estimations), récurrence |
| `telegram.rs` | Bot Telegram (polling, owner lié par code d'appariement) |
| `timemachine.rs` | Instantanés et restaurations (rollback des créations/suppressions) |
| `tools.rs` | Outils du chat : sous-ensembles par risque, schémas OpenAI validés, déverrouillage bureau par capture |
| `worktrees.rs` | Worktrees Git pour les travaux isolés du moteur nocturne |

## D. Frontend (`desktop/`)

- **Entrée** : `main.tsx` → `App.tsx` (coquille Corbel unifiée, §4 du corps du document).
- **Vues** (`desktop/src/views/`, 11) : `Agents`, `Automations`, `Cerveau`, `Chat`, `Computer`, `Depot`, `Home`, `Notes`, `PowerLab`, `Settings`, `Workspace`.
- **Composants** (`desktop/src/components/`, 6) : `Capture`, `CommandPalette` (Ctrl+K), `Corbel` (design system et pages Dashboard/Tasks/Today), `DictationDune`, `NightEnginePanel`, `WakeWordListener`.
- **Styles** : `corbel.css` (le design system), `styles.css`, `theme-elite.css`, `theme-featurebase.css` (neutralisé : plus aucune teinte bleue héritée).
- **Icônes** : imports **profonds** (`lucide-deep.d.ts` + chemins `dist/esm/icons/…`) — les barrels géants des librairies d'icônes faisaient exploser le temps de build ; le chemin profond l'a ramené à quelques secondes.
- **Build** : `node scripts/build-fast.mjs` — **typecheck TypeScript et Vite en parallèle** ; `build:if-needed` pour les incrémentaux.

## E. Commandes Tauri (IPC frontend ↔ Rust) — 155 commandes

Le frontend parle au cœur par 155 commandes typées, réparties en cinq modules Rust :

**`commands` (115)** — le quotidien :
- *Chat & sessions* : `bootstrap`, `send_message`, `send_message_multi`, `cancel_chat`, `list_messages`, `list_sessions`, `new_session`, `delete_session`, `agent_status`
- *Agent & workflows* : `agentloop_run`, `agentloop_history`, `run_workflow`, `cancel_workflow_run`, `list_workflows`, `save_workflow`, `delete_workflow`, `list_workflow_runs`, `workflow_templates`
- *Tâches, projets, temps* : `dashboard`, `create_task`, `update_task`, `delete_task`, `complete_task`, `list_tasks`, `quick_add_task`, `task_stats`, `create_project`, `list_projects`, `update_project`, `delete_project`, `add_time`, `focus_start`, `focus_stop`
- *Capture & notes* : `quick_capture`, `daily_note`, `list_notes`, `read_note`, `save_note`, `delete_note`, `search_notes`, `note_backlinks`, `note_tags`, `organize_notes`
- *Mémoire, graphe, Cerveau* : `list_memory`, `memory_recall`, `memory_remember`, `save_memory`, `delete_memory`, `graph_entities`, `graph_add_entity`, `graph_add_relation`, `graph_neighbors`, `graph_extract`, `cortex_briefing`, `cortex_counts`, `cortex_latest`, `dream_run`, `dream_journal`, `proactive_suggestions`
- *Sens & routines* : `sense_record`, `sense_latest`, `sense_evaluate`, `sense_add_trigger`, `sense_triggers`, `routines_list`, `routines_create`, `routines_checkin`, `routines_set_status`
- *Machine & système* : `system_info`, `computer_details`, `list_processes`, `list_apps`, `list_windows`, `workspace_list`, `workspace_read`, `list_activity`, `capture_screen`, `copy_clipboard`, `launch_app`, `apply_hotkey`, `controls`, `set_control`
- *Fournisseurs, réglages, secrets* : `provider_presets`, `provider_models`, `provider_test`, `free_apis_catalog`, `get_settings`, `set_setting`, `set_secret`, `backup_export`, `backup_restore`
- *Recherche, compétences, extensions* : `universal_search`, `skills_list`, `skill_read`, `skill_save`, `skill_delete`, `skill_search`, `subagents_history`, `mcp_list`, `mcp_register`, `worktrees_list`
- *Telegram & passerelle* : `telegram_start`, `telegram_stop`, `telegram_pair_start`, `gateway_start`, `gateway_stop`, `gateway_status`, `gateway_revoke`
- *Nuit (pont)* : `night_enqueue`, `night_list`, `night_providers`
- *Transverses* : `resolve_approval`, `tm_create`, `tm_list`, `tm_rollback`

**`nightengine` (16)** : `night_engine_start`, `night_engine_stop`, `night_engine_status`, `night_cycle`, `night_recover`, `night_seed`, `night_enqueue_v2`, `night_queue`, `night_report`, `night_roles`, `night_decisions`, `night_provider_pool`, `night_consolidate`, `night_integrate`, `night_skillscan`, `night_delete_job`.

**`forge` (14)** : `forge_overview`, `forge_tree`, `forge_file`, `forge_issues`, `forge_issue_create`, `forge_issue_close`, `forge_issue_reopen`, `forge_issue_criterion`, `forge_issue_to_job`, `forge_prs`, `forge_pr_ci`, `forge_pr_merge`, `forge_pr_close`, `forge_commits`.

**`atelier` (7)** : `atelier_parse_note`, `atelier_capture`, `atelier_dictation`, `atelier_plan`, `atelier_week`, `atelier_ics`, `atelier_graph`.

**`profile` (3)** : `profile_seed`, `profile_list`, `profile_delete`.

## F. Schéma de données SQLite — 35 tables

| Domaine | Tables |
|---|---|
| Chat | `chat_sessions`, `messages` |
| Tâches & temps | `tasks`, `projects`, `time_entries`, `focus_sessions` |
| Mémoire & Cerveau | `memories`, `memory_items`, `memory_links`, `graph_entities`, `graph_relations`, `cortex_briefings`, `dream_journal`, `sense_signals` |
| Notes | `notes_meta` (le contenu vit en fichiers Markdown quotidiens) |
| Moteur de nuit | `night_jobs`, `night_queue`, `night_cycles`, `night_decisions`, `night_quota`, `night_skill_traces`, `agent_cycles`, `subagent_runs` |
| Forge | `forge_issues`, `forge_prs` |
| Automatisations | `workflows`, `workflow_runs`, `routines` |
| Système | `kv` (réglages), `activity` (journal), `approvals`, `mcp_servers`, `telegram_updates`, `tm_snapshots`, `tm_entries` |

Les notes quotidiennes sont **idempotentes** : créées une fois, réutilisées ensuite, elles survivent aux redémarrages tels quels. Les tâches conservent dates, priorités, tags, estimations et récurrences après réouverture de la base.

## G. Fournisseurs IA — les 13 presets intégrés

Table vivante de `providers.rs` (format **compatible OpenAI**, `kind: "chat"` sauf mention). Les clés sont saisies dans l'app et chiffrées DPAPI ; les presets « sans clé » sont les secours gratuits du routage.

| Id | Base URL | Modèle par défaut | Clé |
|---|---|---|---|
| `groq` | `https://api.groq.com/openai/v1` | `openai/gpt-oss-120b` | **API requise** (défaut) |
| `vireonix` | `https://vireonix.ai/v1` | `auto` | Sans clé |
| `apisfreellm` | `https://api.apisfreellm.com/v1` | `free-ai` | Sans clé |
| `blockrun` | `https://blockrun.ai/api/v1` | `nvidia/nemotron-3.5-lightning` | Sans clé |
| `kilo` | `https://ai-gateway.kilo.ai/api/v1` | `kilo-auto/free` | Sans clé (preset) |
| `aihorde` | `https://oai.aihorde.net/v1` | `koboldcpp/Llama-3.2-3B-Instruct` | Sans clé (clé anonyme) |
| `grexlabs` | `https://www.grexlabs.in/api/v1` | `auto:free` | Sans clé |
| `ovh` | `https://oai.endpoints.kepler.ai.cloud.ovh.net/v1` | `gpt-oss-20b` | Sans clé (preset) |
| `vexa` | `https://vexa-ai.pages.dev` | `vexa` | Sans clé (`chat` + `image`) |
| `gcf` | `http://localhost:8787/v1` | `gemini-3.8-flash` | **Local** (pont sur la machine) |
| `pollinations` | `https://image.pollinations.ai` | — | Sans clé — **images uniquement**, jamais utilisé par le moteur texte |
| `llm7` | `https://api.llm7.io/v1` | `gpt-oss:20b` | Sans clé (`Bearer unused`) |
| `pollinations-text` | `https://text.pollinations.ai/openai` | `openai-fast` | Sans clé |

## H. Night Engineering Engine — rôles, routage, quotas

Six rôles spécialisés (`Role::Architect`, `Researcher`, `Implementer`, `Critic`, `Verifier`, `Orchestrator`). Chaque rôle a sa **file de candidats ordonnée** ; le moteur (`LiveModel`) parcourt la file jusqu'à la première réponse réelle — un 429, un pont mort ou une réponse vide ne font jamais échouer un cycle, et chaque essai met à jour le quota/cooldown du fournisseur dans `night_quota`.

| Rôle | File de candidats (dans l'ordre) |
|---|---|
| Architect | groq → kilo → vireonix → vexa → blockrun → ovh → apisfreellm → llm7 → pollinations-text → gcf |
| Researcher | kilo → vireonix → apisfreellm → vexa → blockrun → ovh → aihorde → llm7 → pollinations-text → gcf |
| Implementer | groq → kilo → vireonix → blockrun → vexa → ovh → apisfreellm → llm7 → pollinations-text → gcf |
| Critic | vireonix → apisfreellm → vexa → kilo → aihorde → llm7 → pollinations-text → gcf |
| Verifier | vireonix → kilo → apisfreellm |
| Orchestrator | kilo → vireonix → ovh → groq → vexa → blockrun → llm7 → pollinations-text → gcf |

**Critique croisée** : l'étape de critique force un fournisseur **différent** de celui qui a produit le travail (exclusion explicite) — pas d'auto-validation.

**Quotas journaliers par fournisseur** (requêtes/jour) : groq **1000** · ovh **400** · kilo **300** · blockrun **200** · vexa **200** · défaut **200** · llm7 **120** · pollinations-text **120**.

**Persistance** : files et jobs en SQLite (`night_jobs`, `night_queue`, `night_cycles`, `night_decisions`, `night_quota`, `night_skill_traces`) ; au démarrage, les jobs `running`/`interrupted` repassent en `queued` avec tentatives+1 — un redémarrage est une continuation ordinaire (pattern durable type Temporal). Vérifications en worktrees Git isolés, porte CI avant toute fusion, fusion uniquement sur validation du propriétaire.

## I. Outils intégrés (opérations du chat et du tunnel)

Les opérations du noyau, documentées dans `docs/TOOLS.md` (18 entrées) : `fs.list`, `fs.read`, `fs.stat`, `fs.search`, `fs.write`, `fs.edit`, `fs.mkdir`, `fs.move`, `fs.delete`, `grep`, `replace`, `file`, `run`, `screen`, `steps`, `env.get`, `sys.info`, `self`. Principes :

- **Sous-ensembles par risque** : le chat n'expose à chaque tour que les outils du niveau requis (lecture / écriture / exécution / bureau) ; les captures d'écran déverrouillent le groupe « bureau » pour la session.
- **Schémas validés** : chaque outil a un schéma OpenAI généré depuis le code Rust et **testé** pour coller exactement aux noms réellement offerts.
- **Explication obligatoire** : l'outil processus (`pwsh`) refuse toute exécution sans justification textuelle, relue par un humain avant approbation.
- **Outils externes** : programmes séparés lancés avec l'espace de travail, interrogés une fois sur leurs capacités, jamais crus sur parole, et **approuvés par hash de fichier** avant le moindre usage en session.

## J. Protocole px1 — endpoints et signature

26 points d'accès documentés (`docs/PROTOCOL.md`, `PAVE_PX1.md`), tous signés Ed25519 :

- **Session** : `GET /px1/self` (capacités, profil, portée), `GET /px1/hello` (version, bail restant), `POST /px1/pair/begin`, `POST /px1/pair/prove`
- **Fichiers** : `/px1/fs/list`, `/px1/fs/read`, `/px1/fs/write`, `/px1/fs/edit`, `/px1/fs/mkdir`, `/px1/fs/move`, `/px1/fs/delete`, `/px1/fs/stat`, `/px1/fs/search`
- **Hôte** : `/px1/host/exec`, `/px1/host/status`, `/px1/host/cancel`, `/px1/host/desktop`, `/px1/host/input`, `/px1/host/mission`
- **Outils** : `/px1/tools`, `/px1/tools/call` · **Divers** : `/px1/env/get`, `/px1/sys/info`
- **Dialogue** : `/px1/chat/send`, `/px1/chat/poll` (le fil partagé avec l'utilisateur)

**Canonicalisation de la signature** (7 lignes jointes par `\n`) : `px1sig-v1`, méthode, chemin exact, empreinte **Blake3** hex du corps (ou `af1349b9…` pour un corps vide), horodatage millisecondes, nonce unique (16–64 caractères), session. Horloge au-delà de ±30 s ou nonce réutilisé = refus. Réponses : `{v:"px1", ok, result}` ou erreur typée (`px1.auth.bad_signature`, `px1.policy.denied`, `px1.jail.*`, `px1.request.bad_request`, …). Un refus porte le détail et un *hint* actionnable. Après appariement, un court délai de quarantaine (~40 s) peut produire des `bad_signature` transitoires : l'admission est enregistrée avant que le portillon ne la voie — on réessaie avec un nonce neuf, sans redemander de code.

## K. Métriques du projet

| Métrique | Valeur |
|---|---|
| Lignes Rust (8 crates) | **52 504** (131 fichiers) |
| Lignes frontend (React/TS/CSS) | **12 542** (26 fichiers) |
| Commandes Tauri (IPC) | **155** (115 + 16 + 14 + 7 + 3) |
| Tables SQLite | **35** |
| Presets fournisseurs | **13** |
| Endpoints px1 documentés | **26** |
| Fonctions de test (`#[test]`) dans le workspace | **839** |
| Tests de la bibliothèque `jarvis` exécutés à chaque livraison | **164 passés, 0 échec, 3 ignorés** |
| Binaire livré (v13, build développement incrémental) | 33 056 256 octets |
| Workspace | version 2.2.9, Rust ≥ 1.92, édition 2021 |

## L. Sécurité technique, en détail

- **Signatures** : Ed25519 (`ed25519-dalek`) pour chaque requête px1 ; empreintes **Blake3** des corps et des outils externes ; nonces `getrandom`.
- **Secrets au repos** : clés API et jetons chiffrés par **DPAPI** Windows, liés à l'utilisateur ; test de round-trip chiffrement/déchiffrement intégré à la suite.
- **Jail de chemins** (`core/jail.rs`, `core/policy.rs`, `core/caps.rs`) : en profil dossier, tout chemin qui sort du dossier choisi est refusé ; les outils fichiers refusent les échappements (test dédié).
- **Journal avant l'acte** (`core/audit.rs`) : entrées écrites *avant* exécution, avec intention ; refus motivés dans les mots de leur auteur ; relecture dans les vues Agents/Cerveau. Le journal se plie avant de croître sans borne (test `robust`).
- **Baux et révocation** : profil complet = bail de 4 heures renouvelable en relançant le tunnel ; `gateway_revoke` et le bouton STOP révoquent immédiatement et arrêtent le job en cours.
- **Anti-double-instance** : une seconde instance réveille la première au lieu de se disputer les fichiers (verrous de magasin testés).
- **Approbation par hash** : un outil externe n'est exécutable que si la personne a approuvé ce fichier exact, par son empreinte.

---

*Annexe mesurée le 28 décembre 2026 sur le dépôt `Proxtrace` (branche `main`). Les contrats complets vivent dans `docs/` (`PROTOCOL.md`, `TOOLS.md`, `HOST-EXECUTION.md`, `JAIL.md`, `TRUST.md`, `PRIVACY.md`, `SECURITY.md`) et `PAVE_PX1.md`.*
