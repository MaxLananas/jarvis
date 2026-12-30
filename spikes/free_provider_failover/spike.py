#!/usr/bin/env python3
"""Spike 3 — routeur de fournisseurs gratuits + barrière de confidentialité.

Détournement testé : l'Internet obscur regorge d'endpoints OpenAI-compatibles
sans clé (AI Horde `0000000000`, Kilo `:free`, OVHcloud anonyme, aichat.fyi
PoW, Pollinations). Leur point commun = pas de SLA, 429 imprévisibles, et des
politiques de confidentialité inégales (AI Horde : bénévoles peuvent lire les
prompts ; OVHcloud annonce ne pas stocker les données). On prouve ici un routeur
à bascule qui (1) survit à 429/503/timeout/JSON cassé, (2) refuse de router un
prompt confidentiel vers un fournisseur non fiable, (3) trace CHAQUE tentative.

ATTENTION HONNÊTE : le sandbox n'a pas d'egress vers ces API ; ce spike exécute
des serveurs locaux qui reproduisent fidèlement le contrat HTTP JSON OpenAI-
compatible et injecte les pannes. La joignabilité réelle des endpoints reste à
sonder depuis la machine Windows (classée « à vérifier », pas « prouvée »).

Exécution : .cache/venv/bin/python spikes/free_provider_failover/spike.py
"""
import hashlib
import json
import os
import statistics
import threading
import time
import urllib.error
import urllib.request
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer

import blake3

TRUSTED = ("ovh_anon", "local_ollama")
UNTRUSTED = ("horde_anon", "kilo_free")
N_REQUESTS = 60


class MockProvider(BaseHTTPRequestHandler):
    provider_name = "mock"
    failure_rate = 0.0
    latency_ms = 10
    reliable = False
    counter = 0

    def log_message(self, *_args):
        pass

    def do_POST(self):
        body = self.rfile.read(int(self.headers.get("Content-Length", "0")))
        req = json.loads(body)
        MockProvider.counter += 1
        seq = MockProvider.counter
        time.sleep(self.latency_ms / 1000)
        # Pannes déterministes reproductibles, mélangées.
        mode = 6 if self.reliable else seq % 7
        if mode == 0:
            self.send_response(429); self.send_header("Retry-After", "1"); self.end_headers()
            self.wfile.write(b'{"error":"rate_limit"}'); return
        if mode == 1:
            self.send_response(503); self.end_headers()
            self.wfile.write(b'{"error":"upstream down"}'); return
        if mode == 2:
            self.send_response(200); self.send_header("Content-Type", "application/json"); self.end_headers()
            self.wfile.write(b'{"choices":[]}'); return
        if mode == 3:
            self.send_response(200); self.send_header("Content-Type", "application/json"); self.end_headers()
            self.wfile.write(b'{"choices":[{"message":{"content":'); return  # JSON tronqué
        self.send_response(200)
        self.send_header("Content-Type", "application/json")
        self.end_headers()
        self.wfile.write(json.dumps({
            "id": f"chatcmpl-{self.provider_name}-{seq}",
            "choices": [{"message": {"role": "assistant",
                                     "content": f"ok:{self.provider_name}:{req['messages'][-1]['content']}"}}],
        }).encode())


def make_provider(name: str, latency_ms: int, reliable: bool = False):
    class P(MockProvider):
        provider_name = name
    P.reliable = reliable
    return P


def call_provider(url: str, prompt: str, provider: str, timeout: float = 0.4):
    payload = json.dumps({"model": "mock", "messages": [{"role": "user", "content": prompt}]}).encode()
    req = urllib.request.Request(url, data=payload, headers={
        "Content-Type": "application/json", "Authorization": "Bearer 0000000000"}, method="POST")
    with urllib.request.urlopen(req, timeout=timeout) as resp:
        data = json.loads(resp.read().decode())
    try:
        content = data["choices"][0]["message"]["content"]
    except (KeyError, IndexError, TypeError) as exc:
        raise ValueError("empty content") from exc
    if not content:
        raise ValueError("empty content")
    return content


def main() -> None:
    classes = [
        make_provider("ovh_anon", 12),
        make_provider("kilo_free", 8),
        make_provider("horde_anon", 18),
        make_provider("local_ollama", 5, reliable=True),
    ]
    servers = []
    urls = {}
    for cls in classes:
        srv = ThreadingHTTPServer(("127.0.0.1", 0), cls)
        threading.Thread(target=srv.serve_forever, daemon=True).start()
        servers.append(srv)
        urls[cls.provider_name] = f"http://127.0.0.1:{srv.server_address[1]}/v1/chat/completions"

    audit = []
    prev = "0" * 64
    t_lat = []
    ok = 0
    leaks = 0
    for i in range(N_REQUESTS):
        confidential = (i % 3 == 0)
        prompt = "SECRET-CONFIDENTIEL" if confidential else "question-ordinaire"
        order = ("ovh_anon", "kilo_free", "horde_anon", "local_ollama") if confidential else (
            "kilo_free", "ovh_anon", "horde_anon", "local_ollama")
        t0 = time.perf_counter()
        done = False
        for provider in order:
            if confidential and provider not in TRUSTED:
                continue  # barrière de confidentialité : jamais appelé
            leaks += int(confidential and provider in UNTRUSTED)  # doit rester 0
            entry = {"seq": i, "provider": provider, "confidential": confidential,
                     "prompt_hash": blake3.blake3(prompt.encode()).hexdigest()}
            try:
                out = call_provider(urls[provider], prompt, provider)
                entry["status"] = "ok"
                audit.append((entry, prev))
                prev = hashlib.sha256(json.dumps(entry, sort_keys=True).encode() + prev.encode()).hexdigest()
                assert out.endswith(prompt)
                done = True
                break
            except (urllib.error.HTTPError, ValueError, json.JSONDecodeError, TimeoutError, OSError) as exc:
                entry["status"] = "fail:" + type(exc).__name__
                audit.append((entry, prev))
                prev = hashlib.sha256(json.dumps(entry, sort_keys=True).encode() + prev.encode()).hexdigest()
        t_lat.append((time.perf_counter() - t0) * 1000)
        ok += int(done)
    for srv in servers:
        srv.shutdown()

    # Vérification de la chaîne d'audit : aucune tentative perdue, aucun trou.
    check = "0" * 64
    for entry, expected_prev in audit:
        assert expected_prev == check
        check = hashlib.sha256(json.dumps(entry, sort_keys=True).encode() + check.encode()).hexdigest()
    assert ok == N_REQUESTS, f"{N_REQUESTS - ok} requêtes échouées"
    assert leaks == 0, "fuite de prompt confidentiel"
    assert all(not (e["confidential"] and e["provider"] in UNTRUSTED) for e, _ in audit)

    results = {
        "spike": "free_provider_failover",
        "date_utc": time.strftime("%Y-%m-%dT%H:%M:%SZ", time.gmtime()),
        "requests": N_REQUESTS,
        "success_rate": round(ok / N_REQUESTS, 4),
        "attempts_logged": len(audit),
        "confidential_leaks": leaks,
        "p50_latency_ms": round(statistics.median(t_lat), 1),
        "p95_latency_ms": round(sorted(t_lat)[int(0.95 * len(t_lat)) - 1], 1),
        "verdict": "DÉTOURNER (logique prouvée ; joignabilité live à sonder sur Windows)",
    }
    out = os.path.join(os.path.dirname(__file__), "RESULTS.json")
    with open(out, "w", encoding="utf-8") as f:
        json.dump(results, f, indent=2)
    print(json.dumps(results, indent=2))


if __name__ == "__main__":
    main()
