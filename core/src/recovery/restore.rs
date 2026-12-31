//! The database built again as of a moment, from the archive: the newest base at or before it,
//! then each commit after the base up to the moment, its pages written where they go and the file
//! cut to the length it left. What the archive can restore to, generation by generation
//! (`spans`); a database restored in place reconciled with the one it replaces (`reconcile`) and
//! written into it in one transaction (`copy_into`).

use std::collections::BTreeSet;
use std::fs::{self, File};
use std::os::unix::fs::{FileExt as _, OpenOptionsExt as _};
use std::path::Path;

use anyhow::{Context as _, Result, bail};
use chrono::Utc;
use rusqlite::{Connection, OptionalExtension as _};

use super::archive::{Archive, Generation, Reader, read_base_header, read_segment_header, tmp_of};

/// What a generation can be restored to: any moment from `start` (its first base's) to `end` (its
/// last commit's), in ms since 1970.
#[derive(Clone, Debug)]
pub struct Span {
    pub generation: Generation,
    pub start: i64,
    pub end: i64,
    /// Its commits archived since its first base.
    pub commits: u64,
}

/// The archive's generations that can be restored to, oldest first. One that can't be read is
/// said in the log and left out (`unread`): the others can be restored to all the same.
pub fn spans(archive: &Archive) -> Result<Vec<Span>> {
    let mut spans = Vec::new();
    for generation in archive.generations()? {
        match span(&generation) {
            Ok(span) => spans.extend(span),
            Err(error) => log::warn!(
                "recovery: generation {} can't be read: {error:#}",
                generation.name
            ),
        }
    }
    Ok(spans)
}

/// What `generation` can be restored to: up to its last segment that can be read. None if its
/// start was cut short.
fn span(generation: &Generation) -> Result<Option<Span>> {
    let bases = generation.bases()?;
    let (Some(first), Some(last)) = (bases.first(), bases.last()) else {
        return Ok(None);
    };
    let (first, last) = (
        read_base_header(&first.path)?,
        read_base_header(&last.path)?,
    );
    let (mut commit, mut end) = (last.commit, last.time);
    for segment in generation.segments()?.iter().rev() {
        match read_segment_header(&segment.path) {
            Ok(header) => {
                (commit, end) = (header.last, header.last_time);
                break;
            }
            Err(error) => log::warn!("recovery: a segment can't be read: {error:#}"),
        }
    }
    Ok(Some(Span {
        generation: generation.clone(),
        start: first.time,
        end,
        commits: commit.saturating_sub(first.commit),
    }))
}

/// The generations that got going but aren't among `spans`: they can't be read.
pub fn unread(archive: &Archive, spans: &[Span]) -> Result<Vec<Generation>> {
    let mut generations = archive.generations()?;
    generations.retain(|generation| {
        !spans.iter().any(|span| span.generation == *generation) && !generation.unstarted()
    });
    Ok(generations)
}

/// What was built: the database as of commit `commit`, made at `time`.
#[derive(Clone, Copy, Debug)]
pub struct Built {
    pub commit: u64,
    pub time: i64,
}

/// The database as of the last commit at or before `at` the archive has, built into `out` (a
/// new file).
pub fn build(archive: &Archive, at: i64, out: &Path) -> Result<Built> {
    let spans = spans(archive)?;
    let unread = unread(archive, &spans)?;
    let Some(span) = spans.iter().rev().find(|span| span.start <= at) else {
        match spans.first() {
            None if !unread.is_empty() => bail!("the archive can't be read: the log says why"),
            Some(oldest) => bail!(
                "the archive goes back to {} only",
                super::local(oldest.start)
            ),
            None => bail!("there's nothing in the archive yet"),
        }
    };
    // What the database was then may be in a later one that can't be read: said, rather than
    // given as it was before.
    let lost = unread.iter().find(|generation| {
        generation.order() > span.generation.order()
            && generation.started().is_some_and(|started| started <= at)
    });
    if let Some(lost) = lost {
        bail!(
            "generation {}, which has it, can't be read: before it, the archive goes up to {}",
            lost.name,
            super::local(span.end)
        );
    }
    build_in(&span.generation, at, out)
}

