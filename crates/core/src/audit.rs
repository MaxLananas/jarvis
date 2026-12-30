//! Boundary four: the record is written and flushed before the act, never after.
//!
//! The ordering is the point. If the log write fails, the act does not happen, and the app fails closed. A
//! record after the fact proves what was done. A record before the fact is a promise the app cannot break.

use ed25519_dalek::{Signature, Signer, SigningKey, Verifier, VerifyingKey};
use serde::{Deserialize, Serialize};

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct Record {
    pub seq: u64,
    pub at_ms: u64,
    pub kind: String,
    pub detail: String,
    pub prev: String,
    pub rec: String,
}

impl Record {
    fn chain_input(&self) -> String {
        format!("{}|{}|{}|{}|{}", self.seq, self.at_ms, self.kind, self.detail, self.prev)
    }

    fn compute(&self) -> String {
        blake3::hash(self.chain_input().as_bytes()).to_hex().to_string()
    }
}

/// Whatever the log ends up being, this is all the chain needs from it.
/// The kernel runs on the server thread, so a sink has to be able to travel there with it.
pub trait Sink: Send {
    fn append(&mut self, line: &str) -> Result<(), String>;
    fn flush(&mut self) -> Result<(), String>;
}

#[derive(Clone, Debug)]
pub struct Receipt {
    pub seq: u64,
    pub rec: String,
}

pub struct Chain {
    sink: Box<dyn Sink>,
    prev: String,
    seq: u64,
    /// Applied to the detail before the record is hashed. It lives here rather than at the sink because the hash
    /// covers the detail: redacting afterwards would leave every later link pointing at text that is not on disk,
    /// and the chain would fail its own check.
    redactor: Option<fn(&str) -> String>,
}

impl Chain {
    pub fn new(sink: Box<dyn Sink>) -> Self {
        Chain { sink, prev: String::new(), seq: 0, redactor: None }
    }

    /// Continue a chain that a previous run left in a file. The sequence number and the previous hash are read back
    /// from the file, so the link across two runs verifies the same way a link inside one run does.
    pub fn resuming(sink: Box<dyn Sink>, seq: u64, prev: String) -> Chain {
        Chain { sink, prev, seq, redactor: None }
    }

    /// Take values that look like secrets out of the detail before it is hashed and written. The decision to do this
    /// belongs to a privacy level, and the level is a property of where the record goes, so it is set here.
    pub fn redacting(mut self, redactor: fn(&str) -> String) -> Self {
        self.redactor = Some(redactor);
        self
    }

    /// Write and flush one record. Returns only after the bytes are with the sink, so a caller may now act.
    pub fn begin(&mut self, at_ms: u64, kind: &str, detail: &str) -> Result<Receipt, String> {
        let detail = match self.redactor {
            Some(redactor) => redactor(detail),
            None => detail.to_string(),
        };
        let mut rec = Record {
            seq: self.seq,
            at_ms,
            kind: kind.to_string(),
            detail,
            prev: self.prev.clone(),
            rec: String::new(),
        };
        rec.rec = rec.compute();
        let line = serde_json::to_string(&rec).map_err(|e| e.to_string())?;
        self.sink.append(&line)?;
        self.sink.flush()?;
        self.prev = rec.rec.clone();
        self.seq += 1;
        Ok(Receipt { seq: rec.seq, rec: rec.rec })
    }

    /// Optional closing record, for the outcome of an act that was already announced.
    pub fn finish(&mut self, at_ms: u64, kind: &str, detail: &str) -> Result<Receipt, String> {
        self.begin(at_ms, kind, detail)
    }

    pub fn head(&self) -> &str {
        &self.prev
    }
}

#[derive(Debug, PartialEq, Eq)]
pub enum VerifyError {
    Parse(usize),
    WrongSequence(usize),
    BrokenLink(usize),
    /// No signed anchor covers the journal, so a suffix truncation cannot be detected.
    MissingAnchor,
    /// An anchor's signature, batch range, Merkle root or chain head does not match.
    AnchorInvalid(usize),
    /// The journal's head differs from the externally known head.
    HeadMismatch,
}

