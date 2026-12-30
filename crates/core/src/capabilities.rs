//! Signed capabilities: least privilege per agent and per act.
//!
//! `auth.rs` proves *who* signed a request; this module answers *how far* that agent may go.
//! A capability is an Ed25519-signed, time-bounded grant scoped to one tool, a set of `Cap`s and a set
//! of workspace path prefixes. A holder may delegate only a strict subset of what it received
//! (attenuation), and an authority may revoke a grant and every descendant in one step.
//!
//! Reuses `auth::b64_encode`/`b64_decode`, `policy::Cap` and `token::cap_name`; no new dependency.

use crate::auth::{b64_decode, b64_encode, DEFAULT_SKEW_MS};
use crate::ids;
use crate::policy::{normalise, Cap};
use crate::token::cap_name;
use ed25519_dalek::{Signature, Signer, SigningKey, Verifier, VerifyingKey};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

pub const CAP_SCHEME: &str = "px1cap-v2";

/// Deterministic binding of an approval receipt to one exact (session, tool, path, cap) request.
pub fn request_hash(session_id: &str, tool: &str, path: &str, cap: &str) -> String {
    blake3::hash(format!("{}|{}|{}|{}", session_id, tool, path, cap).as_bytes()).to_hex().to_string()
}

/// A verifiable human-approval receipt. Signed by the machine authority, never by the agent that
/// requested the act; `request_hash` binds it to one exact (tool, path, body hash) triple.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ApprovalReceipt {
    pub request_hash: String,
    pub session_id: String,
    pub approved_by: String,
    pub at_ms: u64,
    pub sig: String,
}

impl ApprovalReceipt {
    fn canonical(&self) -> String {
        format!(
            "px1approval-v1\n{}\n{}\n{}\n{}",
            self.request_hash, self.session_id, self.approved_by, self.at_ms
        )
    }

    pub fn sign(seed: &[u8; 32], request_hash: &str, session_id: &str, approved_by: &str, at_ms: u64) -> Self {
        let mut receipt = ApprovalReceipt {
            request_hash: request_hash.to_string(),
            session_id: session_id.to_string(),
            approved_by: approved_by.to_string(),
            at_ms,
            sig: String::new(),
        };
        let sig = SigningKey::from_bytes(seed).sign(receipt.canonical().as_bytes());
        receipt.sig = b64_encode(&sig.to_bytes());
        receipt
    }

    pub fn verify(&self, authority: &VerifyingKey) -> bool {
        let Some(bytes) = b64_decode(&self.sig) else { return false };
        let Ok(arr): Result<[u8; 64], _> = bytes.as_slice().try_into() else { return false };
        authority.verify(self.canonical().as_bytes(), &Signature::from_bytes(&arr)).is_ok()
    }
}

/// One signed capability grant. `id` is the blake3 hash of the signed canonical body, so a token
/// cannot be mutated without changing its identity and breaking every reference to it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Capability {
    pub id: String,
    pub parent: Option<String>,
    pub subject: String,
    pub session_id: String,
    pub tool: String,
    pub caps: Vec<Cap>,
    /// Workspace-relative path prefixes (whole segments). Empty or `["*"]` means the whole workspace.
    pub paths: Vec<String>,
    pub issued_ms: u64,
    pub expires_ms: u64,
    pub approval_hash: Option<String>,
    /// Public key of the signer for delegated grants; `None` for a root grant signed by the authority.
    pub delegator: Option<[u8; 32]>,
    pub sig: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CapError {
    Malformed,
    BadSignature,
    Expired,
    NotYetValid,
    WrongSession,
    WrongTool,
    MissingCap(Cap),
    PathOutsideScope,
    NotAttenuating,
    Revoked,
    UnknownParent,
    BadApproval,
}

impl CapError {
    pub fn reason(&self) -> &'static str {
        match self {
            CapError::Malformed => "malformed capability",
            CapError::BadSignature => "capability signature invalid",
            CapError::Expired => "capability expired",
            CapError::NotYetValid => "capability not yet valid",
            CapError::WrongSession => "capability belongs to another session",
            CapError::WrongTool => "capability does not cover this tool",
            CapError::MissingCap(_) => "capability lacks the required permission",
            CapError::PathOutsideScope => "path is outside the capability scope",
            CapError::NotAttenuating => "delegation widened its parent capability",
            CapError::Revoked => "capability has been revoked",
            CapError::UnknownParent => "capability parent is missing",
            CapError::BadApproval => "approval receipt does not match",
        }
    }
}