/// The database as of the last commit at or before `at` in `generation`, built into `out`, a new
/// file that's mine alone to read, as the mail in it is.
pub fn build_in(generation: &Generation, at: i64, out: &Path) -> Result<Built> {
    let mut base = None;
    for named in generation.bases()? {
        let header = read_base_header(&named.path)?;
        if header.time <= at {
            base = Some((named, header));
        }
    }
    let Some((named, header)) = base else {
        bail!("generation {} starts after that", generation.name);
    };
    let file = File::options()
        .create_new(true)
        .write(true)
        .mode(0o600)
        .open(out)
        .with_context(|| format!("creating {}", out.display()))?;
    let page_size = header.page_size;
    let (mut reader, _) = Reader::base(&named.path)?;
    let mut buffer = vec![0; 1 << 20];
    let mut left = u64::from(header.pages) * u64::from(page_size);
    let mut offset = 0;
    while left > 0 {
        let n = buffer.len().min(usize::try_from(left)?);
        reader.read(&mut buffer[..n])?;
        file.write_all_at(&buffer[..n], offset)?;
        offset += n as u64;
        left -= n as u64;
    }
    reader.finish()?;
    let mut built = Built {
        commit: header.commit,
        time: header.time,
    };
    let mut page = vec![0; page_size as usize];
    'segments: for segment in generation.segments()? {
        if segment.last <= built.commit {
            continue;
        }
        match read_segment_header(&segment.path) {
            Ok(header) if header.first_time > at => break,
            Ok(_) => {}
            // As of the last commit before it, that's all there is to read.
            Err(_) if built.time >= at => break,
            Err(error) => {
                let last = super::local(built.time);
                return Err(error.context(format!("the archive can't be read after {last}")));
            }
        }
        let whole = || format!("{} is damaged", segment.path.display());
        let (mut reader, header) = Reader::segment(&segment.path)?;
        if header.page_size != page_size {
            bail!("{} has pages of another size", segment.path.display());
        }
        while let Some(commit) = reader.commit()? {
            if commit.number <= built.commit {
                for _ in 0..commit.count {
                    reader.page(&mut page)?;
                }
                continue;
            }
            if commit.time > at {
                // The rest of it read all the same, for its checksum: it covers what was written.
                reader.finish().with_context(whole)?;
                break 'segments;
            }
            if commit.number != built.commit + 1 {
                bail!(
                    "commit {} is missing from generation {}",
                    built.commit + 1,
                    generation.name
                );
            }
            for _ in 0..commit.count {
                let number = reader.page(&mut page)?;
                file.write_all_at(&page, u64::from(number - 1) * u64::from(page_size))?;
            }
            file.set_len(u64::from(commit.size) * u64::from(page_size))?;
            built.commit = commit.number;
            built.time = commit.time;
        }
        reader.finish().with_context(whole)?;
    }
    // A database of its own, not one in the log's mode: opened, it makes no log beside it.
    file.write_all_at(&[1, 1], 18)?;
    file.sync_all()?;
    Ok(built)
}

/// How closely a database built is checked.
#[derive(Clone, Copy, Debug)]
pub enum Check {
    /// All of it, each index against its table (`PRAGMA integrity_check`).
    Whole,
    /// Its pages and rows alone (`PRAGMA quick_check`).
    Quick,
}

/// Whether the database built at `path` is whole, and of a version this Wavelope knows.
pub fn check(path: &Path, how: Check) -> Result<()> {
    let connection = Connection::open(path)?;
    let pragma = match how {
        Check::Whole => "PRAGMA integrity_check",
        Check::Quick => "PRAGMA quick_check",
    };
    let result: String = connection.query_row(pragma, [], |row| row.get(0))?;
    if result != "ok" {
        bail!("the database built isn't whole: {result}");
    }
    let version: i64 = connection.pragma_query_value(None, "user_version", |row| row.get(0))?;
    let latest = crate::store::latest_version();
    if version > latest {
        bail!("it's from a newer Wavelope (version {version}; this one knows {latest})");
    }
    Ok(())
}

