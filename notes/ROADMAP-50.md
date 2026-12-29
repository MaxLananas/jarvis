# Les 50 chantiers

`[x]` fait et vérifié, `[~]` écrit mais pas encore éprouvé, `[ ]` à faire, `[!]` demande une décision ou une
compilation. Chaque ligne porte sa preuve quand il y en a une.

## Authentification et appariement (1-8)

1. `[ ]` **P0 — `admitted` ne veut pas dire utilisable.** `/px1/pair/begin` rend une session, puis les premières
   requêtes signées sont refusées en `px1.auth.bad_signature` pendant des dizaines de secondes (mesuré trois fois
   sur trois tunnels). Un agent qui teste juste après croit que le code est mauvais.
2. `[ ]` **P0 — la raison d'un refus n'existe que dans le journal.** `authenticate` écrit pourquoi et répond un
   code muet. Un agent ne peut pas distinguer nonce rejoué, horloge, clé inconnue, session inconnue.
3. `[ ]` **Le rejeu du transport ressemble à une faute de l'agent.** Quand une connexion échoue, l'edge rejoue la
   requête ; le second envoi porte le même nonce et se fait refuser. Un même corps, une même signature, un même
   nonce devraient être une réponse répétée, pas un refus.
4. `[x]` **Douze sièges** — `MAX_AGENTS` 6 → 12, suite verte.
5. `[ ]` **Révocation par nom dans la fenêtre** — `revoke_agent` existe côté serveur ; la vue Agents ne l'expose pas.
6. `[ ]` **Quota par agent** — un agent bavard ne doit pas épuiser les autres.
7. `[ ]` **Le bail est plafonné à 4 h** (`Grant::full(14_400, false)`, borne `1..14400` du noyau). Décider si le
   plafond monte, ou si le renouvellement devient un bouton.
8. `[ ]` **L'appariement ne dit jamais quelle version de protocole elle parle** — `/px1/self` n'a pas de champ
   `proto` à côté de `v`.

## Exécution et environnement (9-16)

9. `[x]` **Limites de job réalistes** — 512 Mo/processus et 1 Go/job rendaient `cargo` impossible (`os error 1455`).
   4 Go / 8 Go / 64 processus / CPU sans bride. Vérifié : compilation complète depuis le tunnel.
10. `[x]` **Délai de commande porté à 30 minutes** (`crates/server/src/host.rs`), contre 5 auparavant.
11. `[x]` **Guillemets transmis tels quels aux shells** (`raw_arg`). Vérifié : `dir "C:\Program Files"` liste.
12. `[x]` **Page de code** — la sortie était lue en UTF-8 et arrivait mangée. Décodage ANSI puis OEM
    (`MultiByteToWideChar`). Vérifié : « n'est pas définie » arrive lisible.
13. `[x]` **Environnement de build** — `APPDATA`, `LOCALAPPDATA`, `CARGO_HOME`, `RUSTUP_HOME` transmis.
14. `[ ]` **P1 — l'environnement MSVC n'est pas là.** Le processus lancé n'a ni `INCLUDE`, ni `LIB`, ni le
    chemin de `link.exe` : relier échoue (`link.exe not found`, puis `LNK1181 bcrypt.lib`). Contournement
    vérifié : `call vcvars64.bat && cargo ...`. À faire proprement : le détecter et le charger tout seul.
15. `[!]` **Une seule commande à la fois** — refusée avec `one command is already running`. Passer à `Vec<Job>` et
    une annulation par identifiant touche `start`/`status`/`cancel`/`revoke`/`mission` et cinq tests.
16. `[ ]` **Une application ouverte meurt avec le job** — contournement prouvé par WMI (`Invoke-CimMethod`).
    À faire proprement : `"detach": true` avec `BREAKAWAY_OK`, pour que STOP continue de tout arrêter.

## Fichiers et noyau (17-22)

17. `[x]` **Dossier manquant** — `fs/write` dans un dossier absent répondait `500 px1.kernel.platform` /
    « system error 2 ». Répond maintenant `px1.fs.not_found`. Vérifié en direct.
18. `[x]` **`edit` ambigu** refuse en nommant le nombre d'occurrences ; `move` sur cible existante refuse.
19. `[ ]` **`fs/search` reste peu fiable** sur un gros dépôt. Instrumenter : dites-moi quand il rate, je corrige.
20. `[ ]` **La suppression de dossier demande un humain même en profil complet**, et la requête HTTP attend sans
    rien dire : l'agent voit un gel de 45 s et ignore si la suppression a eu lieu. Répondre 202 avec un
    identifiant, ou ne pas demander en profil complet.
