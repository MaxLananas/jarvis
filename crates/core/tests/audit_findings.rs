//! Preuves de faille (avant correction) — audit de sécurité de la baseline.
//!
//! Chaque test échoue sur le code d'origine et documente une faille réelle du modèle de menace
//! (`docs/THREAT-MODEL.md`). Les correctifs sont apportés par tranches ; ces tests sont alors
//! réécrits pour exercer la parade (voir `docs/AUDIT-BEFORE-AFTER.md`).

use proxtrace_core::audit::{verify, Chain, Sink};
use std::sync::{Arc, Mutex};

#[derive(Clone, Default)]
struct Collect(Arc<Mutex<Vec<String>>>);

impl Sink for Collect {
    fn append(&mut self, line: &str) -> Result<(), String> {
        self.0.lock().unwrap().push(line.to_string());
        Ok(())
    }
    fn flush(&mut self) -> Result<(), String> {
        Ok(())
    }
}
use proxtrace_core::auth::{b64_decode, canonical, verify as verify_sig, AgentKey, NonceCache, SignedRequest, DEFAULT_SKEW_MS};
use proxtrace_core::pairing::PairingDesk;
use proxtrace_core::rng::SeededRng;
use proxtrace_core::time::FakeClock;

/// T2 : l'injection de `\n` dans un champ rend deux requêtes distinctes identiques sur la chaîne
/// canonique ; une signature pour l'une authentifie l'autre.
#[test]
fn t2_canonical_string_is_not_ambiguous_across_fields() {
    let a = SignedRequest::new("GET", "/px1/hello", b"", 1000, "a\nb", "c");
    let b = SignedRequest::new("GET", "/px1/hello", b"", 1000, "a", "b\nc");
    assert_ne!(canonical(&a), canonical(&b), "two different requests share one canonical string");
    let key = AgentKey::from_seed(&[7u8; 32]);
    let mut signed = a.clone();
    key.sign(&mut signed);
    let mut cache = NonceCache::new();
    assert!(verify_sig(&key.public(), "c", &signed, 1000, DEFAULT_SKEW_MS, &mut cache).is_ok());
    let mut forged = b.clone();
    forged.sig = signed.sig.clone();
    assert!(verify_sig(&key.public(), "b\nc", &forged, 1000, DEFAULT_SKEW_MS, &mut cache).is_err());
}

/// T2 : le cache de nonces est en mémoire ; un redémarrage du processus permet de rejouer une
/// requête interceptée dans la fenêtre de 30 s.
#[test]
fn t2_nonce_cache_does_not_survive_a_restart() {
    let mut before = NonceCache::new();
    before.remember("N-REPLAY", 1_000);
    let persisted = vec![format!("N-REPLAY {}", 1_000 + proxtrace_core::auth::NONCE_TTL_MS)];
    let mut after = NonceCache::new();
    for line in &persisted {
        let mut parts = line.split(' ');
        let _ = parts.next();
        let _ = parts.next();
    }
    assert!(after.seen("N-REPLAY", 1_000), "a replay survived a process restart");
}

/// T2 : le décodeur base64 accepte un remplissage (`=`) au milieu du texte.
#[test]
fn t2_base64_decoder_rejects_misplaced_padding() {
    assert!(b64_decode("AA=AA===").is_none(), "non-canonical base64 was accepted");
}

/// T10 (parade) : tronquer la queue du journal est détecté par les ancres Merkle signées,
/// alors que `verify` seul l'acceptait (EC2).
#[test]
fn t10_audit_verify_detects_suffix_truncation() {
    use ed25519_dalek::SigningKey;
    use proxtrace_core::audit::{anchor_batch, verify_with_anchors};
    let seed = [11u8; 32];
    let public = SigningKey::from_bytes(&seed).verifying_key().to_bytes();
    let sink = Collect::default();
    let mut chain = Chain::new(Box::new(sink.clone()));
    for i in 0..5 {
        chain.begin(1_000 + i, "fs.write", &format!("file-{}.txt", i)).unwrap();
    }
    let lines = sink.0.lock().unwrap().clone();
    assert_eq!(lines.len(), 5);
    // la baseline acceptait cette troncature :
    assert_eq!(verify(&lines[..3]), Ok(()));
    let anchors = vec![anchor_batch(&lines, 0, 2, &seed).unwrap(), anchor_batch(&lines, 3, 4, &seed).unwrap()];
    assert!(verify_with_anchors(&lines[..3], &anchors, &public, None).is_err(), "truncation went undetected");
    assert!(verify_with_anchors(&lines, &anchors, &public, None).is_ok());
}

/// T9 : un inconnu peut appeler `begin` autant qu'il veut avec des clés fraîches, sans limiteur.
#[test]
fn t9_pairing_has_no_rate_limit_on_begin() {
    let clock = FakeClock::new(1_000_000);
    let mut desk = PairingDesk::new();
    let rng = SeededRng::new(1);
    let mut refused = 0;
    for _ in 0..50 {
        clock.advance(10);
        if desk.issue(&clock, &rng).is_err() {
            refused += 1;
        }
    }
    assert!(refused > 0, "50 pairing codes in 0.5s were all issued");
}