fn check_field(s: &str) -> bool {
    !s.contains(['\n', '\r', ',', '|']) && !s.chars().any(|c| (c as u32) < 0x20)
}

fn check_paths(paths: &[String]) -> bool {
    paths.iter().all(|p| {
        check_field(p) && (p == "*" || normalise(p).is_some_and(|n| !n.starts_with("..")))
    })
}

/// Prefix match on whole segments, the same grammar as `policy::Grant::covers`.
pub fn path_covers(scope: &str, relative: &str) -> bool {
    let path = match normalise(relative) {
        Some(p) => p,
        None => return false,
    };
    if scope == "*" || scope.is_empty() || scope == "." {
        return true;
    }
    let prefix = normalise(scope).unwrap_or_default();
    path == prefix || path.starts_with(&format!("{}/", prefix))
}

fn covered_by_any(scopes: &[String], relative: &str) -> bool {
    scopes.is_empty() || scopes.iter().any(|s| path_covers(s, relative))
}

fn sub_scope(child: &[String], parent: &[String]) -> bool {
    // Empty child means "whole workspace", allowed only if the parent also covers everything.
    if child.is_empty() || child.iter().any(|s| s == "*") {
        return parent.is_empty() || parent.iter().any(|s| s == "*");
    }
    child.iter().all(|c| covered_by_any(parent, c))
}

fn canonical_body(c: &Capability) -> Option<String> {
    if !check_field(&c.subject)
        || !check_field(&c.session_id)
        || !check_field(&c.tool)
        || !c.caps.iter().all(|cap| check_field(cap_name(cap)))
        || !check_paths(&c.paths)
        || c.approval_hash.as_deref().is_some_and(|h| !check_field(h))
        || c.parent.as_deref().is_some_and(|p| !check_field(p))
    {
        return None;
    }
    Some(format!(
        "{}\n{}\n{}\n{}\n{}\n{}\n{}\n{}\n{}\n{}",
        CAP_SCHEME,
        c.parent.as_deref().unwrap_or("-"),
        c.subject,
        c.session_id,
        c.tool,
        c.caps.iter().map(cap_name).collect::<Vec<_>>().join(","),
        if c.paths.is_empty() { "*".to_string() } else { c.paths.join(",") },
        c.issued_ms,
        c.expires_ms,
        c.approval_hash.as_deref().unwrap_or("-"),
    ))
}

fn sign_body(body: &str, key: &SigningKey) -> String {
    b64_encode(&key.sign(body.as_bytes()).to_bytes())
}

fn body_hash(body: &str) -> String {
    blake3::hash(body.as_bytes()).to_hex().to_string()
}

fn verify_signature(body: &str, sig: &str, key: &VerifyingKey) -> bool {
    let Some(bytes) = b64_decode(sig) else { return false };
    let Ok(arr): Result<[u8; 64], _> = bytes.as_slice().try_into() else { return false };
    key.verify(body.as_bytes(), &Signature::from_bytes(&arr)).is_ok()
}

/// Builds, delegates, revokes and verifies capabilities for one machine authority.
pub struct Authority {
    signing: SigningKey,
    issued: BTreeMap<String, Capability>,
    revoked: BTreeSet<String>,
    receipts: BTreeMap<String, ApprovalReceipt>,
}

fn authority_public_bytes(signing: &SigningKey) -> [u8; 32] {
    signing.verifying_key().to_bytes()
}

impl Authority {
    pub fn new(seed: &[u8; 32]) -> Self {
        Authority {
            signing: SigningKey::from_bytes(seed),
            issued: BTreeMap::new(),
            revoked: BTreeSet::new(),
            receipts: BTreeMap::new(),
        }
    }

    pub fn public_bytes(&self) -> [u8; 32] {
        authority_public_bytes(&self.signing)
    }

    /// Sign a verifiable human-approval receipt with the machine authority key.
    pub fn approve(&self, request_hash: &str, session_id: &str, approved_by: &str, at_ms: u64) -> ApprovalReceipt {
        let seed = self.signing.to_bytes();
        ApprovalReceipt::sign(&seed, request_hash, session_id, approved_by, at_ms)
    }

