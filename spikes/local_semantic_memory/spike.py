#!/usr/bin/env python3
"""Spike 2 — mémoire sémantique locale DANS le fichier SQLite de JARVIS (sqlite-vec 0.1.9).

Détournement testé : JARVIS a déjà une base SQLite durable (journal d'activité,
compétences, MCP). Au lieu d'ajouter un serveur vectoriel / Pinecone / Qdrant, on
charge l'extension C `sqlite-vec` et on stocke les vecteurs dans LE MÊME fichier,
donc dans la même transaction que l'acte audité.

Mesures : ingest, p50/p95 k=10, rappel exact vs brute-force, taille disque.
Exécution : .cache/venv/bin/python spikes/local_semantic_memory/spike.py
"""
import json
import os
import random
import sqlite3
import statistics
import struct
import time

import numpy as np
import sqlite_vec

DIM = 384
K = 10
N_QUERIES = 20
SIZES = (10_000, 50_000)
DB_PATH = os.path.join(os.path.dirname(__file__), "bench.sqlite3")


def vec_blob(values: list[float]) -> bytes:
    return struct.pack(f"<{len(values)}f", *values)


def make_embeddings(n: int, rng: random.Random) -> list[list[float]]:
    """Vecteurs unitaires à 8 centres : recherche non triviale mais reproductible."""
    centers = [[rng.gauss(0, 1) for _ in range(DIM)] for _ in range(8)]
    out = []
    for i in range(n):
        c = centers[i % 8]
        v = [c[j] + rng.gauss(0, 0.6) for j in range(DIM)]
        norm = sum(x * x for x in v) ** 0.5
        out.append([x / norm for x in v])
    return out


def measure(size: int, rng: random.Random) -> dict:
    if os.path.exists(DB_PATH):
        os.remove(DB_PATH)
    conn = sqlite3.connect(DB_PATH)
    conn.execute("PRAGMA journal_mode=OFF")
    conn.execute("PRAGMA synchronous=OFF")
    conn.enable_load_extension(True)
    sqlite_vec.load(conn)
    conn.enable_load_extension(False)
    assert conn.execute("SELECT vec_version()").fetchone()[0].startswith("v0.1.")
    conn.execute("CREATE TABLE activity(id INTEGER PRIMARY KEY, kind TEXT, payload TEXT)")
    conn.execute("CREATE VIRTUAL TABLE chunk_vec USING vec0(embedding float[384] distance_metric=cosine)")
    conn.execute("CREATE TABLE chunks(id INTEGER PRIMARY KEY, source TEXT, text TEXT)")

    embs = make_embeddings(size, rng)
    blobs = [vec_blob(v) for v in embs]
    t0 = time.perf_counter()
    conn.executemany("INSERT INTO chunk_vec(rowid, embedding) VALUES (?, ?)",
                     [(i + 1, b) for i, b in enumerate(blobs)])
    conn.executemany("INSERT INTO chunks(id, source, text) VALUES (?, ?, ?)",
                     [(i + 1, f"note-{i}.md", f"chunk {i}") for i in range(size)])
    conn.commit()
    ingest_ms = (time.perf_counter() - t0) * 1000

    # Écriture métier + vecteur dans le même fichier SQLite (co-localisation prouvée).
    conn.execute("INSERT INTO activity(kind, payload) VALUES (?, ?)",
                 ("memory_ingest", json.dumps({"vectors": size, "dim": DIM})))
    conn.commit()

    mat = np.frombuffer(b"".join(blobs), dtype="<f4").reshape(size, DIM)
    queries = [vec_blob(v) for v in make_embeddings(N_QUERIES, rng)]
    lat, recall = [], []
    for q in queries:
        t0 = time.perf_counter()
        got = conn.execute(
            "SELECT rowid, distance FROM chunk_vec WHERE embedding MATCH ? AND k = ? ORDER BY distance",
            (q, K),
        ).fetchall()
        lat.append((time.perf_counter() - t0) * 1000)
        qf = np.frombuffer(q, dtype="<f4")
        truth = {int(i) + 1 for i in np.argsort(1.0 - mat @ qf)[:K]}
        recall.append(len({rowid for rowid, _ in got} & truth) / K)
    assert min(recall) >= 0.99, f"rappel exact dégradé: {min(recall)}"
    assert conn.execute("SELECT count(*) FROM chunks").fetchone()[0] == size
    assert conn.execute("SELECT count(*) FROM activity").fetchone()[0] == 1
    db_size_mb = round(os.path.getsize(DB_PATH) / 1e6, 1)
    conn.close()
    os.remove(DB_PATH)
    return {
        "vectors": size,
        "dim": DIM,
        "ingest_ms": round(ingest_ms, 1),
        "p50_knn_ms": round(statistics.median(lat), 2),
        "p95_knn_ms": round(sorted(lat)[int(0.95 * len(lat)) - 1], 2),
        "mean_recall_at_10": round(statistics.mean(recall), 4),
        "db_size_mb": db_size_mb,
    }


def main() -> None:
    rng = random.Random(20261230)
    rows = []
    for size in SIZES:
        rows.append(measure(size, rng))
    results = {
        "spike": "local_semantic_memory",
        "date_utc": time.strftime("%Y-%m-%dT%H:%M:%SZ", time.gmtime()),
        "sqlite_vec": "v0.1.9",
        "measurements": rows,
        "verdict": "ADOPTER (shortcut: full scan pre-1.0, <200k vecteurs)",
    }
    out = os.path.join(os.path.dirname(__file__), "RESULTS.json")
    with open(out, "w", encoding="utf-8") as f:
        json.dump(results, f, indent=2)
    print(json.dumps(results, indent=2))


if __name__ == "__main__":
    main()
