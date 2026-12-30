# Spikes — preuves par exécution

Date d'exécution : **2026-12-30** (UTC). Aucun spike ne touche à `crates/` ni `desktop/`.

Environnement : Python 3.11.2, venv local `.cache/venv` (non versionné) avec
`cryptography 51.0.1`, `blake3 1.0.12`, `sqlite-vec v0.1.9`, `numpy 2.4.6`.
`cargo`/`rustc` sont **absents du sandbox** : les spikes sont donc exécutés en
Python mais reproduisent les contrats réels du dépôt (`clients/proxtrace_agent.py`,
protocole `px1sig-v1`, SQLite `rusqlite` + extension C `sqlite-vec`, JSON-RPC/MCP
OpenAI-compatible). Chaque spike contient des `assert` et écrit son `RESULTS.json`.

| Spike | Ce qui est prouvé | Mesure clé | Verdict |
|---|---|---|---|
| `px1_attestation/spike.py` | Le vrai signeur px1 du dépôt + registre de parole chaîné + ancre Merkle signée, détection de falsification | 4,11 ms/acte à l'écriture (RFC 8032 Python pur), **0,14 ms/acte** à la vérification hors ligne, 1,02 ms pour l'ancre de 500 entrées, falsification détectée | **ADOPTER + DÉTOURNER** |
| `local_semantic_memory/spike.py` | `sqlite-vec` dans LE MÊME fichier SQLite que le journal d'activité, rappel exact vs brute-force | 10k×384 : p50 **9,03 ms**, ingest 189 ms ; 50k×384 : p50 **47,44 ms**, p95 49,11 ms, ingest 1 096 ms, rappel@10 **1,0000** | **ADOPTER** (`shortcut:` full scan pre-1.0, <200k vecteurs) |
| `free_provider_failover/spike.py` | Bascule sur 4 fournisseurs avec 429/503/JSON tronqué/choices vide + barrière de confidentialité + audit de chaque tentative | **60/60** succès, **104** tentatives tracées en chaîne, **0** fuite confidentielle, p50 11,9 ms / p95 47,2 ms | **DÉTOURNER** (logique prouvée ; joignabilité live NON prouvée ici) |
| `provenance_firewall/spike.py` | Marquage canari + propagation de souillure avant l'acte px1, vs détecteur par mots-clés | **14/14** injections bloquées (rappel 1,0), baseline mots-clés 10/14, **0,005 ms**/acte, 2 approbations supplémentaires sur 10 bénins | **DÉTOURNER** |
| `skill_audit/spike.py` | Porte de tri déterministe des `SKILL.md` avant import dans `skills/` | ponytail réel **100/100** (787 tokens estimés) vs skill vague synthétique **30/100**, 1,09 ms | **ADOPTER** |

## Reproduire

```bash
python3 -m venv .cache/venv
.cache/venv/bin/pip install cryptography blake3 sqlite-vec numpy
for s in px1_attestation local_semantic_memory free_provider_failover provenance_firewall skill_audit; do
  .cache/venv/bin/python "spikes/$s/spike.py"
done
```

## Limites honnêtes

1. **Aucun appel réseau vers un fournisseur d'inférence gratuit n'a été exécuté** : le
   sandbox restreint l'egress à `github.com`, `codeload.github.com`,
   `api.github.com`, `registry.npmjs.org`, `pypi.org`, `files.pythonhosted.org`.
   Le spike `free_provider_failover` utilise des serveurs HTTP locaux qui
   reproduisent le contrat JSON OpenAI-compatible et injectent des pannes
   déterministes. Les endpoints vivants (AI Horde, Kilo, OVHcloud, aichat.fyi,
   Pollinations) restent **« à sonder depuis la machine Windows »**, pas prouvés.
2. **Aucun test sur Windows réel** : pas de MSVC, pas de `vcvars64.bat`, pas de
   session graphique, pas de `Windows.Media.Ocr` ni de `SendInput` dans ce
   sandbox. Les trouvailles WinRT/OCR, `xcap`/`enigo`, UIA et MXC sont donc
   documentées avec leurs mesures *publiées* (URL + date) et classées « à
   mesurer sur poste Windows », pas « prouvées ici ».
3. `px1_attestation` mesure la lenteur de l'implémentation RFC 8032 **Python
   pure** (4,11 ms/acte) ; la version Rust `ed25519-dalek` de JARVIS sera
   sensiblement plus rapide, mais ce gain n'est pas mesuré ici.
4. `provenance_firewall` est un corpus synthétique de 24 cas, dont 4 attaques
   adaptées ; il démontre le mécanisme, pas une sécurité absolue contre un
   adversaire adaptatif arbitraire.
