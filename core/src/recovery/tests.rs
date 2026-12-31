//! The archive against SQLite itself: its log read as SQLite wrote it, and every moment archived
//! built again exactly, through checkpoints, the log starting over, a VACUUM, a schema change, a
//! relaunch, a crash and a write the archive didn't see.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicI64, Ordering};

use chrono::{TimeZone as _, Utc};
use rusqlite::Connection;

use super::archive::Archive;
use super::archiver::Archiver;
use super::wal::Wal;
use super::*;

/// A clock that starts at `start` (ms) and goes on a millisecond each time it's read; `set` and
/// `advance` move it.
#[derive(Clone)]
struct TestClock(Arc<AtomicI64>);

impl TestClock {
    fn new(start: i64) -> Self {
        Self(Arc::new(AtomicI64::new(start)))
    }

    fn clock(&self) -> Clock {
        let ms = self.0.clone();
        Arc::new(move || {
            let now = ms.fetch_add(1, Ordering::SeqCst);
            Utc.timestamp_millis_opt(now).unwrap()
        })
    }

    fn now(&self) -> i64 {
        self.0.load(Ordering::SeqCst)
    }

    fn advance(&self, ms: i64) {
        self.0.fetch_add(ms, Ordering::SeqCst);
    }

    fn set(&self, ms: i64) {
        self.0.store(ms, Ordering::SeqCst);
    }
}

const START: i64 = 1_765_000_000_000;

fn small() -> Thresholds {
    Thresholds {
        checkpoint_frames: 20,
        segment_ms: 0,
    }
}

fn database(dir: &Path) -> (PathBuf, Connection) {
    let path = dir.join("mail.sqlite");
    let connection = crate::store::connect(&path).unwrap();
    connection
        .execute_batch("CREATE TABLE t (id INTEGER PRIMARY KEY, v TEXT NOT NULL);")
        .unwrap();
    (path, connection)
}

fn archiver(path: &Path, clock: &TestClock, thresholds: Thresholds) -> Archiver {
    let lock = Archive::of(path).lock().unwrap().expect("the lock");
    Archiver::open(path, lock, clock.clock(), thresholds, None).unwrap()
}

/// What's in the database: its schema and every row of `t`, in order.
fn digest(path: &Path) -> String {
    digest_on(&Connection::open(path).unwrap())
}

fn digest_on(connection: &Connection) -> String {
    let schema: String = connection
        .query_row(
            "SELECT group_concat(sql, ';') FROM (SELECT sql FROM sqlite_schema ORDER BY name)",
            [],
            |row| row.get(0),
        )
        .unwrap();
    let mut statement = connection.prepare("SELECT * FROM t ORDER BY id").unwrap();
    let columns = statement.column_count();
    let rows: Vec<String> = statement
        .query_map([], |row| {
            (0..columns)
                .map(|column| row.get::<_, rusqlite::types::Value>(column))
                .map(|value| value.map(|value| format!("{value:?}")))
                .collect::<rusqlite::Result<Vec<_>>>()
                .map(|values| values.join("|"))
        })
        .unwrap()
        .map(Result::unwrap)
        .collect();
    format!("{schema}\n{}", rows.join(","))
}

/// The digest of the database built as of `at`.
fn built(dir: &Path, database: &Path, at: i64) -> String {
    let out = dir.join(format!("built-{at}.sqlite"));
    restore::build(&Archive::of(database), at, &out).unwrap();
    let digest = digest(&out);
    std::fs::remove_file(&out).unwrap();
    digest
}

/// A little pseudo-random sequence, the same each run.
struct Steps(u64);

impl Steps {
    fn next(&mut self, below: u64) -> u64 {
        self.0 = self
            .0
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        (self.0 >> 33) % below
    }
}

/// A transaction of a few inserts, updates and deletes, some rows long enough to span pages.
fn change(connection: &Connection, steps: &mut Steps) {
    connection.execute_batch("BEGIN").unwrap();
    changes(connection, steps);
    connection.execute_batch("COMMIT").unwrap();
}

/// What `change` does, in a transaction already begun.
fn changes(connection: &Connection, steps: &mut Steps) {
    for _ in 0..=steps.next(4) {
        let id = steps.next(400) as i64;
        match steps.next(3) {
            0 => {
                let len = if steps.next(5) == 0 { 9000 } else { 40 };
                let text = format!("{id}-{}", "x".repeat(len + steps.next(50) as usize));
                connection
                    .execute(
                        "INSERT OR REPLACE INTO t (id, v) VALUES (?1, ?2)",
                        rusqlite::params![id, text],
                    )
                    .unwrap();
            }
            1 => {
                connection
                    .execute("UPDATE t SET v = v || 'u' WHERE id = ?1", [id])
                    .unwrap();
            }
            _ => {
                connection
                    .execute("DELETE FROM t WHERE id >= ?1 AND id < ?1 + 3", [id])
                    .unwrap();
            }
        }
    }
}

#[test]
fn reads_the_log_as_sqlite_wrote_it() {
    let dir = tempfile::tempdir().unwrap();
    let _archiving = Archiving::new();
    let (path, connection) = database(dir.path());
    for n in 0..5 {
        connection
            .execute("INSERT INTO t (v) VALUES (?1)", [format!("row {n}")])
            .unwrap();
    }
    let wal = Wal::open(&path).unwrap().expect("a log");
    assert_eq!(wal.header.page_size, 4096);
    let commits = wal.commits_after(&wal.header.start()).unwrap();
    // The table made, and five rows: six transactions.
    assert_eq!(commits.len(), 6);
    let pages: u32 = connection
        .pragma_query_value(None, "page_count", |row| row.get(0))
        .unwrap();
    assert_eq!(commits.last().unwrap().pages, pages);
    assert!(wal.has(&commits[2].end).unwrap());
    let mut torn = commits[2].end;
    torn.checksum.0 ^= 1;
    assert!(!wal.has(&torn).unwrap());
    // SQLite counts the same frames.
    let (_, log, _): (i64, i64, i64) = connection
        .query_row("PRAGMA wal_checkpoint(PASSIVE)", [], |row| {
            Ok((row.get(0)?, row.get(1)?, row.get(2)?))
        })
        .unwrap();
    assert_eq!(i64::from(commits.last().unwrap().end.frame), log);
}

#[test]
fn builds_every_moment_again() {
    let dir = tempfile::tempdir().unwrap();
    let _archiving = Archiving::new();
    let (path, a) = database(dir.path());
    let b = crate::store::connect(&path).unwrap();
    let clock = TestClock::new(START);
    let mut archiver = archiver(&path, &clock, small());
    let mut steps = Steps(7);
    let mut moments = Vec::new();
    for step in 0..400 {
        let connection = if steps.next(2) == 0 { &a } else { &b };
        change(connection, &mut steps);
        if step == 150 {
            a.execute_batch("VACUUM").unwrap();
        }
        if step == 250 {
            b.execute_batch("ALTER TABLE t ADD COLUMN w TEXT; UPDATE t SET w = 'w' WHERE id < 50")
                .unwrap();
        }
        if steps.next(3) == 0 {
            clock.advance(10);
            archiver.pass().unwrap();
            moments.push((clock.now(), digest(&path)));
            clock.advance(10);
        }
    }
    archiver.flush().unwrap();
    moments.push((clock.now(), digest(&path)));
    assert_eq!(Archive::of(&path).generations().unwrap().len(), 1);
    assert!(
        Archive::of(&path).generations().unwrap()[0]
            .checkpoint()
            .unwrap()
            .is_some(),
        "the log was checkpointed"
    );
    for (at, expected) in &moments {
        assert_eq!(&built(dir.path(), &path, *at), expected, "as of {at}");
    }
}