/// Whether the database attached as `schema` has `table`.
fn has_table(connection: &Connection, schema: &str, table: &str) -> Result<bool> {
    let sql = format!("SELECT 1 FROM {schema}.sqlite_schema WHERE type = 'table' AND name = ?1");
    let found = connection.query_row(&sql, [table], |_| Ok(())).optional()?;
    Ok(found.is_some())
}

/// Where a restore notes the queued changes it took out of the queue: never sent, so not sent
/// since either (`reconcile`).
const WITHDRAWN: &str = "withdrawn_changes";

/// The changes a restore took out of the queue, by the database attached as `schema`.
fn withdrawn(connection: &Connection, schema: &str) -> Result<BTreeSet<i64>> {
    if !has_table(connection, schema, "settings")? {
        return Ok(BTreeSet::new());
    }
    let sql = format!("SELECT value FROM {schema}.settings WHERE key = ?1");
    let ids: Option<String> = connection
        .query_row(&sql, [WITHDRAWN], |row| row.get(0))
        .optional()?;
    let ids = ids.unwrap_or_default();
    Ok(ids.split(',').filter_map(|id| id.parse().ok()).collect())
}

/// The database built at `path`, as of `at`, reconciled with the one it replaces, `database`,
/// before it's written into it: its queue (`reconcile_queue`), and what the server has of the
/// records and the address book, if both sync with the same account. And no id is used again that
/// the database has used (each table's `sqlite_sequence` at least as far on). `archive` is the
/// database's. How many messages not queued now are to be sent after all.
pub fn reconcile(path: &Path, database: &Path, archive: &Archive, at: i64) -> Result<usize> {
    let connection = Connection::open(path)?;
    let live = database
        .to_str()
        .context("the database's path isn't UTF-8")?;
    connection.execute("ATTACH DATABASE ?1 AS live", [live])?;
    let both = |table: &str| -> Result<bool> {
        Ok(has_table(&connection, "main", table)? && has_table(&connection, "live", table)?)
    };
    let queue = both("pending_changes")?;
    let sequences = both("sqlite_sequence")?;
    // What the database replaced knows of another account's server is nothing to this one's.
    let same_account = both("sync_state")? && same_account(&connection)?;
    let records = same_account && both("records")?;
    let cards = same_account && both("cards")?;
    connection.execute_batch("BEGIN")?;
    note_restored(&connection)?;
    if records {
        reconcile_records(&connection)?;
    }
    if cards {
        reconcile_cards(&connection)?;
    }
    let unsent = match queue {
        true => reconcile_queue(&connection, archive, at, &tmp_of(path))?,
        false => 0,
    };
    if sequences {
        connection.execute_batch(
            "UPDATE main.sqlite_sequence
                SET seq = max(seq, (SELECT l.seq FROM live.sqlite_sequence l
                                     WHERE l.name = main.sqlite_sequence.name))
              WHERE name IN (SELECT name FROM live.sqlite_sequence);
             INSERT INTO main.sqlite_sequence (name, seq)
             SELECT l.name, l.seq FROM live.sqlite_sequence l
              WHERE l.name NOT IN (SELECT name FROM main.sqlite_sequence)
                AND l.name IN (SELECT name FROM main.sqlite_schema WHERE type = 'table');",
        )?;
    }
    connection.execute_batch("COMMIT")?;
    connection.execute_batch("DETACH DATABASE live")?;
    Ok(unsent)
}

/// Notes in the database restored that it was, now: files it doesn't name are kept a while, as
/// undoing the restore brings back drafts with them (`Store::sweep_attachments`). And what an AI
/// agent was being asked then isn't asked again: it was answered since, or can be asked anew.
fn note_restored(connection: &Connection) -> Result<()> {
    if has_table(connection, "main", "settings")? {
        let now = Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Millis, true);
        connection.execute(
            "INSERT OR REPLACE INTO main.settings (key, value) VALUES (?1, ?2)",
            [crate::store::RESTORED_AT, &now],
        )?;
    }
    if has_table(connection, "main", "agent_questions")? {
        connection.execute("DELETE FROM main.agent_questions", [])?;
    }
    Ok(())
}

