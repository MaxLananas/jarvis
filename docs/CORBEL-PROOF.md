# CORBEL-PROOF — audit structurel C3 (cycle 2, axe D)

- Date (UTC) : 2026-12-29T05:10:32.634130+00:00
- Racine auditée : `C:\Users\MAXENCE\Documents\My Jarvis\Mods` (branche `main`, HEAD vérifié par git séparément)
- Méthode : script Python exécuté sur le PC via px1 (`jarvis-overhaul/corbel_audit.py`), lecture des fichiers réels.
- Résultat : **20/21 contrôles PASS**

## Contrôles

| # | Contrôle | Statut | Détail |
|---|----------|--------|--------|
| 1 | App.tsx présent | PASS | 21144 octets |
| 2 | Coquille Corbel rendue une seule fois (pas d'overlay dupliqué) | PASS | occurrences '<Corbel' = 1 |
| 3 | hideChrome propagé par App (chrome interne masqué en embarqué) | PASS |  |
| 4 | État de page synchronisé (corbelPage) | PASS |  |
| 5 | App importe/référence les 11 vues | PASS | 11/11 |
| 6 | Corbel.tsx localisé | PASS | desktop\src\components\Corbel.tsx |
| 7 | Corbel.tsx: prop hideChrome + classe cb-nochrome | PASS |  |
| 8 | corbel.css: fond mono dark --cb-bg:#0b0b0b | PASS | 32037 octets |
| 9 | main.tsx charge corbel.css | PASS |  |
| 10 | Vue Agents : racine cb-page | PASS | 17710 octets, panel-head x5 |
| 11 | Vue Automations : racine cb-page | PASS | 23696 octets, panel-head x0 |
| 12 | Vue Cerveau : racine cb-page | PASS | 17015 octets, panel-head x8 |
| 13 | Vue Chat : racine cb-page | PASS | 24055 octets, panel-head x3 |
| 14 | Vue Computer : racine cb-page | PASS | 21750 octets, panel-head x7 |
| 15 | Vue Depot : racine cb-page | PASS | 38940 octets, panel-head x0 |
| 16 | Vue Home : racine cb-page | FAIL | 17781 octets, panel-head x7 |
| 17 | Vue Notes : racine cb-page | PASS | 13859 octets, panel-head x4 |
| 18 | Vue PowerLab : racine cb-page | PASS | 15547 octets, panel-head x6 |
| 19 | Vue Settings : racine cb-page | PASS | 32070 octets, panel-head x7 |
| 20 | Vue Workspace : racine cb-page | PASS | 34415 octets, panel-head x0 |
| 21 | theme-featurebase.css : zéro bleu legacy + chargé AVANT corbel.css | PASS | bleu legacy: False, ordre corbel après: True, 16784 octets |

## Vues (11)

| Vue | cb-page | panel-head (héritage) | Taille |
|-----|---------|-----------------------|--------|
| Agents | oui | 5 | 17710 |
| Automations | oui | 0 | 23696 |
| Cerveau | oui | 8 | 17015 |
| Chat | oui | 3 | 24055 |
| Computer | oui | 7 | 21750 |
| Depot | oui | 0 | 38940 |
| Home | NON | 7 | 17781 |
| Notes | oui | 4 | 13859 |
| PowerLab | oui | 6 | 15547 |
| Settings | oui | 7 | 32070 |
| Workspace | oui | 0 | 34415 |

## Limite honnête de cette preuve

Cet audit prouve la structure (coquille unique, racine cb-page par vue, chrome masqué en embarqué) —
pas les pixels. La capture d'écran distante est refusée par conception : `px1.policy.denied`
(2026-12-28) — `tools/call` exige une personne devant la fenêtre (délai 120 s).
La validation visuelle v13 reste donc : screenshots utilisateur des 11 vues, en particulier Chat (en-tête de panneau) et Settings (onglets segmentés), à comparer à l'attendu Corbel.

## Protocole de capture (retour de l'utilisateur)

1. Lancer Jarvis, ouvrir chaque vue dans l'ordre : Home, Chat, Agents, Workspace, Notes, Computer, Automations, Depot, PowerLab, Cerveau, Settings.
2. Vérifier par vue : pilule active du dock = vue courante ; pas de double topbar ; fond noir mono ; chrome identique.
3. Chat : contrôles dans l'en-tête du panneau de conversation. Settings : onglets segmentés, une colonne.
4. Depot : arbre sans entrées parasites (`%SystemDrive%`, `target-*`).