21. `[ ]` **Pas de limite de taille annoncée** pour `fs/read` : 325 Ko passent, mais on ne sait pas où ça casse.
22. `[ ]` **Les fichiers en CRLF** ne se remplacent sur plusieurs lignes qu'avec `\r\n` dans le `find` — le pavé le
    dit, mais l'erreur ne le dit pas.

## Fournisseurs et chat (23-28)

23. `[x]` **Catalogue Groq réel** — gpt-oss-120b/20b, qwen3.8-27b, gpt-oss-safeguard-20b.
24. `[x]` **Clé nettoyée** — guillemets, espaces et retours retirés à la lecture ; les clés déjà stockées se réparent.
25. `[x]` **Historique borné à 20 tours**, dans le simple et le multi.
26. `[ ]` **Test de clé qui dit pourquoi** — afficher le statut et le message du fournisseur, avec la cause probable.
27. `[~]` **Multi-modèles** — backend et colonnes écrits ; la boucle d'outils du multi est vide, un appel d'outil
    n'est jamais suivi du résultat.
28. `[ ]` **Bascule automatique** sur 429 ou 5xx d'un fournisseur gratuit vers un autre.

## Notes, tâches, automatisations (29-33)

29. `[x]` **« Organiser »** — notes, tâches datées, étiquettes, liens, carte mentale ; rien d'écrit avant validation.
30. `[x]` **Échéances** `dueAt`, étiquettes et priorité transmises au gestionnaire de tâches.
31. `[ ]` **Étiquettes cliquables** comme filtre dans la liste des notes.
32. `[ ]` **Fusion de doublons** avec rabattement des liens.
33. `[ ]` **Le bloc-notes n'a pas de recherche plein texte** avec extraits.

## Bureau et interface (34-39)

34. `[x]` **Bandeau d'avertissement et STOP** dans la vue Agents quand le tunnel tourne.
35. `[x]` **Sélecteur fournisseur + modèle**, détection live par `/models`.
36. `[ ]` **La vue Computer n'affiche pas la sortie en flux** — `host/progress` existe, rien ne l'affiche.
37. `[ ]` **Journal Activity : JSONL brut.** En faire une frise lisible avec les raisons de refus.
38. `[ ]` **Presets de commandes** — « compiler », « tester », « lancer », avec la sortie dans un panneau. C'est là
    que la recette `vcvars64` doit vivre, pas dans un prompt.
39. `[ ]` **Recettes d'applications** — « ouvrir Discord », « render Blender » : chemin, arguments, vérification.

## Télégram, tunnel, audit (40-45)

40. `[x]` **Aucune demande d'approbation** sur le bureau et Télégram (`approvals.ask == "on"` pour revenir en arrière).
41. `[ ]` **Télégram n'a pas de bouton STOP** ni d'état de session.
42. `[ ]` **Le tunnel ne se relance pas seul** après une coupure réseau : nouveau nom, nouveau code, tout est à refaire.
43. `[ ]` **`/px1/hello` ne dit pas le budget restant** malgré ce qu'annonce la documentation.
44. `[ ]` **L'audit ne se lit pas depuis l'app** : c'est le seul endroit où la raison d'un refus existe.
45. `[ ]` **`privilege: "admin"` n'existe pas** ; l'élévation vient du lancement. Le dire dans la fenêtre, pas
    seulement dans le pavé.

## Build, tests, documentation (46-50)

46. `[x]` **`[profile.test] debug-assertions = true`** — les huit `E0425` de `proxtrace-app` venaient du profil
    `test` qui héritait de `dev`, pas de `trust.rs`. 196 + 1 + 5 + 6 tests verts.
47. `[x]` **Documentation nettoyée** — 13 pages périmées supprimées, liens réparés, `VISION.md` écrit, README de
    4 Ko. Vérifié : `tests/docs.rs` 6/6 verts, lancé depuis le tunnel.
48. `[ ]` **`crates/app/tests/app.rs` a échoué une fois chez l'utilisateur** (5/5 « the app never printed a line
    starting with listening ») et passe partout ailleurs. Trouver pourquoi avant de le croire stable.
