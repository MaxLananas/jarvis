# PROBES — sondes datées Round 2

Généré par `spikes/r2/make_probes_md.py` depuis `spikes/r2/logs/probes.jsonl` (sondes `curl` du harpoon `scan.py`).
Date d'exécution : 2026-12-30 (UTC). Statut = code HTTP réel. `access_type` = ce que la sonde a constaté.

## Synthèse par surface

| Surface | Sondes | HTTP 200 | Autres statuts | Accès constaté |
|---|---|---|---|---|
| github_gists | 10 | 10 | — | public_gist_read×10 |
| github_repo_meta | 180 | 180 | — | public_repo_read×180 |
| github_search_repositories | 66 | 66 | — | token_keyless_public_api×66 |
| meta | 5 | 5 | — | public_api_meta×5 |
| npm_packument | 6 | 3 | 404×3 | —×3, public_metadata_keyless×3 |
| npm_registry | 28 | 12 | 429×16 | public_registry_keyless×12, —×16 |
| pypi_json | 19 | 17 | 404×2 | public_wheel_keyless×17, —×2 |
| pypi_simple | 1 | 1 | — | public_index_keyless×1 |

## Sondes `curl` (détail)

| ts (UTC) | probe_id | URL | HTTP | accès | note |
|---|---|---|---|---|---|
| 2026-12-30T03:47:59Z | R01.p1 | `https://api.github.com/search/repositories?q=stars%3A0..100+keyless+llm&page=1&per_page=100&sort=updated` | 200 | token_keyless_public_api | q=stars:0..100 keyless llm; page=1; ms=3546.4; returned=100; reset= |
| 2026-12-30T03:48:05Z | R01.p2 | `https://api.github.com/search/repositories?q=stars%3A0..100+keyless+llm&page=2&per_page=100&sort=updated` | 200 | token_keyless_public_api | q=stars:0..100 keyless llm; page=2; ms=4797.4; returned=100; reset= |
| 2026-12-30T03:48:07Z | R01.p3 | `https://api.github.com/search/repositories?q=stars%3A0..100+keyless+llm&page=3&per_page=100&sort=updated` | 200 | token_keyless_public_api | q=stars:0..100 keyless llm; page=3; ms=1922.1; returned=35; reset= |
| 2026-12-30T03:48:09Z | R02.p1 | `https://api.github.com/search/repositories?q=stars%3A0..100+no+credit+card+ai+api&page=1&per_page=100&sort=updated` | 200 | token_keyless_public_api | q=stars:0..100 no credit card ai api; page=1; ms=2133.6; returned=47; reset= |
| 2026-12-30T03:48:13Z | R03.p1 | `https://api.github.com/search/repositories?q=stars%3A0..100+offline+windows+agent&page=1&per_page=100&sort=updated` | 200 | token_keyless_public_api | q=stars:0..100 offline windows agent; page=1; ms=3646.8; returned=100; reset= |
| 2026-12-30T03:48:16Z | R03.p2 | `https://api.github.com/search/repositories?q=stars%3A0..100+offline+windows+agent&page=2&per_page=100&sort=updated` | 200 | token_keyless_public_api | q=stars:0..100 offline windows agent; page=2; ms=3035.4; returned=100; reset= |
| 2026-12-30T03:48:20Z | R03.p3 | `https://api.github.com/search/repositories?q=stars%3A0..100+offline+windows+agent&page=3&per_page=100&sort=updated` | 200 | token_keyless_public_api | q=stars:0..100 offline windows agent; page=3; ms=3366.0; returned=100; reset= |
| 2026-12-30T03:48:22Z | R04.p1 | `https://api.github.com/search/repositories?q=stars%3A0..100+ed25519+audit+log+agent&page=1&per_page=100&sort=updated` | 200 | token_keyless_public_api | q=stars:0..100 ed25519 audit log agent; page=1; ms=1466.0; returned=35; reset= |
| 2026-12-30T03:48:24Z | R05.p1 | `https://api.github.com/search/repositories?q=stars%3A0..100+sqlite+vec+memory+agent&page=1&per_page=100&sort=updated` | 200 | token_keyless_public_api | q=stars:0..100 sqlite vec memory agent; page=1; ms=2303.4; returned=70; reset= |
| 2026-12-30T03:48:27Z | R06.p1 | `https://api.github.com/search/repositories?q=stars%3A0..100+skill.md+agent&page=1&per_page=100&sort=updated` | 200 | token_keyless_public_api | q=stars:0..100 skill.md agent; page=1; ms=2815.0; returned=100; reset= |
| 2026-12-30T03:48:30Z | R06.p2 | `https://api.github.com/search/repositories?q=stars%3A0..100+skill.md+agent&page=2&per_page=100&sort=updated` | 200 | token_keyless_public_api | q=stars:0..100 skill.md agent; page=2; ms=3163.3; returned=100; reset= |
| 2026-12-30T03:48:35Z | R06.p3 | `https://api.github.com/search/repositories?q=stars%3A0..100+skill.md+agent&page=3&per_page=100&sort=updated` | 200 | token_keyless_public_api | q=stars:0..100 skill.md agent; page=3; ms=4062.3; returned=100; reset= |
| 2026-12-30T03:48:36Z | R07.p1 | `https://api.github.com/search/repositories?q=stars%3A0..100+skill.md+fran%C3%A7ais&page=1&per_page=100&sort=updated` | 200 | token_keyless_public_api | q=stars:0..100 skill.md français; page=1; ms=530.2; returned=3; reset= |
| 2026-12-30T03:48:39Z | R08.p1 | `https://api.github.com/search/repositories?q=stars%3A0..100+%E3%82%A8%E3%83%BC%E3%82%B8%E3%82%A7%E3%83%B3%E3%83%88+%E6%97%A5%E6%9C%AC%E8%AA%9E&page=1&per_page=100&sort=updated` | 200 | token_keyless_public_api | q=stars:0..100 エージェント 日本語; page=1; ms=3237.7; returned=74; reset= |
| 2026-12-30T03:48:40Z | R09.p1 | `https://api.github.com/search/repositories?q=stars%3A0..100+agente+espa%C3%B1ol+windows&page=1&per_page=100&sort=updated` | 200 | token_keyless_public_api | q=stars:0..100 agente español windows; page=1; ms=645.8; returned=8; reset= |
| 2026-12-30T03:48:40Z | R10.p1 | `https://api.github.com/search/repositories?q=stars%3A0..100+agente+%D1%80%D1%83%D1%81%D1%81%D0%BA%D0%B8%D0%B9&page=1&per_page=100&sort=updated` | 200 | token_keyless_public_api | q=stars:0..100 agente русский; page=1; ms=326.3; returned=0; reset= |
| 2026-12-30T03:48:43Z | R11.p1 | `https://api.github.com/search/repositories?q=stars%3A0..100+mcp+server+windows+uia&page=1&per_page=100&sort=updated` | 200 | token_keyless_public_api | q=stars:0..100 mcp server windows uia; page=1; ms=3272.9; returned=83; reset= |
| 2026-12-30T03:48:44Z | R12.p1 | `https://api.github.com/search/repositories?q=stars%3A0..100+powershell+ocr+winrt&page=1&per_page=100&sort=updated` | 200 | token_keyless_public_api | q=stars:0..100 powershell ocr winrt; page=1; ms=350.8; returned=0; reset= |
| 2026-12-30T03:48:47Z | R13.p1 | `https://api.github.com/search/repositories?q=stars%3A0..100+prompt+injection+canary&page=1&per_page=100&sort=updated` | 200 | token_keyless_public_api | q=stars:0..100 prompt injection canary; page=1; ms=3382.1; returned=100; reset= |
| 2026-12-30T03:48:51Z | R13.p2 | `https://api.github.com/search/repositories?q=stars%3A0..100+prompt+injection+canary&page=2&per_page=100&sort=updated` | 200 | token_keyless_public_api | q=stars:0..100 prompt injection canary; page=2; ms=3555.6; returned=100; reset= |
| 2026-12-30T03:48:53Z | R13.p3 | `https://api.github.com/search/repositories?q=stars%3A0..100+prompt+injection+canary&page=3&per_page=100&sort=updated` | 200 | token_keyless_public_api | q=stars:0..100 prompt injection canary; page=3; ms=1700.8; returned=36; reset= |
| 2026-12-30T03:48:54Z | R14.p1 | `https://api.github.com/search/repositories?q=stars%3A0..100+proof+of+work+free+inference&page=1&per_page=100&sort=updated` | 200 | token_keyless_public_api | q=stars:0..100 proof of work free inference; page=1; ms=377.9; returned=0; reset= |
| 2026-12-30T03:48:54Z | R15.p1 | `https://api.github.com/search/repositories?q=stars%3A0..100+blake3+cas+agent&page=1&per_page=100&sort=updated` | 200 | token_keyless_public_api | q=stars:0..100 blake3 cas agent; page=1; ms=409.1; returned=2; reset= |
| 2026-12-30T03:48:58Z | R16.p1 | `https://api.github.com/search/repositories?q=stars%3A0..100+audit+trail+eu+ai+act&page=1&per_page=100&sort=updated` | 200 | token_keyless_public_api | q=stars:0..100 audit trail eu ai act; page=1; ms=4376.9; returned=98; reset= |
| 2026-12-30T03:48:59Z | R16.p2 | `https://api.github.com/search/repositories?q=stars%3A0..100+audit+trail+eu+ai+act&page=2&per_page=100&sort=updated` | 200 | token_keyless_public_api | q=stars:0..100 audit trail eu ai act; page=2; ms=327.1; returned=0; reset= |
| 2026-12-30T03:48:59Z | R17.p1 | `https://api.github.com/search/repositories?q=stars%3A0..100+wishlist+local-first+agent&page=1&per_page=100&sort=updated` | 200 | token_keyless_public_api | q=stars:0..100 wishlist local-first agent; page=1; ms=342.2; returned=0; reset= |
| 2026-12-30T03:49:01Z | R18.p1 | `https://api.github.com/search/repositories?q=stars%3A0..100+abandoned+computer+use&page=1&per_page=100&sort=updated` | 200 | token_keyless_public_api | q=stars:0..100 abandoned computer use; page=1; ms=1467.9; returned=24; reset= |
| 2026-12-30T03:49:01Z | R19.p1 | `https://api.github.com/search/repositories?q=created%3A2020..2023+pushed%3A%3C2024-01-01+stars%3A1..80+windows+automation+rust&page=1&per_page=100&sort=updated` | 200 | token_keyless_public_api | q=created:2020..2023 pushed:<2024-01-01 stars:1..80 windows automation rust; page=1; ms=495.6; returned=1; reset= |
| 2026-12-30T03:49:02Z | R20.p1 | `https://api.github.com/search/repositories?q=created%3A2018..2022+pushed%3A%3C2023-01-01+stars%3A1..50+sqlite+fts&page=1&per_page=100&sort=updated` | 200 | token_keyless_public_api | q=created:2018..2022 pushed:<2023-01-01 stars:1..50 sqlite fts; page=1; ms=1105.4; returned=18; reset= |
| 2026-12-30T03:49:07Z | R21.p1 | `https://api.github.com/search/repositories?q=topic%3Akeyless+stars%3A0..100&page=1&per_page=100&sort=updated` | 200 | token_keyless_public_api | q=topic:keyless stars:0..100; page=1; ms=4294.8; returned=100; reset= |
| 2026-12-30T03:49:10Z | R22.p1 | `https://api.github.com/search/repositories?q=topic%3Alocal-first+stars%3A0..100+agent&page=1&per_page=100&sort=updated` | 200 | token_keyless_public_api | q=topic:local-first stars:0..100 agent; page=1; ms=2823.4; returned=100; reset= |
| 2026-12-30T03:49:14Z | R22.p2 | `https://api.github.com/search/repositories?q=topic%3Alocal-first+stars%3A0..100+agent&page=2&per_page=100&sort=updated` | 200 | token_keyless_public_api | q=topic:local-first stars:0..100 agent; page=2; ms=3557.4; returned=100; reset= |
| 2026-12-30T03:49:18Z | R22.p3 | `https://api.github.com/search/repositories?q=topic%3Alocal-first+stars%3A0..100+agent&page=3&per_page=100&sort=updated` | 200 | token_keyless_public_api | q=topic:local-first stars:0..100 agent; page=3; ms=4036.1; returned=100; reset= |
| 2026-12-30T03:49:19Z | R23.p1 | `https://api.github.com/search/repositories?q=topic%3Aagent-skills+stars%3A0..100+langue%3Afr&page=1&per_page=100&sort=updated` | 200 | token_keyless_public_api | q=topic:agent-skills stars:0..100 langue:fr; page=1; ms=460.5; returned=0; reset= |
| 2026-12-30T03:49:20Z | R24.p1 | `https://api.github.com/search/repositories?q=topic%3Agist+stars%3A0..50+agent&page=1&per_page=100&sort=updated` | 200 | token_keyless_public_api | q=topic:gist stars:0..50 agent; page=1; ms=632.2; returned=7; reset= |
| 2026-12-30T03:49:22Z | R25.p1 | `https://api.github.com/search/repositories?q=topic%3Aprompt-injection+stars%3A0..50&page=1&per_page=100&sort=updated` | 200 | token_keyless_public_api | q=topic:prompt-injection stars:0..50; page=1; ms=2514.6; returned=100; reset= |
| 2026-12-30T03:49:26Z | R25.p2 | `https://api.github.com/search/repositories?q=topic%3Aprompt-injection+stars%3A0..50&page=2&per_page=100&sort=updated` | 200 | token_keyless_public_api | q=topic:prompt-injection stars:0..50; page=2; ms=3918.7; returned=100; reset= |
| 2026-12-30T03:49:30Z | R25.p3 | `https://api.github.com/search/repositories?q=topic%3Aprompt-injection+stars%3A0..50&page=3&per_page=100&sort=updated` | 200 | token_keyless_public_api | q=topic:prompt-injection stars:0..50; page=3; ms=2831.4; returned=100; reset= |
| 2026-12-30T03:49:34Z | R26.p1 | `https://api.github.com/search/repositories?q=topic%3Acomputer-use+stars%3A0..100&page=1&per_page=100&sort=updated` | 200 | token_keyless_public_api | q=topic:computer-use stars:0..100; page=1; ms=3754.0; returned=100; reset= |
| 2026-12-30T03:49:38Z | R27.p1 | `https://api.github.com/search/repositories?q=topic%3Awindows-automation+stars%3A0..100&page=1&per_page=100&sort=updated` | 200 | token_keyless_public_api | q=topic:windows-automation stars:0..100; page=1; ms=3911.4; returned=100; reset= |
| 2026-12-30T03:49:42Z | R28.p1 | `https://api.github.com/search/repositories?q=topic%3Aoffline-ai+stars%3A0..100&page=1&per_page=100&sort=updated` | 200 | token_keyless_public_api | q=topic:offline-ai stars:0..100; page=1; ms=3958.5; returned=100; reset= |
| 2026-12-30T03:49:46Z | R28.p2 | `https://api.github.com/search/repositories?q=topic%3Aoffline-ai+stars%3A0..100&page=2&per_page=100&sort=updated` | 200 | token_keyless_public_api | q=topic:offline-ai stars:0..100; page=2; ms=4306.2; returned=100; reset= |
| 2026-12-30T03:49:50Z | R28.p3 | `https://api.github.com/search/repositories?q=topic%3Aoffline-ai+stars%3A0..100&page=3&per_page=100&sort=updated` | 200 | token_keyless_public_api | q=topic:offline-ai stars:0..100; page=3; ms=2926.9; returned=100; reset= |
| 2026-12-30T03:49:54Z | D01.p2 | `https://api.github.com/search/repositories?q=stars%3A1..100+agent+windows&page=2&per_page=100&sort=updated` | 200 | token_keyless_public_api | q=stars:1..100 agent windows; page=2; ms=3532.8; returned=100; reset= |
| 2026-12-30T03:49:58Z | D02.p2 | `https://api.github.com/search/repositories?q=stars%3A1..100+mcp+server&page=2&per_page=100&sort=updated` | 200 | token_keyless_public_api | q=stars:1..100 mcp server; page=2; ms=4183.4; returned=100; reset= |
| 2026-12-30T03:50:02Z | D03.p2 | `https://api.github.com/search/repositories?q=stars%3A0..100+free+api+no+key&page=2&per_page=100&sort=updated` | 200 | token_keyless_public_api | q=stars:0..100 free api no key; page=2; ms=4255.9; returned=100; reset= |
| 2026-12-30T03:50:07Z | D03.p3 | `https://api.github.com/search/repositories?q=stars%3A0..100+free+api+no+key&page=3&per_page=100&sort=updated` | 200 | token_keyless_public_api | q=stars:0..100 free api no key; page=3; ms=4105.5; returned=100; reset= |
| 2026-12-30T03:50:11Z | D03.p4 | `https://api.github.com/search/repositories?q=stars%3A0..100+free+api+no+key&page=4&per_page=100&sort=updated` | 200 | token_keyless_public_api | q=stars:0..100 free api no key; page=4; ms=3983.0; returned=100; reset= |
| 2026-12-30T03:50:15Z | D03.p5 | `https://api.github.com/search/repositories?q=stars%3A0..100+free+api+no+key&page=5&per_page=100&sort=updated` | 200 | token_keyless_public_api | q=stars:0..100 free api no key; page=5; ms=3729.6; returned=100; reset= |
| 2026-12-30T03:50:19Z | D03.p6 | `https://api.github.com/search/repositories?q=stars%3A0..100+free+api+no+key&page=6&per_page=100&sort=updated` | 200 | token_keyless_public_api | q=stars:0..100 free api no key; page=6; ms=3766.1; returned=100; reset= |
| 2026-12-30T03:50:23Z | D03.p7 | `https://api.github.com/search/repositories?q=stars%3A0..100+free+api+no+key&page=7&per_page=100&sort=updated` | 200 | token_keyless_public_api | q=stars:0..100 free api no key; page=7; ms=3316.4; returned=100; reset= |
| 2026-12-30T03:50:27Z | D03.p8 | `https://api.github.com/search/repositories?q=stars%3A0..100+free+api+no+key&page=8&per_page=100&sort=updated` | 200 | token_keyless_public_api | q=stars:0..100 free api no key; page=8; ms=3424.3; returned=100; reset= |
| 2026-12-30T03:50:30Z | D03.p9 | `https://api.github.com/search/repositories?q=stars%3A0..100+free+api+no+key&page=9&per_page=100&sort=updated` | 200 | token_keyless_public_api | q=stars:0..100 free api no key; page=9; ms=3080.2; returned=100; reset= |
| 2026-12-30T03:50:34Z | D03.p10 | `https://api.github.com/search/repositories?q=stars%3A0..100+free+api+no+key&page=10&per_page=100&sort=updated` | 200 | token_keyless_public_api | q=stars:0..100 free api no key; page=10; ms=3526.2; returned=100; reset= |
| 2026-12-30T03:50:38Z | D04.p2 | `https://api.github.com/search/repositories?q=stars%3A0..100+agent+skills&page=2&per_page=100&sort=updated` | 200 | token_keyless_public_api | q=stars:0..100 agent skills; page=2; ms=2919.2; returned=100; reset= |
| 2026-12-30T03:50:42Z | D04.p3 | `https://api.github.com/search/repositories?q=stars%3A0..100+agent+skills&page=3&per_page=100&sort=updated` | 200 | token_keyless_public_api | q=stars:0..100 agent skills; page=3; ms=4232.0; returned=100; reset= |
| 2026-12-30T03:50:46Z | D04.p4 | `https://api.github.com/search/repositories?q=stars%3A0..100+agent+skills&page=4&per_page=100&sort=updated` | 200 | token_keyless_public_api | q=stars:0..100 agent skills; page=4; ms=3001.8; returned=100; reset= |
| 2026-12-30T03:50:49Z | D05.p2 | `https://api.github.com/search/repositories?q=stars%3A0..100+computer+use&page=2&per_page=100&sort=updated` | 200 | token_keyless_public_api | q=stars:0..100 computer use; page=2; ms=3074.6; returned=100; reset= |
| 2026-12-30T03:50:52Z | D05.p3 | `https://api.github.com/search/repositories?q=stars%3A0..100+computer+use&page=3&per_page=100&sort=updated` | 200 | token_keyless_public_api | q=stars:0..100 computer use; page=3; ms=2899.4; returned=100; reset= |
| 2026-12-30T03:50:56Z | D05.p4 | `https://api.github.com/search/repositories?q=stars%3A0..100+computer+use&page=4&per_page=100&sort=updated` | 200 | token_keyless_public_api | q=stars:0..100 computer use; page=4; ms=3463.7; returned=100; reset= |
| 2026-12-30T03:50:59Z | D05.p5 | `https://api.github.com/search/repositories?q=stars%3A0..100+computer+use&page=5&per_page=100&sort=updated` | 200 | token_keyless_public_api | q=stars:0..100 computer use; page=5; ms=2971.9; returned=100; reset= |
| 2026-12-30T03:51:03Z | D05.p6 | `https://api.github.com/search/repositories?q=stars%3A0..100+computer+use&page=6&per_page=100&sort=updated` | 200 | token_keyless_public_api | q=stars:0..100 computer use; page=6; ms=3159.9; returned=100; reset= |
| 2026-12-30T03:51:06Z | D05.p7 | `https://api.github.com/search/repositories?q=stars%3A0..100+computer+use&page=7&per_page=100&sort=updated` | 200 | token_keyless_public_api | q=stars:0..100 computer use; page=7; ms=3117.0; returned=100; reset= |
| 2026-12-30T03:51:11Z | D05.p8 | `https://api.github.com/search/repositories?q=stars%3A0..100+computer+use&page=8&per_page=100&sort=updated` | 200 | token_keyless_public_api | q=stars:0..100 computer use; page=8; ms=3872.9; returned=100; reset= |
| 2026-12-30T03:51:14Z | D05.p9 | `https://api.github.com/search/repositories?q=stars%3A0..100+computer+use&page=9&per_page=100&sort=updated` | 200 | token_keyless_public_api | q=stars:0..100 computer use; page=9; ms=2962.8; returned=100; reset= |
| 2026-12-30T03:51:18Z | D05.p10 | `https://api.github.com/search/repositories?q=stars%3A0..100+computer+use&page=10&per_page=100&sort=updated` | 200 | token_keyless_public_api | q=stars:0..100 computer use; page=10; ms=3548.6; returned=100; reset= |
| 2026-12-30T03:51:53Z | M0 | `https://api.github.com/repos/dthinkr/openrouter-uptime` | 200 | public_repo_read | repo=dthinkr/openrouter-uptime; stars=3; pushed=2026-12-30T03:46:33Z; ms=616.1 |
| 2026-12-30T03:51:54Z | R0 | `https://api.github.com/repos/dthinkr/openrouter-uptime/releases` | 200 | public_repo_read | repo=dthinkr/openrouter-uptime; stars=3; pushed=2026-12-30T03:46:33Z; ms=319.6 |
| 2026-12-30T03:51:55Z | T0 | `https://api.github.com/repos/dthinkr/openrouter-uptime/tags` | 200 | public_repo_read | repo=dthinkr/openrouter-uptime; stars=3; pushed=2026-12-30T03:46:33Z; ms=458.9 |
| 2026-12-30T03:51:55Z | M1 | `https://api.github.com/repos/copernicusjones/ai-stack-pricing-mcp` | 200 | public_repo_read | repo=copernicusjones/ai-stack-pricing-mcp; stars=0; pushed=2026-12-30T03:40:58Z; ms=556.9 |
| 2026-12-30T03:51:56Z | R1 | `https://api.github.com/repos/copernicusjones/ai-stack-pricing-mcp/releases` | 200 | public_repo_read | repo=copernicusjones/ai-stack-pricing-mcp; stars=0; pushed=2026-12-30T03:40:58Z; ms=348.5 |
| 2026-12-30T03:51:56Z | T1 | `https://api.github.com/repos/copernicusjones/ai-stack-pricing-mcp/tags` | 200 | public_repo_read | repo=copernicusjones/ai-stack-pricing-mcp; stars=0; pushed=2026-12-30T03:40:58Z; ms=384.1 |
| 2026-12-30T03:51:57Z | M2 | `https://api.github.com/repos/f-tiger/verified-ai-free-tiers` | 200 | public_repo_read | repo=f-tiger/verified-ai-free-tiers; stars=1; pushed=2026-12-30T03:37:16Z; ms=430.6 |
| 2026-12-30T03:51:57Z | R2 | `https://api.github.com/repos/f-tiger/verified-ai-free-tiers/releases` | 200 | public_repo_read | repo=f-tiger/verified-ai-free-tiers; stars=1; pushed=2026-12-30T03:37:16Z; ms=358.3 |
| 2026-12-30T03:51:58Z | T2 | `https://api.github.com/repos/f-tiger/verified-ai-free-tiers/tags` | 200 | public_repo_read | repo=f-tiger/verified-ai-free-tiers; stars=1; pushed=2026-12-30T03:37:16Z; ms=413.7 |
| 2026-12-30T03:51:58Z | M3 | `https://api.github.com/repos/AndrewAvery7/promptspend` | 200 | public_repo_read | repo=AndrewAvery7/promptspend; stars=1; pushed=2026-12-30T03:46:38Z; ms=426.1 |
| 2026-12-30T03:51:59Z | R3 | `https://api.github.com/repos/AndrewAvery7/promptspend/releases` | 200 | public_repo_read | repo=AndrewAvery7/promptspend; stars=1; pushed=2026-12-30T03:46:38Z; ms=441.0 |
| 2026-12-30T03:52:00Z | T3 | `https://api.github.com/repos/AndrewAvery7/promptspend/tags` | 200 | public_repo_read | repo=AndrewAvery7/promptspend; stars=1; pushed=2026-12-30T03:46:38Z; ms=377.1 |
| 2026-12-30T03:52:00Z | M4 | `https://api.github.com/repos/XOF-ops/XOF-ops-elpida-guest-chamber` | 200 | public_repo_read | repo=XOF-ops/XOF-ops-elpida-guest-chamber; stars=0; pushed=2026-12-30T00:41:37Z; ms=454.9 |
| 2026-12-30T03:52:01Z | R4 | `https://api.github.com/repos/XOF-ops/XOF-ops-elpida-guest-chamber/releases` | 200 | public_repo_read | repo=XOF-ops/XOF-ops-elpida-guest-chamber; stars=0; pushed=2026-12-30T00:41:37Z; ms=327.8 |
| 2026-12-30T03:52:01Z | T4 | `https://api.github.com/repos/XOF-ops/XOF-ops-elpida-guest-chamber/tags` | 200 | public_repo_read | repo=XOF-ops/XOF-ops-elpida-guest-chamber; stars=0; pushed=2026-12-30T00:41:37Z; ms=374.2 |
| 2026-12-30T03:52:02Z | M5 | `https://api.github.com/repos/2troll/kansai-radar` | 200 | public_repo_read | repo=2troll/kansai-radar; stars=0; pushed=2026-12-29T23:55:29Z; ms=485.7 |
| 2026-12-30T03:52:02Z | R5 | `https://api.github.com/repos/2troll/kansai-radar/releases` | 200 | public_repo_read | repo=2troll/kansai-radar; stars=0; pushed=2026-12-29T23:55:29Z; ms=301.8 |
| 2026-12-30T03:52:03Z | T5 | `https://api.github.com/repos/2troll/kansai-radar/tags` | 200 | public_repo_read | repo=2troll/kansai-radar; stars=0; pushed=2026-12-29T23:55:29Z; ms=384.0 |
| 2026-12-30T03:52:03Z | M6 | `https://api.github.com/repos/IOServicesLabs/searchio` | 200 | public_repo_read | repo=IOServicesLabs/searchio; stars=0; pushed=2026-12-29T23:04:00Z; ms=489.3 |
| 2026-12-30T03:52:04Z | R6 | `https://api.github.com/repos/IOServicesLabs/searchio/releases` | 200 | public_repo_read | repo=IOServicesLabs/searchio; stars=0; pushed=2026-12-29T23:04:00Z; ms=367.7 |
| 2026-12-30T03:52:05Z | T6 | `https://api.github.com/repos/IOServicesLabs/searchio/tags` | 200 | public_repo_read | repo=IOServicesLabs/searchio; stars=0; pushed=2026-12-29T23:04:00Z; ms=367.0 |
| 2026-12-30T03:52:05Z | M7 | `https://api.github.com/repos/keenableai/keenable-sdk` | 200 | public_repo_read | repo=keenableai/keenable-sdk; stars=6; pushed=2026-12-29T18:47:14Z; ms=571.0 |
| 2026-12-30T03:52:06Z | R7 | `https://api.github.com/repos/keenableai/keenable-sdk/releases` | 200 | public_repo_read | repo=keenableai/keenable-sdk; stars=6; pushed=2026-12-29T18:47:14Z; ms=653.7 |
| 2026-12-30T03:52:07Z | T7 | `https://api.github.com/repos/keenableai/keenable-sdk/tags` | 200 | public_repo_read | repo=keenableai/keenable-sdk; stars=6; pushed=2026-12-29T18:47:14Z; ms=465.1 |
| 2026-12-30T03:52:08Z | M8 | `https://api.github.com/repos/saya-ch/keyless-llm` | 200 | public_repo_read | repo=saya-ch/keyless-llm; stars=1; pushed=2026-12-29T15:47:25Z; ms=767.4 |
| 2026-12-30T03:52:08Z | R8 | `https://api.github.com/repos/saya-ch/keyless-llm/releases` | 200 | public_repo_read | repo=saya-ch/keyless-llm; stars=1; pushed=2026-12-29T15:47:25Z; ms=421.2 |
| 2026-12-30T03:52:09Z | T8 | `https://api.github.com/repos/saya-ch/keyless-llm/tags` | 200 | public_repo_read | repo=saya-ch/keyless-llm; stars=1; pushed=2026-12-29T15:47:25Z; ms=379.8 |
| 2026-12-30T03:52:09Z | M9 | `https://api.github.com/repos/keenableai/langchain-keenable` | 200 | public_repo_read | repo=keenableai/langchain-keenable; stars=0; pushed=2026-12-29T15:16:20Z; ms=525.8 |
| 2026-12-30T03:52:10Z | R9 | `https://api.github.com/repos/keenableai/langchain-keenable/releases` | 200 | public_repo_read | repo=keenableai/langchain-keenable; stars=0; pushed=2026-12-29T15:16:20Z; ms=449.0 |
| 2026-12-30T03:52:11Z | T9 | `https://api.github.com/repos/keenableai/langchain-keenable/tags` | 200 | public_repo_read | repo=keenableai/langchain-keenable; stars=0; pushed=2026-12-29T15:16:20Z; ms=431.5 |
| 2026-12-30T03:52:11Z | M10 | `https://api.github.com/repos/beasaltfish/panseek` | 200 | public_repo_read | repo=beasaltfish/panseek; stars=0; pushed=2026-12-29T14:42:43Z; ms=456.6 |
| 2026-12-30T03:52:12Z | R10 | `https://api.github.com/repos/beasaltfish/panseek/releases` | 200 | public_repo_read | repo=beasaltfish/panseek; stars=0; pushed=2026-12-29T14:42:43Z; ms=417.9 |
| 2026-12-30T03:52:12Z | T10 | `https://api.github.com/repos/beasaltfish/panseek/tags` | 200 | public_repo_read | repo=beasaltfish/panseek; stars=0; pushed=2026-12-29T14:42:43Z; ms=418.9 |
| 2026-12-30T03:52:13Z | M11 | `https://api.github.com/repos/jamesandrs/bansos-router-go` | 200 | public_repo_read | repo=jamesandrs/bansos-router-go; stars=1; pushed=2026-12-29T14:37:17Z; ms=456.5 |
| 2026-12-30T03:52:14Z | R11 | `https://api.github.com/repos/jamesandrs/bansos-router-go/releases` | 200 | public_repo_read | repo=jamesandrs/bansos-router-go; stars=1; pushed=2026-12-29T14:37:17Z; ms=557.3 |
| 2026-12-30T03:52:14Z | T11 | `https://api.github.com/repos/jamesandrs/bansos-router-go/tags` | 200 | public_repo_read | repo=jamesandrs/bansos-router-go; stars=1; pushed=2026-12-29T14:37:17Z; ms=369.7 |
| 2026-12-30T03:52:15Z | M12 | `https://api.github.com/repos/pxlcrtiv/position-guard` | 200 | public_repo_read | repo=pxlcrtiv/position-guard; stars=0; pushed=2026-12-29T12:07:40Z; ms=466.2 |
| 2026-12-30T03:52:15Z | R12 | `https://api.github.com/repos/pxlcrtiv/position-guard/releases` | 200 | public_repo_read | repo=pxlcrtiv/position-guard; stars=0; pushed=2026-12-29T12:07:40Z; ms=359.3 |
| 2026-12-30T03:52:16Z | T12 | `https://api.github.com/repos/pxlcrtiv/position-guard/tags` | 200 | public_repo_read | repo=pxlcrtiv/position-guard; stars=0; pushed=2026-12-29T12:07:40Z; ms=396.2 |
| 2026-12-30T03:52:16Z | M13 | `https://api.github.com/repos/pxlcrtiv/pocket-eval` | 200 | public_repo_read | repo=pxlcrtiv/pocket-eval; stars=1; pushed=2026-12-29T12:07:36Z; ms=468.8 |
| 2026-12-30T03:52:17Z | R13 | `https://api.github.com/repos/pxlcrtiv/pocket-eval/releases` | 200 | public_repo_read | repo=pxlcrtiv/pocket-eval; stars=1; pushed=2026-12-29T12:07:36Z; ms=318.1 |
| 2026-12-30T03:52:17Z | T13 | `https://api.github.com/repos/pxlcrtiv/pocket-eval/tags` | 200 | public_repo_read | repo=pxlcrtiv/pocket-eval; stars=1; pushed=2026-12-29T12:07:36Z; ms=361.7 |
| 2026-12-30T03:52:18Z | M14 | `https://api.github.com/repos/Shreyash021104/ai-agent` | 200 | public_repo_read | repo=Shreyash021104/ai-agent; stars=0; pushed=2026-12-29T07:39:49Z; ms=455.0 |
| 2026-12-30T03:52:18Z | R14 | `https://api.github.com/repos/Shreyash021104/ai-agent/releases` | 200 | public_repo_read | repo=Shreyash021104/ai-agent; stars=0; pushed=2026-12-29T07:39:49Z; ms=307.7 |
| 2026-12-30T03:52:19Z | T14 | `https://api.github.com/repos/Shreyash021104/ai-agent/tags` | 200 | public_repo_read | repo=Shreyash021104/ai-agent; stars=0; pushed=2026-12-29T07:39:49Z; ms=450.6 |
| 2026-12-30T03:52:20Z | M15 | `https://api.github.com/repos/aliabbas-muhammadi/citation-rag` | 200 | public_repo_read | repo=aliabbas-muhammadi/citation-rag; stars=4; pushed=2026-12-29T13:17:35Z; ms=433.9 |
| 2026-12-30T03:52:20Z | R15 | `https://api.github.com/repos/aliabbas-muhammadi/citation-rag/releases` | 200 | public_repo_read | repo=aliabbas-muhammadi/citation-rag; stars=4; pushed=2026-12-29T13:17:35Z; ms=343.1 |
| 2026-12-30T03:52:21Z | T15 | `https://api.github.com/repos/aliabbas-muhammadi/citation-rag/tags` | 200 | public_repo_read | repo=aliabbas-muhammadi/citation-rag; stars=4; pushed=2026-12-29T13:17:35Z; ms=388.0 |
| 2026-12-30T03:52:21Z | M16 | `https://api.github.com/repos/aliabbas-muhammadi/judgelab` | 200 | public_repo_read | repo=aliabbas-muhammadi/judgelab; stars=3; pushed=2026-12-29T13:17:36Z; ms=475.3 |
| 2026-12-30T03:52:22Z | R16 | `https://api.github.com/repos/aliabbas-muhammadi/judgelab/releases` | 200 | public_repo_read | repo=aliabbas-muhammadi/judgelab; stars=3; pushed=2026-12-29T13:17:36Z; ms=322.9 |
| 2026-12-30T03:52:22Z | T16 | `https://api.github.com/repos/aliabbas-muhammadi/judgelab/tags` | 200 | public_repo_read | repo=aliabbas-muhammadi/judgelab; stars=3; pushed=2026-12-29T13:17:36Z; ms=484.7 |
| 2026-12-30T03:52:23Z | M17 | `https://api.github.com/repos/xonoxitron/caplock` | 200 | public_repo_read | repo=xonoxitron/caplock; stars=0; pushed=2026-12-28T15:13:48Z; ms=387.3 |
| 2026-12-30T03:52:24Z | R17 | `https://api.github.com/repos/xonoxitron/caplock/releases` | 200 | public_repo_read | repo=xonoxitron/caplock; stars=0; pushed=2026-12-28T15:13:48Z; ms=515.4 |
| 2026-12-30T03:52:24Z | T17 | `https://api.github.com/repos/xonoxitron/caplock/tags` | 200 | public_repo_read | repo=xonoxitron/caplock; stars=0; pushed=2026-12-28T15:13:48Z; ms=435.3 |
| 2026-12-30T03:52:25Z | M18 | `https://api.github.com/repos/piratesshield/X-IT` | 200 | public_repo_read | repo=piratesshield/X-IT; stars=1; pushed=2026-12-28T12:48:31Z; ms=486.7 |
| 2026-12-30T03:52:25Z | R18 | `https://api.github.com/repos/piratesshield/X-IT/releases` | 200 | public_repo_read | repo=piratesshield/X-IT; stars=1; pushed=2026-12-28T12:48:31Z; ms=363.2 |
| 2026-12-30T03:52:26Z | T18 | `https://api.github.com/repos/piratesshield/X-IT/tags` | 200 | public_repo_read | repo=piratesshield/X-IT; stars=1; pushed=2026-12-28T12:48:31Z; ms=381.0 |
| 2026-12-30T03:52:27Z | M19 | `https://api.github.com/repos/keenableai/lfx-keenable` | 200 | public_repo_read | repo=keenableai/lfx-keenable; stars=0; pushed=2026-12-28T12:41:58Z; ms=477.7 |
| 2026-12-30T03:52:27Z | R19 | `https://api.github.com/repos/keenableai/lfx-keenable/releases` | 200 | public_repo_read | repo=keenableai/lfx-keenable; stars=0; pushed=2026-12-28T12:41:58Z; ms=387.4 |
| 2026-12-30T03:52:28Z | T19 | `https://api.github.com/repos/keenableai/lfx-keenable/tags` | 200 | public_repo_read | repo=keenableai/lfx-keenable; stars=0; pushed=2026-12-28T12:41:58Z; ms=476.0 |
| 2026-12-30T03:52:28Z | M20 | `https://api.github.com/repos/chinaselection-01/stwadd-chat` | 200 | public_repo_read | repo=chinaselection-01/stwadd-chat; stars=0; pushed=2026-12-28T02:54:27Z; ms=428.1 |
| 2026-12-30T03:52:29Z | R20 | `https://api.github.com/repos/chinaselection-01/stwadd-chat/releases` | 200 | public_repo_read | repo=chinaselection-01/stwadd-chat; stars=0; pushed=2026-12-28T02:54:27Z; ms=331.4 |
| 2026-12-30T03:52:29Z | T20 | `https://api.github.com/repos/chinaselection-01/stwadd-chat/tags` | 200 | public_repo_read | repo=chinaselection-01/stwadd-chat; stars=0; pushed=2026-12-28T02:54:27Z; ms=382.7 |
| 2026-12-30T03:52:30Z | M21 | `https://api.github.com/repos/larplaw/LeakCode` | 200 | public_repo_read | repo=larplaw/LeakCode; stars=0; pushed=2026-12-29T23:36:41Z; ms=468.6 |
| 2026-12-30T03:52:30Z | R21 | `https://api.github.com/repos/larplaw/LeakCode/releases` | 200 | public_repo_read | repo=larplaw/LeakCode; stars=0; pushed=2026-12-29T23:36:41Z; ms=445.1 |
| 2026-12-30T03:52:31Z | T21 | `https://api.github.com/repos/larplaw/LeakCode/tags` | 200 | public_repo_read | repo=larplaw/LeakCode; stars=0; pushed=2026-12-29T23:36:41Z; ms=386.3 |
| 2026-12-30T03:52:32Z | M22 | `https://api.github.com/repos/frosty-sys/rnatv` | 200 | public_repo_read | repo=frosty-sys/rnatv; stars=3; pushed=2026-12-27T04:47:24Z; ms=581.8 |
| 2026-12-30T03:52:32Z | R22 | `https://api.github.com/repos/frosty-sys/rnatv/releases` | 200 | public_repo_read | repo=frosty-sys/rnatv; stars=3; pushed=2026-12-27T04:47:24Z; ms=548.5 |
| 2026-12-30T03:52:33Z | T22 | `https://api.github.com/repos/frosty-sys/rnatv/tags` | 200 | public_repo_read | repo=frosty-sys/rnatv; stars=3; pushed=2026-12-27T04:47:24Z; ms=503.9 |
| 2026-12-30T03:52:34Z | M23 | `https://api.github.com/repos/Trysac/u1307-rag-docs-starter` | 200 | public_repo_read | repo=Trysac/u1307-rag-docs-starter; stars=0; pushed=2026-12-26T18:41:17Z; ms=475.3 |
| 2026-12-30T03:52:34Z | R23 | `https://api.github.com/repos/Trysac/u1307-rag-docs-starter/releases` | 200 | public_repo_read | repo=Trysac/u1307-rag-docs-starter; stars=0; pushed=2026-12-26T18:41:17Z; ms=344.1 |
| 2026-12-30T03:52:35Z | T23 | `https://api.github.com/repos/Trysac/u1307-rag-docs-starter/tags` | 200 | public_repo_read | repo=Trysac/u1307-rag-docs-starter; stars=0; pushed=2026-12-26T18:41:17Z; ms=419.7 |
| 2026-12-30T03:52:35Z | M24 | `https://api.github.com/repos/Yanir-R/ai-portfolio-kit` | 200 | public_repo_read | repo=Yanir-R/ai-portfolio-kit; stars=0; pushed=2026-12-26T11:23:57Z; ms=410.4 |
| 2026-12-30T03:52:36Z | R24 | `https://api.github.com/repos/Yanir-R/ai-portfolio-kit/releases` | 200 | public_repo_read | repo=Yanir-R/ai-portfolio-kit; stars=0; pushed=2026-12-26T11:23:57Z; ms=308.9 |
| 2026-12-30T03:52:36Z | T24 | `https://api.github.com/repos/Yanir-R/ai-portfolio-kit/tags` | 200 | public_repo_read | repo=Yanir-R/ai-portfolio-kit; stars=0; pushed=2026-12-26T11:23:57Z; ms=377.9 |
| 2026-12-30T03:52:37Z | M25 | `https://api.github.com/repos/Trysac/bolete-operations-agent` | 200 | public_repo_read | repo=Trysac/bolete-operations-agent; stars=0; pushed=2026-12-26T08:23:48Z; ms=406.2 |
| 2026-12-30T03:52:37Z | R25 | `https://api.github.com/repos/Trysac/bolete-operations-agent/releases` | 200 | public_repo_read | repo=Trysac/bolete-operations-agent; stars=0; pushed=2026-12-26T08:23:48Z; ms=313.0 |
| 2026-12-30T03:52:38Z | T25 | `https://api.github.com/repos/Trysac/bolete-operations-agent/tags` | 200 | public_repo_read | repo=Trysac/bolete-operations-agent; stars=0; pushed=2026-12-26T08:23:48Z; ms=423.0 |
| 2026-12-30T03:52:38Z | M26 | `https://api.github.com/repos/jmrplens/libgen-mcp` | 200 | public_repo_read | repo=jmrplens/libgen-mcp; stars=60; pushed=2026-12-28T07:12:19Z; ms=396.3 |
| 2026-12-30T03:52:39Z | R26 | `https://api.github.com/repos/jmrplens/libgen-mcp/releases` | 200 | public_repo_read | repo=jmrplens/libgen-mcp; stars=60; pushed=2026-12-28T07:12:19Z; ms=646.3 |
| 2026-12-30T03:52:40Z | T26 | `https://api.github.com/repos/jmrplens/libgen-mcp/tags` | 200 | public_repo_read | repo=jmrplens/libgen-mcp; stars=60; pushed=2026-12-28T07:12:19Z; ms=478.7 |
| 2026-12-30T03:52:41Z | M27 | `https://api.github.com/repos/SUDARSHANCHAUDHARI/OmniUIAgents` | 200 | public_repo_read | repo=SUDARSHANCHAUDHARI/OmniUIAgents; stars=1; pushed=2026-12-25T17:00:33Z; ms=490.5 |
| 2026-12-30T03:52:41Z | R27 | `https://api.github.com/repos/SUDARSHANCHAUDHARI/OmniUIAgents/releases` | 200 | public_repo_read | repo=SUDARSHANCHAUDHARI/OmniUIAgents; stars=1; pushed=2026-12-25T17:00:33Z; ms=370.2 |
| 2026-12-30T03:52:42Z | T27 | `https://api.github.com/repos/SUDARSHANCHAUDHARI/OmniUIAgents/tags` | 200 | public_repo_read | repo=SUDARSHANCHAUDHARI/OmniUIAgents; stars=1; pushed=2026-12-25T17:00:33Z; ms=412.4 |
| 2026-12-30T03:52:42Z | M28 | `https://api.github.com/repos/s4hibsaifi-ai/FreeLLMRouter` | 200 | public_repo_read | repo=s4hibsaifi-ai/FreeLLMRouter; stars=0; pushed=2026-12-25T13:30:23Z; ms=482.5 |
| 2026-12-30T03:52:43Z | R28 | `https://api.github.com/repos/s4hibsaifi-ai/FreeLLMRouter/releases` | 200 | public_repo_read | repo=s4hibsaifi-ai/FreeLLMRouter; stars=0; pushed=2026-12-25T13:30:23Z; ms=416.7 |
| 2026-12-30T03:52:43Z | T28 | `https://api.github.com/repos/s4hibsaifi-ai/FreeLLMRouter/tags` | 200 | public_repo_read | repo=s4hibsaifi-ai/FreeLLMRouter; stars=0; pushed=2026-12-25T13:30:23Z; ms=389.7 |
| 2026-12-30T03:52:44Z | M29 | `https://api.github.com/repos/Baron197/agentic-research-assistant` | 200 | public_repo_read | repo=Baron197/agentic-research-assistant; stars=0; pushed=2026-12-25T04:30:48Z; ms=465.7 |
| 2026-12-30T03:52:44Z | R29 | `https://api.github.com/repos/Baron197/agentic-research-assistant/releases` | 200 | public_repo_read | repo=Baron197/agentic-research-assistant; stars=0; pushed=2026-12-25T04:30:48Z; ms=308.3 |
| 2026-12-30T03:52:45Z | T29 | `https://api.github.com/repos/Baron197/agentic-research-assistant/tags` | 200 | public_repo_read | repo=Baron197/agentic-research-assistant; stars=0; pushed=2026-12-25T04:30:48Z; ms=379.3 |
| 2026-12-30T03:52:46Z | M30 | `https://api.github.com/repos/kurtvalcorza/agentic-research` | 200 | public_repo_read | repo=kurtvalcorza/agentic-research; stars=0; pushed=2026-12-25T05:25:07Z; ms=461.2 |
| 2026-12-30T03:52:46Z | R30 | `https://api.github.com/repos/kurtvalcorza/agentic-research/releases` | 200 | public_repo_read | repo=kurtvalcorza/agentic-research; stars=0; pushed=2026-12-25T05:25:07Z; ms=341.3 |
| 2026-12-30T03:52:47Z | T30 | `https://api.github.com/repos/kurtvalcorza/agentic-research/tags` | 200 | public_repo_read | repo=kurtvalcorza/agentic-research; stars=0; pushed=2026-12-25T05:25:07Z; ms=377.2 |
| 2026-12-30T03:52:47Z | M31 | `https://api.github.com/repos/hccccc01333/dsh-eval` | 200 | public_repo_read | repo=hccccc01333/dsh-eval; stars=6; pushed=2026-12-24T13:08:03Z; ms=537.6 |
| 2026-12-30T03:52:48Z | R31 | `https://api.github.com/repos/hccccc01333/dsh-eval/releases` | 200 | public_repo_read | repo=hccccc01333/dsh-eval; stars=6; pushed=2026-12-24T13:08:03Z; ms=593.7 |
| 2026-12-30T03:52:49Z | T31 | `https://api.github.com/repos/hccccc01333/dsh-eval/tags` | 200 | public_repo_read | repo=hccccc01333/dsh-eval; stars=6; pushed=2026-12-24T13:08:03Z; ms=542.4 |
| 2026-12-30T03:52:49Z | M32 | `https://api.github.com/repos/mainulBUBT/TierMux` | 200 | public_repo_read | repo=mainulBUBT/TierMux; stars=4; pushed=2026-12-24T11:37:03Z; ms=451.8 |
| 2026-12-30T03:52:50Z | R32 | `https://api.github.com/repos/mainulBUBT/TierMux/releases` | 200 | public_repo_read | repo=mainulBUBT/TierMux; stars=4; pushed=2026-12-24T11:37:03Z; ms=317.9 |
| 2026-12-30T03:52:50Z | T32 | `https://api.github.com/repos/mainulBUBT/TierMux/tags` | 200 | public_repo_read | repo=mainulBUBT/TierMux; stars=4; pushed=2026-12-24T11:37:03Z; ms=409.0 |
| 2026-12-30T03:52:51Z | M33 | `https://api.github.com/repos/chefnero2999/OmniLLM` | 200 | public_repo_read | repo=chefnero2999/OmniLLM; stars=4; pushed=2026-12-24T09:49:11Z; ms=528.9 |
| 2026-12-30T03:52:52Z | R33 | `https://api.github.com/repos/chefnero2999/OmniLLM/releases` | 200 | public_repo_read | repo=chefnero2999/OmniLLM; stars=4; pushed=2026-12-24T09:49:11Z; ms=495.9 |
| 2026-12-30T03:52:52Z | T33 | `https://api.github.com/repos/chefnero2999/OmniLLM/tags` | 200 | public_repo_read | repo=chefnero2999/OmniLLM; stars=4; pushed=2026-12-24T09:49:11Z; ms=590.0 |
| 2026-12-30T03:52:53Z | M34 | `https://api.github.com/repos/pkuinfo/pku-harness` | 200 | public_repo_read | repo=pkuinfo/pku-harness; stars=1; pushed=2026-12-24T07:55:57Z; ms=502.4 |
| 2026-12-30T03:52:54Z | R34 | `https://api.github.com/repos/pkuinfo/pku-harness/releases` | 200 | public_repo_read | repo=pkuinfo/pku-harness; stars=1; pushed=2026-12-24T07:55:57Z; ms=1001.9 |
| 2026-12-30T03:52:55Z | T34 | `https://api.github.com/repos/pkuinfo/pku-harness/tags` | 200 | public_repo_read | repo=pkuinfo/pku-harness; stars=1; pushed=2026-12-24T07:55:57Z; ms=431.1 |
| 2026-12-30T03:52:55Z | M35 | `https://api.github.com/repos/pablopis/shipyourllm-starter` | 200 | public_repo_read | repo=pablopis/shipyourllm-starter; stars=0; pushed=2026-12-23T14:58:13Z; ms=478.7 |
| 2026-12-30T03:52:56Z | R35 | `https://api.github.com/repos/pablopis/shipyourllm-starter/releases` | 200 | public_repo_read | repo=pablopis/shipyourllm-starter; stars=0; pushed=2026-12-23T14:58:13Z; ms=395.0 |
| 2026-12-30T03:52:57Z | T35 | `https://api.github.com/repos/pablopis/shipyourllm-starter/tags` | 200 | public_repo_read | repo=pablopis/shipyourllm-starter; stars=0; pushed=2026-12-23T14:58:13Z; ms=377.9 |
| 2026-12-30T03:52:57Z | M36 | `https://api.github.com/repos/zaidwhy/github-pr-agent` | 200 | public_repo_read | repo=zaidwhy/github-pr-agent; stars=1; pushed=2026-12-23T08:48:19Z; ms=495.5 |
| 2026-12-30T03:52:58Z | R36 | `https://api.github.com/repos/zaidwhy/github-pr-agent/releases` | 200 | public_repo_read | repo=zaidwhy/github-pr-agent; stars=1; pushed=2026-12-23T08:48:19Z; ms=330.3 |
| 2026-12-30T03:52:58Z | T36 | `https://api.github.com/repos/zaidwhy/github-pr-agent/tags` | 200 | public_repo_read | repo=zaidwhy/github-pr-agent; stars=1; pushed=2026-12-23T08:48:19Z; ms=416.8 |
| 2026-12-30T03:52:59Z | M37 | `https://api.github.com/repos/jinhuang712/pi-lite-web` | 200 | public_repo_read | repo=jinhuang712/pi-lite-web; stars=0; pushed=2026-12-23T08:11:01Z; ms=439.7 |
| 2026-12-30T03:52:59Z | R37 | `https://api.github.com/repos/jinhuang712/pi-lite-web/releases` | 200 | public_repo_read | repo=jinhuang712/pi-lite-web; stars=0; pushed=2026-12-23T08:11:01Z; ms=326.6 |
| 2026-12-30T03:53:00Z | T37 | `https://api.github.com/repos/jinhuang712/pi-lite-web/tags` | 200 | public_repo_read | repo=jinhuang712/pi-lite-web; stars=0; pushed=2026-12-23T08:11:01Z; ms=382.7 |
| 2026-12-30T03:53:00Z | M38 | `https://api.github.com/repos/heart100313-glitch/heartwood-tooldef-convert` | 200 | public_repo_read | repo=heart100313-glitch/heartwood-tooldef-convert; stars=0; pushed=2026-12-23T06:27:18Z; ms=448.3 |
| 2026-12-30T03:53:01Z | R38 | `https://api.github.com/repos/heart100313-glitch/heartwood-tooldef-convert/releases` | 200 | public_repo_read | repo=heart100313-glitch/heartwood-tooldef-convert; stars=0; pushed=2026-12-23T06:27:18Z; ms=311.2 |
| 2026-12-30T03:53:01Z | T38 | `https://api.github.com/repos/heart100313-glitch/heartwood-tooldef-convert/tags` | 200 | public_repo_read | repo=heart100313-glitch/heartwood-tooldef-convert; stars=0; pushed=2026-12-23T06:27:18Z; ms=400.1 |
| 2026-12-30T03:53:02Z | M39 | `https://api.github.com/repos/heart100313-glitch/tooldef-convert-src` | 200 | public_repo_read | repo=heart100313-glitch/tooldef-convert-src; stars=0; pushed=2026-12-23T06:27:12Z; ms=408.2 |
| 2026-12-30T03:53:02Z | R39 | `https://api.github.com/repos/heart100313-glitch/tooldef-convert-src/releases` | 200 | public_repo_read | repo=heart100313-glitch/tooldef-convert-src; stars=0; pushed=2026-12-23T06:27:12Z; ms=318.6 |
| 2026-12-30T03:53:03Z | T39 | `https://api.github.com/repos/heart100313-glitch/tooldef-convert-src/tags` | 200 | public_repo_read | repo=heart100313-glitch/tooldef-convert-src; stars=0; pushed=2026-12-23T06:27:12Z; ms=367.7 |
| 2026-12-30T03:53:04Z | M40 | `https://api.github.com/repos/illien-dev/svipall` | 200 | public_repo_read | repo=illien-dev/svipall; stars=24; pushed=2026-12-23T00:12:08Z; ms=419.9 |
| 2026-12-30T03:53:05Z | R40 | `https://api.github.com/repos/illien-dev/svipall/releases` | 200 | public_repo_read | repo=illien-dev/svipall; stars=24; pushed=2026-12-23T00:12:08Z; ms=794.8 |
| 2026-12-30T03:53:05Z | T40 | `https://api.github.com/repos/illien-dev/svipall/tags` | 200 | public_repo_read | repo=illien-dev/svipall; stars=24; pushed=2026-12-23T00:12:08Z; ms=437.0 |
| 2026-12-30T03:53:06Z | M41 | `https://api.github.com/repos/arpankernel/palisade` | 200 | public_repo_read | repo=arpankernel/palisade; stars=2; pushed=2026-12-22T18:05:23Z; ms=469.7 |
| 2026-12-30T03:53:06Z | R41 | `https://api.github.com/repos/arpankernel/palisade/releases` | 200 | public_repo_read | repo=arpankernel/palisade; stars=2; pushed=2026-12-22T18:05:23Z; ms=493.6 |
| 2026-12-30T03:53:07Z | T41 | `https://api.github.com/repos/arpankernel/palisade/tags` | 200 | public_repo_read | repo=arpankernel/palisade; stars=2; pushed=2026-12-22T18:05:23Z; ms=431.1 |
| 2026-12-30T03:53:08Z | M42 | `https://api.github.com/repos/hkaanturgut/azure-ai-gateway-in-practice` | 200 | public_repo_read | repo=hkaanturgut/azure-ai-gateway-in-practice; stars=0; pushed=2026-12-22T13:43:09Z; ms=448.8 |
| 2026-12-30T03:53:08Z | R42 | `https://api.github.com/repos/hkaanturgut/azure-ai-gateway-in-practice/releases` | 200 | public_repo_read | repo=hkaanturgut/azure-ai-gateway-in-practice; stars=0; pushed=2026-12-22T13:43:09Z; ms=403.5 |
| 2026-12-30T03:53:09Z | T42 | `https://api.github.com/repos/hkaanturgut/azure-ai-gateway-in-practice/tags` | 200 | public_repo_read | repo=hkaanturgut/azure-ai-gateway-in-practice; stars=0; pushed=2026-12-22T13:43:09Z; ms=397.9 |
| 2026-12-30T03:53:09Z | M43 | `https://api.github.com/repos/AiEnthu2026/complaints-copilot` | 200 | public_repo_read | repo=AiEnthu2026/complaints-copilot; stars=1; pushed=2026-12-25T05:03:09Z; ms=505.1 |
| 2026-12-30T03:53:10Z | R43 | `https://api.github.com/repos/AiEnthu2026/complaints-copilot/releases` | 200 | public_repo_read | repo=AiEnthu2026/complaints-copilot; stars=1; pushed=2026-12-25T05:03:09Z; ms=334.9 |
| 2026-12-30T03:53:10Z | T43 | `https://api.github.com/repos/AiEnthu2026/complaints-copilot/tags` | 200 | public_repo_read | repo=AiEnthu2026/complaints-copilot; stars=1; pushed=2026-12-25T05:03:09Z; ms=374.1 |
| 2026-12-30T03:53:11Z | M44 | `https://api.github.com/repos/lam-Mo/Bemora.lol` | 200 | public_repo_read | repo=lam-Mo/Bemora.lol; stars=8; pushed=2026-12-20T18:05:21Z; ms=474.9 |
| 2026-12-30T03:53:11Z | R44 | `https://api.github.com/repos/lam-Mo/Bemora.lol/releases` | 200 | public_repo_read | repo=lam-Mo/Bemora.lol; stars=8; pushed=2026-12-20T18:05:21Z; ms=339.4 |
| 2026-12-30T03:53:12Z | T44 | `https://api.github.com/repos/lam-Mo/Bemora.lol/tags` | 200 | public_repo_read | repo=lam-Mo/Bemora.lol; stars=8; pushed=2026-12-20T18:05:21Z; ms=412.2 |
| 2026-12-30T03:53:13Z | M45 | `https://api.github.com/repos/imzyrix/streamx-api` | 200 | public_repo_read | repo=imzyrix/streamx-api; stars=3; pushed=2026-12-20T15:21:21Z; ms=413.4 |
| 2026-12-30T03:53:13Z | R45 | `https://api.github.com/repos/imzyrix/streamx-api/releases` | 200 | public_repo_read | repo=imzyrix/streamx-api; stars=3; pushed=2026-12-20T15:21:21Z; ms=343.6 |
| 2026-12-30T03:53:14Z | T45 | `https://api.github.com/repos/imzyrix/streamx-api/tags` | 200 | public_repo_read | repo=imzyrix/streamx-api; stars=3; pushed=2026-12-20T15:21:21Z; ms=418.7 |
| 2026-12-30T03:53:14Z | M46 | `https://api.github.com/repos/onthefox/ReActClaw` | 200 | public_repo_read | repo=onthefox/ReActClaw; stars=0; pushed=2026-12-20T13:57:01Z; ms=479.5 |
| 2026-12-30T03:53:15Z | R46 | `https://api.github.com/repos/onthefox/ReActClaw/releases` | 200 | public_repo_read | repo=onthefox/ReActClaw; stars=0; pushed=2026-12-20T13:57:01Z; ms=354.4 |
| 2026-12-30T03:53:15Z | T46 | `https://api.github.com/repos/onthefox/ReActClaw/tags` | 200 | public_repo_read | repo=onthefox/ReActClaw; stars=0; pushed=2026-12-20T13:57:01Z; ms=402.1 |
| 2026-12-30T03:53:16Z | M47 | `https://api.github.com/repos/Sggin1/dsh-plugins` | 200 | public_repo_read | repo=Sggin1/dsh-plugins; stars=0; pushed=2026-12-20T05:33:00Z; ms=453.7 |
| 2026-12-30T03:53:16Z | R47 | `https://api.github.com/repos/Sggin1/dsh-plugins/releases` | 200 | public_repo_read | repo=Sggin1/dsh-plugins; stars=0; pushed=2026-12-20T05:33:00Z; ms=309.3 |
| 2026-12-30T03:53:17Z | T47 | `https://api.github.com/repos/Sggin1/dsh-plugins/tags` | 200 | public_repo_read | repo=Sggin1/dsh-plugins; stars=0; pushed=2026-12-20T05:33:00Z; ms=374.5 |
| 2026-12-30T03:53:17Z | M48 | `https://api.github.com/repos/ferzkopp/StrixHaloGLM53Setup` | 200 | public_repo_read | repo=ferzkopp/StrixHaloGLM53Setup; stars=0; pushed=2026-12-20T01:15:47Z; ms=443.6 |
| 2026-12-30T03:53:18Z | R48 | `https://api.github.com/repos/ferzkopp/StrixHaloGLM53Setup/releases` | 200 | public_repo_read | repo=ferzkopp/StrixHaloGLM53Setup; stars=0; pushed=2026-12-20T01:15:47Z; ms=310.2 |
| 2026-12-30T03:53:18Z | T48 | `https://api.github.com/repos/ferzkopp/StrixHaloGLM53Setup/tags` | 200 | public_repo_read | repo=ferzkopp/StrixHaloGLM53Setup; stars=0; pushed=2026-12-20T01:15:47Z; ms=376.9 |
| 2026-12-30T03:53:19Z | M49 | `https://api.github.com/repos/datakoot/base-intel-mcp` | 200 | public_repo_read | repo=datakoot/base-intel-mcp; stars=0; pushed=2026-12-19T23:17:52Z; ms=667.8 |
| 2026-12-30T03:53:20Z | R49 | `https://api.github.com/repos/datakoot/base-intel-mcp/releases` | 200 | public_repo_read | repo=datakoot/base-intel-mcp; stars=0; pushed=2026-12-19T23:17:52Z; ms=288.1 |
| 2026-12-30T03:53:20Z | T49 | `https://api.github.com/repos/datakoot/base-intel-mcp/tags` | 200 | public_repo_read | repo=datakoot/base-intel-mcp; stars=0; pushed=2026-12-19T23:17:52Z; ms=414.1 |
| 2026-12-30T03:53:21Z | M50 | `https://api.github.com/repos/datakoot/regulatory-intel-mcp` | 200 | public_repo_read | repo=datakoot/regulatory-intel-mcp; stars=0; pushed=2026-12-19T23:17:49Z; ms=462.0 |
| 2026-12-30T03:53:21Z | R50 | `https://api.github.com/repos/datakoot/regulatory-intel-mcp/releases` | 200 | public_repo_read | repo=datakoot/regulatory-intel-mcp; stars=0; pushed=2026-12-19T23:17:49Z; ms=312.6 |
| 2026-12-30T03:53:22Z | T50 | `https://api.github.com/repos/datakoot/regulatory-intel-mcp/tags` | 200 | public_repo_read | repo=datakoot/regulatory-intel-mcp; stars=0; pushed=2026-12-19T23:17:49Z; ms=397.2 |
| 2026-12-30T03:53:23Z | M51 | `https://api.github.com/repos/datakoot/domain-intel-mcp` | 200 | public_repo_read | repo=datakoot/domain-intel-mcp; stars=1; pushed=2026-12-19T23:17:47Z; ms=569.6 |
| 2026-12-30T03:53:23Z | R51 | `https://api.github.com/repos/datakoot/domain-intel-mcp/releases` | 200 | public_repo_read | repo=datakoot/domain-intel-mcp; stars=1; pushed=2026-12-19T23:17:47Z; ms=318.5 |
| 2026-12-30T03:53:24Z | T51 | `https://api.github.com/repos/datakoot/domain-intel-mcp/tags` | 200 | public_repo_read | repo=datakoot/domain-intel-mcp; stars=1; pushed=2026-12-19T23:17:47Z; ms=390.6 |
| 2026-12-30T03:53:24Z | M52 | `https://api.github.com/repos/datakoot/weather-intel-mcp` | 200 | public_repo_read | repo=datakoot/weather-intel-mcp; stars=1; pushed=2026-12-19T23:17:45Z; ms=483.3 |
| 2026-12-30T03:53:25Z | R52 | `https://api.github.com/repos/datakoot/weather-intel-mcp/releases` | 200 | public_repo_read | repo=datakoot/weather-intel-mcp; stars=1; pushed=2026-12-19T23:17:45Z; ms=293.5 |
| 2026-12-30T03:53:25Z | T52 | `https://api.github.com/repos/datakoot/weather-intel-mcp/tags` | 200 | public_repo_read | repo=datakoot/weather-intel-mcp; stars=1; pushed=2026-12-19T23:17:45Z; ms=407.4 |
| 2026-12-30T03:53:26Z | M53 | `https://api.github.com/repos/datakoot/market-intel-mcp` | 200 | public_repo_read | repo=datakoot/market-intel-mcp; stars=0; pushed=2026-12-19T23:17:43Z; ms=458.0 |
| 2026-12-30T03:53:26Z | R53 | `https://api.github.com/repos/datakoot/market-intel-mcp/releases` | 200 | public_repo_read | repo=datakoot/market-intel-mcp; stars=0; pushed=2026-12-19T23:17:43Z; ms=307.1 |
| 2026-12-30T03:53:27Z | T53 | `https://api.github.com/repos/datakoot/market-intel-mcp/tags` | 200 | public_repo_read | repo=datakoot/market-intel-mcp; stars=0; pushed=2026-12-19T23:17:43Z; ms=397.9 |
| 2026-12-30T03:53:28Z | M54 | `https://api.github.com/repos/datakoot/economy-intel-mcp` | 200 | public_repo_read | repo=datakoot/economy-intel-mcp; stars=0; pushed=2026-12-19T23:17:41Z; ms=538.8 |
| 2026-12-30T03:53:28Z | R54 | `https://api.github.com/repos/datakoot/economy-intel-mcp/releases` | 200 | public_repo_read | repo=datakoot/economy-intel-mcp; stars=0; pushed=2026-12-19T23:17:41Z; ms=317.8 |
| 2026-12-30T03:53:29Z | T54 | `https://api.github.com/repos/datakoot/economy-intel-mcp/tags` | 200 | public_repo_read | repo=datakoot/economy-intel-mcp; stars=0; pushed=2026-12-19T23:17:41Z; ms=387.4 |
| 2026-12-30T03:53:29Z | M55 | `https://api.github.com/repos/datakoot/filings-intel-mcp` | 200 | public_repo_read | repo=datakoot/filings-intel-mcp; stars=1; pushed=2026-12-19T23:17:39Z; ms=439.4 |
| 2026-12-30T03:53:30Z | R55 | `https://api.github.com/repos/datakoot/filings-intel-mcp/releases` | 200 | public_repo_read | repo=datakoot/filings-intel-mcp; stars=1; pushed=2026-12-19T23:17:39Z; ms=327.6 |
| 2026-12-30T03:53:30Z | T55 | `https://api.github.com/repos/datakoot/filings-intel-mcp/tags` | 200 | public_repo_read | repo=datakoot/filings-intel-mcp; stars=1; pushed=2026-12-19T23:17:39Z; ms=388.5 |
| 2026-12-30T03:53:31Z | M56 | `https://api.github.com/repos/datakoot/package-intel-mcp` | 200 | public_repo_read | repo=datakoot/package-intel-mcp; stars=0; pushed=2026-12-19T23:17:37Z; ms=482.9 |
| 2026-12-30T03:53:31Z | R56 | `https://api.github.com/repos/datakoot/package-intel-mcp/releases` | 200 | public_repo_read | repo=datakoot/package-intel-mcp; stars=0; pushed=2026-12-19T23:17:37Z; ms=328.4 |
| 2026-12-30T03:53:32Z | T56 | `https://api.github.com/repos/datakoot/package-intel-mcp/tags` | 200 | public_repo_read | repo=datakoot/package-intel-mcp; stars=0; pushed=2026-12-19T23:17:37Z; ms=389.4 |
| 2026-12-30T03:53:33Z | M57 | `https://api.github.com/repos/datakoot/security-intel-mcp` | 200 | public_repo_read | repo=datakoot/security-intel-mcp; stars=0; pushed=2026-12-19T23:17:35Z; ms=498.7 |
| 2026-12-30T03:53:33Z | R57 | `https://api.github.com/repos/datakoot/security-intel-mcp/releases` | 200 | public_repo_read | repo=datakoot/security-intel-mcp; stars=0; pushed=2026-12-19T23:17:35Z; ms=349.5 |
| 2026-12-30T03:53:34Z | T57 | `https://api.github.com/repos/datakoot/security-intel-mcp/tags` | 200 | public_repo_read | repo=datakoot/security-intel-mcp; stars=0; pushed=2026-12-19T23:17:35Z; ms=376.3 |
| 2026-12-30T03:53:34Z | M58 | `https://api.github.com/repos/jwadow/mcp-web-research` | 200 | public_repo_read | repo=jwadow/mcp-web-research; stars=1; pushed=2026-12-19T19:37:26Z; ms=459.5 |
| 2026-12-30T03:53:35Z | R58 | `https://api.github.com/repos/jwadow/mcp-web-research/releases` | 200 | public_repo_read | repo=jwadow/mcp-web-research; stars=1; pushed=2026-12-19T19:37:26Z; ms=289.1 |
| 2026-12-30T03:53:35Z | T58 | `https://api.github.com/repos/jwadow/mcp-web-research/tags` | 200 | public_repo_read | repo=jwadow/mcp-web-research; stars=1; pushed=2026-12-19T19:37:26Z; ms=352.3 |
| 2026-12-30T03:53:36Z | M59 | `https://api.github.com/repos/byte5ai/idaria-llm-ollama` | 200 | public_repo_read | repo=byte5ai/idaria-llm-ollama; stars=0; pushed=2026-12-19T16:39:33Z; ms=518.5 |
| 2026-12-30T03:53:36Z | R59 | `https://api.github.com/repos/byte5ai/idaria-llm-ollama/releases` | 200 | public_repo_read | repo=byte5ai/idaria-llm-ollama; stars=0; pushed=2026-12-19T16:39:33Z; ms=296.6 |
| 2026-12-30T03:53:37Z | T59 | `https://api.github.com/repos/byte5ai/idaria-llm-ollama/tags` | 200 | public_repo_read | repo=byte5ai/idaria-llm-ollama; stars=0; pushed=2026-12-19T16:39:33Z; ms=384.4 |
| 2026-12-30T03:53:38Z | G.p1 | `https://api.github.com/gists/public?page=1&per_page=100` | 200 | public_gist_read | ms=1101.8; interesting=3 |
| 2026-12-30T03:53:40Z | G.p2 | `https://api.github.com/gists/public?page=2&per_page=100` | 200 | public_gist_read | ms=1405.0; interesting=0 |
| 2026-12-30T03:53:42Z | G.p3 | `https://api.github.com/gists/public?page=3&per_page=100` | 200 | public_gist_read | ms=1389.3; interesting=0 |
| 2026-12-30T03:53:43Z | G.p4 | `https://api.github.com/gists/public?page=4&per_page=100` | 200 | public_gist_read | ms=1255.4; interesting=0 |
| 2026-12-30T03:53:45Z | G.p5 | `https://api.github.com/gists/public?page=5&per_page=100` | 200 | public_gist_read | ms=1350.9; interesting=0 |
| 2026-12-30T03:53:46Z | G.p6 | `https://api.github.com/gists/public?page=6&per_page=100` | 200 | public_gist_read | ms=1403.2; interesting=0 |
| 2026-12-30T03:53:48Z | G.p7 | `https://api.github.com/gists/public?page=7&per_page=100` | 200 | public_gist_read | ms=1451.3; interesting=0 |
| 2026-12-30T03:53:50Z | G.p8 | `https://api.github.com/gists/public?page=8&per_page=100` | 200 | public_gist_read | ms=1494.3; interesting=0 |
| 2026-12-30T03:53:52Z | G.p9 | `https://api.github.com/gists/public?page=9&per_page=100` | 200 | public_gist_read | ms=1283.7; interesting=0 |
| 2026-12-30T03:53:53Z | G.p10 | `https://api.github.com/gists/public?page=10&per_page=100` | 200 | public_gist_read | ms=1345.1; interesting=0 |
| 2026-12-30T03:53:54Z | N.keyless.p0 | `https://registry.npmjs.org/-/v1/search?text=keyless&size=50&from=0` | 200 | public_registry_keyless | ms=377.9; returned=50 |
| 2026-12-30T03:53:54Z | N.keyless.p1 | `https://registry.npmjs.org/-/v1/search?text=keyless&size=50&from=50` | 200 | public_registry_keyless | ms=235.7; returned=50 |
| 2026-12-30T03:53:55Z | N.offline llm.p0 | `https://registry.npmjs.org/-/v1/search?text=offline+llm&size=50&from=0` | 200 | public_registry_keyless | ms=214.1; returned=50 |
| 2026-12-30T03:53:55Z | N.offline llm.p1 | `https://registry.npmjs.org/-/v1/search?text=offline+llm&size=50&from=50` | 200 | public_registry_keyless | ms=166.3; returned=50 |
| 2026-12-30T03:53:55Z | N.windows ocr.p0 | `https://registry.npmjs.org/-/v1/search?text=windows+ocr&size=50&from=0` | 200 | public_registry_keyless | ms=187.1; returned=50 |
| 2026-12-30T03:53:56Z | N.windows ocr.p1 | `https://registry.npmjs.org/-/v1/search?text=windows+ocr&size=50&from=50` | 200 | public_registry_keyless | ms=213.2; returned=50 |
| 2026-12-30T03:53:56Z | N.ed25519 audit.p0 | `https://registry.npmjs.org/-/v1/search?text=ed25519+audit&size=50&from=0` | 200 | public_registry_keyless | ms=183.6; returned=50 |
| 2026-12-30T03:53:57Z | N.ed25519 audit.p1 | `https://registry.npmjs.org/-/v1/search?text=ed25519+audit&size=50&from=50` | 200 | public_registry_keyless | ms=192.6; returned=50 |
| 2026-12-30T03:53:57Z | N.sqlite vec.p0 | `https://registry.npmjs.org/-/v1/search?text=sqlite+vec&size=50&from=0` | 200 | public_registry_keyless | ms=206.0; returned=50 |
| 2026-12-30T03:53:57Z | N.sqlite vec.p1 | `https://registry.npmjs.org/-/v1/search?text=sqlite+vec&size=50&from=50` | 200 | public_registry_keyless | ms=144.5; returned=50 |
| 2026-12-30T03:53:57Z | N.agent skills.p0 | `https://registry.npmjs.org/-/v1/search?text=agent+skills&size=50&from=0` | 429 | — | ms=90.7; returned=0 |
| 2026-12-30T03:53:58Z | N.agent skills.p1 | `https://registry.npmjs.org/-/v1/search?text=agent+skills&size=50&from=50` | 429 | — | ms=89.3; returned=0 |
| 2026-12-30T03:53:58Z | N.mcp proxy.p0 | `https://registry.npmjs.org/-/v1/search?text=mcp+proxy&size=50&from=0` | 429 | — | ms=89.7; returned=0 |
| 2026-12-30T03:53:58Z | N.mcp proxy.p1 | `https://registry.npmjs.org/-/v1/search?text=mcp+proxy&size=50&from=50` | 429 | — | ms=83.4; returned=0 |
| 2026-12-30T03:53:58Z | N.canary token.p0 | `https://registry.npmjs.org/-/v1/search?text=canary+token&size=50&from=0` | 429 | — | ms=85.3; returned=0 |
| 2026-12-30T03:53:59Z | N.canary token.p1 | `https://registry.npmjs.org/-/v1/search?text=canary+token&size=50&from=50` | 429 | — | ms=81.2; returned=0 |
| 2026-12-30T03:53:59Z | N.proof of work.p0 | `https://registry.npmjs.org/-/v1/search?text=proof+of+work&size=50&from=0` | 429 | — | ms=83.6; returned=0 |
| 2026-12-30T03:53:59Z | N.proof of work.p1 | `https://registry.npmjs.org/-/v1/search?text=proof+of+work&size=50&from=50` | 429 | — | ms=81.4; returned=0 |
| 2026-12-30T03:53:59Z | N.local-first.p0 | `https://registry.npmjs.org/-/v1/search?text=local-first&size=50&from=0` | 429 | — | ms=89.1; returned=0 |
| 2026-12-30T03:54:00Z | N.local-first.p1 | `https://registry.npmjs.org/-/v1/search?text=local-first&size=50&from=50` | 429 | — | ms=89.6; returned=0 |
| 2026-12-30T03:54:00Z | N.prompt injection.p0 | `https://registry.npmjs.org/-/v1/search?text=prompt+injection&size=50&from=0` | 429 | — | ms=79.8; returned=0 |
| 2026-12-30T03:54:00Z | N.prompt injection.p1 | `https://registry.npmjs.org/-/v1/search?text=prompt+injection&size=50&from=50` | 429 | — | ms=81.4; returned=0 |
| 2026-12-30T03:54:00Z | N.winrt.p0 | `https://registry.npmjs.org/-/v1/search?text=winrt&size=50&from=0` | 429 | — | ms=78.9; returned=0 |
| 2026-12-30T03:54:00Z | N.winrt.p1 | `https://registry.npmjs.org/-/v1/search?text=winrt&size=50&from=50` | 429 | — | ms=85.8; returned=0 |
| 2026-12-30T03:54:01Z | N.blake3.p0 | `https://registry.npmjs.org/-/v1/search?text=blake3&size=50&from=0` | 200 | public_registry_keyless | ms=208.1; returned=50 |
| 2026-12-30T03:54:01Z | N.blake3.p1 | `https://registry.npmjs.org/-/v1/search?text=blake3&size=50&from=50` | 429 | — | ms=82.5; returned=0 |
| 2026-12-30T03:54:01Z | N.acp agent.p0 | `https://registry.npmjs.org/-/v1/search?text=acp+agent&size=50&from=0` | 429 | — | ms=79.9; returned=0 |
| 2026-12-30T03:54:02Z | N.acp agent.p1 | `https://registry.npmjs.org/-/v1/search?text=acp+agent&size=50&from=50` | 200 | public_registry_keyless | ms=405.6; returned=50 |
| 2026-12-30T03:54:02Z | NP.win-ocr | `https://registry.npmjs.org/win-ocr` | 404 | — | ms=135.3 |
| 2026-12-30T03:54:02Z | NP.pwsh-ocr | `https://registry.npmjs.org/pwsh-ocr` | 404 | — | ms=131.8 |
| 2026-12-30T03:54:02Z | NP.sqlite-vec | `https://registry.npmjs.org/sqlite-vec` | 200 | public_metadata_keyless | ms=109.6 |
| 2026-12-30T03:54:02Z | NP.mcp-proxy | `https://registry.npmjs.org/mcp-proxy` | 200 | public_metadata_keyless | ms=119.4 |
| 2026-12-30T03:54:03Z | NP.agent-skills | `https://registry.npmjs.org/agent-skills` | 200 | public_metadata_keyless | ms=137.5 |
| 2026-12-30T03:54:03Z | NP.canary-token | `https://registry.npmjs.org/canary-token` | 404 | — | ms=143.4 |
| 2026-12-30T03:54:03Z | P.sqlite-vec | `https://pypi.org/pypi/sqlite-vec/json` | 200 | public_wheel_keyless | ms=179.0; version=0.1.9; license=MIT License, Apache License, Version 2.0; requires_python= |
| 2026-12-30T03:54:03Z | P.fastmcp | `https://pypi.org/pypi/fastmcp/json` | 200 | public_wheel_keyless | ms=259.2; version=4.2.12; license=None; requires_python=>=3.11 |
| 2026-12-30T03:54:04Z | P.mcp | `https://pypi.org/pypi/mcp/json` | 200 | public_wheel_keyless | ms=248.4; version=2.4.1; license=MIT; requires_python=>=3.11 |
| 2026-12-30T03:54:04Z | P.blake3 | `https://pypi.org/pypi/blake3/json` | 200 | public_wheel_keyless | ms=127.5; version=1.0.12; license=CC0-1.0 OR Apache-2.0; requires_python=>=3.11 |
| 2026-12-30T03:54:04Z | P.ed25519 | `https://pypi.org/pypi/ed25519/json` | 200 | public_wheel_keyless | ms=158.6; version=1.5; license=MIT; requires_python= |
| 2026-12-30T03:54:04Z | P.cryptography | `https://pypi.org/pypi/cryptography/json` | 200 | public_wheel_keyless | ms=162.4; version=51.0.1; license=None; requires_python=!=3.9.0,!=3.9.1,>=3.9 |
| 2026-12-30T03:54:04Z | P.win-ocr | `https://pypi.org/pypi/win-ocr/json` | 404 | — | ms=263.4; version=; license=; requires_python= |
| 2026-12-30T03:54:04Z | P.winocr | `https://pypi.org/pypi/winocr/json` | 200 | public_wheel_keyless | ms=149.5; version=0.0.15; license=None; requires_python= |
| 2026-12-30T03:54:05Z | P.pywinrt | `https://pypi.org/pypi/pywinrt/json` | 404 | — | ms=274.0; version=; license=; requires_python= |
| 2026-12-30T03:54:05Z | P.winsdk | `https://pypi.org/pypi/winsdk/json` | 200 | public_wheel_keyless | ms=314.0; version=1.0.0b10; license=MIT; requires_python=>=3.8 |
| 2026-12-30T03:54:05Z | P.agent-audit-logger-mcp | `https://pypi.org/pypi/agent-audit-logger-mcp/json` | 200 | public_wheel_keyless | ms=240.8; version=1.1.10; license=MIT License
        
        Copyright (; requires_python=>=3.10 |
| 2026-12-30T03:54:05Z | P.mcp-proxy | `https://pypi.org/pypi/mcp-proxy/json` | 200 | public_wheel_keyless | ms=164.3; version=0.15.4; license=None; requires_python=>=3.10 |
| 2026-12-30T03:54:06Z | P.httpx | `https://pypi.org/pypi/httpx/json` | 200 | public_wheel_keyless | ms=107.5; version=0.29.0; license=None; requires_python=>=3.10 |
| 2026-12-30T03:54:06Z | P.uv | `https://pypi.org/pypi/uv/json` | 200 | public_wheel_keyless | ms=391.6; version=0.14.0; license=None; requires_python=>=3.8 |
| 2026-12-30T03:54:06Z | P.ctypes | `https://pypi.org/pypi/ctypes/json` | 200 | public_wheel_keyless | ms=151.9; version=1.0.2; license=MIT License; requires_python= |
| 2026-12-30T03:54:06Z | P.rag | `https://pypi.org/pypi/rag/json` | 200 | public_wheel_keyless | ms=152.7; version=0.1.0; license=MIT; requires_python=>=3.8,<4.0 |
| 2026-12-30T03:54:06Z | P.pypdf | `https://pypi.org/pypi/pypdf/json` | 200 | public_wheel_keyless | ms=102.4; version=7.4.2; license=None; requires_python=>=3.10 |
| 2026-12-30T03:54:07Z | P.pillow | `https://pypi.org/pypi/pillow/json` | 200 | public_wheel_keyless | ms=386.8; version=13.0.0; license=None; requires_python=>=3.11 |
| 2026-12-30T03:54:07Z | P.numpy | `https://pypi.org/pypi/numpy/json` | 200 | public_wheel_keyless | ms=153.3; version=2.6.0; license=None; requires_python=>=3.12 |
| 2026-12-30T03:54:08Z | PS.index | `https://pypi.org/simple/` | 200 | public_index_keyless | ms=395.1; bytes=50754226 |
| 2026-12-30T03:54:08Z | RL.1 | `https://api.github.com/rate_limit` | 200 | public_api_meta | core_remaining=9695; search_remaining=30; ms=319.5 |
| 2026-12-30T03:54:08Z | RL.2 | `https://api.github.com/rate_limit` | 200 | public_api_meta | core_remaining=9695; search_remaining=30; ms=292.2 |
| 2026-12-30T03:54:09Z | RL.3 | `https://api.github.com/rate_limit` | 200 | public_api_meta | core_remaining=9695; search_remaining=30; ms=242.3 |
| 2026-12-30T03:54:09Z | RL.4 | `https://api.github.com/rate_limit` | 200 | public_api_meta | core_remaining=9695; search_remaining=30; ms=272.0 |
| 2026-12-30T03:54:10Z | RL.5 | `https://api.github.com/rate_limit` | 200 | public_api_meta | core_remaining=9695; search_remaining=30; ms=258.1 |

## Sondes `fetch_page` (2026-12-30, outil de lecture web, pas `curl`)

Ces sondes passent par l'outil de lecture web (egress différent de `curl`). Statut = réponse JSON/HTML réelle (`success`) ou `Failed to fetch page` (échec documenté).

| Surface | URL sondée | Résultat | Accès |
|---|---|---|---|
| hn_algolia | `hn.algolia.com/api/v1/search?query=keyless%20llm` (session R2) | success, Show HN | keyless |
| hn_algolia | `hn.algolia.com/api/v1/search?query=mcp%20audit&tags=story&hitsPerPage=50&page=2` | success, 50 hits pages 2 | keyless |
| gitlab_api | `gitlab.com/api/v4/projects?search=px1&per_page=2` (session R2) | success | keyless |
| gitlab_api | `gitlab.com/api/v4/projects?search=audit%20agent&per_page=50&page=2&order_by=last_activity_at` | success, page 2 | keyless |
| huggingface_api | `huggingface.co/api/models?limit=2` (session R2) | success | keyless |
| huggingface_api | `huggingface.co/api/models?search=prompt-injection&limit=50&p=2` | success, page 2 (likes, downloads, licence) | keyless |
| crates_io | `crates.io/api/v1/crates?q=audit%20agent&per_page=50&page=2` | success, page 2 | keyless (User-Agent requis en prod) |
| codeberg_api | `codeberg.org/api/v1/repos/search?q=agent&limit=2` (session R2) | **Failed to fetch page** | — (échec) |
| codeberg_api | `codeberg.org/api/v1/repos/search?q=audit&limit=50&page=2` | **Failed to fetch page** | — (échec) |
| stackexchange | `api.stackexchange.com/2.3/search?intitle=mcp%20audit&site=stackoverflow&page=2` | success, 0 items, quota 299/300 | keyless (quota 300/jour) |
| lobsters | `lobste.rs/search.json?q=agent+audit` | **Failed to fetch page** | — (échec) |
| sourcehut | `git.sr.ht/~sircmpwn/sr.ht-docs` | success (page HTML du dépôt) | keyless (lecture) |

## Sondes Rust (`spikes/rust-probes`, binaire `probe`, exécuté via `cargo build --release`)

Voir `spikes/r2/logs/rust_probe_run.jsonl` : api.github.com/rate_limit 200, registry.npmjs.org/-/ping 200, pypi.org/pypi/requests/json 200, api.github.com/repos/nonexistent-zz/none-zz 404, api.github.com/repos/MaxLananas/jarvis 200.

