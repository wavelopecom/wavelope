//! The dots beside the toolbar's tabs (`Tab::dots`, `references/tab-dots.html`): Inbox's, one
//! while anything's in Sort through and one while anything's in Get back to, read or not; News's,
//! one while anything's in Read later. News's for the latest news, and Spam's, on its drawer
//! (`Drawer::dot`), go by what's been seen instead: on for an unread message that came since the
//! list was last open for `SEEN_AFTER`.
//!
//! What's been seen is the last message that was there then, by its id: ids only go up, as mail
//! comes in here, whatever its date. It's this Mac's (`settings`, in no record on the server).
//! What was moved to Spam (`x`, or the rest of a spammer's mail) didn't come there: it's not new,
//! until mail comes in to its thread there.

use std::time::Duration;

use anyhow::Result;

use super::{EmailId, Mailbox, Store};

/// How long the latest news, or Spam, is open before what's there has been seen.
pub const SEEN_AFTER: Duration = Duration::from_secs(3);

/// The setting with the id of the last message in a mailbox as it was last seen, if its dot goes
/// by that.
fn seen_setting(mailbox: Mailbox) -> Option<&'static str> {
    match mailbox {
        Mailbox::News => Some("news_seen"),
        Mailbox::Junk => Some("spam_seen"),
        _ => None,
    }
}

/// In mailbox `?1`, the last message that came in, and the last of the unread (`CROSS JOIN` keeps
/// SQLite to the mailbox's threads). Not in a thread moved to Spam: it has a `spam_from`, and no
/// `spam_came` till more comes in to it (`Store::file_into`).
pub(super) const LAST_IN: &str = "SELECT max(e.id), max(CASE WHEN NOT e.seen THEN e.id END)
     FROM threads t CROSS JOIN emails e ON e.thread_id = t.id
     WHERE t.mailbox = ?1 AND (t.spam_from IS NULL OR t.spam_came) AND e.role = 'received'";

impl Store {
    /// Whether a mailbox with a dot (`Tab::dots`, `Drawer::dot`) has it on now.
    pub fn has_dot(&self, mailbox: Mailbox) -> Result<bool> {
        match seen_setting(mailbox) {
            Some(_) => Ok(self.to_see(mailbox)?.is_some()),
            None => Ok(self.count(mailbox)? > 0),
        }
    }

    /// With an unread message in the latest news, or in Spam, that came since it was last seen:
    /// the last one there, read or not, which seeing it now goes through (`see`). None in a
    /// mailbox whose dot doesn't go by what's been seen.
    pub fn to_see(&self, mailbox: Mailbox) -> Result<Option<EmailId>> {
        let Some(setting) = seen_setting(mailbox) else {
            return Ok(None);
        };
        let (last, last_unread): (Option<EmailId>, Option<EmailId>) = self
            .connection
            .prepare_cached(LAST_IN)?
            .query_row([mailbox], |row| Ok((row.get(0)?, row.get(1)?)))?;
        let seen = self.last_seen(setting)?;
        Ok(last.filter(|_| last_unread.is_some_and(|unread| unread.0 > seen)))
    }

    /// The latest news, or Spam, has been open for `SEEN_AFTER`, message `through` the last there.
    pub fn see(&self, mailbox: Mailbox, through: EmailId) -> Result<()> {
        if let Some(setting) = seen_setting(mailbox)
            && through.0 > self.last_seen(setting)?
        {
            self.set_setting(setting, &through.0.to_string())?;
        }
        Ok(())
    }

    /// The id of the last message seen, in `setting`: 0, none has been.
    fn last_seen(&self, setting: &str) -> Result<i64> {
        let seen = self.setting(setting)?;
        Ok(seen.and_then(|id| id.parse().ok()).unwrap_or(0))
    }
}