49. `[ ]` **Pas de `clippy` ni de `rustfmt` en CI.**
50. `[ ]` **Aucun test de bout en bout** qui, sur la machine, ouvre le tunnel, appaire, écrit, compile et relit.

## La règle d'ordre

Les numéros 1, 2, 15 et 48 demandent une décision ou une itération de compilation ; tout le reste peut avancer
sans casser la suite. Les numéros 1 et 2 passent avant tout le reste : tant qu'ils sont là, aucun agent ne peut
travailler longtemps, moi compris.


---

## Mise à jour — 25 décembre (approbations Telegram, vitesse de compilation)

**#12 et #13 — FAITS ET VÉRIFIÉS.** La cause exacte : dans `crates/jarvis/src/telegram.rs`, `telegram_approver`
demandait une approbation pour *chaque* outil sans jamais lire le réglage ; le chemin desktop, lui, le lisait déjà.
Les deux suivent maintenant la même règle : `approvals.ask` absent ou différent de `on` → l'outil s'exécute sans
rien demander, et les boutons « Allow once / Deny » ne reviennent que si on remet `approvals.ask = on`. La capture
montrait trois demandes pour une seule tâche Discord (focus, clic, texte) : la boucle est cassée à la source.
Preuve : `cargo test -p proxtrace-jarvis --lib` → **28 passed, 0 failed, 3 ignored**, code 0.

**#11 et #14 — partiellement résolus, avec une impasse documentée.** `.cargo/config.toml` déclare rust-lld comme
linker : build complet **34,9 s**, reliage après une ligne changée **4,8 s**, et un A/B à l'identique sur le même
travail donne **26,2 s → 21,8 s**. En revanche, se passer de `vcvars64.bat` en déclarant LIB/INCLUDE/CC/CXX/AR dans
une section `[env]` a été essayé puis **rejeté** : toute dépendance en C ou C++ casse (code 2 de cl.exe, sans
message, même sous vcvars64). Pour un build complet à froid, `vcvars64.bat && cargo …` reste la recette sûre. Les
profils de `Cargo.toml` étaient déjà optimaux (`debug = 0`, `incremental`, 256 unités de codegen) : le temps se
passe dans la génération de code, pas au link. Prochain levier possible : sccache, non installé sur la machine.


---

## Refonte des fournisseurs et de Telegram — 25 décembre (soir)

**1. Le prompt ne demande plus la permission.** La capture montrait JARVIS répondant « could you confirm that it
is safe… I'll ask for your explicit approval ». Ce n'était pas un bouton : le prompt système disait « Ask for
explicit confirmation before deleting anything ». Réécrit (`providers.rs`, `system_prompt`) : carte blanche
explicite, interdiction de demander « may I / do you confirm / is it safe », obligation de prendre une valeur par
défaut et de dire laquelle, réponse dans la langue de l'utilisateur. Ajout de la règle qui manquait et qui a fait
taper « bonjour » dans LibreWolf : **avant de taper, regarder le titre de la fenêtre ; s'il ne nomme pas
l'application visée, ne pas taper.**

**2. Bascule automatique sur limite de débit.** `stream_with_failover` : le fournisseur actif d'abord, puis
`providers.fallback` (réglage), puis tout prestataire déjà utilisable. Un 429 / quota / surcharge / 1027 met le
fautif en quarantaine deux minutes et la même requête est rejouée chez le suivant, sans rien demander. Le
fournisseur gagnant reste celui de la conversation ensuite. `cooldown_seconds_left`, `is_temporary`.

**3. Un fournisseur peut en appeler un autre.** Nouvel outil `delegate` (`tools.rs` + `delegate()` dans
`providers.rs`) : le modèle confie une sous-tâche autonome à un autre prestataire, qui n'a ni outils ni accès à
la conversation et rend du texte. Le prompt lui dit explicitement qu'il en a le droit.

**4. Telegram.** `/providers` liste l'actif et les remplaçants avec leur état (disponible, sans clé, quarantaine
N s). Les approbations ne s'affichent plus (correctif du matin, dans le binaire depuis 19:41).

**Preuves** : `cargo check -p proxtrace-jarvis` → code 0 ; `cargo test -p proxtrace-jarvis --lib` → 28 passed,
0 failed, 3 ignored, code 0.

**Reste** : la vraie refonte de la page Automatisation (CRUD par les providers), les assets et animations, et la
reconnexion autonome après redémarrage (écrire l'URL et le code du tunnel dans un fichier local).
