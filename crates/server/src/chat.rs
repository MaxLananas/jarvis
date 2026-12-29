//! Optional session-local chat transport. No model, execution or persistent transcript.
use std::collections::VecDeque;

pub const LIMIT: usize = 128;
pub const TEXT_LIMIT: usize = 4096;

#[derive(Default)]
pub struct Chat {
    next: u64,
    /// Per-agent acknowledgement cursors, keyed by admitted agent name. One agent reading a message must
    /// not expire another agent's cursor — with several seats in the room, each polls at its own pace.
    acknowledged: std::collections::HashMap<String, u64>,
    outbound: VecDeque<(u64, String)>,
    /// Incoming (agent → window) lines tagged with the admitted name they arrived under, so the
    /// conversation can attribute each line instead of flattening a roster into one "Agent".
    incoming: VecDeque<(String, String)>,
    pub polled: bool,
}

pub fn valid(text: &str) -> bool {
    !text.trim().is_empty() && text.len() <= TEXT_LIMIT
        && !text.chars().any(|c| c.is_control() && c != '\n' && c != '\t')
}

impl Chat {
    pub fn send(&mut self, text: String) -> Result<u64, &'static str> {
        if !valid(&text) { return Err("Message vide, trop long (4096 octets), ou caractères de contrôle interdits."); }
        if self.outbound.len() >= LIMIT { return Err("Boîte pleine : l’agent doit confirmer la lecture des messages."); }
        self.next += 1;
        self.outbound.push_back((self.next, text));
        Ok(self.next)
    }

    /// The cursor acknowledges previously received messages, for this agent (`who`, its admitted name).
    /// Retries with the same cursor are safe. Messages are pruned only once every known agent has
    /// acknowledged past them — the floor is the slowest cursor in the room.
    pub fn poll(&mut self, after: u64, who: &str) -> Result<Vec<(u64, String)>, &'static str> {
        let acked = self.acknowledged.get(who).copied().unwrap_or(0);
        if after > self.next || after < acked { return Err("Curseur invalide ou expiré."); }
        self.acknowledged.insert(who.to_string(), after);
        self.polled = true;
        let floor = self.acknowledged.values().min().copied().unwrap_or(after);
        while self.outbound.front().is_some_and(|(id, _)| *id <= floor) { self.outbound.pop_front(); }
        Ok(self.outbound.iter().filter(|(id, _)| *id > after).cloned().collect())
    }

    pub fn receive(&mut self, text: String, from: String) -> Result<(), &'static str> {
        if !valid(&text) { return Err("Message invalide (4096 octets maximum, sans contrôles terminal)."); }
        if self.incoming.len() >= LIMIT { return Err("Boîte de réception pleine."); }
        self.incoming.push_back((from, text));
        Ok(())
    }

    pub fn drain(&mut self) -> Vec<(String, String)> { self.incoming.drain(..).collect() }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn roundtrip_retry_ack_and_bounds() {
        let mut chat = Chat::default();
        assert_eq!(chat.send("Créé à côté 🦀".into()), Ok(1));
        assert_eq!(chat.poll(0, "a").unwrap(), chat.poll(0, "a").unwrap());
        assert!(chat.poll(2, "a").is_err());
        assert!(chat.poll(1, "a").unwrap().is_empty());
        assert!(chat.poll(0, "a").is_err());
        for _ in 0..LIMIT { chat.send("bonjour".into()).unwrap(); }
        assert!(chat.send("plein".into()).is_err());
        chat.receive("Réponse distante".into(), "Agent Arena".into()).unwrap();
        assert_eq!(chat.drain(), vec![("Agent Arena".to_string(), "Réponse distante".to_string())]);
        assert!(chat.drain().is_empty());
        assert!(!valid("\x1b[2J"));
        assert!(!valid(&"a".repeat(TEXT_LIMIT + 1)));
    }

    #[test]
    fn cursors_are_per_agent_and_messages_survive_until_everyone_read() {
        let mut chat = Chat::default();
        chat.send("m1".into()).unwrap();
        chat.send("m2".into()).unwrap();
        // The worker reads first, from the start: it sees both messages.
        assert_eq!(chat.poll(0, "worker").unwrap().len(), 2);
        // The coordinator races ahead: pruning must wait for the worker's cursor (the floor is 0).
        assert_eq!(chat.poll(2, "coord").unwrap().len(), 0);
        assert_eq!(chat.poll(0, "worker").unwrap().len(), 2, "still there for the slow reader");
        // Once the worker acknowledges too, going backwards is expired for it alone.
        assert_eq!(chat.poll(2, "worker").unwrap().len(), 0);
        assert!(chat.poll(1, "worker").is_err());
        assert_eq!(chat.poll(2, "coord").unwrap().len(), 0, "the coordinator's cursor is unaffected");
        // Attribution round-trips with the message.
        chat.receive("rapport".into(), "worker".into()).unwrap();
        chat.receive("vu".into(), "coord".into()).unwrap();
        assert_eq!(chat.drain(), vec![
            ("worker".to_string(), "rapport".to_string()),
            ("coord".to_string(), "vu".to_string()),
        ]);
    }
}
