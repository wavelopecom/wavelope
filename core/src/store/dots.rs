//! The dots beside the toolbar's tabs (`Tab::dots`, `references/tab-dots.html`): Inbox's, one
//! while anything's in Sort through and one while anything's in Get back to, read or not; News's,
//! one while anything's in Read later, and one for the latest news, which goes by what's been seen
//! instead: on for an unread issue that came since the list was last open for `NEWS_SEEN_AFTER`.
//!
//! What's been seen is the last message that was there then, by its id: ids only go up, as mail
//! comes in here, whatever its date. It's this Mac's (`settings`, in no record on the server).

use std::time::Duration;

use anyhow::Result;

use super::{EmailId, Mailbox, Store};

/// How long the latest news is open before what's there has been seen.
pub const NEWS_SEEN_AFTER: Duration = Duration::from_secs(3);

/// The setting: the id of the last message in the latest news as it was last seen.
const NEWS_SEEN: &str = "news_seen";

/// In mailbox `?1`, the last message that came in, and the last of the unread (`CROSS JOIN` keeps
/// SQLite to the mailbox's threads).
pub(super) const LAST_IN: &str = "SELECT max(e.id), max(CASE WHEN NOT e.seen THEN e.id END)
     FROM threads t CROSS JOIN emails e ON e.thread_id = t.id
     WHERE t.mailbox = ?1 AND e.role = 'received'";

impl Store {
    /// Whether a mailbox with a dot (`Tab::dots`) has it on now.
    pub fn has_dot(&self, mailbox: Mailbox) -> Result<bool> {
        match mailbox {
            Mailbox::News => Ok(self.news_to_see()?.is_some()),
            mailbox => Ok(self.count(mailbox)? > 0),
        }
    }

    /// With an unread message in the latest news that came since it was last seen: the last one
    /// there, read or not, which seeing it now goes through (`see_news`).
    pub fn news_to_see(&self) -> Result<Option<EmailId>> {
        let (last, last_unread): (Option<EmailId>, Option<EmailId>) = self
            .connection
            .prepare_cached(LAST_IN)?
            .query_row([Mailbox::News], |row| Ok((row.get(0)?, row.get(1)?)))?;
        let seen = self.news_seen()?;
        Ok(last.filter(|_| last_unread.is_some_and(|unread| unread.0 > seen)))
    }

    /// The latest news has been open for `NEWS_SEEN_AFTER`, message `through` the last there.
    pub fn see_news(&self, through: EmailId) -> Result<()> {
        if through.0 > self.news_seen()? {
            self.set_setting(NEWS_SEEN, &through.0.to_string())?;
        }
        Ok(())
    }

    /// The id of the last message seen in the latest news: 0, none has been.
    fn news_seen(&self) -> Result<i64> {
        let seen = self.setting(NEWS_SEEN)?;
        Ok(seen.and_then(|id| id.parse().ok()).unwrap_or(0))
    }
}
