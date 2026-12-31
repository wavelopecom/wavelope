//! What the server refused or couldn't give that isn't a change in the queue: a record, a card.
//! Each is left alone for longer after each try, as a change is (`outgoing::retry_after`), or its
//! picture would be uploaded again with every message read. Changed since, it's tried at once, and
//! so is everything as the sync starts.

use std::collections::HashMap;

use chrono::{DateTime, Utc};

use super::outgoing::retry_after;

#[derive(Default)]
pub(super) struct Refused(HashMap<String, Refusal>);

struct Refusal {
    /// What it was then.
    what: String,
    tries: u32,
    /// When to try again.
    again: DateTime<Utc>,
}

impl Refused {
    /// Whether `key`, which is `what` now, isn't to be tried yet at `now`.
    pub fn waits(&self, key: &str, what: &str, now: DateTime<Utc>) -> bool {
        (self.0.get(key)).is_some_and(|refusal| refusal.what == what && now < refusal.again)
    }

    /// `key`, tried as `what`, was refused at `now`.
    pub fn add(&mut self, key: &str, what: &str, now: DateTime<Utc>) {
        let before = self.0.get(key).filter(|refusal| refusal.what == what);
        let tries = before.map_or(0, |refusal| refusal.tries.saturating_add(1));
        let refusal = Refusal {
            what: what.to_string(),
            tries,
            again: now + retry_after(tries),
        };
        self.0.insert(key.to_string(), refusal);
    }

    /// `key` went.
    pub fn remove(&mut self, key: &str) {
        self.0.remove(key);
    }
}

#[cfg(test)]
mod tests {
    use chrono::Duration;

    use super::*;

    #[test]
    fn whats_refused_waits_longer_each_time_unless_it_changed() {
        let mut refused = Refused::default();
        let now = Utc::now();
        assert!(!refused.waits("card", "Nina", now));
        refused.add("card", "Nina", now);
        assert!(refused.waits("card", "Nina", now + Duration::seconds(29)));
        assert!(!refused.waits("card", "Nina", now + Duration::seconds(30)));
        assert!(!refused.waits("card", "Nina Novak", now), "changed");
        assert!(!refused.waits("another", "Nina", now));
        refused.add("card", "Nina", now);
        assert!(refused.waits("card", "Nina", now + Duration::seconds(59)));
        refused.add("card", "Nina Novak", now);
        assert!(!refused.waits("card", "Nina Novak", now + Duration::seconds(30)));
        refused.remove("card");
        assert!(!refused.waits("card", "Nina Novak", now));
    }
}
