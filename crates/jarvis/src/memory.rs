//! #6 5-Layer Cognitive Memory stored locally in SQLite.
//! Layers: working (short-term), fact (verified), note (searchable chunk), link (graph edge), lesson (distilled).

use crate::store::{new_id, now};
use rusqlite::{params, Connection};
use std::sync::Arc;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MemoryItem {
    pub id: String,
    pub layer: String,
    pub title: String,
    pub content: String,
    pub tags: Vec<String>,
    pub importance: i64,
    pub created_at: i64,
    pub updated_at: i64,
    /// Hybrid score at recall time (#91 explainability); None outside recall.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub score: Option<i64>,
    /// Which channel surfaced this item: fts / trigram / vector / link / like.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub via: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MemoryLink {
    pub id: String,
    pub from_id: String,
    pub to_id: String,
    pub relation: String,
    pub created_at: i64,
}

pub fn init_schema(conn: &Connection) -> Result<(), String> {
    // One-time per database (see store::schema_ready): the DDL batch + FTS backfill
    // anti-join used to run on every remember/recall/link call.
    if crate::store::schema_ready(conn, "schema_memory_v2") {
        return Ok(());
    }
    conn.execute_batch(
        "CREATE TABLE IF NOT EXISTS memory_items(
            id TEXT PRIMARY KEY,
            layer TEXT NOT NULL,
            title TEXT NOT NULL,
            content TEXT NOT NULL,
            tags TEXT NOT NULL DEFAULT '[]',
            importance INTEGER NOT NULL DEFAULT 5,
            created_at INTEGER NOT NULL,
            updated_at INTEGER NOT NULL
        );
        CREATE INDEX IF NOT EXISTS memory_layer ON memory_items(layer);\n        CREATE INDEX IF NOT EXISTS memory_layer_updated ON memory_items(layer, updated_at DESC);\n        CREATE INDEX IF NOT EXISTS memory_updated ON memory_items(updated_at DESC);
        CREATE TABLE IF NOT EXISTS memory_links(
            id TEXT PRIMARY KEY,
            from_id TEXT NOT NULL,
            to_id TEXT NOT NULL,
            relation TEXT NOT NULL,
            created_at INTEGER NOT NULL
        );\n        CREATE VIRTUAL TABLE IF NOT EXISTS memory_fts USING fts5(title, content, tags);\n        CREATE TRIGGER IF NOT EXISTS memory_fts_ai AFTER INSERT ON memory_items BEGIN\n            INSERT INTO memory_fts(rowid, title, content, tags) VALUES (new.rowid, new.title, new.content, new.tags);\n        END;\n        CREATE TRIGGER IF NOT EXISTS memory_fts_ad AFTER DELETE ON memory_items BEGIN\n            DELETE FROM memory_fts WHERE rowid = old.rowid;\n        END;\n        CREATE TRIGGER IF NOT EXISTS memory_fts_au AFTER UPDATE ON memory_items BEGIN\n            DELETE FROM memory_fts WHERE rowid = old.rowid;\n            INSERT INTO memory_fts(rowid, title, content, tags) VALUES (new.rowid, new.title, new.content, new.tags);\n        END;",
    )
    .map_err(|e| e.to_string())?;
    // #8: secondary trigram index for intra-word fragments unicode61 cannot see
    // ("ilation" inside "initialization"). Kept beside — not instead of — the
    // main index: trigram wins exact-substring lookups but costs ~2.4x size and
    // would change prefix-query semantics for every existing caller.
    conn.execute_batch(
        "CREATE VIRTUAL TABLE IF NOT EXISTS memory_fts_tri USING fts5(title, content, tokenize='trigram');
         CREATE TRIGGER IF NOT EXISTS memory_fts_tri_ai AFTER INSERT ON memory_items BEGIN INSERT INTO memory_fts_tri(rowid, title, content) VALUES (new.rowid, new.title, new.content); END;
         CREATE TRIGGER IF NOT EXISTS memory_fts_tri_ad AFTER DELETE ON memory_items BEGIN DELETE FROM memory_fts_tri WHERE rowid = old.rowid; END;
         CREATE TRIGGER IF NOT EXISTS memory_fts_tri_au AFTER UPDATE ON memory_items BEGIN DELETE FROM memory_fts_tri WHERE rowid = old.rowid; INSERT INTO memory_fts_tri(rowid, title, content) VALUES (new.rowid, new.title, new.content); END;",
    )
    .map_err(|e| e.to_string())?;
    ensure_memory_columns(conn);
    // Recall hot path: layer-filtered ranking by importance/recency without a sort.
    let _ = conn.execute(
        "CREATE INDEX IF NOT EXISTS memory_recall_idx ON memory_items(layer, importance DESC, updated_at DESC)",
        [],
    );
    // Backfill rows written before the FTS index existed (idempotent: NOT IN guard).
    let _ = conn.execute(
        "INSERT INTO memory_fts(rowid, title, content, tags)
         SELECT rowid, title, content, tags FROM memory_items
         WHERE rowid NOT IN (SELECT rowid FROM memory_fts)",
        [],
    );
    let _ = conn.execute(
        "INSERT INTO memory_fts_tri(rowid, title, content)
         SELECT rowid, title, content FROM memory_items
         WHERE rowid NOT IN (SELECT rowid FROM memory_fts_tri)",
        [],
    );
    // Weighted bm25: title terms count 5x, tags 3x — the cheapest ranking lever
    // in FTS5 (research: column weights beat most query-rewrite tricks).
    let _ = conn.execute(
        "INSERT INTO memory_fts(memory_fts, rank) VALUES('rank', 'bm25(5.0, 1.0, 3.0)')",
        [],
    );
    crate::store::mark_schema_ready(conn, "schema_memory_v2");
    Ok(())
}

pub fn remember(
    conn: &Connection,
    layer: &str,
    title: &str,
    content: &str,
    tags: &[String],
    importance: i64,
) -> Result<MemoryItem, String> {
    init_schema(conn)?;
    let valid_layer = match layer {
        "working" | "fact" | "note" | "lesson" | "procedure" => layer,
        _ => "note",
    };
    let id = new_id("mem");
    let ts = now();
    let tags_json = serde_json::to_string(tags).unwrap_or_else(|_| "[]".to_string());
    let imp = importance.clamp(1, 10);
    // Secrets never enter the memory graph verbatim (#79): a key pasted into a
    // fact is stored redacted, not searchable, not leakable through exports.
    let title_owned = crate::security::redact_secrets(title);
    let content_owned = crate::security::redact_secrets(content);
    let (title, content) = (title_owned.as_str(), content_owned.as_str());
    // Exact duplicates merge at the source instead of growing the table for the
    // consolidation pass to clean later: bump the keeper and hand it back.
    let existing: Option<MemoryItem> = conn
        .query_row(
            "SELECT id, layer, title, content, tags, importance, created_at, updated_at
             FROM memory_items
             WHERE layer = ?1 AND title = ?2 AND content = ?3 AND IFNULL(archived,0) = 0
             ORDER BY updated_at DESC LIMIT 1",
            params![valid_layer, title, content],
            row_to_item,
        )
        .ok();
    if let Some(mut item) = existing {
        let _ = conn.execute(
            "UPDATE memory_items SET access_count = IFNULL(access_count,0) + 1, updated_at = ?1 WHERE id = ?2",
            params![ts, item.id],
        );
        item.updated_at = ts;
        return Ok(item);
    }
    // Near-duplicate (#9): same normalised content head under a different title.
    // Not an exact dup (kept), but link the pair so recall can surface both.
    let near_existing: Option<String> = conn
        .query_row(
            "SELECT id FROM memory_items
             WHERE layer = ?1 AND lower(substr(content,1,160)) = lower(substr(?2,1,160))
               AND content <> ?2 AND IFNULL(archived,0) = 0
             ORDER BY updated_at DESC LIMIT 1",
            params![valid_layer, content],
            |r| r.get(0),
        )
        .ok();
    let emb = emb_bytes(&embedding_of(title, content, tags));
    conn.execute(
        "INSERT INTO memory_items(id, layer, title, content, tags, importance, created_at, updated_at, embedding)
          VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?7, ?8)",
        params![id, valid_layer, title, content, tags_json, imp, ts, emb],
    )
    .map_err(|e| e.to_string())?;
    if let Some(other) = near_existing {
        let _ = link(conn, &id, &other, "near_duplicate");
    }
    Ok(MemoryItem {
        id,
        layer: valid_layer.to_string(),
        title: title.to_string(),
        content: content.to_string(),
        tags: tags.to_vec(),
        importance: imp,
        created_at: ts,
        updated_at: ts,
        score: None,
        via: None,
    })
}

