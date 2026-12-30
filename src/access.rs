//! The mod's own ban list and whitelist. Names compare without case.
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;

#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Access {
    /// Overrides the config's `useWhiteList` once set by command.
    pub whitelist_on: Option<bool>,
    pub whitelist: BTreeSet<String>,
    pub banned: BTreeSet<String>,
}

impl Access {
    pub fn refusal(&self, name: &str, default_whitelist: bool) -> Option<&'static str> {
        let name = name.to_ascii_lowercase();
        if self.banned.contains(&name) {
            Some("multiplayer.disconnect.banned")
        } else if self.whitelist_on.unwrap_or(default_whitelist) && !self.whitelist.contains(&name) {
            Some("multiplayer.disconnect.not_whitelisted")
        } else {
            None
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bans_beat_the_whitelist() {
        let mut a = Access::default();
        assert_eq!(a.refusal("Alex", false), None);
        assert!(a.refusal("Alex", true).is_some());
        a.whitelist.insert("alex".into());
        assert_eq!(a.refusal("Alex", true), None);
        a.banned.insert("alex".into());
        assert_eq!(a.refusal("ALEX", false), Some("multiplayer.disconnect.banned"));
    }
}
