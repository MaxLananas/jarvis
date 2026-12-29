# JARVIS — 100 chantiers titanesques

Pas cent petites tâches. Cent chantiers qui changent la nature de la machine : ce qu'elle sait survivre,
se rappeler, orchestrer, piloter, garantir, et se réparer. Chaque entrée dit **ce que ça débloque** et
**le premier pas**, pour qu'aucune ne reste un mot.

Ordre de lecture recommandé : I (survie), IX (auto-amélioration), IV (pouvoir) — c'est ce trio qui fait
passer JARVIS de « assistant qu'on relance » à « système qu'on ne peut plus arrêter ».

---

## I. SURVIE ET CONTINUITÉ — « il ne meurt jamais »

1. **Le démon persistant.** Un service Windows qui élève JARVIS au rang de système : il démarre avant la
   session, redémarre le processus après un crash, un gel ou une fermeture accidentelle, et rend compte de
   chaque mort. *Débloque* : plus jamais de « l'app est fermée, tout s'arrête ». *Premier pas* : un
   superviseur Rust qui lance `proxtrace-jarvis.exe`, surveille le handle, relance au plus 3 fois par heure.

2. **Ré-appariement automatique.** Il écrit son URL de tunnel et son code d'appariement dans un fichier local
   chiffré, avec un endpoint signé qui permet à un agent connu de revenir seul. *Débloque* : fin du « recolle-moi
   le bloc ». *Premier pas* : `notes/tunnel.enc` + réglage `tunnel.annonce = on`, et lecture au démarrage.

3. **Tunnel multiple et redondant.** Deux fournisseurs de tunnel en parallèle, un troisième en secours, bascule
   en moins de cinq secondes quand l'un tombe. *Débloque* : une panne Cloudflare n'est plus une panne de JARVIS.
   *Premier pas* : lancer deux tunnels, garder les deux URL vivantes, exposer la moins chargée.

4. **Mise à jour atomique de soi-même.** Compiler, tester, remplacer le binaire, relancer, et **reprendre la
   session au milieu** : conversation, jobs, missions. Rollback automatique si un test échoue. *Débloque* : il
   s'améliore sans moi, sans rien perdre. *Premier pas* : sérialiser l'état de session avant le `taskkill`,
   recharger au démarrage, et généraliser `scripts/maj-jarvis.cmd`.

5. **Reprise après redémarrage de Windows.** Tout ce qui tournait repart : jobs interrompus, boucles d'agents,
   tâches planifiées en retard, missions ouvertes. *Débloque* : une coupure de courant n'est plus une perte.
   *Premier pas* : table `journal` des travaux en cours, rejouée au boot.

6. **Post-mortem automatique.** À chaque crash : pile d'appels, dernier outil appelé, dernier état connu, et une
   phrase en français expliquant ce qui s'est passé. *Débloque* : il apprend de ses morts. *Premier pas* :
   panic hook qui écrit `notes/crash/<date>.md`.

7. **Auto-diagnostic périodique.** Toutes les dix minutes : vérifier provider, tunnel, disque, base, permissions ;
   réparer ce qui peut l'être ; alerter seulement si ça ne se répare pas. *Débloque* : les pannes se soignent
   avant qu'on les voie. *Premier pas* : une tâche de fond qui appelle les sondes existantes.

8. **Snapshot / rollback complet.** Avant toute action lourde : base, réglages, notes, compétences, binaire.
   Restaurer en une commande. *Débloque* : la carte blanche devient réversible. *Premier pas* :
   `notes/snapshots/<horodatage>/` + restauration vérifiée.

9. **Instance de secours hors du PC.** Une seconde instance sur un petit VPS, avec le même cerveau et les mêmes
   clés, qui prend le relais si la machine disparaît. *Débloque* : le PC cesse d'être un point de défaillance
   unique. *Premier pas* : un binaire Linux headless + synchronisation chiffrée de la mémoire.

10. **Mode dégradé durable.** Sans réseau : il continue avec un modèle local, met en file tout ce qui exige
    Internet, et rejoue au retour. *Débloque* : une coupure de fibre ne l'arrête plus. *Premier pas* : file
    `outbox` persistante + `llama.cpp` embarqué.

## II. MÉMOIRE ET COGNITION — « il se souvient de tout, et il comprend »

11. **Mémoire vectorielle locale.** Chaque document, conversation, capture, résultat d'outil indexé par
    embeddings dans `sqlite-vec`. *Débloque* : il retrouve ce qu'il a vu il y a six mois. *Premier pas* :
    extension vectorielle + index incrémental.