fn row_to_item(r: &rusqlite::Row<'_>) -> rusqlite::Result<MemoryItem> {
    let tags_str: String = r.get(4)?;
    let tags: Vec<String> = serde_json::from_str(&tags_str).unwrap_or_default();
    Ok(MemoryItem {
        id: r.get(0)?,
        layer: r.get(1)?,
        title: r.get(2)?,
        content: r.get(3)?,
        tags,
        importance: r.get(5)?,
        created_at: r.get(6)?,
        updated_at: r.get(7)?,
        score: None,
        via: None,
    })
}

/// Full-text recall: every term must appear somewhere in title/content/tags
/// (AND semantics across fields), ranked as before (importance, then recency).
/// Joining back to memory_items makes orphaned index rows harmless; the sync
/// triggers keep the index itself clean.
// ─────────────────────────────────────────────────────────────────────────────
// Dense-lite channel (#1): deterministic feature-hashing embeddings.
// Word unigrams/bigrams + char 3-grams are signed-hashed into 384 dims,
// L2-normalised and quantised to i8. No model download, no network — the
// cosine reflects token/morphology overlap (typos, inflections, fragments)
// that BM25's exact terms miss, blended INTO the hybrid score rather than
// replacing FTS. A trained embedder can slot in behind embed_text later.
// ─────────────────────────────────────────────────────────────────────────────

pub const EMBED_DIM: usize = 384;

fn fnv1a(data: &[u8]) -> u64 {
    let mut h: u64 = 0xcbf29ce484222325;
    for &b in data {
        h ^= b as u64;
        h = h.wrapping_mul(0x100000001b3);
    }
    h
}

pub fn embed_text(text: &str) -> Vec<i8> {
    let mut acc = vec![0f32; EMBED_DIM];
    let low = text.to_lowercase();
    let words: Vec<&str> = low.split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()).collect();
    let add = |feat: &str, w: f32, acc: &mut Vec<f32>| {
        let h = fnv1a(feat.as_bytes());
        let idx = (h % EMBED_DIM as u64) as usize;
        let sign = if (h >> 32) & 1 == 1 { -1.0f32 } else { 1.0f32 };
        acc[idx] += sign * w;
    };
    for w in &words {
        add(w, 0.8, &mut acc);
    }
    for pair in words.windows(2) {
        let feat = format!("{} {}", pair[0], pair[1]);
        add(&feat, 0.5, &mut acc);
    }
    let chars: Vec<char> = low.chars().collect();
    if chars.len() >= 3 {
        for i in 0..chars.len() - 2 {
            let g: String = chars[i..i + 3].iter().collect();
            add(&g, 0.9, &mut acc);
        }
    }
    let norm = acc.iter().map(|v| v * v).sum::<f32>().sqrt();
    if norm == 0.0 {
        return vec![0; EMBED_DIM];
    }
    acc.iter().map(|v| ((v / norm) * 127.0).clamp(-127.0, 127.0) as i8).collect()
}

pub fn cosine_i8(a: &[i8], b: &[i8]) -> f64 {
    if a.len() != b.len() || a.is_empty() {
        return 0.0;
    }
    let (mut dot, mut na, mut nb) = (0f64, 0f64, 0f64);
    for (x, y) in a.iter().zip(b.iter()) {
        let (x, y) = (*x as f64, *y as f64);
        dot += x * y;
        na += x * x;
        nb += y * y;
    }
    if na == 0.0 || nb == 0.0 {
        0.0
    } else {
        dot / (na.sqrt() * nb.sqrt())
    }
}

fn emb_bytes(v: &[i8]) -> Vec<u8> {
    v.iter().map(|x| *x as u8).collect()
}

fn emb_from_bytes(b: &[u8]) -> Vec<i8> {
    b.iter().map(|x| *x as i8).collect()
}

fn embedding_of(title: &str, content: &str, tags: &[String]) -> Vec<i8> {
    embed_text(&format!("{title} {content} {}", tags.join(" ")))
}

// Recall quality metrics (#19): atomics on the hot path (zero locking), flushed
// to kv by recall_metrics() so a restart does not erase the counters entirely.
static RECALL_CALLS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
static RECALL_HITS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
static RECALL_ZERO: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
static RECALL_LATENCY_MS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

fn note_recall(out_len: usize, elapsed_ms: u64) {
    use std::sync::atomic::Ordering::SeqCst;
    RECALL_CALLS.fetch_add(1, SeqCst);
    if out_len > 0 {
        RECALL_HITS.fetch_add(1, SeqCst);
    } else {
        RECALL_ZERO.fetch_add(1, SeqCst);
    }
    RECALL_LATENCY_MS.fetch_add(elapsed_ms, SeqCst);
}

/// Flush recall counters to kv and report quality: volume, hit rate, zero-result
/// rate and mean latency. Without this we cannot tell whether the brain improves.
pub fn recall_metrics(conn: &Connection) -> Value {
    use std::sync::atomic::Ordering::SeqCst;
    let get = |k: &str| -> u64 {
        crate::store::kv_get(conn, k).and_then(|v| v.parse().ok()).unwrap_or(0)
    };
    let calls = get("metrics.recall_calls") + RECALL_CALLS.swap(0, SeqCst);
    let hits = get("metrics.recall_hits") + RECALL_HITS.swap(0, SeqCst);
    let zero = get("metrics.recall_zero") + RECALL_ZERO.swap(0, SeqCst);
    let lat = get("metrics.recall_latency_ms") + RECALL_LATENCY_MS.swap(0, SeqCst);
    let _ = crate::store::kv_set(conn, "metrics.recall_calls", &calls.to_string());
    let _ = crate::store::kv_set(conn, "metrics.recall_hits", &hits.to_string());
    let _ = crate::store::kv_set(conn, "metrics.recall_zero", &zero.to_string());
    let _ = crate::store::kv_set(conn, "metrics.recall_latency_ms", &lat.to_string());
    json!({
        "calls": calls,
        "hits": hits,
        "zero": zero,
        "zero_rate": if calls > 0 { zero as f64 / calls as f64 } else { 0.0 },
        "avg_ms": if calls > 0 { lat as f64 / calls as f64 } else { 0.0 },
        "last_consolidation": crate::store::kv_get(conn, "memory.last_consolidation")
            .and_then(|v| serde_json::from_str::<Value>(&v).ok())
            .unwrap_or(Value::Null),
    })
}