/// The archiver never holds writers back for long: a writer that gives up after 50 ms commits
/// all along while it takes a base of a 30 MB log and checkpoints a vacuum's, and every moment
/// archived is one the writer committed.
#[test]
fn writers_go_on_while_it_takes_a_base_and_checkpoints() {
    let dir = tempfile::tempdir().unwrap();
    let _archiving = Archiving::new();
    let (path, writer) = database(dir.path());
    writer
        .execute_batch(
            "CREATE TABLE seq (k INTEGER NOT NULL); INSERT INTO seq VALUES (0);
             CREATE TABLE big (b BLOB);
             WITH RECURSIVE n(i) AS (SELECT 1 UNION ALL SELECT i + 1 FROM n WHERE i < 30)
               INSERT INTO big SELECT zeroblob(1048576) FROM n;",
        )
        .unwrap();
    assert!(Wal::open(&path).unwrap().unwrap().len().unwrap() > 30 << 20);
    let clock = TestClock::new(START);
    let done = Arc::new(std::sync::atomic::AtomicBool::new(false));
    let archiving = {
        let (path, clock, done) = (path.clone(), clock.clone(), done.clone());
        std::thread::spawn(move || -> Result<()> {
            let mut archiver = archiver(&path, &clock, small());
            while !done.load(Ordering::SeqCst) {
                archiver.pass()?;
                std::thread::sleep(std::time::Duration::from_millis(2));
            }
            archiver.flush()?;
            Ok(())
        })
    };
    writer
        .busy_timeout(std::time::Duration::from_millis(50))
        .unwrap();
    let mut steps = Steps(13);
    // What `t` held after each commit, by `seq`'s number.
    let mut committed = vec![digest_on(&writer)];
    for k in 1..=300 {
        writer.execute_batch("BEGIN").unwrap();
        writer.execute("UPDATE seq SET k = ?1", [k]).unwrap();
        changes(&writer, &mut steps);
        writer.execute_batch("COMMIT").unwrap();
        committed.push(digest_on(&writer));
        if k == 150 {
            writer.execute_batch("VACUUM").unwrap();
        }
        std::thread::sleep(std::time::Duration::from_millis(1));
    }
    done.store(true, Ordering::SeqCst);
    archiving.join().unwrap().unwrap();

    let archive = Archive::of(&path);
    assert_eq!(archive.generations().unwrap().len(), 1);
    let end = archive.generations().unwrap()[0]
        .end()
        .unwrap()
        .unwrap()
        .time;
    let mut seen = Vec::new();
    for at in (0..=12).map(|n| START + (end - START) * n / 12) {
        let out = dir.path().join(format!("built-{at}.sqlite"));
        restore::build(&archive, at, &out).unwrap();
        let built = Connection::open(&out).unwrap();
        let k: usize = built
            .query_row("SELECT k FROM seq", [], |row| row.get(0))
            .unwrap();
        assert_eq!(digest_on(&built), committed[k], "as of {at}, commit {k}");
        drop(built);
        std::fs::remove_file(&out).unwrap();
        seen.push(k);
    }
    assert_eq!(seen.last(), Some(&300), "all of it archived");
    assert!(seen.is_sorted(), "{seen:?}");
}

#[test]
fn goes_on_after_a_relaunch_a_crash_and_not_after_a_write_unseen() {
    let dir = tempfile::tempdir().unwrap();
    let archiving = Archiving::new();
    let (path, connection) = database(dir.path());
    let clock = TestClock::new(START);
    let mut steps = Steps(11);
    let mut moments = Vec::new();

    let mut archiver = archiver(&path, &clock, small());
    for _ in 0..30 {
        change(&connection, &mut steps);
        archiver.pass().unwrap();
    }
    moments.push((clock.now(), digest(&path)));
    // Quit and launched again: the same generation goes on.
    archiver.flush().unwrap();
    drop(archiver);
    clock.advance(1000);
    let mut archiver = archiver_again(&path, &clock);
    for _ in 0..30 {
        change(&connection, &mut steps);
        archiver.pass().unwrap();
    }
    moments.push((clock.now(), digest(&path)));
    let generations = || Archive::of(&path).generations().unwrap().len();
    assert_eq!(generations(), 1, "a relaunch goes on");

    // A crash: commits not archived yet, still in the log, archived at the next launch.
    for _ in 0..5 {
        change(&connection, &mut steps);
    }
    drop(archiver);
    clock.advance(1000);
    // Timed as the log was last written: by the test's clock, which isn't the Mac's.
    let left_over = left_over(&path).unwrap().map(|left| archiver::LeftOver {
        time: clock.now() - 500,
        ..left
    });
    let lock = Archive::of(&path).lock().unwrap().unwrap();
    let mut archiver = Archiver::open(&path, lock, clock.clock(), small(), left_over).unwrap();
    archiver.pass().unwrap();
    moments.push((clock.now(), digest(&path)));
    assert_eq!(generations(), 1, "after a crash it goes on");

    // Written and checkpointed while no Wavelope watched: a new generation.
    archiver.flush().unwrap();
    drop(archiver);
    drop(archiving);
    {
        let plain = Connection::open(&path).unwrap();
        plain
            .execute("INSERT INTO t (v) VALUES ('unseen')", [])
            .unwrap();
        plain
            .query_row("PRAGMA wal_checkpoint(TRUNCATE)", [], |_| Ok(()))
            .unwrap();
    }
    let _archiving = Archiving::new();
    clock.advance(1000);
    // The log's empty: archived all the same, before anything else is written.
    let mut archiver = archiver_again(&path, &clock);
    archiver.flush().unwrap();
    assert_eq!(generations(), 2, "a write unseen starts a new generation");
    moments.push((clock.now(), digest(&path)));
    clock.advance(1000);
    change(&connection, &mut steps);
    archiver.pass().unwrap();
    moments.push((clock.now(), digest(&path)));
    assert_eq!(generations(), 2, "which goes on");
    for (at, expected) in &moments {
        assert_eq!(&built(dir.path(), &path, *at), expected, "as of {at}");
    }
}

fn archiver_again(path: &Path, clock: &TestClock) -> Archiver {
    archiver(path, clock, small())
}

#[test]
fn keeps_thirty_days() {
    let dir = tempfile::tempdir().unwrap();
    let _archiving = Archiving::new();
    let (path, connection) = database(dir.path());
    let day = chrono::Duration::days(1).num_milliseconds();
    let clock = TestClock::new(START);
    let mut archiver = archiver(&path, &clock, small());
    let mut steps = Steps(3);
    let mut moments = Vec::new();
    // A few changes a day for 45 days, each archived on its own.
    for d in 0..45 {
        clock.set(START + d * day);
        for _ in 0..4 {
            change(&connection, &mut steps);
            archiver.pass().unwrap();
            moments.push((clock.now(), digest(&path)));
            clock.advance(60_000);
        }
    }
    archiver.flush().unwrap();
    let archive = Archive::of(&path);
    let generation = archive.generations().unwrap().pop().unwrap();
    let segments = generation.segments().unwrap().len();
    let now = Utc.timestamp_millis_opt(START + 45 * day).unwrap();
    let report = maintain::maintain(&archive, now).unwrap();
    assert_eq!(report.rolled, 1);
    assert!(
        report.merged > 30,
        "each past day's segments merged: {report:?}"
    );
    assert!(generation.segments().unwrap().len() < segments / 2);
    let horizon = START + 15 * day;
    let oldest = report.oldest.unwrap();
    assert!(
        oldest <= horizon && oldest > horizon - day,
        "the base at the horizon"
    );
    for (at, expected) in moments.iter().filter(|(at, _)| *at >= horizon) {
        assert_eq!(&built(dir.path(), &path, *at), expected, "as of {at}");
    }
    let out = dir.path().join("too-early.sqlite");
    let early = restore::build(&archive, START + 10 * day, &out).unwrap_err();
    assert!(early.to_string().contains("goes back to"), "{early}");
    // Again the same day: nothing more to do.
    let again = maintain::maintain(&archive, now).unwrap();
    assert_eq!((again.rolled, again.merged, again.removed), (0, 0, 0));
}

/// A database of Wavelope's, its queue and ids as a restore finds them.
fn queue(path: &Path) -> Vec<i64> {
    let connection = Connection::open(path).unwrap();
    connection
        .prepare("SELECT id FROM pending_changes ORDER BY id")
        .unwrap()
        .query_map([], |row| row.get(0))
        .unwrap()
        .map(Result::unwrap)
        .collect()
}

fn sequence(path: &Path, table: &str) -> i64 {
    Connection::open(path)
        .unwrap()
        .query_row(
            "SELECT seq FROM sqlite_sequence WHERE name = ?1",
            [table],
            |row| row.get(0),
        )
        .unwrap()
}