    /// Root grant, signed by the machine authority. `subject` is an `agent_id` (or node id).
    pub fn issue(
        &mut self,
        subject: &str,
        session_id: &str,
        tool: &str,
        caps: Vec<Cap>,
        paths: Vec<String>,
        at_ms: u64,
        ttl_ms: u64,
        approval: Option<ApprovalReceipt>,
    ) -> Result<Capability, CapError> {
        let mut c = Capability {
            id: String::new(),
            parent: None,
            subject: subject.to_string(),
            session_id: session_id.to_string(),
            tool: tool.to_string(),
            caps,
            paths,
            issued_ms: at_ms,
            expires_ms: at_ms.saturating_add(ttl_ms),
            approval_hash: approval.as_ref().map(|r| blake3::hash(r.canonical().as_bytes()).to_hex().to_string()),
            delegator: None,
            sig: String::new(),
        };
        let body = canonical_body(&c).ok_or(CapError::Malformed)?;
        c.id = body_hash(&body);
        let body = canonical_body(&c).ok_or(CapError::Malformed)?;
        c.sig = sign_body(&body, &self.signing);
        if let Some(receipt) = approval {
            if !receipt.verify(&self.signing.verifying_key()) {
                return Err(CapError::BadApproval);
            }
            let approval_hash = blake3::hash(receipt.canonical().as_bytes()).to_hex().to_string();
            self.receipts.insert(approval_hash, receipt);
        }
        self.issued.insert(c.id.clone(), c.clone());
        Ok(c)
    }

    /// Attenuating delegation: the caller proves possession of `delegator_seed`, and the child
    /// may never exceed its parent in tool, capabilities, paths, subject scope or lifetime.
    pub fn delegate(
        &mut self,
        parent: &Capability,
        child_subject: &str,
        child_tool: &str,
        child_caps: Vec<Cap>,
        child_paths: Vec<String>,
        at_ms: u64,
        expires_ms: u64,
        delegator_seed: &[u8; 32],
    ) -> Result<Capability, CapError> {
        let delegator = SigningKey::from_bytes(delegator_seed);
        // Only the subject of the parent grant may delegate it.
        if ids::agent_id(&delegator.verifying_key().to_bytes()) != parent.subject {
            return Err(CapError::BadSignature);
        }
        let attenuates = (parent.tool == "*" || parent.tool == child_tool)
            && child_caps.iter().all(|c| parent.caps.contains(c))
            && sub_scope(&child_paths, &parent.paths)
            && at_ms >= parent.issued_ms
            && expires_ms <= parent.expires_ms
            && check_field(child_subject)
            && check_field(child_tool);
        if !attenuates {
            return Err(CapError::NotAttenuating);
        }
        let mut c = Capability {
            id: String::new(),
            parent: Some(parent.id.clone()),
            subject: child_subject.to_string(),
            session_id: parent.session_id.clone(),
            tool: child_tool.to_string(),
            caps: child_caps,
            paths: child_paths,
            issued_ms: at_ms,
            expires_ms,
            approval_hash: None,
            delegator: Some(delegator.verifying_key().to_bytes()),
            sig: String::new(),
        };
        let body = canonical_body(&c).ok_or(CapError::Malformed)?;
        c.id = body_hash(&body);
        let body = canonical_body(&c).ok_or(CapError::Malformed)?;
        c.sig = sign_body(&body, &delegator);
        self.issued.insert(c.id.clone(), c.clone());
        Ok(c)
    }

    /// Immediate revocation; descendants are revoked with their ancestor.
    pub fn revoke(&mut self, id: &str) -> usize {
        if !self.revoked.insert(id.to_string()) {
            return 0;
        }
        let mut frontier = vec![id.to_string()];
        let mut count = 1usize;
        while let Some(parent) = frontier.pop() {
            for (child_id, child) in &self.issued {
                if child.parent.as_deref() == Some(parent.as_str()) && self.revoked.insert(child_id.clone()) {
                    frontier.push(child_id.clone());
                    count += 1;
                }
            }
        }
        count
    }

    pub fn is_revoked(&self, id: &str) -> bool {
        self.revoked.contains(id)
    }

    pub fn receipt(&self, request_hash: &str) -> Option<&ApprovalReceipt> {
        self.receipts.values().find(|r| r.request_hash == request_hash)
    }