fn recall_fts(
    conn: &Connection,
    terms: &[String],
    layer: Option<&str>,
    tag_pattern: Option<&str>,
    limit: usize,
    qemb: &[i8],
) -> Result<Vec<MemoryItem>, String> {
    let expr = terms
        .iter()
        .map(|t| format!("\"{t}\"*"))
        .collect::<Vec<_>>()
        .join(" AND ");
    // Over-fetch, then blend: FTS relevance preselects, but the final order is a hybrid
    // score (importance, real access count, recency, bm25, vector cosine) so
    // proven-useful memories surface instead of merely recent ones. Crucially the
    // preselection is ORDER BY rank (bm25): without it SQLite returns rowid order
    // and the best matches can be cut before scoring.
    let fetch = (limit * 3).clamp(limit.max(1), 200) as i64;
    let mut stmt = conn
        .prepare_cached(
            "SELECT m.id, m.layer, m.title, m.content, m.tags, m.importance, m.created_at, m.updated_at, IFNULL(m.access_count,0), memory_fts.rank, m.embedding
             FROM memory_fts JOIN memory_items m ON m.rowid = memory_fts.rowid
             WHERE memory_fts MATCH ?1 AND (?2 IS NULL OR m.layer = ?2)
               AND (?4 IS NULL OR m.tags LIKE ?5 ESCAPE '\') AND IFNULL(m.archived,0) = 0
             ORDER BY memory_fts.rank LIMIT ?3",
        )
        .map_err(|e| e.to_string())?;
    let rows = stmt
        .query_map(params![expr, layer, fetch, tag_pattern, tag_pattern], |r| {
            Ok((row_to_item(r)?, r.get::<_, i64>(8)?, r.get::<_, f64>(9)?, r.get::<_, Option<Vec<u8>>>(10)?))
        })
        .map_err(|e| e.to_string())?;
    let mut scored: Vec<(MemoryItem, i64)> = Vec::new();
    let now_ms = now();
    for r in rows {
        let (item, access, rank, emb) = r.map_err(|e| e.to_string())?;
        // FTS5 rank is negative bm25 (smaller = better): map to a 0..=24 bonus.
        let bm25_bonus = ((-rank) * 10.0).round().clamp(0.0, 24.0) as i64;
        // Dense-lite bonus (#1): cosine in [-1,1] → 0..=18 points — enough to lift
        // a morphologically-close hit, never enough to beat a strong BM25 match.
        let vec_bonus = match &emb {
            Some(b) if !b.is_empty() => (cosine_i8(qemb, &emb_from_bytes(b)) * 18.0).round().clamp(0.0, 18.0) as i64,
            _ => 0,
        };
        let age = now_ms - item.updated_at;
        let recency = if age < 86_400_000 {
            3
        } else if age < 7 * 86_400_000 {
            2
        } else if age < 30 * 86_400_000 {
            1
        } else {
            0
        };
        let score = item.importance * 2 + access.min(25) + recency + bm25_bonus + vec_bonus;
        scored.push((item, score));
    }
    drop(stmt);
    scored.sort_by(|a, b| b.1.cmp(&a.1));
    // Link spreading (#18): in a wide-enough window, reserve the last slots for
    // memories LINKED to the winners — a fact tied to a recalled fact is the
    // cheapest cross-sell in a local graph, and memory_links existed unused.
    let keep = if limit >= 4 { limit - 2 } else { limit };
    scored.truncate(keep);
    let mut out: Vec<MemoryItem> = scored
        .into_iter()
        .map(|(mut it, s)| {
            it.score = Some(s);
            it.via = Some("fts".to_string());
            it
        })
        .collect();
    if out.len() < limit {
        let seeds: Vec<String> = out.iter().map(|i| i.id.clone()).collect();
        'spread: for seed in &seeds {
            if out.len() >= limit {
                break;
            }
            let mut linked_ids: Vec<String> = Vec::new();
            for sql in [
                "SELECT to_id FROM memory_links WHERE from_id=?1 LIMIT 2",
                "SELECT from_id FROM memory_links WHERE to_id=?1 LIMIT 2",
            ] {
                if let Ok(mut st) = conn.prepare(sql) {
                    if let Ok(rows) = st.query_map(params![seed], |r| r.get::<_, String>(0)) {
                        for id in rows.flatten() {
                            linked_ids.push(id);
                        }
                    }
                }
            }
            for lid in linked_ids {
                if out.len() >= limit {
                    break 'spread;
                }
                if out.iter().any(|i| i.id == lid) {
                    continue;
                }
                if let Ok(mut item) = conn.query_row(
                    "SELECT id, layer, title, content, tags, importance, created_at, updated_at FROM memory_items WHERE id=?1 AND IFNULL(archived,0) = 0 AND (?2 IS NULL OR layer = ?2) AND (?3 IS NULL OR tags LIKE ?4 ESCAPE '\')",
                    params![lid, layer, tag_pattern, tag_pattern],
                    row_to_item,
                ) {
                    item.via = Some("link".to_string());
                    out.push(item);
                }
            }
        }
    }
    Ok(out)
}