#[test]
fn restores_in_place_without_sending_twice_and_undoes() {
    let dir = tempfile::tempdir().unwrap();
    let _archiving = Archiving::new();
    let path = dir.path().join("mail.sqlite");
    drop(crate::store::Store::open(&path).unwrap());
    let connection = crate::store::connect(&path).unwrap();
    let queue_change = |change: &str| {
        connection
            .execute(
                "INSERT INTO pending_changes (email_id, change, created_at) VALUES (1, ?1, 'now')",
                [change],
            )
            .unwrap();
    };
    let clock = TestClock::new(START);
    let mut archiver = archiver(&path, &clock, Thresholds::default());
    queue_change("mailbox=archive");
    queue_change("seen=1");
    archiver.flush().unwrap();
    let restore_point = clock.now();
    clock.advance(60_000);
    // After it: the first change sent, another queued.
    connection
        .execute("DELETE FROM pending_changes WHERE id = 1", [])
        .unwrap();
    queue_change("mailbox=later");
    archiver.flush().unwrap();
    assert_eq!(queue(&path), [2, 3]);

    // Refused while Wavelope archives it.
    let at = Utc.timestamp_millis_opt(restore_point).unwrap();
    let refused = restore_to(&path, at, clock.clock()).unwrap_err();
    assert!(refused.to_string().contains("quit it first"), "{refused}");
    drop(archiver);

    clock.advance(60_000);
    let said = restore_to(&path, at, clock.clock()).unwrap();
    assert!(said.contains("To undo it: --restore-to"), "{said}");
    // The change sent since isn't queued again; the one queued since was made after.
    assert_eq!(queue(&path), [2]);
    // No id used twice.
    assert_eq!(sequence(&path, "pending_changes"), 3);
    connection
        .execute(
            "INSERT INTO pending_changes (email_id, change, created_at) VALUES (1, 'x', 'now')",
            [],
        )
        .unwrap();
    assert_eq!(queue(&path), [2, 4]);

    // Undone: back as it was before the restore.
    let undo = said
        .rsplit_once("--restore-to '")
        .unwrap()
        .1
        .trim_end_matches('\'');
    let undo = parse_time(undo).unwrap();
    restore_to(&path, undo, clock.clock()).unwrap();
    assert_eq!(queue(&path), [2, 3]);

    // Brought back, then sent: restored to before again, it's sent already, not queued again.
    connection
        .execute("DELETE FROM pending_changes WHERE id = 3", [])
        .unwrap();
    clock.advance(60_000);
    restore_to(&path, at, clock.clock()).unwrap();
    assert_eq!(queue(&path), [2]);
    assert_eq!(Archive::of(&path).generations().unwrap().len(), 1);
}

#[test]
fn writes_a_copy_that_never_syncs() {
    let dir = tempfile::tempdir().unwrap();
    let _archiving = Archiving::new();
    let path = dir.path().join("mail.sqlite");
    let store = crate::store::Store::open(&path).unwrap();
    store
        .set_sync_account(&crate::store::SyncAccount {
            server: "https://jmap.example.com".into(),
            username: "me@example.com".into(),
        })
        .unwrap();
    let connection = crate::store::connect(&path).unwrap();
    connection
        .execute(
            "INSERT INTO pending_changes (email_id, change, created_at) VALUES (1, 'seen=1', 'now')",
            [],
        )
        .unwrap();
    // A question an AI agent was being asked.
    mail_from(&store, "ivan@example.com");
    connection
        .execute(
            "INSERT INTO agent_questions (email_id, agent) SELECT max(id), 'claude' FROM emails",
            [],
        )
        .unwrap();
    assert_eq!(store.agent_questions().unwrap().len(), 1);
    drop(store);
    let clock = TestClock::new(START);
    let mut archiver = archiver(&path, &clock, Thresholds::default());
    archiver.flush().unwrap();
    let at = Utc.timestamp_millis_opt(clock.now()).unwrap();
    let into = dir.path().join("copy.sqlite");
    // While Wavelope runs, too.
    let said = restore_copy(&path, at, &into).unwrap();
    assert!(said.contains("never syncs"), "{said}");
    let copy = crate::store::Store::open(&into).unwrap();
    assert!(copy.sync_account().unwrap().is_none());
    assert_eq!(queue(&into), Vec::<i64>::new());
    assert_eq!(copy.agent_questions().unwrap(), []);
    assert!(restore_copy(&path, at, &into).is_err(), "not over a file");
}

#[test]
fn reads_times_as_given() {
    let local = |text: &str| parse_time(text).unwrap().with_timezone(&chrono::Local);
    assert_eq!(
        local("2026-12-17 14:30").format("%F %T%.3f").to_string(),
        "2026-12-17 14:30:00.000"
    );
    assert_eq!(
        local("2026-12-17T14:30:05").format("%F %T%.3f").to_string(),
        "2026-12-17 14:30:05.000"
    );
    assert_eq!(
        local("2026-12-17 14:30:05.250")
            .format("%F %T%.3f")
            .to_string(),
        "2026-12-17 14:30:05.250"
    );
    assert_eq!(
        parse_time("2026-12-17T14:30:00Z").unwrap(),
        Utc.with_ymd_and_hms(2026, 12, 17, 14, 30, 0).unwrap()
    );
    assert!(parse_time("yesterday").is_err());
}

/// Space made free in the database at `path`, as a lot of mail deleted at once leaves it:
/// `gone` MiB written and dropped, beside `kept` MiB that stay, in rows of `blob` bytes. SQLite
/// writes new rows into what's free first.
fn free_space(path: &Path, kept: u64, gone: u64, blob: u64) {
    let connection = crate::store::connect(path).unwrap();
    let rows = |mib: u64| (mib << 20) / blob;
    connection
        .execute_batch(&format!(
            "CREATE TABLE IF NOT EXISTS kept (b BLOB);
             CREATE TABLE gone (b BLOB);
             WITH RECURSIVE n(i) AS (SELECT 1 UNION ALL SELECT i + 1 FROM n WHERE i < {})
               INSERT INTO kept SELECT zeroblob({blob}) FROM n WHERE {kept} > 0;
             WITH RECURSIVE n(i) AS (SELECT 1 UNION ALL SELECT i + 1 FROM n WHERE i < {})
               INSERT INTO gone SELECT zeroblob({blob}) FROM n;
             DROP TABLE gone;",
            rows(kept).max(1),
            rows(gone),
        ))
        .unwrap();
}

#[test]
fn a_vacuum_is_due_once_a_lot_is_free_and_not_while_mail_comes_in() {
    let mib = |n: u64| n << 20;
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("mail.sqlite");
    let store = crate::store::Store::open(&path).unwrap();
    assert_eq!(vacuum_due(&store).unwrap(), None, "a new database");

    // Most of it free, but less than 64 MiB.
    free_space(&path, 10, 60, 1 << 20);
    assert_eq!(vacuum_due(&store).unwrap(), None, "less than 64 MiB");
    // 70 MiB more written (the 60 free first) and deleted: 70 MiB free of 80.
    free_space(&path, 0, 70, 1 << 20);
    let due = vacuum_due(&store).unwrap().expect("due");
    assert!(due.free > mib(70) && due.free < mib(71), "{due:?}");
    assert!(due.size > mib(80) && due.size < mib(82), "{due:?}");

    // An account's mail still coming in, which would fill it again: not yet.
    let account = crate::store::SyncAccount::new("https://jmap.example.com", "me@example.com");
    store.set_sync_account(&account).unwrap();
    assert_eq!(vacuum_due(&store).unwrap(), None, "nothing brought in yet");
    let coming = r#"{"pass":"all","position":2000,"total":9000}"#;
    store.set_sync_value("backfill", coming).unwrap();
    assert_eq!(vacuum_due(&store).unwrap(), None, "bringing it in");
    let done = r#"{"pass":"check","position":9000,"total":9000,"done":true}"#;
    store.set_sync_value("backfill", done).unwrap();
    assert_eq!(vacuum_due(&store).unwrap(), Some(due), "all of it here");

    // 300 MiB more kept (the 70 free first), then 70 MiB free again: of 380, not worth it.
    free_space(&path, 300, 70, 1 << 20);
    let (pages, free, page_size) = store.free_pages().unwrap();
    assert!(free * page_size > mib(70), "{free} free");
    assert!(pages * page_size > mib(380), "{pages} pages");
    assert_eq!(vacuum_due(&store).unwrap(), None, "a small share of it");
}

#[test]
fn a_vacuum_interrupted_as_it_runs_changes_nothing_and_is_due_again() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("mail.sqlite");
    let store = crate::store::Store::open(&path).unwrap();
    // In rows of a kilobyte: many, each a step of the VACUUM's copying it.
    free_space(&path, 16, 80, 1000);
    let due = vacuum_due(&store).unwrap().expect("due");

    let connection = crate::store::connect(&path).unwrap();
    let interrupt = connection.get_interrupt_handle();
    let (running, began) = std::sync::mpsc::channel();
    // Every so many of its steps: it's running, and slowly enough to be interrupted then.
    connection.progress_handler(
        100,
        Some(move || {
            running.send(()).ok();
            std::thread::sleep(std::time::Duration::from_micros(200));
            false
        }),
    );
    let checked = path.clone();
    let interrupting = std::thread::spawn(move || {
        began.recv().unwrap();
        // The archiver leaves the log alone meanwhile.
        assert!(vacuuming(&checked));
        interrupt.interrupt();
    });
    let error = vacuum(&connection, &path).unwrap_err();
    interrupting.join().unwrap();
    let code = error.downcast_ref::<rusqlite::Error>();
    assert_eq!(
        code.and_then(rusqlite::Error::sqlite_error_code),
        Some(rusqlite::ErrorCode::OperationInterrupted),
        "{error:#}"
    );
    assert!(!vacuuming(&path));
    assert_eq!(vacuum_due(&store).unwrap(), Some(due), "nothing changed");

    // Let be, it's done: nothing free.
    connection.progress_handler(0, None::<fn() -> bool>);
    let after = vacuum(&connection, &path).unwrap();
    assert!(after <= due.size - due.free && after > 16 << 20, "{after}");
    assert_eq!(vacuum_due(&store).unwrap(), None);
    assert_eq!(store.free_pages().unwrap().1, 0);
}