    /// Verify signature, delegation chain, attenuation, revocation, time window and requested scope.
    pub fn verify(
        &self,
        token: &Capability,
        at_ms: u64,
        expected_session: &str,
        tool: &str,
        cap: Cap,
        relative: &str,
    ) -> Result<(), CapError> {
        let mut chain = vec![token.clone()];
        let mut cursor = token.clone();
        let mut seen = BTreeSet::new();
        while let Some(parent_id) = cursor.parent.as_deref() {
            if !seen.insert(cursor.id.clone()) {
                return Err(CapError::Malformed);
            }
            if self.revoked.contains(parent_id) {
                return Err(CapError::Revoked);
            }
            let parent = self.issued.get(parent_id).ok_or(CapError::UnknownParent)?;
            if !(parent.tool == "*" || parent.tool == cursor.tool)
                || !cursor.caps.iter().all(|c| parent.caps.contains(c))
                || !sub_scope(&cursor.paths, &parent.paths)
                || cursor.issued_ms < parent.issued_ms
                || cursor.expires_ms > parent.expires_ms
                || cursor.session_id != parent.session_id
            {
                return Err(CapError::NotAttenuating);
            }
            let bytes = cursor.delegator.ok_or(CapError::BadSignature)?;
            if ids::agent_id(&bytes) != parent.subject {
                return Err(CapError::BadSignature);
            }
            chain.push(parent.clone());
            cursor = parent.clone();
        }
        // Verify from the root downward. The root is signed by the machine authority; each child
        // by the public key its `delegator` field names.
        let root_public = self.signing.verifying_key();
        for i in (0..chain.len()).rev() {
            let node = &chain[i];
            if self.revoked.contains(&node.id) {
                return Err(CapError::Revoked);
            }
            let body = canonical_body(node).ok_or(CapError::Malformed)?;
            if body_hash(&body) != node.id {
                return Err(CapError::Malformed);
            }
            let key = if i + 1 == chain.len() {
                root_public
            } else {
                let bytes = node.delegator.ok_or(CapError::BadSignature)?;
                VerifyingKey::from_bytes(&bytes).map_err(|_| CapError::BadSignature)?
            };
            if !verify_signature(&body, &node.sig, &key) {
                return Err(CapError::BadSignature);
            }
        }
        if token.expires_ms < at_ms {
            return Err(CapError::Expired);
        }
        if token.issued_ms > at_ms.saturating_add(DEFAULT_SKEW_MS) {
            return Err(CapError::NotYetValid);
        }
        if token.session_id != expected_session {
            return Err(CapError::WrongSession);
        }
        if token.tool != "*" && token.tool != tool {
            return Err(CapError::WrongTool);
        }
        if !token.caps.contains(&cap) {
            return Err(CapError::MissingCap(cap));
        }
        if !covered_by_any(&token.paths, relative) {
            return Err(CapError::PathOutsideScope);
        }
        if let Some(hash) = &token.approval_hash {
            let receipt = self.receipts.get(hash).ok_or(CapError::BadApproval)?;
            if !receipt.verify(&root_public) || receipt.session_id != expected_session {
                return Err(CapError::BadApproval);
            }
        }
        Ok(())
    }