/// Trigram substring channel (#8): quoted-phrase MATCH on the trigram index
/// finds fragments inside words ("ilation" in "initialization") that the
/// unicode61 index cannot represent. Length ≥ 3 only (trigram minimum).
fn recall_trigram(
    conn: &Connection,
    query: &str,
    layer: Option<&str>,
    tag_pattern: Option<&str>,
    limit: usize,
) -> Result<Vec<MemoryItem>, String> {
    let q = query.trim();
    if q.chars().count() < 3 {
        return Ok(Vec::new());
    }
    let phrase = format!("\"{}\"", q.replace('"', " "));
    let mut stmt = conn.prepare(
        "SELECT m.id, m.layer, m.title, m.content, m.tags, m.importance, m.created_at, m.updated_at
         FROM memory_fts_tri JOIN memory_items m ON m.rowid = memory_fts_tri.rowid
         WHERE memory_fts_tri MATCH ?1 AND (?2 IS NULL OR m.layer = ?2)
           AND (?3 IS NULL OR m.tags LIKE ?4 ESCAPE '\') AND IFNULL(m.archived,0) = 0
         ORDER BY memory_fts_tri.rank LIMIT ?5",
    ).map_err(|e| e.to_string())?;
    let rows = stmt.query_map(params![phrase, layer, tag_pattern, tag_pattern, limit as i64], |r| {
        let mut item = row_to_item(r)?;
        item.via = Some("trigram".to_string());
        Ok(item)
    }).map_err(|e| e.to_string())?;
    let mut out = Vec::new();
    for r in rows {
        out.push(r.map_err(|e| e.to_string())?);
    }
    Ok(out)
}

/// Pure-vector fallback (#1): bounded scan (400 newest embedded rows) ranked by
/// cosine — catches typos/reformulations when exact terms miss everywhere.
fn recall_vector_scan(
    conn: &Connection,
    qemb: &[i8],
    query: &str,
    layer: Option<&str>,
    tag_pattern: Option<&str>,
    limit: usize,
) -> Vec<MemoryItem> {
    let mut stmt = match conn.prepare(
        "SELECT id, layer, title, content, tags, importance, created_at, updated_at, embedding
         FROM memory_items
         WHERE embedding IS NOT NULL AND IFNULL(archived,0) = 0
           AND (?1 IS NULL OR layer = ?1) AND (?2 IS NULL OR tags LIKE ?3 ESCAPE '\')
         ORDER BY updated_at DESC LIMIT 400",
    ) {
        Ok(s) => s,
        Err(_) => return Vec::new(),
    };
    let mut scored: Vec<(MemoryItem, f64)> = Vec::new();
    if let Ok(rows) = stmt.query_map(params![layer, tag_pattern, tag_pattern], |r| {
        Ok((row_to_item(r)?, r.get::<_, Option<Vec<u8>>>(8)?))
    }) {
        // Lexical floor: with 384-d feature hashing, micro-documents can reach
        // cos >= 0.12 by pure hash collision. The channel is lexical by nature
        // (shared char-3grams), so require at least one genuinely shared
        // query trigram — noise dies, morphology (typos) survives.
        let qgrams: Vec<String> = query
            .to_lowercase()
            .split(|c: char| !c.is_alphanumeric())
            .filter(|w| w.chars().count() >= 3)
            .flat_map(|w| {
                let ch: Vec<char> = w.chars().collect();
                (0..ch.len() - 2).map(move |i| ch[i..i + 3].iter().collect::<String>())
            })
            .collect();
        for r in rows.flatten() {
            if let Some(b) = r.1 {
                let cos = cosine_i8(qemb, &emb_from_bytes(&b));
                if cos <= 0.0 {
                    continue;
                }
                let doc_text = format!("{} {}", r.0.title, r.0.content).to_lowercase();
                if !qgrams.iter().any(|g| doc_text.contains(g.as_str())) {
                    continue;
                }
                scored.push((r.0, cos));
            }
        }
    }
    scored.sort_by(|a, b| b.1.partial_cmp(&a.1).unwrap_or(std::cmp::Ordering::Equal));
    // Dominance gate: feature-hash cosines on micro-documents are noisy in
    // absolute terms — surface the scan only when a clear winner emerges.
    let best = scored.first().map(|(_, c)| *c).unwrap_or(0.0);
    let second = scored.get(1).map(|(_, c)| *c).unwrap_or(0.0);
    if best < 0.12 || (second >= 0.06 && best < second * 1.8) {
        return Vec::new();
    }
    scored.retain(|(_, c)| *c >= (best * 0.45).max(0.10));
    scored.truncate(limit);
    scored
        .into_iter()
        .map(|(mut it, cos)| {
            it.score = Some((cos * 40.0).round() as i64);
            it.via = Some("vector".to_string());
            it
        })
        .collect()
}

pub fn recall(
    conn: &Connection,
    query: &str,
    layer: Option<&str>,
    limit: usize,
) -> Result<Vec<MemoryItem>, String> {
    recall_tagged(conn, query, layer, None, limit)
}

/// Tag-filtered recall (#20): `tag` matches a JSON-array element exactly
/// (pattern `%\"tag\"%` over the stored JSON, wildcards stripped from the tag).
/// Channel order: FTS hybrid → trigram substring → LIKE → bounded vector scan.
pub fn recall_tagged(
    conn: &Connection,
    query: &str,
    layer: Option<&str>,
    tag: Option<&str>,
    limit: usize,
) -> Result<Vec<MemoryItem>, String> {
    init_schema(conn)?;
    let t0 = std::time::Instant::now();
    let qemb = embed_text(query);
    let tag_pattern: Option<String> = tag.map(|t| {
        let clean: String = t.chars().filter(|c| *c != '%' && *c != '_' && *c != '\\' && *c != '"').collect();
        format!("%\"{clean}\"%")
    });
    let terms: Vec<String> = query
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty())
        .map(str::to_string)
        .collect();
    let mut out: Vec<MemoryItem> = Vec::new();
    if !terms.is_empty() {
        if let Ok(v) = recall_fts(conn, &terms, layer, tag_pattern.as_deref(), limit, &qemb) {
            if !v.is_empty() {
                out = v;
            }
        }
    }
    if out.is_empty() {
        if let Ok(v) = recall_trigram(conn, query, layer, tag_pattern.as_deref(), limit) {
            if !v.is_empty() {
                out = v;
            }
        }
    }
    if out.is_empty() {
        let pattern = format!("%{}%", query.trim());
        let mut sql = String::from(
            "SELECT id, layer, title, content, tags, importance, created_at, updated_at
             FROM memory_items
             WHERE IFNULL(archived,0) = 0 AND (title LIKE ? OR content LIKE ? OR tags LIKE ?)",
        );
        let mut binds: Vec<rusqlite::types::Value> = vec![
            rusqlite::types::Value::Text(pattern.clone()),
            rusqlite::types::Value::Text(pattern.clone()),
            rusqlite::types::Value::Text(pattern),
        ];
        if let Some(l) = layer {
            sql.push_str(" AND layer = ?");
            binds.push(rusqlite::types::Value::Text(l.to_string()));
        }
        if let Some(tp) = &tag_pattern {
            sql.push_str(" AND tags LIKE ? ESCAPE '\\'");
            binds.push(rusqlite::types::Value::Text(tp.clone()));
        }
        sql.push_str(" ORDER BY importance DESC, updated_at DESC LIMIT ?");
        binds.push(rusqlite::types::Value::Integer(limit as i64));
        if let Ok(mut stmt) = conn.prepare(&sql) {
            if let Ok(rows) = stmt.query_map(rusqlite::params_from_iter(binds.iter()), |r| {
                let mut item = row_to_item(r)?;
                item.via = Some("like".to_string());
                Ok(item)
            }) {
                for r in rows.flatten() {
                    out.push(r);
                }
            }
        }
    }
    if out.is_empty() {
        out = recall_vector_scan(conn, &qemb, query, layer, tag_pattern.as_deref(), limit);
    }
    note_recall(out.len(), t0.elapsed().as_millis() as u64);
    bump_access_count(conn, &out);
    Ok(out)
}

pub fn link(conn: &Connection, from_id: &str, to_id: &str, relation: &str) -> Result<MemoryLink, String> {
    init_schema(conn)?;
    // Refuse les liens orphelins : les deux extrémités doivent exister.
    for (label, endpoint) in [("from", from_id), ("to", to_id)] {
        let exists: i64 = conn
            .query_row("SELECT COUNT(*) FROM memory_items WHERE id = ?1", params![endpoint], |r| r.get(0))
            .unwrap_or(0);
        if exists == 0 {
            return Err(format!("memory.link: {label}_id '{endpoint}' does not exist"));
        }
    }
    let id = new_id("lnk");
    let ts = now();
    conn.execute(
        "INSERT INTO memory_links(id, from_id, to_id, relation, created_at) VALUES (?1, ?2, ?3, ?4, ?5)",
        params![id, from_id, to_id, relation, ts],
    )
    .map_err(|e| e.to_string())?;
    Ok(MemoryLink {
        id,
        from_id: from_id.to_string(),
        to_id: to_id.to_string(),
        relation: relation.to_string(),
        created_at: ts,
    })
}

pub fn build_context_block(conn: &Connection, query: &str, max_items: usize) -> Result<String, String> {
    let items = recall(conn, query, None, max_items)?;
    // Hybrid escalation (GraphRAG-lite): when the query names known entities,
    // append their strongest active relations — relational context lexical
    // recall cannot see. Query routing in miniature: FTS first, graph when
    // entities are present (there is no vector channel yet — see AUTOCRITIQUE #1/#4).
    let mut graph_lines: Vec<String> = Vec::new();
    let qlow = query.to_lowercase();
    if !qlow.trim().is_empty() {
        let mut names: Vec<String> = Vec::new();
        if let Ok(mut stmt) = conn.prepare("SELECT name FROM graph_entities") {
            if let Ok(rows) = stmt.query_map([], |r| r.get::<_, String>(0)) {
                for name in rows.flatten() {
                    if !name.is_empty() && qlow.contains(&name.to_lowercase()) {
                        names.push(name);
                    }
                }
            }
        }
        names.truncate(3);
        for name in &names {
            if let Ok(neigh) = crate::graph::neighbors_named(conn, name) {
                for rel in neigh.iter().take(3) {
                    let from = rel.get("from").and_then(|f| f.get("name")).and_then(|v| v.as_str()).unwrap_or("?");
                    let to = rel.get("to").and_then(|f| f.get("name")).and_then(|v| v.as_str()).unwrap_or("?");
                    let relation = rel.get("relation").and_then(|v| v.as_str()).unwrap_or("?");
                    graph_lines.push(format!("- (graphe) {from} —{relation}→ {to}"));
                }
            }
        }
    }
    if items.is_empty() && graph_lines.is_empty() {
        return Ok(String::new());
    }
    // Character budget (#5): max_items bounds count, not size — three giant
    // items could saturate a model context. First item is never dropped
    // (truncated at 2000 chars); the rest compete for the remaining budget.
    const CHAR_BUDGET: usize = 6000;
    let mut lines = vec!["[Mémoire locale Jarvis]".to_string()];
    let mut used = lines[0].len();
    for (i, item) in items.into_iter().enumerate() {
        let mut line = format!("- ({}) {}: {}", item.layer, item.title, item.content);
        if i == 0 && line.chars().count() > 2000 {
            line = line.chars().take(2000).collect();
        }
        if i > 0 && used + line.len() > CHAR_BUDGET {
            break;
        }
        used += line.len();
        lines.push(line);
    }
    for g in graph_lines {
        if used + g.len() > CHAR_BUDGET {
            break;
        }
        used += g.len();
        lines.push(g);
    }
    Ok(lines.join("\n"))
}

fn ensure_memory_columns(conn: &Connection) {
    let has = |col: &str| -> bool {
        conn.query_row(
            "SELECT COUNT(*) FROM pragma_table_info('memory_items') WHERE name=?1",
            params![col],
            |r| r.get::<_, i64>(0),
        )
        .map(|n| n > 0)
        .unwrap_or(false)
    };
    if !has("access_count") {
        let _ = conn.execute(
            "ALTER TABLE memory_items ADD COLUMN access_count INTEGER NOT NULL DEFAULT 0",
            [],
        );
    }
    if !has("embedding") {
        let _ = conn.execute("ALTER TABLE memory_items ADD COLUMN embedding BLOB", []);
    }
    if !has("archived") {
        let _ = conn.execute(
            "ALTER TABLE memory_items ADD COLUMN archived INTEGER NOT NULL DEFAULT 0",
            [],
        );
    }
}

/// Every recall is also a vote: items the system actually used gain access count, which the
/// hybrid ranking then honours. This is the feedback loop that keeps memory honest.
fn bump_access_count(conn: &Connection, items: &[MemoryItem]) {
    if items.is_empty() {
        return;
    }
    // One statement, one commit — recall used to pay one autocommit transaction per hit.
    let placeholders = items.iter().map(|_| "?").collect::<Vec<_>>().join(",");
    let sql = format!(
        "UPDATE memory_items SET access_count = IFNULL(access_count,0) + 1 WHERE id IN ({placeholders})"
    );
    let ids: Vec<&str> = items.iter().map(|i| i.id.as_str()).collect();
    let _ = conn.execute(&sql, rusqlite::params_from_iter(ids.iter()));
    // Reconsolidation (#3/#6): every fifth confirmed use raises importance by
    // one (capped at 10) — usage recalibrates relevance instead of only the
    // declaring caller. Runs after the +1 above, so %5==0 means "just crossed".
    let sql2 = format!(
        "UPDATE memory_items SET importance = MIN(importance + 1, 10)
         WHERE id IN ({placeholders}) AND IFNULL(access_count,0) > 0 AND IFNULL(access_count,0) % 5 = 0 AND importance < 10"
    );
    let _ = conn.execute(&sql2, rusqlite::params_from_iter(ids.iter()));
}

/// The living consolidation pass (memory v2): exact duplicates merge (access counts and
/// links move to the keeper), stale untouched working memories archive, heavily-used
/// important notes promote to verified facts, and near-duplicate titles get linked instead
/// of deleted — a human can judge what a machine only suspects.
pub fn consolidate(conn: &Connection) -> Result<Value, String> {
    init_schema(conn)?;
    ensure_memory_columns(conn);
    let mut merged = 0i64;
    let groups: Vec<(String, String, String)> = {
        let mut stmt = conn
            .prepare(
                "SELECT layer, title, content FROM memory_items
                 WHERE IFNULL(archived,0) = 0 GROUP BY layer, title, content HAVING COUNT(*) > 1",
            )
            .map_err(|e| e.to_string())?;
        let rows = stmt
            .query_map([], |r| {
                Ok((
                    r.get::<_, String>(0)?,
                    r.get::<_, String>(1)?,
                    r.get::<_, String>(2)?,
                ))
            })
            .map_err(|e| e.to_string())?;
        rows.flatten().collect()
    };
    for (layer, title, content) in groups {
        let mut stmt = conn
            .prepare(
                "SELECT id, IFNULL(access_count,0) FROM memory_items
                 WHERE layer = ?1 AND title = ?2 AND content = ?3 AND IFNULL(archived,0) = 0
                 ORDER BY importance DESC, updated_at DESC",
            )
            .map_err(|e| e.to_string())?;
        let members: Vec<(String, i64)> = stmt
            .query_map(params![layer, title, content], |r| {
                Ok((r.get::<_, String>(0)?, r.get::<_, i64>(1)?))
            })
            .map_err(|e| e.to_string())?
            .flatten()
            .collect();
        drop(stmt);
        let Some((keeper, _)) = members.first() else { continue };
        let total_access: i64 = members.iter().map(|m| m.1).sum();
        let _ = conn.execute(
            "UPDATE memory_items SET access_count = ?1 WHERE id = ?2",
            params![total_access, keeper],
        );
        for (loser, _) in members.iter().skip(1) {
            let _ = conn.execute(
                "UPDATE memory_links SET from_id = ?1 WHERE from_id = ?2",
                params![keeper, loser],
            );
            let _ = conn.execute(
                "UPDATE memory_links SET to_id = ?1 WHERE to_id = ?2",
                params![keeper, loser],
            );
            let _ = conn.execute("DELETE FROM memory_items WHERE id = ?1", params![loser]);
            merged += 1;
        }
    }
    let week_ago = now() - 7 * 86_400_000;
    let archived = conn
        .execute(
            "UPDATE memory_items SET archived = 1
             WHERE layer = 'working' AND IFNULL(archived,0) = 0 AND updated_at < ?1",
            params![week_ago],
        )
        .unwrap_or(0);
    let promoted = conn
        .execute(
            "UPDATE memory_items SET layer = 'fact', updated_at = ?1
             WHERE layer = 'note' AND IFNULL(archived,0) = 0 AND IFNULL(access_count,0) >= 5 AND importance >= 7",
            params![now()],
        )
        .unwrap_or(0);
    let near: Vec<String> = {
        let mut stmt = conn
            .prepare(
                "SELECT lower(trim(title)) FROM memory_items WHERE IFNULL(archived,0) = 0
                 GROUP BY 1 HAVING COUNT(*) > 1 AND COUNT(DISTINCT content) > 1",
            )
            .map_err(|e| e.to_string())?;
        let rows = stmt
            .query_map([], |r| r.get::<_, String>(0))
            .map_err(|e| e.to_string())?;
        rows.flatten().collect()
    };
    let mut near_linked = 0i64;
    for title in &near {
        let mut stmt = conn
            .prepare(
                "SELECT id FROM memory_items WHERE lower(trim(title)) = ?1 AND IFNULL(archived,0) = 0
                 ORDER BY updated_at DESC LIMIT 2",
            )
            .map_err(|e| e.to_string())?;
        let ids: Vec<String> = stmt
            .query_map(params![title], |r| r.get::<_, String>(0))
            .map_err(|e| e.to_string())?
            .flatten()
            .collect();
        drop(stmt);
        if ids.len() == 2 && link(conn, &ids[0], &ids[1], "near_duplicate").is_ok() {
            near_linked += 1;
        }
    }
    let total: i64 = conn
        .query_row(
            "SELECT COUNT(*) FROM memory_items WHERE IFNULL(archived,0) = 0",
            [],
            |r| r.get(0),
        )
        .unwrap_or(0);
    // Embedding backfill (#1): rows written before the vector channel existed
    // gain their vector here — capped per pass so consolidate stays snappy.
    {
        let missing: Vec<(String, String, String, String)> = {
            let mut stmt = conn
                .prepare("SELECT id, title, content, tags FROM memory_items WHERE embedding IS NULL AND IFNULL(archived,0) = 0 LIMIT 400")
                .map_err(|e| e.to_string())?;
            let rows = stmt
                .query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?, r.get::<_, String>(2)?, r.get::<_, String>(3)?)))
                .map_err(|e| e.to_string())?;
            rows.flatten().collect()
        };
        for (mid, title, content, tags_json) in missing {
            let tags: Vec<String> = serde_json::from_str(&tags_json).unwrap_or_default();
            let _ = conn.execute(
                "UPDATE memory_items SET embedding=?1 WHERE id=?2",
                params![emb_bytes(&embedding_of(&title, &content, &tags)), mid],
            );
        }
    }
    // Surface the last pass (#92) for stats/UI instead of silent sweeps.
    let _ = crate::store::kv_set(
        conn,
        "memory.last_consolidation",
        &json!({"at": now(), "merged": merged, "archived": archived, "promoted": promoted, "nearLinked": near_linked}).to_string(),
    );
    // Keep the inverted index compact after today's churn (merge FTS segments).
    let _ = conn.execute("INSERT INTO memory_fts(memory_fts) VALUES('optimize')", []);
    Ok(json!({
        "merged": merged,
        "archived": archived,
        "promoted": promoted,
        "nearDuplicateGroups": near.len() as i64,
        "nearLinked": near_linked,
        "total": total,
    }))
}

