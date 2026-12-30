//! Company logos as they're kept (`logos.rs` finds them): by the domain each was looked up for,
//! whether it has one or not, with when it's asked for again. Whose is shown goes by the contacts
//! as they are: an approved one's, by the first of their addresses, in their order, at a domain
//! that has one. So merging contacts, taking an address off one, or blocking them and undoing it,
//! needs nothing done here.

use std::collections::{BTreeSet, HashMap};

use anyhow::Result;
use chrono::{DateTime, Utc};
use rusqlite::{OptionalExtension, params};

use super::rows::{parse_timestamp, timestamp};
use super::{ContactId, Store};
use crate::logos::{self, Found, bimi};

/// A contact's company's logo (`Store::logos`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Logo {
    /// The domain it was looked up for, one of their addresses': what `Store::logo` has it by.
    pub domain: String,
    /// The domain whose record names it: that one, or its organization's.
    pub found_at: String,
    /// It was taken off them (`ContactEdit::logo`), so it isn't shown.
    pub off: bool,
}

impl Store {
    /// The domains of those who may have a logo, each contact's in their addresses' order, with
    /// whether theirs was taken off: approved, not blocked, not me, nor an AI agent.
    fn logo_domains(&self) -> Result<Vec<(ContactId, bool, String)>> {
        let mut statement = self.connection.prepare_cached(
            "SELECT c.id, c.logo_off, a.address
             FROM contacts c JOIN contact_addresses a ON a.contact_id = c.id
             WHERE c.approved AND NOT c.blocked AND NOT c.me AND c.agent IS NULL
             ORDER BY c.id, a.position, a.address",
        )?;
        let rows = statement.query_map([], |row| {
            Ok((row.get(0)?, row.get(1)?, row.get::<_, String>(2)?))
        })?;
        let mut domains = Vec::new();
        for row in rows {
            let (id, off, address) = row?;
            if let Some(domain) = bimi::domain_of(&address) {
                domains.push((id, off, domain));
            }
        }
        Ok(domains)
    }

    /// The logo each contact's company has, those taken off too (`Logo::off`). Someone with a
    /// picture of their own is among them: it goes before it.
    pub fn logos(&self) -> Result<HashMap<ContactId, Logo>> {
        let mut statement = self
            .connection
            .prepare_cached("SELECT domain, found_at FROM logos WHERE picture IS NOT NULL")?;
        let found: HashMap<String, String> = statement
            .query_map([], |row| Ok((row.get(0)?, row.get(1)?)))?
            .collect::<rusqlite::Result<_>>()?;
        let mut logos = HashMap::new();
        if found.is_empty() {
            return Ok(logos);
        }
        for (id, off, domain) in self.logo_domains()? {
            if let Some(found_at) = found.get(&domain) {
                logos.entry(id).or_insert_with(|| Logo {
                    domain,
                    found_at: found_at.clone(),
                    off,
                });
            }
        }
        Ok(logos)
    }

    /// The logo looked up for `domain`: a PNG.
    pub fn logo(&self, domain: &str) -> Result<Option<Vec<u8>>> {
        Ok(self
            .connection
            .prepare_cached("SELECT picture FROM logos WHERE domain = ?1")?
            .query_row([domain], |row| row.get::<_, Option<Vec<u8>>>(0))
            .optional()?
            .flatten())
    }

    /// The domains to look up by `now`: those never asked for, and those due again. None with
    /// logos turned off. One due that's no contact's any more is forgotten.
    pub fn due_logos(&self, now: DateTime<Utc>) -> Result<Vec<String>> {
        if !logos::shows_logos(self) {
            return Ok(Vec::new());
        }
        let wanted: BTreeSet<String> = (self.logo_domains()?.into_iter())
            .map(|(_, _, domain)| domain)
            .collect();
        let mut statement = self
            .connection
            .prepare_cached("SELECT domain, due_at <= ?1 FROM logos")?;
        let known: HashMap<String, bool> = statement
            .query_map([timestamp(now)], |row| Ok((row.get(0)?, row.get(1)?)))?
            .collect::<rusqlite::Result<_>>()?;
        for (domain, _) in (known.iter()).filter(|(domain, due)| **due && !wanted.contains(*domain))
        {
            self.connection
                .execute("DELETE FROM logos WHERE domain = ?1", [domain])?;
        }
        let due = |domain: &String| known.get(domain).copied().unwrap_or(true);
        Ok(wanted.into_iter().filter(due).collect())
    }

    /// When the next domain is due again, if any has been looked up.
    pub fn next_logo_due(&self) -> Result<Option<DateTime<Utc>>> {
        let due: Option<String> =
            (self.connection).query_row("SELECT min(due_at) FROM logos", [], |row| row.get(0))?;
        Ok(due.as_deref().and_then(parse_timestamp))
    }

    /// `domain` was looked up at `now`: what was `found` is kept, or if that couldn't be found
    /// out, what there was. Whether what's shown may have changed. With logos turned off
    /// meanwhile, nothing is kept.
    pub fn logo_checked(&self, domain: &str, found: &Found, now: DateTime<Utc>) -> Result<bool> {
        self.in_transaction(|store| {
            if !logos::shows_logos(store) {
                return Ok(false);
            }
            type Known = (Option<String>, Option<Vec<u8>>, u32);
            let known: Option<Known> = (store.connection)
                .query_row(
                    "SELECT found_at, picture, failures FROM logos WHERE domain = ?1",
                    [domain],
                    |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
                )
                .optional()?;
            let (was_at, was, failures) = known.unwrap_or_default();
            let failures = match found {
                Found::Failed(_) => failures.saturating_add(1),
                Found::Logo { .. } | Found::None => 0,
            };
            let due = timestamp(logos::due_after(found, failures, domain, now));
            let (at, url, picture) = match found {
                Found::Failed(_) => {
                    store.connection.execute(
                        "INSERT INTO logos (domain, due_at, failures) VALUES (?1, ?2, ?3)
                         ON CONFLICT (domain) DO UPDATE SET due_at = excluded.due_at,
                             failures = excluded.failures",
                        params![domain, due, failures],
                    )?;
                    return Ok(false);
                }
                Found::None => (None, None, None),
                Found::Logo { at, url, picture } => (Some(at), Some(url), Some(picture)),
            };
            // The same logo isn't written again: each write goes to the archive (`recovery.rs`).
            if was.as_ref() == picture && was_at.as_ref() == at {
                store.connection.execute(
                    "INSERT INTO logos (domain, checked_at, due_at) VALUES (?1, ?2, ?3)
                     ON CONFLICT (domain) DO UPDATE SET checked_at = excluded.checked_at,
                         due_at = excluded.due_at, failures = 0",
                    params![domain, timestamp(now), due],
                )?;
                return Ok(false);
            }
            store.connection.execute(
                "INSERT INTO logos (domain, found_at, url, picture, checked_at, due_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6)
                 ON CONFLICT (domain) DO UPDATE SET found_at = excluded.found_at,
                     url = excluded.url, picture = excluded.picture,
                     checked_at = excluded.checked_at, due_at = excluded.due_at, failures = 0",
                params![domain, at, url, picture, timestamp(now), due],
            )?;
            Ok(true)
        })
    }

    /// Forgets every logo, and when each is due.
    pub fn forget_logos(&self) -> Result<()> {
        self.connection.execute("DELETE FROM logos", [])?;
        Ok(())
    }
}

#[cfg(test)]
mod tests;