/// A message come in to `store` from `from`: their contact.
fn mail_from(store: &crate::store::Store, from: &str) -> crate::store::ContactId {
    use crate::store::{Incoming, Mailbox};
    store
        .insert_incoming(&Incoming {
            mailbox: Mailbox::Inbox,
            seen: false,
            from: crate::address::Address::new("", from),
            reply_to: "",
            to: "me@example.com",
            cc: "",
            subject: "Hello",
            text: "Hi.",
            html: "",
            format: crate::rich::TextFormat::default(),
            remote_images: 0,
            received_at: Utc::now(),
            jmap_id: None,
            bcc: "",
            message_id: None,
            references: "",
            thread: None,
        })
        .unwrap();
    store.contact_of(from).unwrap().unwrap()
}

/// The same, approved.
fn approved(store: &crate::store::Store, from: &str) -> crate::store::ContactId {
    let contact = mail_from(store, from);
    store.set_sender_approved(contact, true).unwrap();
    contact
}

/// `store`'s records written as the server takes them, each one's message named for its revision:
/// how many.
fn write_records(store: &crate::store::Store) -> usize {
    let database = store.database_id().unwrap();
    let writes = store.records_to_write(&database, Utc::now()).unwrap();
    for write in &writes {
        let id = format!("{}-{}", write.row.uid, write.file.revision);
        store.record_written(write, &id, None).unwrap();
    }
    writes.len()
}

/// `store`'s cards written as the server takes them, each named for its contact.
fn write_cards(store: &crate::store::Store) {
    let plan = store.cards_to_write().unwrap();
    for write in &plan.write {
        let id = write
            .card
            .clone()
            .unwrap_or(format!("card-{}", write.contact.0));
        store.card_written(write, &id, None).unwrap();
    }
    for id in &plan.destroy {
        store.card_destroyed(id).unwrap();
    }
    if let Some(group) = &plan.group {
        store.group_written("news", &group.members).unwrap();
    }
}

/// The database at `path` as it is, copied to `then`: what a restore builds.
fn copy_of(path: &Path, then: &Path) {
    let connection = Connection::open(path).unwrap();
    let then = then.to_str().unwrap();
    connection.execute("VACUUM INTO ?1", [then]).unwrap();
}

#[test]
fn a_restore_writes_the_records_as_they_were_then_after_the_servers() {
    use crate::store::records::RecordKind;
    use crate::store::{ContactEdit, Store};

    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("mail.sqlite");
    let store = Store::open(&path).unwrap();
    let jana = mail_from(&store, "jana@example.com");
    let ivan = mail_from(&store, "ivan@example.com");
    store.set_sender_approved(ivan, true).unwrap();
    write_records(&store);
    let ivan_uid = store.record_of(ivan).unwrap().unwrap().uid;
    let then = dir.path().join("then.sqlite");
    copy_of(&path, &then);

    // Since: Jana approved, Ivan's company, Otto a new contact, all on the server.
    store.set_sender_approved(jana, true).unwrap();
    store
        .save_contact(&ContactEdit {
            id: Some(ivan),
            name: "Ivan".into(),
            company: "Acme".into(),
            addresses: vec!["ivan@example.com".into()],
            ..ContactEdit::default()
        })
        .unwrap();
    let otto = mail_from(&store, "otto@example.com");
    store.set_sender_approved(otto, true).unwrap();
    assert_eq!(write_records(&store), 3);
    let jana_uid = store.record_of(jana).unwrap().unwrap().uid;
    let otto_uid = store.record_of(otto).unwrap().unwrap().uid;
    drop(store);

    restore::reconcile(&then, &path, &Archive::of(&path), 0).unwrap();
    let restored = Store::open(&then).unwrap();
    let database = restored.database_id().unwrap();
    let writes = restored.records_to_write(&database, Utc::now()).unwrap();
    let written = |uid: &str| {
        (writes.iter())
            .find(|write| write.row.uid == uid)
            .unwrap_or_else(|| panic!("{uid} written"))
    };
    // Each the revision after the server's, replacing it.
    let ivan_write = written(&ivan_uid);
    assert_eq!(ivan_write.file.revision, 3);
    assert_eq!(
        ivan_write.row.jmap_id.as_deref(),
        Some(&*format!("{ivan_uid}-2"))
    );
    assert_eq!(ivan_write.file.fields["company"], "");
    // Jana's is hers again, as a new sender.
    let jana_write = written(&jana_uid);
    assert_eq!(jana_write.file.revision, 2);
    assert_eq!(jana_write.file.kind, "contact");
    assert_eq!(jana_write.file.fields["approved"], false);
    assert_eq!(restored.record_of(jana).unwrap().unwrap().uid, jana_uid);
    // Otto wasn't anyone then: a tombstone.
    let otto_write = written(&otto_uid);
    assert_eq!(otto_write.file.kind, "tombstone");
    assert_eq!(otto_write.file.revision, 2);
    assert_eq!(
        restored.record_row(&otto_uid).unwrap().unwrap().kind,
        RecordKind::Tombstone
    );
    // The rest is as the server has it.
    assert_eq!(
        writes.len(),
        3,
        "{:?}",
        writes.iter().map(|w| &w.row.uid).collect::<Vec<_>>()
    );
}

#[test]
fn a_restore_keeps_the_address_book_as_it_is_and_writes_the_cards_as_they_were_then() {
    use crate::store::Store;

    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("mail.sqlite");
    let store = Store::open(&path).unwrap();
    let ivan = approved(&store, "ivan@example.com");
    write_records(&store);
    write_cards(&store);
    store.set_sync_value("card_state", "then").unwrap();
    let then = dir.path().join("then.sqlite");
    copy_of(&path, &then);

    // Since: Ivan taken back to New senders (his card deleted), Otto approved (a card made).
    store.set_sender_approved(ivan, false).unwrap();
    let otto = approved(&store, "otto@example.com");
    write_records(&store);
    write_cards(&store);
    let rows = store.card_rows().unwrap();
    assert!(!rows.iter().any(|row| row.id == format!("card-{}", ivan.0)));
    let otto_card = format!("card-{}", otto.0);
    assert!(rows.iter().any(|row| row.id == otto_card));
    store.set_sync_value("card_state", "now").unwrap();
    drop(store);

    restore::reconcile(&then, &path, &Archive::of(&path), 0).unwrap();
    let restored = Store::open(&then).unwrap();
    // Read on from where the address book is now, not then: Ivan's card deleted since isn't
    // one deleted elsewhere, which would send him back to New senders.
    assert_eq!(
        restored.sync_value("card_state").unwrap().as_deref(),
        Some("now")
    );
    assert!(restored.contact(ivan).unwrap().unwrap().approved);
    // Otto's card is Wavelope's, of no one here: deleted. Ivan's made again, his record's uid.
    let plan = restored.cards_to_write().unwrap();
    assert_eq!(plan.destroy, vec![otto_card.clone()]);
    let ivan_write = (plan.write.iter())
        .find(|write| write.contact == ivan)
        .expect("Ivan's card made again");
    assert_eq!(ivan_write.card, None);
    assert_eq!(
        ivan_write.uid,
        restored.record_of(ivan).unwrap().unwrap().uid
    );
    // Read before it's deleted, it's Wavelope's still, and approves no one.
    let otto_row = (restored.card_rows().unwrap().into_iter())
        .find(|row| row.id == otto_card)
        .unwrap();
    let card = crate::store::cards::ServerCard {
        id: otto_card.clone(),
        uid: otto_row.uid.clone(),
        emails: vec!["otto@example.com".into()],
        ..Default::default()
    };
    restored.card_seen(&card, None).unwrap();
    assert!(restored.contact_of("otto@example.com").unwrap().is_none());
    assert_eq!(restored.cards_to_write().unwrap().destroy, vec![otto_card]);
}

/// Another account connected since: what its server has of its records and cards is nothing to the
/// account restored, whose own would be deleted by the other's ids.
#[test]
fn a_restore_to_another_account_leaves_it_what_it_knew_of_its_own() {
    use crate::store::{Store, SyncAccount};

    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("mail.sqlite");
    let store = Store::open(&path).unwrap();
    let connected = |name: &str| {
        let account = SyncAccount::new("https://jmap.example.com", name);
        store.replace_account(&account).unwrap();
        store.set_sync_value("account", name).unwrap();
    };
    let written = |from: &str, state: &str| {
        approved(&store, from);
        write_records(&store);
        write_cards(&store);
        store.set_sync_value("card_state", state).unwrap();
    };
    connected("me@example.com");
    written("ivan@example.com", "10");
    let cards = store.card_rows().unwrap();
    let then = dir.path().join("then.sqlite");
    copy_of(&path, &then);
    connected("other@example.com");
    written("otto@example.com", "12");
    assert_ne!(store.card_rows().unwrap(), cards);
    drop(store);

    restore::reconcile(&then, &path, &Archive::of(&path), 0).unwrap();
    let restored = Store::open(&then).unwrap();
    assert_eq!(
        restored.sync_value("card_state").unwrap().as_deref(),
        Some("10")
    );
    assert_eq!(restored.card_rows().unwrap(), cards);
    let plan = restored.cards_to_write().unwrap();
    assert!(plan.is_empty(), "{plan:?}");
    assert_eq!(write_records(&restored), 0, "as its server has them");
}

