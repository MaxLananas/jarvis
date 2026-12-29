# Rework v6/v7 — édition au curseur, chat attribué, presets, historique persistant

Suite de `REWORK-V4.md`. Même règle : des techniques empruntées aux grands harnais, du code
écrit pour cette base.

## Édition de ligne (readline)

Le brouillon de la conversation a un vrai curseur (offset octet, toujours sur une frontière de
caractère) : insertion au curseur, `←/→` curseur quand le brouillon est non vide (défilement
quand il est vide, l'ancien geste est conservé), `Home`/`Ctrl-A`, `End`/`Ctrl-E`,
`Delete`, `Ctrl-K` (tue la fin), `Ctrl-U` (tue la ligne), `Ctrl-W` (rubout du mot précédent).
Le parseur de touches (`crates/screen/src/input.rs`) décode ces contrôles explicitement au lieu
de les laisser tomber dans le bras « caractères ».

## Chat multi-agent attribué

Les messages agent → fenêtre portent le nom admis de l'expéditeur (`{"from": …, "text": …}`
en interne, affichés `Nom · texte` dans la conversation). Les curseurs de lecture de
`chat/poll` sont par agent : un coordinateur qui avance ne périme plus le curseur d'un worker,
et les messages ne sont purgés qu'une fois acquittés par tous les agents connus (le plancher
est le curseur le plus lent). `POST /px1/chat/send` résout le nom depuis la clé signataire via
la roster d'appairage — l'attribution ne peut pas être forgée par le corps de la requête.

## Toolsets (presets supervisés)

Quatre paquets nommés, expansions de règles supervisées ordinaires, aucune ne widen les droits :
`coding` (exec=ask, observe=auto, input=ask), `lecture` (exec=deny, observe=auto, input=deny),
`bureau` (tout ask), `discret` (observe=auto, jamais de saisie, jamais de fichiers via le bail).
Activation : `/access preset SECONDES <nom>` puis confirmation — `/toolsets` les liste sans
rien activer. Le preset `lecture` donne un agent qui peut regarder et exécuter… rien :
c'est l'équivalent local du mode plan/read-only des autres harnais.

## Divers

- `/tasks` : les dernières actions du journal de session avec leur marque d'état
  (✓ fait / ● en cours / ✕ refus), dérivées des kinds existants (`.done`, `.intent`,
  `-intent`, refus).
- Rôles d'agents dans `/agents` par convention de nom (`coord…`, `worker…/ouvrier…`) —
  affichage seulement, l'admission ne lit jamais le nom.
- L'écran d'approbation affiche le temps d'attente réel (`attente Ns`), pour que « personne
  n'a répondu » se distingue de « je viens de demander ».
- Historique des commandes persistant (`conversation-history.txt` dans le dossier d'état,
  128 entrées, lignes soumises uniquement — jamais les messages de chat), rappelé par ↑/↓
  comme avant, y compris d'un lancement à l'autre.
- `-j 4` dans les scripts de check : constaté sur la machine du projet, un check froid avec
  des dizaines de rustc en parallèle épuise le fichier de pagination (erreur 1455) ; à chaud,
  la borne ne coûte rien. Temps mesurés sur cette machine : check workspace à chaud ≈ 4 s.
