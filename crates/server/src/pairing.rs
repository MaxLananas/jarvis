//! The room a stranger waits in.
//!
//! A public address means anyone who learns it can knock. The knock is not the problem; the problem would be
//! letting a knock in. So the sequence is built so that the human holds the only thing that opens the door:
//!
//! 1. An agent asks, proving it holds the private half of the key it names.
//! 2. The app makes a twelve symbol code and puts it on the screen, where the agent cannot see it.
//! 3. The human reads that code to the agent they are talking to.
//! 4. The agent sends the code back, and only then is it admitted.
//!
//! The code is never returned in an HTTP response. If it were, the agent could approve itself and the human would
//! be decoration. This is the whole reason the room exists.
//!
//! One request at a time, a few minutes to act, and a cooldown after a wrong guess, all of which live in the core
//! pairing desk rather than here.

use proxtrace_core::pairing::{PairError, PairingDesk};
use proxtrace_core::rng::OsRng;
use proxtrace_core::time::{Clock, SystemClock};

/// What the screen needs to know. Only the app ever sees these.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Notice {
    /// Someone asked, and this is the code to read out to them.
    Asking { name: String, code: String },
    /// The code was wrong. The wait is deliberate and the screen should say so.
    Refused { name: String, code: &'static str },
    /// Admitted. From here the agent can make calls.
    Paired { name: String, public: [u8; 32] },
    /// An act that happened, with the facts the record deliberately does not keep.
    ///
    /// The record holds a summary — `notes.md (18 bytes)` — because a record that kept what was written would be a
    /// second copy of the folder. But a person looking at the Session tab and pressing Enter on a line wants the
    /// parameters, and the summary is not them. So the server says what it just did, here, once: `read.done`,
    /// `write.done`, `tool.done` and the rest, with label/value pairs the window can draw.
    ///
    /// This is not evidence and is not written down anywhere. It exists in the window's memory for as long as the
    /// window lives, and the pane that shows it says so.
    Act { kind: String, facts: Vec<(String, String)> },
}

#[derive(Clone, Debug)]
struct Candidate {
    name: String,
    public: [u8; 32],
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PairedAgent {
    pub name: String,
    pub public: [u8; 32],
}

/// How many agents one session may hold at once. Twelve — raised from six so a room of ten arena.ai agents fits
/// beside a coordinator and a spare seat — like the parallel threads a multi-agent harness runs:
/// enough for a coordinator and its workers, few enough that the roster still fits on one screen line and a
/// person can name everyone who is in. The cap is on the room, not on trust — every name on the list was let
/// in by a code read off this screen, one at a time.
pub const MAX_AGENTS: usize = 12;

pub struct PairingRoom {
    desk: PairingDesk,
    candidate: Option<Candidate>,
    paired: Vec<PairedAgent>,
    clock: Box<dyn Clock>,
}

impl PairingRoom {
    pub fn new() -> Self {
        PairingRoom { desk: PairingDesk::new(), candidate: None, paired: Vec::new(), clock: Box::new(SystemClock) }
    }

    /// For a machine that was paired on a previous run, so the agent does not have to be let in every morning.
    pub fn already_paired(name: String, public: [u8; 32]) -> Self {
        let mut room = PairingRoom::new();
        room.paired = vec![PairedAgent { name, public }];
        room
    }

    /// The first agent let in — the one the Session tab names. Kept for callers that only ever drew one name;
    /// new code asks [`Self::agents`] or [`Self::is_paired`] instead.
    pub fn paired_public(&self) -> Option<[u8; 32]> {
        self.paired.first().map(|p| p.public)
    }

    pub fn paired(&self) -> Option<&PairedAgent> {
        self.paired.first()
    }

    /// Everyone currently let in, in the order they proved themselves.
    pub fn agents(&self) -> &[PairedAgent] {
        &self.paired
    }

    /// Whether this key holds a seat. Authentication asks this, so any admitted agent may work — a second
    /// agent is a second signature the person approved, not a guest of the first one's key.
    pub fn is_paired(&self, public: &[u8; 32]) -> bool {
        self.paired.iter().any(|a| &a.public == public)
    }

    /// The key an ongoing conversation is with, if there is one. This is what a proof must be signed by.
    pub fn candidate_public(&self) -> Option<[u8; 32]> {
        self.candidate.as_ref().map(|c| c.public)
    }

    pub fn candidate_name(&self) -> Option<&str> {
        self.candidate.as_ref().map(|c| c.name.as_str())
    }