/// Every change queued in the database built at `path` may have been tried since: it's looked for
/// on the server before it's sent, as after a try whose answer was lost.
pub fn look_first(path: &Path) -> Result<()> {
    let connection = Connection::open(path)?;
    if has_table(&connection, "main", "pending_changes")? {
        connection.execute("UPDATE pending_changes SET attempts = max(attempts, 1)", [])?;
    }
    Ok(())
}

/// Whether the database restored and the one it replaces sync with the same account, or neither
/// with any. The account's id on the server isn't kept till it has been reached.
fn same_account(connection: &Connection) -> Result<bool> {
    let value = |schema: &str, key: &str| -> Result<Option<String>> {
        let sql = format!("SELECT value FROM {schema}.sync_state WHERE key = ?1");
        Ok((connection.query_row(&sql, [key], |row| row.get(0))).optional()?)
    };
    for key in ["server", "username"] {
        if value("main", key)? != value("live", key)? {
            return Ok(false);
        }
    }
    let ids = value("main", "account")?.zip(value("live", "account")?);
    Ok(ids.is_none_or(|(then, now)| then == now))
}

/// The queue restored, but what was sent since, so that nothing reaches the server twice: a change
/// that isn't queued now, unless a restore took it out (`WITHDRAWN`), unsent: undoing that restore
/// queues it again. A message can also have left the queue unsent, deleted for good before it went
/// or with another account connected: it's to be sent still. How many are queued again to be sent.
fn reconcile_queue(
    connection: &Connection,
    archive: &Archive,
    at: i64,
    scratch: &Path,
) -> Result<usize> {
    // Its id, its message's and what it is: ids alone start over in a database made anew.
    let queued = |schema: &str| -> Result<BTreeSet<(i64, i64, String)>> {
        let sql = format!("SELECT id, email_id, change FROM {schema}.pending_changes");
        let mut statement = connection.prepare(&sql)?;
        let rows = statement.query_map([], |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)))?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    };
    let syncs = has_table(connection, "main", "sync_state")?
        && has_table(connection, "live", "sync_state")?;
    let now = queued("live")?;
    let before = withdrawn(connection, "live")?;
    let mut kept = BTreeSet::new();
    let mut unsent = 0;
    for change in queued("main")? {
        let (id, email, what) = &change;
        let queued = now.contains(&change);
        let to_send = syncs && what == "send";
        let keep = queued
            || before.contains(id)
            || (to_send && !was_sent(connection, archive, at, *id, *email, scratch)?);
        if keep {
            unsent += usize::from(to_send && !queued);
            kept.insert(*id);
        } else {
            connection.execute("DELETE FROM main.pending_changes WHERE id = ?1", [id])?;
        }
    }
    if syncs {
        // One tried since may have gone, its answer lost: what's sent is looked for on the
        // server first after a try.
        connection.execute_batch(
            "UPDATE main.pending_changes AS p
                SET attempts = max(p.attempts, coalesce(
                    (SELECT l.attempts FROM live.pending_changes l
                      WHERE (l.id, l.email_id, l.change) = (p.id, p.email_id, p.change)), 1));",
        )?;
    }
    // Taken out now, or by a restore before and not brought back.
    let withdrawn: BTreeSet<i64> = now.iter().map(|(id, ..)| *id).chain(before).collect();
    let withdrawn: Vec<String> = (withdrawn.difference(&kept).map(i64::to_string)).collect();
    if has_table(connection, "main", "settings")? {
        connection.execute("DELETE FROM main.settings WHERE key = ?1", [WITHDRAWN])?;
        if !withdrawn.is_empty() {
            connection.execute(
                "INSERT INTO main.settings (key, value) VALUES (?1, ?2)",
                [WITHDRAWN, &withdrawn.join(",")],
            )?;
        }
    }
    Ok(unsent)
}