pub fn stats(conn: &Connection) -> Result<Value, String> {
    init_schema(conn)?;
    ensure_memory_columns(conn);
    let mut by_layer = serde_json::Map::new();
    {
        let mut stmt = conn
            .prepare(
                "SELECT layer, COUNT(*) FROM memory_items WHERE IFNULL(archived,0) = 0 GROUP BY layer",
            )
            .map_err(|e| e.to_string())?;
        let rows = stmt
            .query_map([], |r| {
                Ok((r.get::<_, String>(0)?, r.get::<_, i64>(1)?))
            })
            .map_err(|e| e.to_string())?;
        for row in rows.flatten() {
            by_layer.insert(row.0, Value::from(row.1));
        }
    }
    let archived: i64 = conn
        .query_row(
            "SELECT COUNT(*) FROM memory_items WHERE IFNULL(archived,0) = 1",
            [],
            |r| r.get(0),
        )
        .unwrap_or(0);
    let top: Vec<Value> = {
        let mut stmt = conn
            .prepare(
                "SELECT title, IFNULL(access_count,0) FROM memory_items
                 WHERE IFNULL(archived,0) = 0 ORDER BY 2 DESC LIMIT 5",
            )
            .map_err(|e| e.to_string())?;
        let rows = stmt
            .query_map([], |r| {
                Ok(json!({ "title": r.get::<_, String>(0)?, "access": r.get::<_, i64>(1)? }))
            })
            .map_err(|e| e.to_string())?;
        rows.flatten().collect()
    };
    Ok(json!({
        "byLayer": Value::Object(by_layer),
        "archived": archived,
        "topAccessed": top,
    }))
}