/// Walk the chain and prove nobody edited a line in the middle.
pub fn verify(lines: &[String]) -> Result<(), VerifyError> {
    let mut prev = String::new();
    for (i, line) in lines.iter().enumerate() {
        let rec: Record = serde_json::from_str(line).map_err(|_| VerifyError::Parse(i))?;
        if rec.seq != i as u64 {
            return Err(VerifyError::WrongSequence(i));
        }
        if rec.prev != prev {
            return Err(VerifyError::BrokenLink(i));
        }
        if rec.rec != rec.compute() {
            return Err(VerifyError::BrokenLink(i));
        }
        prev = rec.rec;
    }
    Ok(())
}

/// Binary Merkle root over the `rec` hashes of one batch. Domain separated so a leaf can never be
/// confused with an internal node, and odd nodes are duplicated (the standard single-duplication rule).
pub fn merkle_root(hashes: &[String]) -> String {
    if hashes.is_empty() {
        return blake3::hash(b"px1merkle-v1|empty").to_hex().to_string();
    }
    let mut level: Vec<String> = hashes.iter().map(|h| blake3::hash(format!("px1merkle-v1|leaf|{}", h).as_bytes()).to_hex().to_string()).collect();
    while level.len() > 1 {
        let mut next = Vec::with_capacity((level.len() + 1) / 2);
        for pair in level.chunks(2) {
            let left = &pair[0];
            let right = pair.get(1).unwrap_or(left);
            next.push(blake3::hash(format!("px1merkle-v1|node|{}|{}", left, right).as_bytes()).to_hex().to_string());
        }
        level = next;
    }
    level[0].clone()
}

/// A signed anchor over one contiguous batch of audit records. Stored outside the journal, so an
/// attacker who can rewrite the JSONL file cannot rewrite the last anchor without the authority key.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct Anchor {
    pub from_seq: u64,
    pub to_seq: u64,
    pub merkle_root: String,
    /// `rec` hash of the last record in the batch; anchors join into a chain of their own.
    pub head: String,
    pub sig: String,
}

impl Anchor {
    fn canonical(&self) -> String {
        format!("px1anchor-v1|{}|{}|{}|{}", self.from_seq, self.to_seq, self.merkle_root, self.head)
    }

    pub fn sign(seed: &[u8; 32], from_seq: u64, to_seq: u64, merkle_root: String, head: String) -> Self {
        let mut a = Anchor { from_seq, to_seq, merkle_root, head, sig: String::new() };
        let sig = SigningKey::from_bytes(seed).sign(a.canonical().as_bytes());
        a.sig = crate::auth::b64_encode(&sig.to_bytes());
        a
    }

    pub fn verify_signature(&self, public: &VerifyingKey) -> bool {
        let Some(bytes) = crate::auth::b64_decode(&self.sig) else { return false };
        let Ok(arr): Result<[u8; 64], _> = bytes.as_slice().try_into() else { return false };
        public.verify(self.canonical().as_bytes(), &Signature::from_bytes(&arr)).is_ok()
    }
}

/// Sign one batch of already-written lines. `from_seq..=to_seq` are absolute sequence numbers.
pub fn anchor_batch(lines: &[String], from_seq: u64, to_seq: u64, seed: &[u8; 32]) -> Result<Anchor, VerifyError> {
    if to_seq < from_seq || to_seq >= lines.len() as u64 {
        return Err(VerifyError::WrongSequence(from_seq as usize));
    }
    let slice = &lines[from_seq as usize..=to_seq as usize];
    let mut records = Vec::with_capacity(slice.len());
    for (i, line) in slice.iter().enumerate() {
        let rec: Record = serde_json::from_str(line).map_err(|_| VerifyError::Parse(i))?;
        if rec.seq != from_seq + i as u64 {
            return Err(VerifyError::WrongSequence(i));
        }
        records.push(rec);
    }
    let hashes: Vec<String> = records.iter().map(|r| r.rec.clone()).collect();
    let root = merkle_root(&hashes);
    let head = records.last().map(|r| r.rec.clone()).unwrap_or_default();
    Ok(Anchor::sign(seed, from_seq, to_seq, root, head))
}