    /// Public, secret-free view for `GET /px1/self`. Only public keys and capability metadata.
    pub fn public_view(&self) -> serde_json::Value {
        let authority = ids::agent_id(&self.public_bytes());
        let tokens: Vec<serde_json::Value> = self.issued.values().map(|c| {
            serde_json::json!({
                "id": c.id,
                "parent": c.parent,
                "subject": c.subject,
                "session": c.session_id,
                "tool": c.tool,
                "caps": c.caps.iter().map(cap_name).collect::<Vec<_>>(),
                "paths": c.paths,
                "issued_ms": c.issued_ms,
                "expires_ms": c.expires_ms,
                "approval_hash": c.approval_hash,
                "revoked": self.revoked.contains(&c.id),
            })
        }).collect();
        serde_json::json!({ "authority": authority, "tokens": tokens })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::auth::AgentKey;

    const AUTH: [u8; 32] = [3u8; 32];
    const DELEGATE: [u8; 32] = [4u8; 32];
    const AGENT: [u8; 32] = [5u8; 32];

    fn subject(seed: &[u8; 32]) -> String {
        ids::agent_id(&AgentKey::from_seed(seed).public_bytes())
    }

    fn auth() -> Authority {
        Authority::new(&AUTH)
    }

    #[test]
    fn root_grant_verifies_within_scope_and_fails_outside() {
        let mut a = auth();
        let token = a.issue(&subject(&AGENT), "ses_1", "fs.write", vec![Cap::Write], vec!["docs".into()], 1_000, 10_000, None).unwrap();
        assert!(a.verify(&token, 2_000, "ses_1", "fs.write", Cap::Write, "docs/a.md").is_ok());
        assert_eq!(a.verify(&token, 2_000, "ses_1", "fs.write", Cap::Write, "other/a.md"), Err(CapError::PathOutsideScope));
        assert_eq!(a.verify(&token, 2_000, "ses_1", "fs.delete", Cap::Write, "docs/a.md"), Err(CapError::WrongTool));
        assert_eq!(a.verify(&token, 2_000, "ses_1", "fs.write", Cap::Delete, "docs/a.md"), Err(CapError::MissingCap(Cap::Delete)));
        assert_eq!(a.verify(&token, 20_000, "ses_1", "fs.write", Cap::Write, "docs/a.md"), Err(CapError::Expired));
        assert_eq!(a.verify(&token, 2_000, "ses_2", "fs.write", Cap::Write, "docs/a.md"), Err(CapError::WrongSession));
    }

    #[test]
    fn tampering_with_a_token_is_refused() {
        let mut a = auth();
        let token = a.issue(&subject(&AGENT), "ses_1", "fs.read", vec![Cap::Read], vec![], 1_000, 10_000, None).unwrap();
        let mut forged = token.clone();
        forged.caps.push(Cap::Delete);
        assert_eq!(a.verify(&forged, 2_000, "ses_1", "fs.read", Cap::Delete, "x"), Err(CapError::Malformed));
        let mut other = token.clone();
        other.sig = b64_encode(&[1u8; 64]);
        assert_eq!(a.verify(&other, 2_000, "ses_1", "fs.read", Cap::Read, "x"), Err(CapError::BadSignature));
    }

    #[test]
    fn delegation_only_attenuates_and_revocation_cascades() {
        let mut a = auth();
        let root = a.issue(&subject(&DELEGATE), "ses_1", "fs.write", vec![Cap::Read, Cap::Write], vec!["docs".into()], 1_000, 10_000, None).unwrap();
        let child = a.delegate(&root, &subject(&AGENT), "fs.write", vec![Cap::Read], vec!["docs/drafts".into()], 1_100, 5_000, &DELEGATE).unwrap();
        assert!(a.verify(&child, 2_000, "ses_1", "fs.write", Cap::Read, "docs/drafts/x.md").is_ok());
        assert_eq!(a.verify(&child, 2_000, "ses_1", "fs.write", Cap::Write, "docs/drafts/x.md"), Err(CapError::MissingCap(Cap::Write)));
        assert_eq!(a.verify(&child, 2_000, "ses_1", "fs.write", Cap::Read, "docs/other.md"), Err(CapError::PathOutsideScope));
        assert_eq!(a.verify(&child, 6_000, "ses_1", "fs.write", Cap::Read, "docs/drafts/x.md"), Err(CapError::Expired));
        assert_eq!(
            a.delegate(&root, &subject(&AGENT), "fs.write", vec![Cap::Read, Cap::Delete], vec![], 1_100, 5_000, &DELEGATE),
            Err(CapError::NotAttenuating)
        );
        assert_eq!(
            a.delegate(&root, &subject(&AGENT), "fs.write", vec![Cap::Read], vec!["docs/drafts".into()], 1_100, 20_000, &DELEGATE),
            Err(CapError::NotAttenuating)
        );
        assert_eq!(a.revoke(&root.id), 2);
        assert_eq!(a.verify(&child, 2_000, "ses_1", "fs.write", Cap::Read, "docs/drafts/x.md"), Err(CapError::Revoked));
    }

    #[test]
    fn approval_receipt_is_verifiable_and_bound_to_one_request() {
        let mut a = auth();
        let hash = blake3::hash(b"fs.delete|notes.txt|body").to_hex().to_string();
        let receipt = ApprovalReceipt::sign(&AUTH, &hash, "ses_1", "human@px1", 1_000);
        assert!(receipt.verify(&a.signing.verifying_key()));
        let mut tampered = receipt.clone();
        tampered.session_id = "ses_2".into();
        assert!(!tampered.verify(&a.signing.verifying_key()));
        let token = a.issue(&subject(&AGENT), "ses_1", "fs.delete", vec![Cap::Delete], vec!["notes.txt".into()], 1_000, 60_000, Some(receipt.clone())).unwrap();
        assert!(a.verify(&token, 1_100, "ses_1", "fs.delete", Cap::Delete, "notes.txt").is_ok());
        assert_eq!(a.receipt(&hash), Some(&receipt));
    }

    #[test]
    fn public_view_has_no_private_key() {
        let mut a = auth();
        a.issue(&subject(&AGENT), "ses_1", "fs.read", vec![Cap::Read], vec![], 1_000, 10_000, None).unwrap();
        let view = a.public_view().to_string();
        assert!(view.contains("authority"));
        assert!(!view.contains(&format!("{:?}", AUTH)));
    }
}
