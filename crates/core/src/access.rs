//! Volatile PC-access profiles. A lease is not a filesystem or process sandbox.
use std::time::{Duration, Instant};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Profile { Folder, Supervised, Full }
impl Profile {
    pub fn name(self) -> &'static str { match self { Self::Folder => "folder", Self::Supervised => "supervised", Self::Full => "full" } }
    /// The ladder, named the way the big harnesses name it (read-only / on-request / never-ask), so a person
    /// choosing a profile recognises the shape of the promise without a manual. Display only — `name()` is the
    /// wire value and does not move.
    pub fn label(self) -> &'static str {
        match self {
            Self::Folder => "dossier seul (lecture seule, aucun accès PC)",
            Self::Supervised => "supervisé (approbation par règle)",
            Self::Full => "full auto (sans demander, journalisé)",
        }
    }
    /// What landing on this profile feels like at the approval desk, in one breath.
    pub fn approval_label(self) -> &'static str {
        match self {
            Self::Folder => "aucune commande possible",
            Self::Supervised => "chaque action réglée sur ask attend un y",
            Self::Full => "rien n'attend un y ; tout est écrit au journal",
        }
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Rule { Deny, Ask, Auto }
impl Rule { pub fn name(self) -> &'static str { match self { Self::Deny => "deny", Self::Ask => "ask", Self::Auto => "auto" } } }
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Capability { Execute, Files, Observe, Input }
impl Capability {
    pub const ALL: [Self; 4] = [Self::Execute, Self::Files, Self::Observe, Self::Input];
    pub fn name(self) -> &'static str { match self { Self::Execute => "exec", Self::Files => "files", Self::Observe => "observe", Self::Input => "input" } }
    fn index(self) -> usize { match self { Self::Execute => 0, Self::Files => 1, Self::Observe => 2, Self::Input => 3 } }
}
/// The preset names `/toolsets` offers, in display order.
pub const PRESET_NAMES: [&str; 4] = ["coding", "lecture", "bureau", "discret"];

/// What each preset expands to, as ordinary supervised rules. `lecture` observes without touching;
/// `coding` lets observation run while execution still asks; `bureau` asks for everything it touches;
/// `discret` never takes input (no keystrokes into anything) and never lets files through the lease.
pub fn preset_rules(name: &str) -> Option<&'static str> {
    match name {
        "coding" => Some("exec=ask,observe=auto,input=ask"),
        "lecture" => Some("exec=deny,observe=auto,input=deny"),
        "bureau" => Some("exec=ask,observe=ask,input=ask"),
        "discret" => Some("exec=ask,observe=auto,input=deny"),
        _ => None,
    }
}