/// A row in `t` that says `v`.
fn insert(connection: &Connection, v: &str) {
    (connection.execute("INSERT INTO t (v) VALUES (?1)", [v])).unwrap();
}

/// The archive's file at `path` as nothing that can be read.
fn damage(path: &Path) {
    std::fs::write(path, b"not one of the archive's").unwrap();
}

#[test]
fn a_damaged_archive_starts_a_new_generation_and_the_rest_can_be_restored() {
    let dir = tempfile::tempdir().unwrap();
    let _archiving = Archiving::new();
    let (path, connection) = database(dir.path());
    let archive = Archive::of(&path);
    let clock = TestClock::new(START);
    let mut moments = Vec::new();
    let mut archiver = archiver(&path, &clock, small());
    for v in ["one", "two", "three"] {
        insert(&connection, v);
        archiver.pass().unwrap();
        moments.push((clock.now(), digest(&path)));
        clock.advance(5000);
    }
    drop(archiver);

    // Its newest segment can't be read: up to the last commit before it, the generation can be
    // restored to still.
    let first = archive.generations().unwrap().pop().unwrap();
    let before = &first.segments().unwrap()[0].path;
    moments[1].0 = archive::read_segment_header(before).unwrap().last_time;
    damage(&first.segments().unwrap().last().unwrap().path);
    let mut archiver = archiver_again(&path, &clock);
    archiver.flush().unwrap();
    assert_eq!(archive.generations().unwrap().len(), 2, "a new one goes on");
    let second = clock.now();
    moments.push((second, digest(&path)));
    for (at, expected) in [&moments[0], &moments[1], &moments[3]] {
        assert_eq!(&built(dir.path(), &path, *at), expected, "as of {at}");
    }
    let out = dir.path().join("lost.sqlite");
    let error = restore::build(&archive, moments[2].0, &out).unwrap_err();
    let error = format!("{error:#}");
    assert!(error.contains("can't be read after"), "{error}");

    // The second can't be read at all, and a third goes on.
    drop(archiver);
    let base = archive.generations().unwrap()[1].bases().unwrap().remove(0);
    damage(&base.path);
    clock.advance(5000);
    let mut archiver = archiver_again(&path, &clock);
    archiver.flush().unwrap();
    assert_eq!(archive.generations().unwrap().len(), 3);
    moments.push((clock.now(), digest(&path)));
    for (at, expected) in [&moments[0], &moments[1], &moments[4]] {
        assert_eq!(&built(dir.path(), &path, *at), expected, "as of {at}");
    }
    let lost = restore::build(&archive, second, &dir.path().join("lost-too.sqlite")).unwrap_err();
    assert!(lost.to_string().contains("can't be read"), "{lost}");
    let points = restore_points(&path).unwrap();
    assert!(points.contains("can be restored to any moment"), "{points}");
    assert!(points.contains("can't be read"), "{points}");
    // Kept to its thirty days, it's left there.
    let now = Utc.timestamp_millis_opt(clock.now()).unwrap();
    let report = maintain::maintain(&archive, now).unwrap();
    assert_eq!(report.removed, 0);
    assert_eq!(archive.generations().unwrap().len(), 3);
}

/// Stops `running` on a thread of its own: whether everything was archived, or none if it hasn't
/// ended within a while.
fn stopped(running: Running) -> Option<bool> {
    let (done, wait) = std::sync::mpsc::channel();
    std::thread::spawn(move || done.send(running.stop()));
    wait.recv_timeout(std::time::Duration::from_secs(30)).ok()
}

#[test]
fn the_archiver_stops_with_everything_archived_or_never_having_started() {
    let dir = tempfile::tempdir().unwrap();
    let (path, connection) = database(dir.path());
    let prepared = prepare_within(&path, Duration::ZERO).unwrap().unwrap();
    let running = spawn(prepared).unwrap();
    change(&connection, &mut Steps(19));
    assert_eq!(stopped(running), Some(true));
    let archive = Archive::of(&path);
    let at = Utc::now().timestamp_millis();
    assert_eq!(built(dir.path(), &path, at), digest(&path));
    assert!(archive.lock().unwrap().is_some(), "its lock let go");

    // No database to open: its thread has ended before it's asked to stop. The lock's held till
    // then all the same, as the app has the database.
    let gone = dir.path().join("gone.sqlite");
    let prepared = prepare_within(&gone, Duration::ZERO).unwrap().unwrap();
    let running = spawn(prepared).unwrap();
    while !running.thread.is_finished() {
        std::thread::sleep(Duration::from_millis(1));
    }
    assert!(Archive::of(&gone).lock().unwrap().is_none(), "held");
    assert_eq!(stopped(running), Some(false));
    assert!(Archive::of(&gone).lock().unwrap().is_some(), "let go");

    // One that panicked.
    let thread = std::thread::spawn(|| panic!("as the test has it"));
    let running = Running {
        stop: Arc::new(AtomicBool::new(false)),
        thread,
        _lock: tempfile::tempfile().unwrap(),
    };
    assert_eq!(stopped(running), Some(false));
}

#[test]
fn a_second_wavelope_is_refused_once_the_first_has_had_time_to_quit() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("mail.sqlite");
    let first = prepare_within(&path, Duration::ZERO).unwrap().unwrap();
    let second = prepare_within(&path, Duration::from_millis(100));
    let refused = second.err().expect("refused").to_string();
    assert!(refused.contains("has this database open"), "{refused}");
    assert!(!path.exists(), "before anything's written");
    // The first quitting as the second starts: waited for.
    let quitting = std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(100));
        drop(first);
    });
    assert!(
        prepare_within(&path, Duration::from_secs(30))
            .unwrap()
            .is_some()
    );
    quitting.join().unwrap();
}

#[test]
fn a_linked_database_is_archived_beside_the_file_itself() {
    let dir = tempfile::tempdir().unwrap();
    let real = dir.path().join("real");
    std::fs::create_dir(&real).unwrap();
    let (path, connection) = database(&real);
    let link = dir.path().join("link.sqlite");
    std::os::unix::fs::symlink(&path, &link).unwrap();
    let prepared = prepare_within(&link, Duration::ZERO).unwrap().unwrap();
    assert_eq!(prepared.database, path.canonicalize().unwrap());
    drop(prepared);
    change(&connection, &mut Steps(23));
    vacuum_now(&link).unwrap();
    let points = restore_points(&link).unwrap();
    assert!(points.contains("can be restored to any moment"), "{points}");
    assert!(real.join("Recovery").is_dir());
    let folders = std::fs::read_dir(dir.path()).unwrap().count();
    assert_eq!(folders, 2, "nothing beside the link");
}

#[test]
fn two_databases_in_a_folder_have_an_archive_each() {
    let of = |name: &str| Archive::of(&Path::new("/tmp/mail").join(name)).dir;
    assert_eq!(of("mail.sqlite"), Path::new("/tmp/mail/Recovery"));
    assert_eq!(
        of("copy.sqlite"),
        Path::new("/tmp/mail/copy.sqlite.Recovery")
    );

    let dir = tempfile::tempdir().unwrap();
    let _archiving = Archiving::new();
    let clock = TestClock::new(START);
    let paths = ["mail.sqlite", "copy.sqlite"].map(|name| {
        let path = dir.path().join(name);
        let connection = crate::store::connect(&path).unwrap();
        let sql = format!("CREATE TABLE t (id INTEGER PRIMARY KEY, v TEXT DEFAULT '{name}')");
        connection.execute_batch(&sql).unwrap();
        path
    });
    let mut archivers = paths.each_ref().map(|path| archiver(path, &clock, small()));
    for archiver in &mut archivers {
        archiver.flush().unwrap();
    }
    for path in &paths {
        assert_eq!(built(dir.path(), path, clock.now()), digest(path));
    }
}