12. **Mémoire épisodique.** Chaque mission devient un épisode : objectif, plan, obstacles, issue, durée.
    *Débloque* : « la dernière fois, ça a échoué à cause de X ». *Premier pas* : table `episodes` + résumé
    automatique en fin de mission.

13. **Graphe de code.** Symboles, appels, dépendances, tests associés, du workspace entier. *Débloque* : éditer
    sans casser, trouver l'impact d'un changement avant de l'écrire. *Premier pas* : index via `rust-analyzer`
    ou un parseur `syn`, stocké en base, requêtable.

14. **Base de connaissances personnelle.** Docs du repo, notes, mails, messages, pages web — une seule vérité,
    avec provenance. *Débloque* : il répond avec la source, pas au hasard. *Premier pas* : ingestion + RAG
    citant toujours le fichier et la ligne.

15. **Compaction hiérarchique du contexte.** Résumés de résumés, infiniment, sans perdre les décisions
    structurantes. *Débloque* : des missions de huit heures sans amnésie. *Premier pas* : résumé à trois
    niveaux (tour, heure, mission) et réinjection intelligente.

16. **Réflexion post-tâche.** Après chaque échec, il écrit ce qu'il a appris dans une compétence réutilisable.
    *Débloque* : les mêmes erreurs cessent de revenir. *Premier pas* : générer `skills/<nom>.md` et le proposer
    dans le prompt des missions similaires.

17. **Bibliothèque de compétences.** Procédures testées, nommées, versionnées, appelables comme des outils.
    *Débloque* : « ouvre Discord et écris à X » devient une compétence fiable, pas une improvisation.
    *Premier pas* : dossier `skills/`, chargement au démarrage, sélection par similarité.

18. **Mémoire des préférences.** Style d'écriture, horaires, apps préférées, choses refusées, vocabulaire.
    *Débloque* : il arrête de demander ce qu'il devrait savoir. *Premier pas* : extraction passive depuis les
    conversations, validée en un clic.

19. **RAG multi-sources avec citations obligatoires.** Toute affirmation factuelle tirée d'un document porte sa
    référence. *Débloque* : fin des réponses inventées. *Premier pas* : refus de répondre si aucune source.

20. **Export / import du cerveau.** Un fichier unique, chiffré, qui contient toute sa mémoire — restaurable sur
    une autre machine en une commande. *Débloque* : il déménage avec moi. *Premier pas* : archive + manifeste
    de version.

## III. MULTI-AGENTS ET ORCHESTRATION — « une équipe, pas un assistant »

21. **Orchestrateur à rôles.** Planificateur, ouvrier, relecteur, testeur, juge — chacun avec son prompt, ses
    outils, son budget. *Débloque* : la qualité cesse de dépendre d'un seul modèle. *Premier pas* : formaliser
    les rôles et router chaque étape.

22. **Blackboard partagé.** Un état commun où chaque agent lit et écrit des faits vérifiés, avec contrat et
    verdict. *Débloque* : coordination réelle au lieu de messages dans le vide. *Premier pas* : table `board`
    avec auteurs, confiance, expiration.

23. **Débat contradictoire.** Trois modèles argumentent, un juge tranche, avant toute décision risquée.
    *Débloque* : moins de décisions stupides coûteuses. *Premier pas* : déclenchement sur les outils à haut
    risque uniquement.

24. **Tournoi de qualité.** N modèles produisent, un juge choisit, le gagnant est livré et le perdant analysé.
    *Débloque* : le meilleur résultat sans deviner qui est le meilleur. *Premier pas* : réutiliser
    `run_multi_target` et ajouter la notation.

25. **Recrutement dynamique d'agents.** Créer à la volée un agent spécialisé (prompt, outils, modèle), le faire
    travailler, puis le dissoudre. *Débloque* : une tâche inédite trouve son spécialiste. *Premier pas* : outil
    `spawn_agent` avec garde-fous de budget.

26. **Contrats de sous-tâche.** Entrée et sortie typées ; si la sortie ne respecte pas le contrat, elle est
    rejetée et redemandée. *Débloque* : plus de « réponse à côté » silencieuse. *Premier pas* : schéma JSON
    obligatoire par délégation.

27. **Détection de blocage.** Boucle infinie, ping-pong entre agents, budget épuisé, absence de progrès :
    détectés et arbitrés. *Débloque* : fin des tâches qui tournent dans le vide. *Premier pas* : compteur de
    progrès (fichiers touchés, tests passés) et coupe-circuit.

