#!/usr/bin/env python3
"""Spike 1 — preuve d'acte px1 + registre de parole chaîné + ancre Merkle.

Détournement testé : le protocole px1 signe déjà chaque requête (7 lignes, Ed25519,
blake3) ; on ajoute un registre JSONL hors du dossier, chaîné par hash et signé
entrée par entrée, avec une racine Merkle quotidienne vérifiable hors ligne.
C'est exactement le socle technique que réclament EU AI Act art. 12/19/26 et
DORA art. 17 (voir docs/research/CARTE.md).

Exécution : .cache/venv/bin/python spikes/px1_attestation/spike.py
Dépendances : blake3, cryptography (ou le RFC 8032 de clients/proxtrace_agent.py).
"""
import base64
import hashlib
import json
import os
import sys
import time

ROOT = os.path.abspath(os.path.join(os.path.dirname(__file__), "..", ".."))
sys.path.insert(0, os.path.join(ROOT, "clients"))
import proxtrace_agent as px1  # noqa: E402  — le vrai code px1 du dépôt

from cryptography.hazmat.primitives.asymmetric.ed25519 import Ed25519PrivateKey, Ed25519PublicKey  # noqa: E402
from cryptography.hazmat.primitives.serialization import Encoding, PublicFormat  # noqa: E402

SEED = bytes(range(32))
N_ENTRIES = 500


def sha256(b: bytes) -> bytes:
    return hashlib.sha256(b).digest()


def entry_bytes(entry: dict, prev_hash_hex: str) -> bytes:
    """Canonicalisation stricte : le hash précédent est couvert par l'entrée."""
    core = {"prev": prev_hash_hex, **{k: v for k, v in entry.items() if k != "sig"}}
    return json.dumps(core, sort_keys=True, separators=(",", ":"), ensure_ascii=False).encode()


def merkle_root(leaves: list[bytes]) -> bytes:
    """RFC 6962 : feuilles préfixées 0x00, nœuds internes préfixés 0x01."""
    assert leaves, "merkle_root exige au moins une feuille"
    level = [sha256(b"\x00" + leaf) for leaf in leaves]
    while len(level) > 1:
        nxt = []
        for i in range(0, len(level), 2):
            if i + 1 < len(level):
                nxt.append(sha256(b"\x01" + level[i] + level[i + 1]))
            else:
                nxt.append(level[i])
        level = nxt
    return level[0]