#[tauri::command]
pub fn memory_consolidate(
    state: tauri::State<'_, Arc<crate::AppState>>,
) -> Result<Value, String> {
    let conn = state.store.lock();
    consolidate(&conn)
}

#[tauri::command]
pub fn memory_stats(
    state: tauri::State<'_, Arc<crate::AppState>>,
) -> Result<Value, String> {
    let conn = state.store.lock();
    stats(&conn)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn recall_matches_terms_across_title_and_content() {
        let conn = Connection::open_in_memory().unwrap();
        remember(&conn, "fact", "Compilation Rust", "vcvars64 requis pour MSVC", &["rust".into()], 9).unwrap();
        remember(&conn, "note", "Cuisine", "recette de soupe", &[], 5).unwrap();
        let found = recall(&conn, "Compilation MSVC", None, 10).unwrap();
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].title, "Compilation Rust");
    }

    #[test]
    fn fts_index_tracks_updates_and_deletes_without_orphans() {
        let conn = Connection::open_in_memory().unwrap();
        let a = remember(&conn, "note", "Bestiaire", "le hibou nocturne", &[], 5).unwrap();
        conn.execute("UPDATE memory_items SET content='le renard rusé' WHERE id=?1", params![a.id]).unwrap();
        assert_eq!(recall(&conn, "renard", None, 10).unwrap().len(), 1);
        let hibou_hits = recall(&conn, "hibou", None, 10).unwrap();
        assert_eq!(hibou_hits.len(), 0, "hibou purged everywhere (via: {:?})", hibou_hits.iter().map(|h| &h.via).collect::<Vec<_>>());
        conn.execute("DELETE FROM memory_items WHERE id=?1", params![a.id]).unwrap();
        assert_eq!(recall(&conn, "renard", None, 10).unwrap().len(), 0);
        let dangling: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM memory_fts f WHERE NOT EXISTS (SELECT 1 FROM memory_items m WHERE m.rowid = f.rowid)",
                [],
                |r| r.get(0),
            )
            .unwrap_or(-1);
        assert_eq!(dangling, 0, "aucune ligne FTS orpheline");
    }

    #[test]
    fn link_refuses_an_unknown_endpoint() {
        let conn = Connection::open_in_memory().unwrap();
        let a = remember(&conn, "fact", "Ancre", "contenu ancre", &[], 5).unwrap();
        let err = link(&conn, &a.id, "mem-inexistante", "relates_to").unwrap_err();
        assert!(err.contains("does not exist"), "{err}");
        let err2 = link(&conn, "mem-inexistante", &a.id, "relates_to").unwrap_err();
        assert!(err2.contains("does not exist"), "{err2}");
    }

    #[test]
    fn remember_recall_and_context_block() {
        let conn = Connection::open_in_memory().unwrap();
        let a = remember(&conn, "fact", "Rust toolchain", "Use vcvars64 for MSVC builds", &["rust".into()], 9).unwrap();
        let b = remember(&conn, "lesson", "Build speed", "Parallel tsc+vite cuts build time in half", &["desktop".into()], 8).unwrap();
        let _lnk = link(&conn, &a.id, &b.id, "relates_to").unwrap();

        let found = recall(&conn, "vcvars64", Some("fact"), 10).unwrap();
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].id, a.id);

        let ctx = build_context_block(&conn, "Build", 5).unwrap();
        assert!(ctx.contains("Build speed"));
    }
}

#[cfg(test)]
mod v2_tests {
    use super::*;

    fn conn() -> Connection {
        let mut path = std::env::temp_dir();
        path.push(format!("jarvis-memv2-{}.sqlite", &new_id("t")[2..]));
        let conn = Connection::open(&path).expect("temp db");
        init_schema(&conn).expect("schema");
        conn
    }