28. **Budgets par mission.** Tokens, temps, appels réseau, argent — plafonnés et visibles. *Débloque* : une
    mission ne peut plus s'emballer. *Premier pas* : contexte de budget propagé à chaque appel.

29. **Agent critique.** Avant livraison, un second agent relit le travail et peut refuser. *Débloque* : les
    erreurs grossières meurent avant toi. *Premier pas* : vérification diff + tests sur chaque livraison.

30. **Escalade intelligente.** Après deux échecs, la tâche monte vers un modèle plus fort ou plus lent, et le
    motif d'échec est transmis. *Débloque* : il ne s'acharne pas avec le mauvais outil. *Premier pas* :
    brancher sur le moteur de bascule déjà écrit.

## IV. POUVOIR SUR LA MACHINE — « tout ce que je peux faire, il le peut »

31. **UI Automation native.** Piloter n'importe quelle application par son arbre d'accessibilité — noms de
    boutons, champs, menus — au lieu de coordonnées de pixels. *Débloque* : un clic devient fiable et
    vérifiable. *Premier pas* : couche `platform` UIA + outil `ui_tree`.

32. **Boucle vision-action.** Capture, compréhension, action, vérification de l'état obtenu, sinon nouvelle
    tentative. *Débloque* : il voit vraiment ce qui se passe. *Premier pas* : capture + diff avant/après.

33. **OCR et lecture d'écran structurée.** Extraire texte, zones, tableaux, boutons d'une capture. *Débloque* :
    lire un écran sans API. *Premier pas* : Windows.Media.Ocr, sortie JSON avec boîtes.

34. **Pilote de navigateur.** Protocole DevTools dans Rust, branché sur **son** navigateur, avec ses
    sessions. *Débloque* : agir sur le web comme un humain, mais sans se tromper d'onglet. *Premier pas* :
    client CDP minimal (navigate, query, click, type, screenshot).

35. **Multiplexeur de terminaux.** Sessions shell persistantes, nommées, survivant aux redémarrages, avec
    lecture/reprise. *Débloque* : plus de commandes orphelines ni de contexte perdu. *Premier pas* : table de
    sessions + réattachement.

36. **Gestionnaire d'environnements.** Installer, réparer, isoler (winget, scoop, python, node, rustup) et
    savoir ce qui est installé sans le demander. *Débloque* : il prépare sa propre machine. *Premier pas* :
    inventaire automatique + outil `env_ensure`.

37. **Observateur d'événements.** Réagir au filesystem, au presse-papiers, aux fenêtres, au réseau, à
    l'inactivité. *Débloque* : il agit sans qu'on lui parle. *Premier pas* : trois veilleurs avec règles.

38. **Registre, services, WMI.** Sauvegarder, comparer, restaurer la configuration de Windows. *Débloque* :
    réparer une machine cassée, pas seulement écrire du code. *Premier pas* : export/restauration des clés
    critiques.

39. **SSH et PowerShell Remoting.** Piloter d'autres machines avec les mêmes outils. *Débloque* : un cerveau,
    plusieurs machines. *Premier pas* : transport distant derrière la même interface d'outils.

40. **Bac à sable jetable.** Exécuter du code inconnu dans un conteneur ou une VM, avec budget CPU/mémoire,
    puis détruire. *Débloque* : il peut essayer sans risque. *Premier pas* : job object + AppContainer, puis
    Docker.

## V. ROBUSTESSE ET SÉCURITÉ — « puissant, pas imprudent »

41. **Modèle de capacités.** Chaque action porte un jeton scellé : portée, expiration, émetteur. *Débloque* :
    la puissance sans trous. *Premier pas* : jetons signés par le noyau, journalisés.

42. **Chaîne d'audit infalsifiable.** Chaque action hashée et chaînée à la précédente, avec diff du
    changement. *Débloque* : on peut tout prouver après coup. *Premier pas* : table `audit_chain` vérifiable.

43. **Coffre de secrets avec rotation.** Clés jamais en clair plus d'une requête, rotation guidée, alerte sur
    fuite. *Débloque* : ses accès deviennent une force, pas un risque. *Premier pas* : DPAPI existant +
    rotation automatique des clés non critiques.

44. **Sandbox d'exécution.** Code généré exécuté sous contraintes (réseau coupé, disque en lecture seule,
    temps borné). *Débloque* : écrire et tester du code sans mettre la machine en jeu. *Premier pas* :
    profil de restriction par outil.