#[derive(Clone, Debug)]
pub struct Grant {
    pub profile: Profile,
    pub rules: [Rule; 4],
    pub seconds: u64,
    pub elevated: bool,
}
impl Grant {
    pub fn full(seconds: u64, elevated: bool) -> Result<Self, &'static str> {
        let grant = Self { profile: Profile::Full, rules: [Rule::Auto; 4], seconds, elevated };
        grant.validate()?; Ok(grant)
    }
    /// A named toolset preset (Hermes-style bundles): the rules for a kind of work, so a person does not
    /// retype a capability list for the same job every session. A preset is only shorthand for a supervised
    /// grant — the rules it expands to are the ordinary ones, shown by `/toolsets` before anyone confirms.
    pub fn preset(seconds: u64, name: &str, elevated: bool) -> Result<Self, &'static str> {
        match preset_rules(name) {
            Some(rules) => Self::supervised(seconds, rules, elevated),
            None => Err("preset inconnu : coding, lecture, bureau, discret"),
        }
    }
    pub fn supervised(seconds: u64, rules: &str, elevated: bool) -> Result<Self, &'static str> {
        let mut grant = Self { profile: Profile::Supervised, rules: [Rule::Deny; 4], seconds, elevated };
        let mut seen = [false; 4];
        for item in rules.split(',') {
            let item = item.trim();
            // Empty pieces (a trailing comma, or the double comma a space-joined bracketed list produces)
            // carry no rule; refusing them would make the documented spelling fail for a cosmetic reason.
            if item.is_empty() { continue; }
            let (name, mode) = item.split_once('=').unwrap_or((item, "ask"));
            let cap = Capability::ALL.into_iter().find(|c| c.name() == name.trim()).ok_or("capacité inconnue : exec,files,observe,input")?;
            // A capability named twice would silently let the last rule win — the person approving a wide
            // profile must be approving the rules they actually typed, so a duplicate is a refusal, not a shrug.
            if seen[cap.index()] { return Err("capacité en double dans les règles supervisées"); }
            seen[cap.index()] = true;
            let rule = match mode.trim() { "ask" => Rule::Ask, "auto" => Rule::Auto, "deny" => Rule::Deny, _ => return Err("règle inconnue : ask,auto,deny") };
            grant.rules[cap.index()] = rule;
        }
        grant.validate()?; Ok(grant)
    }
    pub fn rule(&self, capability: Capability) -> Rule { self.rules[capability.index()] }
    /// One line saying what was granted, in the order a person reads a yes: profile, its approval behaviour,
    /// then the four rules. Shown by `/mode` so the active lease can be audited from the chat without opening
    /// a panel — the same facts the banner carries, in words.
    pub fn describe(&self) -> String {
        let rules: Vec<String> = Capability::ALL.iter().map(|c| format!("{}={}", c.name(), self.rule(*c).name())).collect();
        format!("{} · {} · {}s · {}", self.profile.label(), self.profile.approval_label(), self.seconds, rules.join(" "))
    }
    pub fn validate(&self) -> Result<(), &'static str> {
        if self.profile == Profile::Folder || !(1..=14_400).contains(&self.seconds) { return Err("durée requise : 1 seconde à 4 heures"); }
        Ok(())
    }
}
#[derive(Clone, Debug)]
pub struct Lease { pub grant: Grant, pub deadline: Instant }
impl Lease {
    pub fn new(grant: Grant, now: Instant) -> Result<Self, &'static str> {
        grant.validate()?;
        Ok(Self { deadline: now + Duration::from_secs(grant.seconds), grant })
    }
    pub fn remaining(&self, now: Instant) -> Duration { self.deadline.saturating_duration_since(now) }
    pub fn active(&self, now: Instant) -> bool { now < self.deadline }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn full_is_explicit_auto_and_expires_at_the_boundary() {
        let now = Instant::now();
        let lease = Lease::new(Grant::full(60, false).unwrap(), now).unwrap();
        assert!(lease.active(now));
        assert!(!lease.active(now + Duration::from_secs(60)));
        for cap in Capability::ALL { assert_eq!(lease.grant.rule(cap), Rule::Auto); }
        assert!(Grant::full(0, false).is_err());
        assert!(Grant::full(14_401, false).is_err());
    }
    #[test]
    fn profile_labels_name_the_ladder_without_moving_the_wire_values() {
        // Display names teach the shape (read-only / on-request / never-ask); the wire names stay put, since
        // a machine somewhere is comparing strings.
        assert_eq!(Profile::Folder.name(), "folder");
        assert_eq!(Profile::Supervised.name(), "supervised");
        assert_eq!(Profile::Full.name(), "full");
        assert!(Profile::Folder.label().contains("lecture seule"));
        assert!(Profile::Supervised.label().contains("approbation"));
        assert!(Profile::Full.label().contains("sans demander"));
        assert!(Profile::Full.approval_label().contains("journal"));
        // The one-line grant description carries profile, duration and every rule, so /mode can show it whole.
        let described = Grant::supervised(900, "exec=ask,observe=auto", false).unwrap().describe();
        assert!(described.contains("supervisé"));
        assert!(described.contains("900s"));
        assert!(described.contains("exec=ask"));
        assert!(described.contains("observe=auto"));
        assert!(described.contains("files=deny"), "an unmentioned capability is deny and says so: {described}");
        let full = Grant::full(60, false).unwrap().describe();
        assert!(full.contains("full auto"));
        assert!(full.contains("input=auto"));
    }

    #[test]
    fn presets_expand_to_the_rules_they_name() {
        // Each preset is exactly the supervised grant its rule string spells — no hidden widening.
        let coding = Grant::preset(600, "coding", false).unwrap();
        assert_eq!(coding.profile, Profile::Supervised);
        assert_eq!(coding.rule(Capability::Execute), Rule::Ask);
        assert_eq!(coding.rule(Capability::Observe), Rule::Auto);
        assert_eq!(coding.rule(Capability::Input), Rule::Ask);
        assert_eq!(coding.rule(Capability::Files), Rule::Deny);
        let lecture = Grant::preset(600, "lecture", false).unwrap();
        assert_eq!(lecture.rule(Capability::Execute), Rule::Deny);
        assert_eq!(lecture.rule(Capability::Observe), Rule::Auto);
        assert_eq!(lecture.rule(Capability::Input), Rule::Deny);
        let discret = Grant::preset(600, "discret", false).unwrap();
        assert_eq!(discret.rule(Capability::Input), Rule::Deny);
        assert_eq!(discret.rule(Capability::Observe), Rule::Auto);
        assert!(Grant::preset(600, "tout-powerful", false).is_err());
        assert!(Grant::preset(0, "coding", false).is_err(), "a preset still needs a duration");
        for name in PRESET_NAMES {
            assert!(preset_rules(name).is_some(), "{name}");
            assert!(Grant::preset(60, name, false).unwrap().describe().contains(name) || Grant::preset(60, name, false).unwrap().describe().contains("supervisé"));
        }
    }

    #[test]
    fn supervised_rules_are_independent_and_unknown_options_fail() {
        let grant = Grant::supervised(60, "exec,files=deny,observe=auto", false).unwrap();
        assert_eq!(grant.rule(Capability::Execute), Rule::Ask);
        assert_eq!(grant.rule(Capability::Files), Rule::Deny);
        assert_eq!(grant.rule(Capability::Observe), Rule::Auto);
        assert_eq!(grant.rule(Capability::Input), Rule::Deny);
        assert!(Grant::supervised(60, "secret=auto", false).is_err());
        assert!(Grant::supervised(60, "exec=typo", false).is_err());
        // A capability written twice is refused rather than silently keeping the last rule.
        assert!(Grant::supervised(60, "exec=ask,exec=auto", false).is_err());
        // Spaces around items, names and modes are presentation, not meaning.
        let spaced = Grant::supervised(60, " exec , files = deny ", false).unwrap();
        assert_eq!(spaced.rule(Capability::Execute), Rule::Ask);
        assert_eq!(spaced.rule(Capability::Files), Rule::Deny);
        assert_eq!(Grant::supervised(60, "exec,observe=auto,", false).unwrap().rule(Capability::Observe), Rule::Auto);
    }
}