/// Whether message `email`, whose sending was queued as change `id` at `at` and isn't now, was
/// sent: it's here, sent, with its id on the server; or it was when it left the queue, by the
/// archive. Where the archive can't say, it's taken as not sent: it's looked for on the server
/// before it is.
fn was_sent(
    connection: &Connection,
    archive: &Archive,
    at: i64,
    id: i64,
    email: i64,
    scratch: &Path,
) -> Result<bool> {
    let here = connection.query_row(
        "SELECT EXISTS (SELECT 1 FROM live.emails l JOIN main.emails m USING (id)
                         WHERE id = ?1 AND l.message_id IS m.message_id
                           AND l.role = 'sent' AND l.jmap_id IS NOT NULL)",
        [email],
        |row| row.get(0),
    )?;
    if here {
        return Ok(true);
    }
    log::info!("recovery: looking in the archive for whether email {email} was sent");
    let sent = sent_as_it_left_the_queue(archive, at, id, email, scratch);
    remove_built(scratch);
    Ok(sent.unwrap_or_else(|error| {
        log::warn!("recovery: can't tell whether email {email} was sent: {error:#}");
        false
    }))
}

/// Whether message `email` had its id on the server as change `id`, its sending, queued at `at`,
/// left the queue: sent, it's given it in the same transaction (`Store::adopt_server_copy`), and
/// dropped unsent, the message goes with it. The commit is looked for by halves, the database
/// built at `scratch` as of each moment tried.
fn sent_as_it_left_the_queue(
    archive: &Archive,
    at: i64,
    id: i64,
    email: i64,
    scratch: &Path,
) -> Result<bool> {
    // When the last commit by `at` was made, and whether it's queued and sent as of it.
    let as_of = |at: i64| -> Result<(i64, bool, bool)> {
        remove_built(scratch);
        let built = build(archive, at, scratch)?;
        let connection = Connection::open(scratch)?;
        let queued = connection.query_row(
            "SELECT EXISTS (SELECT 1 FROM pending_changes WHERE id = ?1)",
            [id],
            |row| row.get(0),
        )?;
        let sent = connection.query_row(
            "SELECT EXISTS (SELECT 1 FROM emails
                             WHERE id = ?1 AND role = 'sent' AND jmap_id IS NOT NULL)",
            [email],
            |row| row.get(0),
        )?;
        let queued = queued || withdrawn(&connection, "main")?.contains(&id);
        Ok((built.time, queued, sent))
    };
    let end = spans(archive)?.last().map_or(at, |span| span.end);
    let mut queued_at = at;
    let (mut gone_at, _, mut sent) = as_of(end)?;
    while gone_at - queued_at > 1 {
        let middle = queued_at.midpoint(gone_at);
        match as_of(middle)? {
            (_, true, _) => queued_at = middle,
            (time, false, then) => (gone_at, sent) = (time, then),
        }
    }
    Ok(sent)
}