#[test]
fn a_clock_set_back_holds_nothing_up() {
    let dir = tempfile::tempdir().unwrap();
    let _archiving = Archiving::new();
    let path = dir.path().join("mail.sqlite");
    drop(crate::store::Store::open(&path).unwrap());
    let connection = crate::store::connect(&path).unwrap();
    let set = |value: &str| {
        connection
            .execute(
                "INSERT OR REPLACE INTO settings (key, value) VALUES ('k', ?1)",
                [value],
            )
            .unwrap();
    };
    let value = || -> String {
        connection
            .query_row("SELECT value FROM settings WHERE key = 'k'", [], |row| {
                row.get(0)
            })
            .unwrap()
    };
    let clock = TestClock::new(START);
    let thresholds = Thresholds {
        segment_ms: 1000,
        ..Thresholds::default()
    };
    let mut archiver = archiver(&path, &clock, thresholds);
    set("one");
    archiver.flush().unwrap();
    let one = clock.now();
    clock.advance(5000);
    set("two");
    archiver.flush().unwrap();

    // An hour back: what's committed then is archived at once, after what was before.
    clock.set(START - 3_600_000);
    set("three");
    archiver.pass().unwrap();
    let archived = archiver.last().unwrap().1;
    assert_eq!(archived, 2, "not once the clock's caught up");
    drop(archiver);

    // Restored meanwhile, without waiting for the clock, and undone.
    let at = Utc.timestamp_millis_opt(one).unwrap();
    let said = restore_to(&path, at, clock.clock()).unwrap();
    assert_eq!(value(), "one");
    let undo = said.rsplit_once("--restore-to '").unwrap().1;
    let undo = undo.trim_end_matches('\'');
    assert!(DateTime::parse_from_rfc3339(undo).is_ok(), "{undo}");
    restore_to(&path, parse_time(undo).unwrap(), clock.clock()).unwrap();
    assert_eq!(value(), "three");

    // A generation started then is the newest all the same, by its name.
    let archive = Archive::of(&path);
    let before = archive.generations().unwrap().pop().unwrap();
    for _ in 0..12 {
        let at = Utc.timestamp_millis_opt(clock.now()).unwrap();
        let generation = archive.new_generation(at).unwrap();
        assert!(generation.order() > before.order(), "{}", generation.name);
        assert_eq!(archive.generations().unwrap().last(), Some(&generation));
    }
}

#[test]
fn a_command_times_what_was_left_in_the_log_by_when_it_was_written() {
    let dir = tempfile::tempdir().unwrap();
    let _archiving = Archiving::new();
    let (path, connection) = database(dir.path());
    take_over(&path, system_clock()).unwrap();
    insert(&connection, "left");
    let written = Utc::now().timestamp_millis();
    // Three hours later, on this clock.
    let later: Clock = Arc::new(|| Utc::now() + chrono::Duration::hours(3));
    let (archiver, _held) = take_over(&path, later).unwrap();
    let time = archiver.last().unwrap().2;
    assert!(
        (time - written).abs() < 60_000,
        "{time}, written at {written}"
    );
    drop(archiver);

    // Never later than now: the file's time may be off, or the clock.
    insert(&connection, "left too");
    let now = Utc::now() - chrono::Duration::hours(1);
    let (archiver, _held) = take_over(&path, Arc::new(move || now)).unwrap();
    assert_eq!(
        archiver.last().unwrap().2,
        time,
        "no later than the one before"
    );
}

#[test]
fn a_copy_leaves_the_files_there_and_is_mine_alone_to_read() {
    use std::os::unix::fs::PermissionsExt as _;
    let dir = tempfile::tempdir().unwrap();
    let _archiving = Archiving::new();
    let (path, _connection) = database(dir.path());
    let clock = TestClock::new(START);
    archiver(&path, &clock, small()).flush().unwrap();
    let into = dir.path().join("copy.sqlite");
    let theirs = dir.path().join("copy.sqlite.tmp");
    std::fs::write(&theirs, "someone's").unwrap();
    let at = Utc.timestamp_millis_opt(clock.now()).unwrap();
    restore_copy(&path, at, &into).unwrap();
    assert_eq!(std::fs::read_to_string(&theirs).unwrap(), "someone's");
    let mode = std::fs::metadata(&into).unwrap().permissions().mode();
    assert_eq!(mode & 0o777, 0o600);
    // Its own name taken by a link that leads nowhere: refused too.
    let link = dir.path().join("link.sqlite");
    std::os::unix::fs::symlink(dir.path().join("nowhere"), &link).unwrap();
    assert!(restore_copy(&path, at, &link).is_err());
}

#[test]
fn upkeep_clears_what_was_cut_short_and_goes_on_past_a_damaged_generation() {
    let dir = tempfile::tempdir().unwrap();
    let _archiving = Archiving::new();
    let (path, connection) = database(dir.path());
    let day = chrono::Duration::days(1).num_milliseconds();
    let clock = TestClock::new(START);
    let archive = Archive::of(&path);
    // Two generations of two segments each, on one day, the first's last damaged.
    for n in 0..2 {
        let mut archiver = archiver(&path, &clock, small());
        for v in ["base", "one", "two"] {
            clock.advance(1000);
            insert(&connection, v);
            archiver.pass().unwrap();
        }
        if n == 0 {
            let generation = archive.generations().unwrap().remove(0);
            damage(&generation.segments().unwrap()[1].path);
        }
    }
    let generations = archive.generations().unwrap();
    let [_, second] = &generations[..] else {
        panic!("{generations:?}");
    };
    // A merge of the second's cut short: its first segment is there still.
    let cut_short = second.segments().unwrap()[0].clone();
    let kept = std::fs::read(&cut_short.path).unwrap();
    let now = Utc.timestamp_millis_opt(START + 3 * day).unwrap();
    let report = maintain::maintain(&archive, now).unwrap();
    assert_eq!(
        report.merged, 1,
        "the second's, whatever the first's failed at"
    );
    std::fs::write(&cut_short.path, kept).unwrap();
    // A file the archiver has just renamed, listed and not there: nothing's held up by it.
    let renamed = archive::tmp_of(&second.segment_path(8, 9));
    std::os::unix::fs::symlink(dir.path().join("nowhere"), renamed).unwrap();
    // What a restore was building: one that may be going on, then one from hours ago.
    let building = archive.restoring();
    let journal = archive.dir.join("restoring.sqlite-journal");
    std::fs::write(&building, "").unwrap();
    std::fs::write(&journal, "").unwrap();
    maintain::maintain(&archive, now).unwrap();
    assert!(building.exists(), "just written");
    let long_ago = now - chrono::Duration::hours(2);
    let file = File::options().write(true).open(&building).unwrap();
    file.set_modified(long_ago.into()).unwrap();
    maintain::maintain(&archive, now).unwrap();
    assert!(!building.exists() && !journal.exists());
    assert!(!cut_short.path.exists(), "in the merged one");
    let expected = digest(&path);
    assert_eq!(built(dir.path(), &path, clock.now()), expected);
}

#[test]
fn a_file_of_the_archive_s_not_finished_leaves_nothing() {
    let dir = tempfile::tempdir().unwrap();
    let header = archive::BaseHeader {
        commit: 0,
        time: START,
        page_size: 4096,
        pages: 1,
        position: None,
    };
    let path = dir.path().join("base");
    // The disk full, say: it goes as what was writing it gives up.
    let mut writer = archive::Writer::base(path.clone(), &header).unwrap();
    writer.write(&[1; 4096]).unwrap();
    assert!(archive::tmp_of(&path).exists());
    drop(writer);
    assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 0);
    let mut writer = archive::Writer::base(path.clone(), &header).unwrap();
    writer.write(&[1; 4096]).unwrap();
    writer.finish().unwrap();
    assert!(path.exists() && !archive::tmp_of(&path).exists());
}

#[test]
fn an_archive_removed_while_it_s_kept_is_started_again() {
    let dir = tempfile::tempdir().unwrap();
    let _archiving = Archiving::new();
    let (path, connection) = database(dir.path());
    let archive = Archive::of(&path);
    let clock = TestClock::new(START);
    let mut archiver = archiver(&path, &clock, small());
    for removed in [&archive.dir, &archive.dir, &dir.path().join("nothing")] {
        insert(&connection, "one");
        archiver.pass().unwrap();
        std::fs::remove_dir_all(removed).ok();
        insert(&connection, "two");
        archiver.pass().unwrap();
        assert_eq!(archive.generations().unwrap().len(), 1);
        assert_eq!(built(dir.path(), &path, clock.now()), digest(&path));
    }
}