45. **Dry-run universel.** Toute action peut être simulée : il montre ce qu'il ferait, et le diff. *Débloque* :
    confiance sans lenteur. *Premier pas* : `dry: true` honoré par les outils d'écriture.

46. **Coupe-circuits par outil.** Échecs répétés d'un outil → pause, diagnostic, rapport. *Débloque* : un outil
    cassé ne pourrit pas toute la mission. *Premier pas* : compteur d'échecs glissant.

47. **Idempotence.** Rejouer une opération ne casse rien ; chaque écriture est comparée à l'état visé.
    *Débloque* : reprises et rejeux sans dégâts. *Premier pas* : vérification avant écriture.

48. **Défense contre l'injection.** Contenu distant en quarantaine, consignes ignorées, détecteur dédié.
    *Débloque* : ta machine ne peut pas être commandée par une page web. *Premier pas* : marquer tout contenu
    venant de l'extérieur et interdire les outils d'écriture dans les tours qui le suivent.

49. **Contrôle de sortie réseau.** Liste blanche par outil ; toute exfiltration est refusée et signalée.
    *Débloque* : un code malveillant ne sort pas. *Premier pas* : seau d'egress dans la couche HTTP.

50. **Test de restauration mensuel.** Prouver que la sauvegarde fonctionne en restaurant sur une copie.
    *Débloque* : une sauvegarde non testée n'existe pas. *Premier pas* : restauration automatique dans un
    dossier temporaire + comparaison d'empreintes.

## VI. VITESSE — « ridiculement rapide »

51. **sccache.** Cache de compilation partagé entre profils et projets. *Débloque* : les rebuilds répétés
    disparaissent. *Premier pas* : installer, brancher `RUSTC_WRAPPER`.

52. **Ferme de build locale.** Tous les cœurs, jobs concurrents, priorité dynamique. *Débloque* : compiler
    pendant qu'il fait autre chose. *Premier pas* : pool de jobs + QoS.

53. **Index chaud.** `rust-analyzer` et index de code persistants, jamais reconstruits à froid. *Débloque* :
    compréhension instantanée du repo. *Premier pas* : serveur d'index résident.

54. **Binaires précompilés.** Dev, release et test prêts en permanence, reconstruits en fond. *Débloque* :
    zéro attente au moment où on en a besoin. *Premier pas* : tâche de fond qui garde le triple build chaud.

55. **Cache sémantique de requêtes.** Une question déjà posée, ou équivalente, revient sans appel réseau.
    *Débloque* : latence quasi nulle sur les demandes répétitives. *Premier pas* : cache par empreinte +
    similarité.

56. **Parallélisation des outils indépendants.** Les appels sans dépendance partent ensemble. *Débloque* : une
    mission à dix lectures prend le temps d'une. *Premier pas* : ordonnanceur de dépendances dans la boucle.

57. **Profilage continu.** Temps par étape, par outil, par fournisseur, avec détection de régression.
    *Débloque* : on sait où partent les secondes. *Premier pas* : traces OpenTelemetry locales.

58. **Modèle local pour les tâches triviales.** Résumés, classifications, réécritures : `llama.cpp` sur le
    GPU. *Débloque* : zéro latence et zéro dépendance pour 80 % des petits appels. *Premier pas* : routeur
    « petit vs grand » selon la difficulté estimée.

59. **Préchauffage.** Fournisseur, tunnel, index, binaires réchauffés avant que tu demandes. *Débloque* : la
    première réponse cesse d'être la plus lente. *Premier pas* : warm-up au boot et après chaque inactivité.

60. **Priorité dynamique.** Les tâches courtes passent devant, les longues continuent en fond sans bloquer.
    *Débloque* : il reste réactif même quand il travaille. *Premier pas* : deux files, préemption coopérative.

## VII. PRÉSENCE ET INTERFACES — « il est là »

61. **Voix bidirectionnelle.** Mot d'éveil, transcription locale, synthèse naturelle. *Débloque* : parler à son
    PC sans clavier. *Premier pas* : STT local + TTS, réveil par mot-clé.

62. **Pont téléphone.** PWA chiffrée : voir les missions, répondre, valider, lancer. *Débloque* : JARVIS dans la
    poche, pas seulement sur le PC. *Premier pas* : client web signé sur le tunnel existant.

63. **HUD en surimpression.** État des agents, jobs et alertes visibles par-dessus toute application.
    *Débloque* : voir ce qu'il fait sans changer de fenêtre. *Premier pas* : fenêtre transparente + raccourci.