/// Wavelope's records (`store/records.rs`) as the server has them now, from the database
/// replaced (`live`), with the state restored to written as the next revision of each: what's
/// there that differs. A record of a contact that's here is theirs again; one of a contact made
/// since is a tombstone; a tombstone stays one. A record the server doesn't have (one written
/// for another account, a tombstone kept long enough) is written anew. The server's messages
/// still to destroy, and its threads' dates in the Trash, are kept too.
fn reconcile_records(connection: &Connection) -> Result<()> {
    let now = Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Millis, true);
    connection.execute_batch(
        "UPDATE main.records SET revision = 0, jmap_id = NULL, updated_at = NULL, fields = NULL,
                                 picture = NULL, changed = changed + 1
          WHERE uid NOT IN (SELECT uid FROM live.records);
         UPDATE main.records
            SET revision = l.revision, jmap_id = l.jmap_id, updated_at = l.updated_at,
                fields = l.fields, picture = l.picture, changed = records.changed + 1
           FROM live.records AS l
          WHERE l.uid = records.uid;
         INSERT INTO main.records (uid, kind, contact_id, revision, jmap_id, updated_at, fields,
                                   picture, changed, merged_into, gone_at)
         SELECT uid, kind, NULL, revision, jmap_id, updated_at, fields, picture, 0, merged_into,
                gone_at
           FROM live.records
          WHERE kind = 'tombstone' AND uid NOT IN (SELECT uid FROM main.records);
         INSERT INTO main.records (uid, kind, contact_id, revision, jmap_id, updated_at, fields,
                                   picture, changed, merged_into, gone_at)
         SELECT uid, 'contact', contact_id, revision, jmap_id, updated_at, fields, picture, 1,
                NULL, NULL
           FROM live.records
          WHERE kind = 'contact' AND uid NOT IN (SELECT uid FROM main.records)
            AND contact_id IN (SELECT id FROM main.contacts)
            AND contact_id NOT IN (SELECT contact_id FROM main.records
                                    WHERE contact_id IS NOT NULL);
         INSERT OR IGNORE INTO main.stale_records (jmap_id) SELECT jmap_id FROM live.stale_records;
         INSERT OR IGNORE INTO main.trash_dates (jmap_thread_id, trashed_at)
         SELECT jmap_thread_id, trashed_at FROM live.trash_dates;",
    )?;
    connection.execute(
        "INSERT INTO main.records (uid, kind, contact_id, revision, jmap_id, updated_at, fields,
                                   picture, changed, merged_into, gone_at)
         SELECT uid, 'tombstone', NULL, revision, jmap_id, updated_at, fields, picture, 1, NULL,
                ?1
           FROM live.records
          WHERE uid NOT IN (SELECT uid FROM main.records)",
        [now],
    )?;
    Ok(())
}

/// The address book's cards as the server has them now, and where its read had got to, from
/// the database replaced: read from the restored one's state, a card Wavelope deleted since
/// would be one deleted elsewhere, its contact sent back to New senders. Each of Wavelope's is
/// its contact's by its uid, the record's, in the database restored: a contact made since has
/// none there, so its card is deleted, and one approved then and not since gets a card again.
/// One made elsewhere stays in step with its contact while they're there (ids aren't reused).
fn reconcile_cards(connection: &Connection) -> Result<()> {
    connection.execute_batch(
        "DELETE FROM main.cards;
         INSERT INTO main.cards (id, uid, kind, ours, contact_id, emails, written)
         SELECT l.id, l.uid, l.kind, l.ours,
                CASE WHEN l.ours
                     THEN (SELECT r.contact_id FROM main.records r
                            WHERE r.uid = l.uid
                              AND r.contact_id IN (SELECT id FROM main.contacts))
                     ELSE (SELECT c.id FROM main.contacts c WHERE c.id = l.contact_id)
                END,
                l.emails, l.written
           FROM live.cards l;
         DELETE FROM main.sync_state WHERE key IN ('card_state', 'address_book');
         INSERT INTO main.sync_state (key, value)
         SELECT key, value FROM live.sync_state
          WHERE key IN ('card_state', 'address_book');",
    )?;
    Ok(())
}

/// A copy to look at, never to sync: no account, nothing queued for a server or an AI agent.
pub fn detach(path: &Path) -> Result<()> {
    let connection = Connection::open(path)?;
    for table in ["sync_state", "pending_changes", "agent_questions"] {
        if has_table(&connection, "main", table)? {
            connection.execute(&format!("DELETE FROM {table}"), [])?;
        }
    }
    Ok(())
}

/// The database at `path` written into `database` in one transaction (SQLite's backup), through
/// a connection that archives as the app's do: the archive has the restore as a commit.
pub fn copy_into(path: &Path, database: &Path) -> Result<()> {
    let source = Connection::open_with_flags(path, rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY)?;
    let mut live = crate::store::connect(database)?;
    let backup = rusqlite::backup::Backup::new(&source, &mut live)?;
    match backup.step(-1)? {
        rusqlite::backup::StepResult::Done => Ok(()),
        other => bail!("the restore was cut short ({other:?})"),
    }
}

/// A database built, and what SQLite left beside it.
pub fn remove_built(path: &Path) {
    fs::remove_file(path).ok();
    for suffix in ["-journal", "-wal", "-shm"] {
        let mut name = path.as_os_str().to_owned();
        name.push(suffix);
        fs::remove_file(name).ok();
    }
}