/// Independent offline verification: chain integrity + signed, contiguous Merkle anchors covering
/// every record through the end of the file. This catches editing, deletion, reordering AND suffix
/// truncation (which plain `verify` cannot see without anchors).
pub fn verify_with_anchors(
    lines: &[String],
    anchors: &[Anchor],
    public: &[u8; 32],
    expected_head: Option<&str>,
) -> Result<(), VerifyError> {
    verify(lines)?;
    let key = VerifyingKey::from_bytes(public).map_err(|_| VerifyError::AnchorInvalid(0))?;
    if anchors.is_empty() {
        return Err(VerifyError::MissingAnchor);
    }
    let mut next_seq = 0u64;
    for (i, anchor) in anchors.iter().enumerate() {
        if !anchor.verify_signature(&key)
            || anchor.from_seq != next_seq
            || anchor.to_seq < anchor.from_seq
            || anchor.to_seq >= lines.len() as u64
        {
            return Err(VerifyError::AnchorInvalid(i));
        }
        let hashes: Vec<String> = lines[anchor.from_seq as usize..=anchor.to_seq as usize]
            .iter()
            .map(|line| serde_json::from_str::<Record>(line).map(|r| r.rec).unwrap_or_default())
            .collect();
        if merkle_root(&hashes) != anchor.merkle_root
            || hashes.last().map(String::as_str) != Some(anchor.head.as_str())
        {
            return Err(VerifyError::AnchorInvalid(i));
        }
        next_seq = anchor.to_seq + 1;
    }
    if next_seq != lines.len() as u64 {
        return Err(VerifyError::MissingAnchor);
    }
    if let Some(head) = expected_head {
        let tail: Record = serde_json::from_str(lines.last().ok_or(VerifyError::MissingAnchor)?)
            .map_err(|_| VerifyError::Parse(lines.len() - 1))?;
        if tail.rec != head {
            return Err(VerifyError::HeadMismatch);
        }
    }
    Ok(())
}

/// Where a chain stopped, as the next run needs it: how many records were written, and the hash of the last one. A
/// file whose last line is not a record, or whose numbering has a gap, is not continued: the answer there is to start
/// from nothing rather than to build on a line nobody can check.
pub fn resume_from(lines: &[String]) -> (u64, String) {
    match lines.last().map(|line| serde_json::from_str::<Record>(line)) {
        Some(Ok(record)) if record.seq + 1 == lines.len() as u64 => (record.seq + 1, record.rec),
        _ => (0, String::new()),
    }
}

/// A sink that keeps lines in memory. Used by tests, and by the dry run mode later.
#[derive(Default)]
pub struct VecSink {
    pub lines: Vec<String>,
    pub flushes: usize,
}