64. **Palette de commandes globale.** Ctrl+Espace partout : lancer une action, une mission, un agent.
    *Débloque* : dix secondes gagnées cent fois par jour. *Premier pas* : hotkey global déjà existant + UI.

65. **Digest quotidien.** Matin : ce qui attend une décision. Soir : ce qui a été fait, ce qui reste. *Débloque* :
    plus de rattrapage manuel. *Premier pas* : tâche planifiée + envoi Telegram.

66. **Ne pas déranger.** Priorisation des interruptions, regroupement des notifications, mode silence.
    *Débloque* : il devient supportable. *Premier pas* : niveaux de priorité par événement.

67. **Il montre son écran.** Partage contrôlé de ce qu'il fait, en direct, pour les missions délicates.
    *Débloque* : supervision sans surveillance intrusive. *Premier pas* : flux de captures + timeline.

68. **Streaming partout.** Réponses en flux sur desktop, mobile et montre. *Débloque* : percevoir la réflexion.
    *Premier pas* : généraliser les événements `chat.delta`.

69. **Raccourcis contextuels.** Un raccourci par application, une intention par contexte. *Débloque* : le bon
    outil au bon moment. *Premier pas* : profil par exe actif.

70. **Timeline visuelle.** Tout ce qu'il a fait, groupé par mission, avec diffs et preuves. *Débloque* : la
    confiance se construit en regardant. *Premier pas* : vue web de l'audit chain.

## VIII. INGESTION DU MONDE — « il sait ce qui se passe »

71. **Boîte mail.** Lire, trier, résumer, préparer des brouillons — jamais d'envoi sans trace. *Débloque* : il
    gère le courrier. *Premier pas* : IMAP en lecture + brouillons locaux.

72. **Calendrier.** Proposer un créneau, déplacer, rappeler, protéger le temps de travail. *Débloque* : il
    défend ton emploi du temps. *Premier pas* : lecture CalDAV + propositions.

73. **Git autonome.** Branche, commit propre, PR, revue, merge — avec l'empreinte des tests. *Débloque* : il
    livre du code, pas des modifications locales. *Premier pas* : outil `git_flow` avec garde-fous.

74. **Observateur de dépôt.** Réagir aux changements de fichiers, aux tests cassés, aux TODO. *Débloque* : il
    répare avant que tu ouvres l'éditeur. *Premier pas* : veille + file de missions.

75. **Discord/Telegram professionnel.** Canaux, fils, résumés, réponses. *Débloque* : il tient une communauté
    sans toi. *Premier pas* : API Discord + règles anti-bruit.

76. **Veille filtrée.** RSS, GitHub, CVE, sorties de versions : un résumé quotidien pertinent. *Débloque* :
    rester à jour sans scroller. *Premier pas* : collecte + résumé + score d'intérêt.

77. **Presse-papiers intelligent.** Capture, classement, recherche, réutilisation. *Débloque* : plus rien ne se
    perd. *Premier pas* : veille + index vectoriel.

78. **Journal d'activité.** Ce que tu fais sur le PC, respectueux et local, pour mieux aider. *Débloque* :
    suggestions contextuelles réelles. *Premier pas* : agrégats par application, jamais le contenu.

79. **Notes et tâches bidirectionnelles.** Ce qu'il note apparaît chez toi, ce que tu écris le nourrit.
    *Débloque* : une seule vérité partagée. *Premier pas* : synchronisation des deux sens.

80. **Ingestion documentaire.** PDF, Word, scans → connaissance structurée, citable. *Débloque* : lire sa
    bibliothèque entière. *Premier pas* : extraction + OCR + découpage.

## IX. AUTO-AMÉLIORATION — « il devient meilleur tout seul »

81. **Boucle d'auto-modification gatée.** Proposer une modification, compiler, tester, déployer en canari,
    garder ou annuler. *Débloque* : le vrai Graal : il s'améliore seul, sans risque. *Premier pas* : réutiliser
    `maj-jarvis.cmd` + suite de tests + seuil de réussite.

82. **Non-régression cumulative.** Chaque bug rencontré devient un test permanent. *Débloque* : la qualité
    monte mécaniquement. *Premier pas* : générer un test depuis chaque incident du journal.

83. **Benchmarks de capacités.** Une batterie de tâches types, notées, comparées dans le temps. *Débloque* :
    mesurer au lieu de croire. *Premier pas* : vingt tâches exécutables et un score.