/// What a restore wrote is checked by the archive's own checksums, the last segment's too, though
/// it's needed only up to the moment restored to.
#[test]
fn a_segment_damaged_past_the_moment_restored_to_isn_t_gone_by() {
    let dir = tempfile::tempdir().unwrap();
    let _archiving = Archiving::new();
    let (path, connection) = database(dir.path());
    let archive = Archive::of(&path);
    let day = chrono::Duration::days(1).num_milliseconds();
    let clock = TestClock::new(START);
    let mut archiver = archiver(&path, &clock, small());
    archiver.flush().unwrap();
    for v in ["one", "two"] {
        clock.advance(1000);
        insert(&connection, v);
        archiver.pass().unwrap();
    }
    let at = clock.now() - 500;
    // Both in one segment, as the upkeep merges a day's.
    let now = Utc.timestamp_millis_opt(START + 3 * day).unwrap();
    assert_eq!(maintain::maintain(&archive, now).unwrap().merged, 1);
    let segment = archive.generations().unwrap()[0].segments().unwrap();
    let [segment] = &segment[..] else {
        panic!("{segment:?}");
    };
    let out = dir.path().join("out.sqlite");
    restore::build(&archive, at, &out).unwrap();
    let rows: i64 = Connection::open(&out)
        .unwrap()
        .query_row("SELECT count(*) FROM t", [], |row| row.get(0))
        .unwrap();
    assert_eq!(rows, 1, "the first alone");
    std::fs::remove_file(&out).unwrap();
    // Its checksum, as if something before it had changed.
    let mut bytes = std::fs::read(&segment.path).unwrap();
    let checksum = bytes.len() - 8;
    bytes[checksum] ^= 1;
    std::fs::write(&segment.path, bytes).unwrap();
    let error = restore::build(&archive, at, &out).unwrap_err();
    assert!(error.to_string().contains("is damaged"), "{error:#}");
}

#[test]
fn the_upkeep_is_due_a_day_after_by_the_clock() {
    let at = |hours: i64| Utc.timestamp_opt(1_765_000_000 + hours * 3600, 0).unwrap();
    assert!(upkeep_due(None, at(0)));
    assert!(!upkeep_due(Some(at(0)), at(23)));
    assert!(upkeep_due(Some(at(0)), at(24)));
    assert!(upkeep_due(Some(at(0)), at(-1)), "the clock set back");
}

/// The database another program is to open (`another_program_reads`).
const ANOTHER_PROGRAM: &str = "WAVELOPE_TEST_ANOTHER_PROGRAM";

/// How many rows of `t` another program sees, which opens the database at `path`, reads it and
/// closes it with SQLite as it comes: the last to close a database, by its locks, checkpoints the
/// log and deletes it. It's this test's own program, run for `the_other_program` alone.
fn another_program_reads(path: &Path) -> usize {
    let ran = std::process::Command::new(std::env::current_exe().unwrap())
        .args(["--exact", "recovery::tests::the_other_program"])
        .env(ANOTHER_PROGRAM, path)
        .output()
        .unwrap();
    assert!(ran.status.success(), "{ran:?}");
    let seen = path.with_extension("seen");
    let rows = std::fs::read_to_string(&seen).unwrap().parse().unwrap();
    std::fs::remove_file(&seen).unwrap();
    rows
}

/// What `another_program_reads` runs: nothing on its own.
#[test]
fn the_other_program() {
    let Some(path) = std::env::var_os(ANOTHER_PROGRAM).map(PathBuf::from) else {
        return;
    };
    let connection = Connection::open(&path).unwrap();
    let rows: usize = connection
        .query_row("SELECT count(*) FROM t", [], |row| row.get(0))
        .unwrap();
    connection.close().unwrap();
    std::fs::write(path.with_extension("seen"), rows.to_string()).unwrap();
}

/// A process's locks on a file go as it closes the file, wherever it does: with SQLite's gone,
/// another program would take itself for the last on the database, and delete the log the app
/// writes to.
#[test]
fn taking_a_base_leaves_sqlite_its_locks_on_the_database() {
    let dir = tempfile::tempdir().unwrap();
    let _archiving = Archiving::new();
    let (path, app) = database(dir.path());
    let clock = TestClock::new(START);
    let mut archiver = archiver(&path, &clock, small());
    archiver.flush().unwrap();
    insert(&app, "one");
    assert_eq!(another_program_reads(&path), 1);
    assert!(wal::path_of(&path).exists(), "the log's still there");
    insert(&app, "two");
    assert_eq!(
        another_program_reads(&path),
        2,
        "what the app commits after"
    );
    archiver.flush().unwrap();
    assert_eq!(Archive::of(&path).generations().unwrap().len(), 1);
    assert_eq!(built(dir.path(), &path, clock.now()), digest(&path));
}

/// Where a database can't be cloned (another file system than APFS), copied with the same care.
#[test]
fn a_database_that_can_t_be_cloned_is_copied_with_sqlite_s_locks_left_too() {
    let dir = tempfile::tempdir().unwrap();
    let _archiving = Archiving::new();
    let (path, app) = database(dir.path());
    insert(&app, "one");
    (app.query_row("PRAGMA wal_checkpoint(TRUNCATE)", [], |_| Ok(()))).unwrap();
    insert(&app, "two");
    let copies = ["first", "again"].map(|name| dir.path().join(name));
    for copy in &copies {
        archiver::copy_kept_open(&path, copy).unwrap();
        assert!(
            archiver::copy_kept_open(&path, copy).is_err(),
            "not over it"
        );
    }
    assert_eq!(another_program_reads(&path), 2);
    assert!(wal::path_of(&path).exists(), "the log's still there");
    // Read last: closing it is what drops the locks.
    let whole = std::fs::read(&path).unwrap();
    assert!(whole.len() >= 4096);
    assert!(
        copies
            .iter()
            .all(|copy| std::fs::read(copy).unwrap() == whole)
    );
}

/// A message written and sent offline, to `to`: its `send` queued.
fn sent_offline(store: &crate::store::Store, to: &str) -> crate::store::EmailId {
    let draft = crate::store::Draft {
        to: to.into(),
        cc: String::new(),
        bcc: String::new(),
        subject: "Plans".into(),
        body: "Yes".into(),
        rich: None,
        language: crate::spelling::Language::EnglishUs,
        in_reply_to: None,
    };
    let id = store.save_draft(None, &draft, Utc::now()).unwrap();
    store.send_draft(id, "", Utc::now()).unwrap();
    id
}

/// The messages whose sending is queued in the database at `path`, and how often each was tried.
fn sends(path: &Path) -> Vec<(i64, i64)> {
    let connection = Connection::open(path).unwrap();
    connection
        .prepare("SELECT email_id, attempts FROM pending_changes WHERE change = 'send' ORDER BY id")
        .unwrap()
        .query_map([], |row| Ok((row.get(0)?, row.get(1)?)))
        .unwrap()
        .map(Result::unwrap)
        .collect()
}

/// What waited to be sent at the moment restored to and isn't queued now was sent since, or left
/// the queue unsent: only that is queued again.
#[test]
fn a_restore_sends_what_never_went_and_nothing_that_did() {
    use crate::store::{Change, EmailId, Mailbox, Purge, Store, SyncAccount};

    let dir = tempfile::tempdir().unwrap();
    let _archiving = Archiving::new();
    let path = dir.path().join("mail.sqlite");
    let store = Store::open(&path).unwrap();
    let account = |name: &str| SyncAccount::new("https://jmap.example.com", name);
    store.set_sync_account(&account("me@example.com")).unwrap();
    let [sent, sent_and_gone, gone, tried] =
        ["a", "b", "c", "d"].map(|name| sent_offline(&store, &format!("{name}@example.com")));
    let clock = TestClock::new(START);
    let mut archiver = archiver(&path, &clock, Thresholds::default());
    let mut archive = || {
        archiver.flush().unwrap();
        clock.advance(60_000);
    };
    archive();
    let at = Utc.timestamp_millis_opt(clock.now()).unwrap();

    let pending = |id: EmailId, change: fn(&Change) -> bool| {
        (store.due_changes(Utc::now(), 100).unwrap().into_iter())
            .find(|pending| pending.email == id && change(&pending.change))
            .unwrap()
    };
    let is_send = |change: &Change| *change == Change::Send;
    // Two sent, as the sync has it once the server has.
    for id in [sent, sent_and_gone] {
        let send = pending(id, is_send);
        let jmap_id = format!("m{}", id.0).parse().unwrap();
        store
            .in_transaction(|store| {
                store.adopt_server_copy(id, &jmap_id, &["sent".into()], &["$seen".into()])?;
                store.acknowledge(send.id)
            })
            .unwrap();
        archive();
    }
    // One of them deleted for good since, on the server too; and one that never went.
    for id in [sent_and_gone, gone] {
        let thread = store.thread_of(id).unwrap().unwrap();
        let mut state = store.thread_state(thread).unwrap().unwrap();
        state.mailbox = Some(Mailbox::Trash);
        store.set_thread_state(thread, state).unwrap();
        store.destroy_trash(Purge::All).unwrap();
        archive();
    }
    let destroy = pending(sent_and_gone, |change| matches!(change, Change::Destroy(_)));
    store.acknowledge(destroy.id).unwrap();
    // One tried, its answer lost.
    store.tried(pending(tried, is_send).id).unwrap();
    archive();
    drop(archiver);

    let said = restore_to(&path, at, clock.clock()).unwrap();
    assert!(said.contains("1 message waiting to be sent"), "{said}");
    // Each looked for on the server before it's sent, as after any try.
    assert_eq!(sends(&path), [(gone.0, 1), (tried.0, 1)]);
    for id in [sent, sent_and_gone, gone, tried] {
        assert!(store.email(id).unwrap().is_some());
    }

    // Undone, and another account connected with two still to go.
    let undo = said.rsplit_once("--restore-to '").unwrap().1;
    let undo = parse_time(undo.trim_end_matches('\'')).unwrap();
    restore_to(&path, undo, clock.clock()).unwrap();
    assert_eq!(sends(&path), [(tried.0, 1)]);
    store
        .replace_account(&account("other@example.com"))
        .unwrap();
    clock.advance(60_000);
    let said = restore_to(&path, at, clock.clock()).unwrap();
    assert!(said.contains("2 messages waiting to be sent"), "{said}");
    assert_eq!(sends(&path), [(gone.0, 1), (tried.0, 1)]);
}