    /// A stranger asked. Returns the code for the screen, and never for the wire.
    pub fn begin(&mut self, name: &str, public: [u8; 32]) -> Result<String, PairError> {
        // One knock at a time, and a bounded roster. A second *candidate* is refused rather than queued,
        // because a queue is a list of people waiting for a door that will not open for them; an admitted
        // agent asking again (or a seventh distinct key) is refused for the same reason — the roster is full
        // or they already hold a seat.
        if self.candidate.is_some() || self.paired.len() >= MAX_AGENTS || self.is_paired(&public) {
            return Err(PairError::PendingExists);
        }
        self.desk.expire(self.clock.as_ref());
        // A new asker replaces a stale candidate, so an abandoned request cannot hold the room forever.
        self.candidate = Some(Candidate { name: name.trim().to_string(), public });
        let code = self.desk.issue(self.clock.as_ref(), &OsRng)?;
        Ok(code)
    }

    /// Admit an agent that already proved itself with a pre-shared gateway code (the Proxtrace Jarvis
    /// pairing block). Same roster rules as a normal pairing: a valid name, room for one more seat,
    /// and no duplicate key. The code itself is checked by the caller before this is reached.
    pub fn admit(&mut self, name: &str, public: [u8; 32]) -> Result<PairedAgent, PairError> {
        proxtrace_core::pairing::check_name(name)?;
        if self.is_paired(&public) || self.paired.len() >= MAX_AGENTS {
            return Err(PairError::PendingExists);
        }
        let agent = PairedAgent { name: name.trim().to_string(), public };
        self.paired.push(agent.clone());
        Ok(agent)
    }

    /// The code came back. Only then does anyone get in.
    pub fn prove(&mut self, code: &str) -> Result<PairedAgent, PairError> {
        let candidate = self.candidate.clone().ok_or(PairError::NoCode)?;
        self.desk.expire(self.clock.as_ref());
        self.desk.present(&candidate.name, code, self.clock.as_ref())?;
        let approved = self.desk.approve(self.clock.as_ref())?;
        let agent = PairedAgent { name: approved.name, public: candidate.public };
        // A key re-proving itself (it was forgotten from the panel, say) retakes its seat under its new name
        // instead of holding two; everyone else keeps theirs.
        match self.paired.iter_mut().find(|a| a.public == agent.public) {
            Some(seat) => *seat = agent.clone(),
            None => self.paired.push(agent.clone()),
        }
        self.candidate = None;
        Ok(agent)
    }

    /// Forget every pairing, so the next stranger has to start again. The human's own door.
    pub fn forget(&mut self) {
        self.paired.clear();
        self.candidate = None;
    }

    /// Forget one agent by the name it proved itself under, leaving the others admitted. The window knows
    /// names, not keys (the roster it draws is names), so this is the form a local `/revoke-agent <nom>`
    /// can honestly offer: it removes exactly the seat carrying that name, and says whether there was one.
    pub fn forget_by_name(&mut self, name: &str) -> bool {
        let before = self.paired.len();
        self.paired.retain(|a| a.name != name);
        self.paired.len() != before
    }

    /// Forget one agent by key, leaving the others admitted. A manual refusal after a correct code spends
    /// that agent's seat only — it must not evict agents the person already let in.
    pub fn forget_agent(&mut self, public: &[u8; 32]) -> bool {
        let before = self.paired.len();
        self.paired.retain(|a| &a.public != public);
        self.paired.len() != before
    }