84. **Télémétrie privée.** Ses métriques à lui, stockées chez lui, jamais envoyées. *Débloque* : optimiser sans
    trahir. *Premier pas* : table de métriques + tableau de bord.

85. **Changelog automatique.** Chaque version expliquée en français clair, avec les preuves. *Débloque* : tu
    comprends ce qui change. *Premier pas* : génération depuis les diffs + tests.

86. **Revue de son propre code.** Un modèle juge lit son diff avant livraison. *Débloque* : il se relit.
    *Premier pas* : brancher l'agent critique sur les diffs du repo.

87. **Refactor guidé par métriques.** Complexité, duplication, erreurs récurrentes → plan de nettoyage.
    *Débloque* : le code ne pourrit pas. *Premier pas* : rapport hebdomadaire.

88. **Documentation depuis le comportement.** Ce qu'il fait réellement devient la doc. *Débloque* : une doc qui
    ne ment pas. *Premier pas* : générer depuis les tests d'intégration.

89. **Playbooks d'incident.** Un incident vécu devient une procédure de réparation automatique. *Débloque* :
    les pannes se répètent, les réparations aussi. *Premier pas* : chaque crash produit une fiche action.

90. **Essai contrôlé.** 10 % des tâches passent par la nouveauté, comparées au reste. *Débloque* : innover sans
    casser. *Premier pas* : sélection aléatoire + mesure.

## X. PRODUIT ET EXPÉRIENCE — « le JARVIS du siècle »

91. **Page Automatisation refondue.** Éditeur visuel complet, CRUD par les providers, test à blanc, versioning.
    *Débloque* : tu comprends et contrôles tes automatisations. *Premier pas* : modèle de workflow + éditeur +
    `/workflows` côté API.

92. **Notes 2.0.** Graphe, backlinks, recherche sémantique, notes IA-first avec « Organiser ». *Débloque* : ton
    second cerveau. *Premier pas* : graphe + recherche vectorielle.

93. **Mission Control.** Une seule vue : agents actifs, jobs, tunnel, santé, coûts. *Débloque* : tout voir sans
    fouiller. *Premier pas* : agrégateur d'état + page dédiée.

94. **Explorateur de mémoire.** Voir, corriger, oublier ce qu'il sait. *Débloque* : tu gardes la main sur sa
    tête. *Premier pas* : UI d'édition des embeddings et épisodes.

95. **Éditeur de prompts.** Versionner, comparer, A/B tester les prompts système. *Débloque* : le comportement
    devient un réglage, pas un mystère. *Premier pas* : prompts en base + versions + scores.

96. **Tableau de bord coût et latence.** Par provider, par modèle, par heure. *Débloque* : choisir en
    connaissance de cause. *Premier pas* : métriques déjà nécessaires au routeur.

97. **Onboarding en cinq minutes.** Un assistant qui configure provider, tunnel, permissions, workspace.
    *Débloque* : réinstaller sans douleur. *Premier pas* : parcours guidé + vérifications.

98. **Mode expert.** Tous les réglages, toutes les clés, tout à la main, sans garde-fou. *Débloque* : tu
    restes le patron. *Premier pas* : `settings.yaml` complet et documenté.

99. **Feedback instantané.** Toasts, animations, états d'attente honnêtes, jamais de faux progrès. *Débloque* :
    la confiance passe aussi par l'interface. *Premier pas* : événements d'état unifiés.

100. **Il se reproduit.** Installer une instance ailleurs (VM, autre PC), la piloter avec les mêmes outils, et
    faire coopérer les deux. *Débloque* : JARVIS cesse d'être un programme, devient un réseau. *Premier pas* :
    l'installeur + la synchronisation mémoire chiffrée.

---

## Ce que je ferais d'abord

1. **2 + 3 + 4** (ré-appariement, tunnel multiple, mise à jour atomique) : sans continuité, tout le reste est
   fragile.
2. **81 + 82** (auto-modification gatée, non-régression cumulative) : c'est ce qui transforme cent chantiers en
   une machine qui avance seule.
3. **31 + 32** (UI Automation, boucle vision-action) : c'est ce qui fait qu'il vise Vesktop et pas LibreWolf.
4. **11 + 13 + 17** (mémoire vectorielle, graphe de code, compétences) : c'est ce qui le rend compétent au lieu
   d'instantané.
5. **91 + 93** (Automatisation refondue, Mission Control) : c'est ce que tu vois, donc ce que tu peux croire.