/// What a folder holds, by name.
fn names(dir: &Path) -> Vec<String> {
    let mut names: Vec<String> = std::fs::read_dir(dir)
        .unwrap()
        .map(|entry| entry.unwrap().file_name().into_string().unwrap())
        .collect();
    names.sort_unstable();
    names
}

/// A database that's gone, or can't be read, is built again where it was, with its account and
/// what it had to send: only what never went, by the last the archive has of it.
#[test]
fn a_missing_or_damaged_database_is_built_again_with_its_account_and_queue() {
    use crate::store::{Change, Store, SyncAccount};

    for damaged in [None, Some("header"), Some("page"), Some("emptied")] {
        let dir = tempfile::tempdir().unwrap();
        let _archiving = Archiving::new();
        let path = dir.path().join("mail.sqlite");
        let store = Store::open(&path).unwrap();
        let account = SyncAccount::new("https://jmap.example.com", "me@example.com");
        store.set_sync_account(&account).unwrap();
        for n in 0..200 {
            mail_from(&store, &format!("sender{n}@example.com"));
        }
        let [sent, waiting] =
            ["a", "b"].map(|name| sent_offline(&store, &format!("{name}@example.com")));
        let clock = TestClock::new(START);
        let mut archiver = archiver(&path, &clock, Thresholds::default());
        archiver.flush().unwrap();
        clock.advance(60_000);
        let at = Utc.timestamp_millis_opt(clock.now()).unwrap();
        clock.advance(60_000);
        // One of the two is sent since.
        let send = (store.due_changes(Utc::now(), 1000).unwrap().into_iter())
            .find(|it| it.email == sent && it.change == Change::Send)
            .unwrap();
        store
            .in_transaction(|store| {
                let jmap_id = "m1".parse().unwrap();
                store.adopt_server_copy(sent, &jmap_id, &["sent".into()], &["$seen".into()])?;
                store.acknowledge(send.id)
            })
            .unwrap();
        archiver.flush().unwrap();
        let last = clock.now();
        clock.advance(60_000);
        if damaged.is_none() {
            // Not while Wavelope has it open, gone or not.
            std::fs::remove_file(&path).unwrap();
            let refused = restore_to(&path, at, clock.clock()).unwrap_err();
            assert!(refused.to_string().contains("quit it first"), "{refused}");
        }
        drop((archiver, store));
        let whole = std::fs::read(&path).unwrap_or_default();
        let as_found = match damaged {
            None => {
                for suffix in ["-wal", "-shm"] {
                    std::fs::remove_file(dir.path().join(format!("mail.sqlite{suffix}"))).ok();
                }
                None
            }
            Some("header") => Some([&[b'x'; 200][..], &whole[200..]].concat()),
            Some("page") => {
                let mut bytes = whole.clone();
                let middle = bytes.len() / 4096 / 2 * 4096;
                bytes[middle..middle + 3 * 4096].fill(0xa5);
                Some(bytes)
            }
            _ => Some(Vec::new()),
        };
        if let Some(bytes) = &as_found {
            std::fs::write(&path, bytes).unwrap();
        }
        // To before there's anything: refused, and all's left as it was.
        let before = names(dir.path());
        let too_early = Utc.timestamp_millis_opt(START - 60_000).unwrap();
        restore_to(&path, too_early, clock.clock()).unwrap_err();
        assert_eq!(names(dir.path()), before, "{damaged:?}");
        assert_eq!(std::fs::read(&path).ok(), as_found);

        let said = restore_to(&path, at, clock.clock()).unwrap();
        let expected = match damaged {
            None => "as it was missing",
            Some("emptied") => "as it was empty",
            _ => "as it was damaged",
        };
        assert!(said.contains(expected), "{damaged:?}: {said}");
        let store = Store::open(&path).unwrap();
        assert_eq!(store.sync_account().unwrap(), Some(account));
        assert!(store.email(sent).unwrap().is_some());
        // Looked for on the server before it's sent, as it may have gone in the last second.
        assert_eq!(sends(&path), [(waiting.0, 1)]);
        drop(store);
        // What was there is kept beside it, as it was.
        let aside = names(dir.path())
            .into_iter()
            .find(|name| name.starts_with("mail.sqlite.damaged-") && !name.ends_with("-wal"));
        let kept = aside.map(|name| std::fs::read(dir.path().join(name)).unwrap());
        assert_eq!(kept, as_found, "{damaged:?}");
        // Its last state can still be gone back to, as the command says.
        let undo = said.rsplit_once("--restore-to '").unwrap().1;
        let undo = parse_time(undo.trim_end_matches('\'')).unwrap();
        assert!(undo.timestamp_millis() <= last);
        let _ = std::fs::remove_file(dir.path().join("copy.sqlite"));
        restore_copy(&path, undo, &dir.path().join("copy.sqlite")).unwrap();
        // And it's archived from here on.
        let archive = Archive::of(&path);
        assert_eq!(archive.generations().unwrap().len(), 2);
        assert!(!archive.restoring().exists());
        assert!(!archive.dir.join("latest.sqlite").exists());
    }
}

#[test]
fn a_restore_of_a_database_that_never_was_makes_nothing() {
    let dir = tempfile::tempdir().unwrap();
    let clock = TestClock::new(START);
    let at = Utc.timestamp_millis_opt(START).unwrap();
    let path = dir.path().join("mail.sqlite");
    let error = restore_to(&path, at, clock.clock()).unwrap_err();
    assert!(error.to_string().contains("there's no database"), "{error}");
    assert_eq!(names(dir.path()), Vec::<String>::new());
}

/// A draft made since the moment restored to is gone, and its file isn't: undone, it's whole. An
/// AI agent isn't asked again what it was being asked then.
#[test]
fn a_restore_keeps_drafts_files_for_a_day_and_asks_no_agent_again() {
    use crate::store::Store;

    let dir = tempfile::tempdir().unwrap();
    let _archiving = Archiving::new();
    let path = dir.path().join("mail.sqlite");
    let store = Store::open(&path).unwrap();
    mail_from(&store, "ivan@example.com");
    let ask = || {
        let connection = crate::store::connect(&path).unwrap();
        connection
            .execute(
                "INSERT OR REPLACE INTO agent_questions (email_id, agent)
                 SELECT max(id), 'claude' FROM emails",
                [],
            )
            .unwrap();
    };
    ask();
    let clock = TestClock::new(START);
    let mut archiver = archiver(&path, &clock, Thresholds::default());
    archiver.flush().unwrap();
    clock.advance(60_000);
    let at = Utc.timestamp_millis_opt(clock.now()).unwrap();
    // Since then: a file in the folder no message in the restored database names.
    let folder = store.attachments_dir().join("7-abc");
    std::fs::create_dir_all(&folder).unwrap();
    std::fs::write(folder.join("plan.pdf"), b"the plan").unwrap();
    drop(archiver);
    restore_to(&path, at, clock.clock()).unwrap();
    assert_eq!(store.agent_questions().unwrap(), []);
    assert_eq!(store.sweep_attachments().unwrap(), 0);
    assert!(folder.join("plan.pdf").exists());
    // A day on, it's cleared as ever.
    let long_ago = (Utc::now() - TimeDelta::hours(25)).to_rfc3339();
    store
        .set_setting(crate::store::RESTORED_AT, &long_ago)
        .unwrap();
    assert_eq!(store.sweep_attachments().unwrap(), 1);
    assert!(!folder.exists());
}

#[test]
fn whats_deleted_for_good_isnt_left_in_the_files_free_pages() {
    let dir = tempfile::tempdir().unwrap();
    let (path, connection) = database(dir.path());
    let text = "a secret kept in a row ".repeat(1000);
    connection
        .execute("INSERT INTO t (v) VALUES (?1)", [&text])
        .unwrap();
    let holds = || {
        connection
            .query_row("PRAGMA wal_checkpoint(TRUNCATE)", [], |_| Ok(()))
            .unwrap();
        let file = std::fs::read(&path).unwrap();
        file.windows(8).any(|bytes| bytes == b"a secret")
    };
    assert!(holds());
    connection.execute("DELETE FROM t", []).unwrap();
    assert!(!holds());
}