    /// Give up on a request nobody answered. Called on a timer so a code does not sit open.
    pub fn expire(&mut self) {
        self.desk.expire(self.clock.as_ref());
        if !self.desk.has_code() {
            self.candidate = None;
        }
    }
}

impl Default for PairingRoom {
    fn default() -> Self {
        PairingRoom::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn room() -> PairingRoom {
        PairingRoom::new()
    }

    #[test]
    fn an_asker_gets_a_code_and_does_not_get_in() {
        let mut desk = room();
        let code = desk.begin("laptop", [1u8; 32]).unwrap();
        assert_eq!(code.chars().count(), proxtrace_core::pairing::CODE_LEN);
        assert!(desk.paired().is_none());
        assert_eq!(desk.candidate_name(), Some("laptop"));
    }

    #[test]
    fn the_code_lets_that_one_agent_in_and_only_once() {
        let mut desk = room();
        let code = desk.begin("laptop", [2u8; 32]).unwrap();
        let agent = desk.prove(&code).unwrap();
        assert_eq!(agent.name, "laptop");
        assert_eq!(agent.public, [2u8; 32]);
        assert!(desk.prove(&code).is_err(), "a used code let someone in twice");
    }

    #[test]
    fn a_wrong_code_is_refused_and_costs_the_asker_time() {
        let mut desk = room();
        let code = desk.begin("laptop", [3u8; 32]).unwrap();
        assert_eq!(desk.prove("ZZZZZZZZZZZZ").unwrap_err(), PairError::CodeMismatch);
        // The cooldown is the point: even the right code fails immediately afterwards.
        assert!(matches!(desk.prove(&code).unwrap_err(), PairError::Cooldown(_)));
        assert!(desk.paired().is_none());
    }

    #[test]
    fn a_second_agent_is_refused_once_one_is_in() {
        // The old one-agent guarantee, kept in the form the multi-agent room still needs: a key that already
        // holds a seat cannot knock again, and only one candidate may wait at a time.
        let mut desk = room();
        let code = desk.begin("laptop", [4u8; 32]).unwrap();
        desk.prove(&code).unwrap();
        assert_eq!(desk.begin("laptop again", [4u8; 32]).unwrap_err(), PairError::PendingExists);
        let _ = desk.begin("other", [5u8; 32]).unwrap();
        assert_eq!(desk.begin("third", [6u8; 32]).unwrap_err(), PairError::PendingExists);
    }

    #[test]
    fn several_agents_hold_seats_at_once_up_to_the_cap() {
        let mut desk = room();
        for i in 0..MAX_AGENTS {
            let code = desk.begin(&format!("agent-{}", i), [(i + 1) as u8; 32]).unwrap();
            desk.prove(&code).unwrap();
        }
        assert_eq!(desk.agents().len(), MAX_AGENTS);
        assert!(desk.is_paired(&[1u8; 32]));
        assert!(desk.is_paired(&[MAX_AGENTS as u8; 32]));
        // One key past the cap is the one that is refused: the roster, not patience, is the limit.
        let overflow = [(MAX_AGENTS + 1) as u8; 32];
        assert!(!desk.is_paired(&overflow));
        assert_eq!(desk.begin("agent-overflow", overflow).unwrap_err(), PairError::PendingExists);
        // Forgetting one seat frees exactly one place and leaves the rest admitted.
        assert!(desk.forget_agent(&[3u8; 32]));
        assert!(!desk.is_paired(&[3u8; 32]));
        assert_eq!(desk.agents().len(), MAX_AGENTS - 1);
        assert!(!desk.forget_agent(&[3u8; 32]), "forgetting an absent key must say so");
        let code = desk.begin("agent-overflow", overflow).unwrap();
        assert_eq!(desk.prove(&code).unwrap().name, "agent-overflow");
        assert_eq!(desk.paired().unwrap().name, "agent-0", "the first seat still names the room");
        // Forgetting by name removes that seat alone; an unknown name is a no, not a silent success.
        // (agent-2 already left by key above, so this round takes agent-3, key [4].)
        assert!(desk.forget_by_name("agent-3"));
        assert!(!desk.is_paired(&[4u8; 32]));
        assert!(desk.is_paired(&[5u8; 32]), "the neighbouring seat is untouched");
        assert!(!desk.forget_by_name("agent-3"));
        assert!(!desk.forget_by_name("nobody"));
    }

    #[test]
    fn proving_when_nobody_asked_is_refused() {
        let mut desk = room();
        assert_eq!(desk.prove("AAAAAAAAAAAA").unwrap_err(), PairError::NoCode);
    }

    #[test]
    fn a_machine_paired_before_starts_paired() {
        let mut desk = PairingRoom::already_paired("desktop".to_string(), [6u8; 32]);
        assert_eq!(desk.paired_public(), Some([6u8; 32]));
        // Its own key cannot knock twice, but a second agent may still ask — starting paired is not a lockout.
        assert!(desk.begin("desktop again", [6u8; 32]).is_err());
        assert!(desk.begin("other", [7u8; 32]).is_ok());
    }

    #[test]
    fn forgetting_lets_a_new_agent_ask_again() {
        let mut desk = room();
        let code = desk.begin("laptop", [8u8; 32]).unwrap();
        desk.prove(&code).unwrap();
        desk.forget();
        // A new code, a new asker, and no inherited permission.
        let code = desk.begin("phone", [9u8; 32]).unwrap();
        assert_eq!(desk.prove(&code).unwrap().name, "phone");
    }
}
