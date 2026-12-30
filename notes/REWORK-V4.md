# Rework v4 — conversation permanente, multi-agents, échelle de modes

Objectif : une conversation qui est toujours la vue d'accueil (comme un chat), des panneaux qui
ne sont que des fenêtres temporaires au-dessus, plusieurs agents admis en même temps, et une
échelle de permissions lisible en un coup d'œil. Compilation visée : `cargo check` à chaud < 10 s
sur la machine du projet (voir `scripts/check-fast.ps1`).

## Ce qui a été emprunté aux grands harnais (techniques, pas du code copié)

- **Codex (open-source)** : la séparation `SandboxMode` (ce qui est permis) / `AskForApproval`
  (quand on demande : untrusted / on-request / never / granular) et un routeur d'outils unique où
  approbation et sandbox se décident au même endroit. Chez nous : profil = sandbox, règle
  ask/auto/deny par capacité = granular.
- **Claude Code (technique documentée publiquement)** : l'échelle de modes
  (plan → default → acceptEdits → auto → dontAsk → bypass), les règles deny-first, `/compact`,
  `/context`, et des sous-agents à contexte isolé dont seul le résumé revient au parent.
- **Hermes (open-source)** : les *toolsets* (paquets d'outils par tâche), la délégation parallèle
  bornée, un registre de tâches optionnel plutôt qu'imposé.
- **Roster borné** : Codex plafonne ses threads d'agents parallèles (6 par défaut). Notre salle
  d'appairage plafonne à 6 sièges — même borne, même raison : la liste tient sur un écran, un
  humain peut nommer tout le monde.

## Correspondances dans My Jarvis

| Grande idée | Ici |
|---|---|
| `read-only` | profil `folder` : aucun accès PC |
| `workspace-write` + `on-request` | profil `supervised` : règles par capacité, `ask` attend un `y` |
| `danger-full-access` + `never` | profil `full` : tout `auto`, journalisé, temporaire, `Ctrl-R` révoque |
| granular approval | les quatre règles `exec/files/observe/input` du supervisé |
| professional sub-agents | agents px1 distincts, chacun admis par un code lu à l'écran |
| `/compact`, `/context` | résumé extractif local / occupation de la conversation |
| task board (optionnel) | `/recap` + `/dashboard` existants, inchangés |

## Invariants conservés (volontairement)

- Un seul knock à la fois à la porte d'appairage ; le code ne traverse jamais le réseau.
- Chaque siège est gagné par une preuve signée par la clé qui demande.
- La corbeille de dossier (`fs.delete` + `expect`) demande toujours, même en `full` :
  « avec mon consentement » et « pendant mon absence » sont deux promesses différentes.
- `Ctrl-X` (urgence) et `/quit` sont les seules portes de sortie de session ; `Q`/`Échap`/
  `Ctrl-C` ne referment que des fenêtres.
- Le profil `full` s'active localement, au clavier de la machine, pour une durée bornée
  (1..14400 s), et chaque action reste au journal. Aucune activation distante silencieuse.