    #[test]
    fn columns_exist_and_recall_bumps_access() {
        let conn = conn();
        let item = remember(&conn, "note", "Alpha bravo", "alpha bravo charlie", &[], 5).unwrap();
        let hits = recall(&conn, "alpha", None, 5).unwrap();
        assert_eq!(hits.len(), 1);
        let access: i64 = conn
            .query_row("SELECT access_count FROM memory_items WHERE id=?1", params![item.id], |r| r.get(0))
            .unwrap();
        assert_eq!(access, 1, "every recall is a vote");
    }

    #[test]
    fn hybrid_ranking_favours_proven_items() {
        let conn = conn();
        let old = remember(&conn, "note", "Zebra old", "zebra0 apple", &[], 5).unwrap();
        let new_item = remember(&conn, "note", "Zebra new", "zebra0 banana", &[], 5).unwrap();
        let _ = conn.execute("UPDATE memory_items SET access_count=20, updated_at=?1 WHERE id=?2", params![now() - 40 * 86_400_000, old.id]);
        let hits = recall(&conn, "zebra0", None, 5).unwrap();
        assert_eq!(hits.len(), 2);
        assert_eq!(hits[0].id, old.id, "heavily accessed beats merely recent");
        let _ = new_item;
    }

    #[test]
    fn remember_dedupes_exact_duplicates_at_source() {
        let conn = conn();
        let a = remember(&conn, "note", "Dup source", "corps identique", &["x".into()], 5).unwrap();
        let b = remember(&conn, "note", "Dup source", "corps identique", &["x".into()], 9).unwrap();
        assert_eq!(a.id, b.id, "exact duplicate returns the keeper");
        let n: i64 = conn.query_row("SELECT COUNT(*) FROM memory_items WHERE title='Dup source'", [], |r| r.get(0)).unwrap();
        assert_eq!(n, 1);
        let access: i64 = conn.query_row("SELECT access_count FROM memory_items WHERE id=?1", params![a.id], |r| r.get(0)).unwrap();
        assert_eq!(access, 1, "the re-remember counts as a use");
    }

    #[test]
    fn bm25_best_match_survives_the_fetch_cap() {
        let conn = conn();
        // 24 fillers inserted FIRST (low rowids) with one diluted mention each;
        // the dense target arrives LAST. Without ORDER BY rank the fetch cap
        // (3x limit) would cut it before scoring ever sees it.
        let filler = "quokka ".to_string() + &"mot de remplissage ordinaire ".repeat(30);
        for i in 0..24 {
            remember(&conn, "note", &format!("Filler {i}"), &filler, &[], 5).unwrap();
        }
        let target = remember(&conn, "note", "Quokka dense", "quokka quokka quokka quokka", &[], 5).unwrap();
        let hits = recall(&conn, "quokka", None, 5).unwrap();
        assert_eq!(hits[0].id, target.id, "bm25 preselection + bonus puts the dense match first: {:?}", hits.iter().map(|h| &h.title).collect::<Vec<_>>());
    }

