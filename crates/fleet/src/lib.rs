//! Fleet layer: many JARVIS nodes, each with its own Ed25519 identity, without a central secret
//! or an exotic consensus protocol.
//!
//! Modules are deliberately small and composable: enrollment, LAN discovery, presence, routing,
//! offline store-and-forward, a CRDT for task pointers (never secrets in clear text), and a
//! leader lease. Everything signed uses `my_jarvis_core::auth::b64` + ed25519-dalek; no homegrown
//! cryptography.

pub mod crdt;
pub mod discovery;
pub mod enroll;
pub mod identity;
pub mod lease;
pub mod net;
pub mod sync;
pub mod presence;
pub mod queue;
pub mod routing;
