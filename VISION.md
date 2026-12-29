# Proxtrace Jarvis — la vision

**Un assistant qui vit sur la machine, pas dans un onglet.**

Jarvis n'est pas un chat qui parle d'un ordinateur : c'est un programme qui *est* sur l'ordinateur. Il lit les
fichiers, lance les programmes, bouge la souris, compile le logiciel, se relit lui-même. L'interface n'est qu'une
fenêtre posée dessus ; le produit, c'est l'accès.

## Les trois promesses

1. **Il fait, au lieu de proposer.** Une demande qui peut être exécutée est exécutée : il ouvre, il lance, il
   écrit, il compile. Il ne demande pas la permission pour ce que l'utilisateur a déjà autorisé en lançant le
   programme.
2. **Il peut toujours le prouver.** Chaque acte est écrit au journal *avant* d'avoir lieu, avec son intention.
   « Silencieux » ne veut jamais dire « non enregistré ». Un refus porte les mots de la personne qui l'a prononcé.
3. **Il ne peut pas s'échapper tout seul.** Il n'a que les droits qu'on lui a donnés en démarrant le programme.
   Pas d'élévation dans le dos de personne : l'administrateur, c'est le lancement, pas une demande surprise.

## L'échelle des pouvoirs

| niveau | ce que l'agent peut | comment on l'obtient |
|---|---|---|
| dossier | lire, écrire, supprimer, chercher **dans un dossier** | ouvrir un dossier |
| compte | + exécuter des programmes, le réseau, l'environnement, le bureau, la souris, le clavier | un tunnel avec le profil `full` |
| administrateur | + tout ce que le compte administrateur peut | lancer Proxtrace en administrateur |

Le tunnel est la porte : un code à douze caractères, lu à voix haute, une fois. Il change à chaque démarrage, ne
traverse jamais le réseau, et n'admet personne sans la signature de la clé qui a demandé.

## Ce que Jarvis doit finir par savoir faire

- **se construire lui-même** : modifier son propre code, le compiler, le relancer (`cargo`, `npm`, tests) ;
- **se servir du bureau** : ouvrir une application, cliquer, taper, capturer l'écran, vérifier que le résultat est
  là ;
- **tenir un raisonnement long** : plusieurs fournisseurs interrogés en parallèle, réponses comparées côte à côte,
  sans perdre le fil de la conversation ;
- **ranger à sa place** : du texte en vrac devient des notes propres, des tâches datées, des étiquettes et une
  carte des liens entre les sujets ;
- **parler là où l'on est** : la même session depuis la fenêtre, Telegram, ou un agent venu de l'extérieur ;
- **coûter peu** : un historique borné, des fournisseurs gratuits classés par fiabilité, des prompts courts qui
  disent ce qui est nécessaire et rien de plus.

## Ce que Jarvis ne promet pas

- ni l'absence de trace : il écrit toujours ;
- ni l'invulnérabilité : un accès, même bien fermé, reste un accès — d'où le bouton STOP, le bail qui expire, et
  la révocation ;
- ni l'autonomie permanente : il n'existe que quand la session est ouverte.

## La règle qui tient tout le reste

**Le pouvoir et la preuve avancent ensemble.** Chaque fois qu'on élargit ce que l'agent peut faire, on élargit ce
qu'il laisse derrière lui. Un Jarvis qui peut tout faire sans rien écrire serait une régression déguisée en
progrès.