    #[test]
    fn init_schema_guard_skips_backfill_until_flag_cleared() {
        let mut path = std::env::temp_dir();
        path.push(format!("jarvis-memguard-{}.sqlite", &new_id("t")[2..]));
        let _ = std::fs::remove_file(&path);
        let conn = Connection::open(&path).expect("temp db");
        conn.execute_batch(crate::store::TEST_SCHEMA).unwrap();
        init_schema(&conn).unwrap();
        assert!(crate::store::schema_ready(&conn, "schema_memory_v2"), "flag set after init");
        let item = remember(&conn, "note", "Gardé", "motcléunique", &[], 5).unwrap();
        assert_eq!(recall(&conn, "motcléunique", None, 5).unwrap().len(), 1);
        // Drift: FTS rows vanish. Guarded init must NOT backfill (flag present)…
        // (asserted on the index itself: recall now has LIKE/vector fallbacks
        // that legitimately find the row even with an empty FTS.)
        conn.execute("DELETE FROM memory_fts", []).unwrap();
        init_schema(&conn).unwrap();
        let fts_rows: i64 = conn.query_row("SELECT COUNT(*) FROM memory_fts", [], |r| r.get(0)).unwrap();
        assert_eq!(fts_rows, 0, "guarded init skips the backfill");
        // …until the flag is cleared, then the backfill restores the index.
        conn.execute("DELETE FROM kv WHERE key='schema_memory_v2'", []).unwrap();
        init_schema(&conn).unwrap();
        let fts_rows: i64 = conn.query_row("SELECT COUNT(*) FROM memory_fts", [], |r| r.get(0)).unwrap();
        assert_eq!(fts_rows, 1, "cleared flag re-runs the backfill");
        let hits = recall(&conn, "motcléunique", None, 5).unwrap();
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].id, item.id);
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn access_count_is_capped_so_ancient_popularity_cannot_fossilize() {
        let conn = conn();
        let old = remember(&conn, "note", "Zebra fossile", "zebra1 apple", &[], 5).unwrap();
        let strong = remember(&conn, "note", "Zebra prouvé", "zebra1 banana", &[], 9).unwrap();
        let _ = conn.execute("UPDATE memory_items SET access_count=1000, updated_at=?1 WHERE id=?2", params![now() - 40 * 86_400_000, old.id]);
        let _ = conn.execute("UPDATE memory_items SET access_count=30 WHERE id=?1", params![strong.id]);
        let hits = recall(&conn, "zebra1", None, 5).unwrap();
        assert_eq!(hits[0].id, strong.id, "capped access (+importance+recency) beats fossilized 1000: {:?}", hits.iter().map(|h| &h.title).collect::<Vec<_>>());
    }

    #[test]
    fn context_block_escalates_to_graph_when_query_names_entities() {
        let conn = conn();
        remember(&conn, "fact", "Découverte", "Marie Curie a découvert le radium", &[], 7).unwrap();
        crate::graph::add_relation(&conn, "Marie Curie", "Radium", "discovered", "test").unwrap();
        // The phrasing shares almost no vocabulary with the stored fact: lexical
        // recall alone is weak here — the graph escalation must still fire.
        let ctx = build_context_block(&conn, "Que sait-on de Marie Curie ?", 5).unwrap();
        assert!(ctx.contains("(graphe)"), "graph escalation present: {ctx}");
        assert!(ctx.contains("Radium"), "relation target present: {ctx}");
    }

    #[test]
    fn embeddings_rank_typo_query_closest_and_persist() {
        let conn = conn();
        let a = remember(&conn, "note", "Mise en route SQLite", "initialiser la base sqlite en mode wal puis verifier", &[], 5).unwrap();
        remember(&conn, "note", "Cuisine", "recette de la sauce tomate maison au basilic", &[], 5).unwrap();
        let stored: Option<Vec<u8>> = conn.query_row("SELECT embedding FROM memory_items WHERE id=?1", params![a.id], |r| r.get(0)).unwrap();
        assert!(stored.map(|b| b.len()).unwrap_or(0) > 0, "embedding persisted at remember time");
        let qa = embed_text("initialisation databse wal");
        let ea = emb_from_bytes(&conn.query_row("SELECT embedding FROM memory_items WHERE id=?1", params![a.id], |r| r.get::<_, Vec<u8>>(0)).unwrap());
        let eb = emb_from_bytes(&conn.query_row("SELECT embedding FROM memory_items WHERE title='Cuisine'", [], |r| r.get::<_, Vec<u8>>(0)).unwrap());
        assert!(cosine_i8(&qa, &ea) > cosine_i8(&qa, &eb), "typo query still closest to the SQLite doc");
        let hits = recall(&conn, "initialisation databse", None, 3).unwrap();
        assert!(hits.iter().any(|h| h.id == a.id), "vector/trigram fallback surfaces the doc: {:?}", hits.iter().map(|h| (&h.title, h.via.clone())).collect::<Vec<_>>());
    }

    #[test]
    fn bm25_weighted_title_match_beats_content_match() {
        let conn = conn();
        remember(&conn, "note", "zebra alpha", "lorem ipsum dolor sit amet consectetur", &[], 5).unwrap();
        remember(&conn, "note", "lorem ipsum", "zebra lorem ipsum dolor sit amet consectetur adipiscing elit sed do eiusmod tempor", &[], 5).unwrap();
        let hits = recall(&conn, "zebra", None, 2).unwrap();
        assert_eq!(hits[0].title, "zebra alpha", "title weight 5x must win: {:?}", hits.iter().map(|h| &h.title).collect::<Vec<_>>());
    }

    #[test]
    fn trigram_fallback_matches_intra_word_fragment() {
        let conn = conn();
        remember(&conn, "note", "Boot sequence", "the initialization sequence runs the migrations first", &[], 5).unwrap();
        let hits = recall(&conn, "ializa", None, 3).unwrap();
        assert!(hits.iter().any(|h| h.via.as_deref() == Some("trigram")), "fragment found via trigram: {:?}", hits.iter().map(|h| h.via.clone()).collect::<Vec<_>>());
    }

    #[test]
    fn tag_filter_restricts_recall() {
        let conn = conn();
        remember(&conn, "note", "Rust lifetimes", "borrow checker rules", &["rust".to_string()], 5).unwrap();
        remember(&conn, "note", "Rust release trains", "borrow checker stories", &["cooking".to_string()], 5).unwrap();
        let hits = recall_tagged(&conn, "borrow checker", None, Some("rust"), 5).unwrap();
        assert!(hits.iter().all(|h| h.tags.iter().any(|t| t == "rust")), "only rust-tagged: {:?}", hits.iter().map(|h| &h.tags).collect::<Vec<_>>());
        assert!(!hits.is_empty());
    }

    #[test]
    fn working_layer_expires_even_when_accessed_before() {
        let conn = conn();
        let it = remember(&conn, "working", "Scratch", "temporary working scratch note", &[], 5).unwrap();
        conn.execute("UPDATE memory_items SET access_count=4, updated_at=?1 WHERE id=?2", params![now() - 8 * 86_400_000, it.id]).unwrap();
        consolidate(&conn).unwrap();
        let archived: i64 = conn.query_row("SELECT IFNULL(archived,0) FROM memory_items WHERE id=?1", params![it.id], |r| r.get(0)).unwrap();
        assert_eq!(archived, 1, "accessed-but-stale working memory expires (#10)");
    }

    #[test]
    fn near_duplicate_content_is_linked_not_duplicated() {
        let conn = conn();
        let head = "x".repeat(160);
        let a = remember(&conn, "note", "Rapport alpha", &format!("{head} premiere conclusion alpha"), &[], 5).unwrap();
        let b = remember(&conn, "note", "Rapport beta", &format!("{head} seconde conclusion beta"), &[], 5).unwrap();
        let n: i64 = conn.query_row(
            "SELECT COUNT(*) FROM memory_links WHERE relation='near_duplicate' AND ((from_id=?1 AND to_id=?2) OR (from_id=?2 AND to_id=?1))",
            params![a.id, b.id], |r| r.get(0)).unwrap();
        assert_eq!(n, 1, "near-duplicate pair linked at source");
    }

    #[test]
    fn reconsolidation_raises_importance_every_five_uses() {
        let conn = conn();
        let it = remember(&conn, "note", "Leçon durable", "toujours activer le wal avant les imports", &[], 5).unwrap();
        for _ in 0..5 {
            recall(&conn, "wal imports", None, 1).unwrap();
        }
        let imp: i64 = conn.query_row("SELECT importance FROM memory_items WHERE id=?1", params![it.id], |r| r.get(0)).unwrap();
        assert_eq!(imp, 6, "5 confirmed uses recalibrate importance 5 -> 6");
    }

    #[test]
    fn context_block_obeys_character_budget() {
        let conn = conn();
        let big = format!("budgetword {}", "y ".repeat(4000));
        remember(&conn, "note", "Énorme", &big, &[], 9).unwrap();
        remember(&conn, "note", "Petit", "budgetword petit complement", &[], 5).unwrap();
        let ctx = build_context_block(&conn, "budgetword", 5).unwrap();
        assert!(ctx.chars().count() <= 6100, "total context bounded: {} chars", ctx.chars().count());
        assert!(ctx.contains("budgetword"));
    }

    #[test]
    fn recall_metrics_flush_and_count() {
        let conn = conn();
        remember(&conn, "note", "Métrique", "sonde de qualite du rappel memoire", &[], 5).unwrap();
        recall(&conn, "sonde qualite", None, 2).unwrap();
        recall(&conn, "zzzznomatchqqq", None, 2).unwrap();
        let met = recall_metrics(&conn);
        assert!(met["calls"].as_u64().unwrap_or(0) >= 2, "calls counted: {met}");
        assert!(met["hits"].as_u64().unwrap_or(0) >= 1, "hit counted: {met}");
        assert!(met["zero"].as_u64().unwrap_or(0) >= 1, "zero-result counted: {met}");
    }

    #[test]
    fn remember_redacts_embedded_secrets() {
        let conn = conn();
        let fake = format!("ghp_{}", "A1".repeat(18));
        let it = remember(&conn, "note", "Session", &format!("le jeton employe est {fake} merci"), &[], 5).unwrap();
        assert!(!it.content.contains(&fake), "secret redacted before storage");
        assert!(it.content.contains("SECRET"), "redaction marker visible: {}", it.content);
    }

    #[test]
    fn archived_items_stay_hidden() {
        let conn = conn();
        let item = remember(&conn, "note", "Ghost", "spectre visibleword", &[], 5).unwrap();
        let _ = conn.execute("UPDATE memory_items SET archived=1 WHERE id=?1", params![item.id]);
        assert!(recall(&conn, "visibleword", None, 5).unwrap().is_empty());
    }

    #[test]
    fn consolidate_merges_archives_and_promotes() {
        let conn = conn();
        remember(&conn, "note", "Dup title", "same body text", &[], 5).unwrap();
        // Legacy duplicate inserted raw (remember() now dedupes at the source; the
        // consolidation pass exists precisely for rows written before that guard).
        conn.execute(
            "INSERT INTO memory_items(id, layer, title, content, tags, importance, created_at, updated_at)
             VALUES('mem-legacy-dup','note','Dup title','same body text','[]',6,1,2)",
            [],
        )
        .unwrap();
        let stale = remember(&conn, "working", "Stale", "old working note", &[], 5).unwrap();
        let _ = conn.execute("UPDATE memory_items SET updated_at=?1 WHERE id=?2", params![now() - 10 * 86_400_000, stale.id]);
        let hot = remember(&conn, "note", "Hot note", "frequently used note", &[], 8).unwrap();
        let _ = conn.execute("UPDATE memory_items SET access_count=6 WHERE id=?1", params![hot.id]);
        let report = consolidate(&conn).unwrap();
        assert_eq!(report["merged"], 1, "exact duplicate merged");
        assert_eq!(report["archived"], 1, "stale working archived");
        assert_eq!(report["promoted"], 1, "hot note promoted");
        let layer: String = conn
            .query_row("SELECT layer FROM memory_items WHERE id=?1", params![hot.id], |r| r.get(0))
            .unwrap();
        assert_eq!(layer, "fact");
        let dups: i64 = conn
            .query_row("SELECT COUNT(*) FROM memory_items WHERE title='Dup title' AND IFNULL(archived,0)=0", [], |r| r.get(0))
            .unwrap();
        assert_eq!(dups, 1);
    }
}