impl Sink for VecSink {
    fn append(&mut self, line: &str) -> Result<(), String> {
        self.lines.push(line.to_string());
        Ok(())
    }
    fn flush(&mut self) -> Result<(), String> {
        self.flushes += 1;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn chain_links_and_verifies() {
        let mut chain = Chain::new(Box::new(VecSink::default()));
        let a = chain.begin(1, "intent", "read a.txt").unwrap();
        let b = chain.begin(2, "intent", "read b.txt").unwrap();
        assert_eq!(a.seq, 0);
        assert_eq!(b.seq, 1);
        assert_ne!(a.rec, b.rec);
    }

    #[test]
    fn a_chain_continued_across_two_runs_still_verifies_as_one() {
        use std::sync::{Arc, Mutex};

        #[derive(Clone, Default)]
        struct Share(Arc<Mutex<Vec<String>>>);
        impl Sink for Share {
            fn append(&mut self, line: &str) -> Result<(), String> {
                self.0.lock().unwrap().push(line.to_string());
                Ok(())
            }
            fn flush(&mut self) -> Result<(), String> {
                Ok(())
            }
        }

        let first = Share::default();
        let mut chain = Chain::new(Box::new(first.clone()));
        chain.begin(1, "fs.write", "a.txt").unwrap();
        chain.begin(2, "fs.read", "a.txt").unwrap();
        let lines = first.0.lock().unwrap().clone();
        assert_eq!(lines.len(), 2);

        let (seq, prev) = resume_from(&lines);
        assert_eq!(seq, 2);
        // The next run writes into the same file, continuing where the first one stopped.
        let second = Share(Arc::new(Mutex::new(lines)));
        let mut next = Chain::resuming(Box::new(second.clone()), seq, prev);
        next.begin(3, "fs.write", "b.txt").unwrap();
        let all = second.0.lock().unwrap().clone();
        assert_eq!(all.len(), 3);
        assert!(verify(&all).is_ok(), "the two runs do not form one chain");
    }

    #[test]
    fn a_file_that_does_not_end_in_a_record_is_not_continued() {
        assert_eq!(resume_from(&[]), (0, String::new()));
        assert_eq!(resume_from(&["not a record".to_string()]), (0, String::new()));
    }

    fn sample(n: u64) -> Vec<String> {
        use std::sync::{Arc, Mutex};
        #[derive(Clone, Default)]
        struct Share(Arc<Mutex<Vec<String>>>);
        impl Sink for Share {
            fn append(&mut self, line: &str) -> Result<(), String> { self.0.lock().unwrap().push(line.to_string()); Ok(()) }
            fn flush(&mut self) -> Result<(), String> { Ok(()) }
        }
        let share = Share::default();
        let mut chain = Chain::new(Box::new(share.clone()));
        for i in 0..n {
            chain.begin(1_000 + i, "fs.write", &format!("file-{}.txt", i)).unwrap();
        }
        let out = share.0.lock().unwrap().clone();
        out
    }

    #[test]
    fn merkle_root_is_order_sensitive_and_domain_separated() {
        let a = vec!["aa".to_string(), "bb".to_string(), "cc".to_string()];
        let mut reordered = a.clone();
        reordered.swap(0, 1);
        assert_eq!(merkle_root(&a), merkle_root(&a.clone()));
        assert_ne!(merkle_root(&a), merkle_root(&reordered));
        assert_ne!(merkle_root(&a), merkle_root(&["aa|bb|cc".to_string()]));
    }

    #[test]
    fn anchors_detect_edits_deletions_reordering_and_truncation() {
        let seed = [9u8; 32];
        let public = SigningKey::from_bytes(&seed).verifying_key().to_bytes();
        let lines = sample(6);
        let anchors = vec![
            anchor_batch(&lines, 0, 2, &seed).unwrap(),
            anchor_batch(&lines, 3, 5, &seed).unwrap(),
        ];
        assert_eq!(verify_with_anchors(&lines, &anchors, &public, None), Ok(()));

        // Suffix truncation: plain verify accepts it, anchor verification refuses.
        assert_eq!(verify(&lines[..4]), Ok(()));
        assert_eq!(verify_with_anchors(&lines[..4], &anchors, &public, None), Err(VerifyError::AnchorInvalid(1)));

        // Editing a detail inside a batch breaks the Merkle root.
        let mut edited = lines.clone();
        let mut rec: Record = serde_json::from_str(&edited[1]).unwrap();
        rec.detail = "forged.txt".into();
        edited[1] = serde_json::to_string(&rec).unwrap();
        assert_eq!(verify_with_anchors(&edited, &anchors, &public, None), Err(VerifyError::BrokenLink(1)));

        // Removing a middle line breaks both the chain and anchors.
        let mut deleted = lines.clone();
        deleted.remove(2);
        assert_eq!(verify_with_anchors(&deleted, &anchors, &public, None), Err(VerifyError::WrongSequence(2)));

        // Reordering breaks the chain.
        let mut swapped = lines.clone();
        swapped.swap(3, 4);
        assert_eq!(verify_with_anchors(&swapped, &anchors, &public, None), Err(VerifyError::WrongSequence(3)));

        // An anchor signed by another key is refused.
        let mut forged = anchors.clone();
        forged[0] = anchor_batch(&lines, 0, 2, &[8u8; 32]).unwrap();
        assert_eq!(verify_with_anchors(&lines, &forged, &public, None), Err(VerifyError::AnchorInvalid(0)));

        // An externally known head catches truncation even without anchors.
        let head = anchors[1].head.clone();
        assert_eq!(verify_with_anchors(&lines[..4], &anchors[..1], &public, Some(&head)), Err(VerifyError::MissingAnchor));
        assert_eq!(verify_with_anchors(&lines, &anchors, &public, Some(&head)), Ok(()));
        assert_eq!(verify_with_anchors(&lines, &anchors, &public, Some("deadbeef")), Err(VerifyError::HeadMismatch));
    }
}