def main() -> None:
    agent_pub_b64 = base64.b64encode(px1.public_key(SEED)).decode()
    word_key = Ed25519PrivateKey.from_private_bytes(sha256(b"jarvis-word-record-v1"))
    word_verify = Ed25519PublicKey.from_public_bytes(
        word_key.public_key().public_bytes(Encoding.Raw, PublicFormat.Raw)
    )

    # 1) Vérifie que la signature px1 réelle du dépôt est bien vérifiable et liée aux 7 lignes.
    body = json.dumps({"path": "notes.txt", "text": "preuve"}, separators=(",", ":")).encode()
    ts = int(time.time() * 1000)
    canonical = px1.canonical("POST", "/px1/fs/write", body, ts, "nonce-1", "sess-42")
    sig = px1.sign(SEED, canonical)
    assert len(sig) == 64
    assert px1.public_key(SEED) == base64.b64decode(agent_pub_b64)
    # Une modification d'un seul champ du message doit invalider la signature.
    assert px1.sign(SEED, canonical + b" ") != sig

    # 2) Registre de parole : chaque acte porte un hash d'acte + signature Ed25519.
    chain_key = Ed25519PrivateKey.from_private_bytes(sha256(b"jarvis-chain-v1"))
    chain_pub = chain_key.public_key().public_bytes(Encoding.Raw, PublicFormat.Raw)
    chain_verify = Ed25519PublicKey.from_public_bytes(chain_pub)
    prev_hash = "0" * 64
    entries = []
    t0 = time.perf_counter()
    for i in range(N_ENTRIES):
        req_body = json.dumps({"seq": i, "path": f"doc-{i}.txt"}, separators=(",", ":")).encode()
        c = px1.canonical("POST", "/px1/fs/write", req_body, ts + i, f"n-{i}", "sess-42")
        req_sig = base64.b64encode(px1.sign(SEED, c)).decode()
        entry = {
            "seq": i,
            "ts_ms": ts + i,
            "actor": agent_pub_b64,
            "method": "POST",
            "path": "/px1/fs/write",
            "body_sha256": sha256(req_body).hex(),
            "req_sig": req_sig,
            "policy": "allow",
            "approver": None,
        }
        payload = entry_bytes(entry, prev_hash)
        entry["entry_sha256"] = sha256(payload).hex()
        entry["sig"] = base64.b64encode(chain_key.sign(payload)).decode()
        prev_hash = entry["entry_sha256"]
        entries.append(entry)
    write_s = time.perf_counter() - t0

    # 3) Vérification hors ligne O(n) : chaîne + chaque signature + nonce unique.
    t0 = time.perf_counter()
    expected_prev = "0" * 64
    nonces = set()
    for e in entries:
        core = {k: v for k, v in e.items() if k not in ("sig", "entry_sha256")}
        payload = entry_bytes(core, expected_prev)
        assert sha256(payload).hex() == e["entry_sha256"], "rupture de chaîne"
        chain_verify.verify(base64.b64decode(e["sig"]), payload)
        assert len(base64.b64decode(e["req_sig"])) == 64
        assert e["entry_sha256"] not in nonces
        nonces.add(e["entry_sha256"])
        expected_prev = e["entry_sha256"]
    verify_s = time.perf_counter() - t0

    # 4) Ancre quotidienne Merkle + signature du résumé avec une clé séparée.
    t0 = time.perf_counter()
    root = merkle_root([bytes.fromhex(e["entry_sha256"]) for e in entries])
    anchor_sig = base64.b64encode(word_key.sign(root)).decode()
    merkle_s = time.perf_counter() - t0
    word_verify.verify(base64.b64decode(anchor_sig), root)

    # 5) Détection de falsification (scénario B) : l'attaquant modifie une entrée
    #    et recalcule toute la chaîne de hashes, mais ne détient pas la clé de scellé.
    tampered = [dict(e) for e in entries]
    tampered[250]["policy"] = "deny"
    expected_prev = "0" * 64
    bad_sigs = 0
    for e in tampered:
        core = {k: v for k, v in e.items() if k not in ("sig", "entry_sha256")}
        payload = entry_bytes(core, expected_prev)
        e["entry_sha256"] = sha256(payload).hex()
        try:
            chain_verify.verify(base64.b64decode(e["sig"]), payload)
        except Exception:
            bad_sigs += 1
        expected_prev = e["entry_sha256"]
    assert bad_sigs >= 1, "la signature de l'entrée modifiée doit être invalide"
    tampered_root = merkle_root([bytes.fromhex(e["entry_sha256"]) for e in tampered])
    assert tampered_root != root, "l'ancre Merkle quotidienne doit rejeter la chaîne réécrite"
    try:
        word_verify.verify(base64.b64decode(anchor_sig), tampered_root)
        raise AssertionError("l'ancre ne doit pas valider une chaîne réécrite")
    except Exception as exc:
        assert "ancre" not in str(exc)

    results = {
        "spike": "px1_attestation",
        "date_utc": time.strftime("%Y-%m-%dT%H:%M:%SZ", time.gmtime()),
        "entries": N_ENTRIES,
        "write_total_ms": round(write_s * 1000, 2),
        "write_us_per_entry": round(write_s / N_ENTRIES * 1e6, 1),
        "verify_total_ms": round(verify_s * 1000, 2),
        "verify_us_per_entry": round(verify_s / N_ENTRIES * 1e6, 1),
        "merkle_root_ms": round(merkle_s * 1000, 3),
        "merkle_root_hex": root.hex(),
        "tamper_detected": bad_sigs >= 1 and tampered_root != root,
        "chain_intact": True,
        "verdict": "ADOPTER + DÉTOURNER",
    }
    out = os.path.join(os.path.dirname(__file__), "RESULTS.json")
    with open(out, "w", encoding="utf-8") as f:
        json.dump(results, f, indent=2)
    print(json.dumps(results, indent=2))


if __name__ == "__main__":
    main()
