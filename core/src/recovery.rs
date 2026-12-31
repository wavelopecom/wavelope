//! Point-in-time recovery: the database can be put back as it was at any moment of the last
//! `RECOVERY_DAYS`. Every commit to it goes through its write-ahead log, and the archiver
//! (`archiver.rs`, a thread of its own while the app runs) copies each one from there into
//! `Recovery/` beside the database (`Archive::of`), with the time it was made, before it lets the
//! log be checkpointed. From a base and the commits after it the database is built again as of
//! any of them (`restore.rs`); once a day the archive is kept to the window (`maintain.rs`).
//!
//! It's restored from the command line, with Wavelope quit (`--restore-points`, `--restore-to`): in
//! place, written into the database in one transaction, which the archive keeps as one more commit,
//! so restoring to before it undoes it (one that's missing or damaged is moved aside, and
//! replaced); or into a copy to look at (`--into`), which never syncs. A database that syncs goes
//! on from the state restored: what's on the server comes back as the server has it, and what's
//! only here (contacts, signatures, settings, drafts never sent) is as it was.
//!
//! VACUUM goes through the log like anything else: the archive keeps the whole database it
//! rewrote. So it's done only when it gives back a lot (`vacuum_due`), at launch (on a screen of
//! its own: `vacuuming.rs`), or when asked (`--vacuum`).

mod archive;
mod archiver;
mod maintain;
mod restore;
#[cfg(test)]
mod tests;
mod wal;

use std::ffi::c_int;
use std::fs::{self, File};
use std::mem::DropGuard;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
use std::thread::JoinHandle;
use std::time::Duration;

use anyhow::{Context as _, Result, bail};
use chrono::{DateTime, Local, NaiveDateTime, SecondsFormat, TimeDelta, TimeZone as _, Utc};

use archive::Archive;
use archiver::{Archiver, LeftOver};
use restore::Check;

/// How far back the database can be restored to.
pub const RECOVERY_DAYS: i64 = 30;
/// How far behind the oldest moment kept a generation's base may get before it's rolled forward.
const ROLL_DAYS: i64 = 7;
/// How long what's deleted for good can still be in the archive, at most.
pub const KEPT_DAYS: i64 = RECOVERY_DAYS + ROLL_DAYS;

/// What time it is, for the archive: the Mac's clock, or a test's.
pub type Clock = Arc<dyn Fn() -> DateTime<Utc> + Send + Sync>;

pub fn system_clock() -> Clock {
    Arc::new(Utc::now)
}

/// When the archiver writes and checkpoints.
#[derive(Clone, Copy, Debug)]
pub struct Thresholds {
    /// The log is checkpointed once it's this many frames long (16 MiB of 4 KiB pages).
    pub checkpoint_frames: u32,
    /// Commits read are written out at most this often, in ms (all of them at a flush).
    pub segment_ms: i64,
}

impl Default for Thresholds {
    fn default() -> Self {
        Self {
            checkpoint_frames: 4096,
            segment_ms: 1000,
        }
    }
}

// MARK: The log's hook

/// How many archivers run in this process: while any does, no connection checkpoints on its own.
static ARCHIVERS: AtomicUsize = AtomicUsize::new(0);

/// Commits to every database this process has, counted, and word of each (and of a stop) for the
/// archivers.
static COMMITS: Mutex<u64> = Mutex::new(0);
static WOKEN: Condvar = Condvar::new();

/// A lock that a panic elsewhere left poisoned is as good as any: what's under these is whole.
fn locked<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

/// The hook every connection of `Store::open` has, after each commit to its log: it wakes the
/// archiver. Registering it turns SQLite's own checkpoint after a commit off; with no archiver
/// running (a test's database, one whose archive can't be made), it checkpoints as SQLite would.
pub fn committed(wal: &rusqlite::hooks::Wal, pages: c_int) -> rusqlite::Result<()> {
    if ARCHIVERS.load(Ordering::SeqCst) == 0 {
        if pages >= 1000 {
            wal.checkpoint().ok();
        }
        return Ok(());
    }
    *locked(&COMMITS) += 1;
    WOKEN.notify_all();
    Ok(())
}

/// While it's held, this process archives (`ARCHIVERS`).
struct Archiving;

impl Archiving {
    fn new() -> Self {
        ARCHIVERS.fetch_add(1, Ordering::SeqCst);
        Self
    }
}

impl Drop for Archiving {
    fn drop(&mut self) {
        ARCHIVERS.fetch_sub(1, Ordering::SeqCst);
    }
}

// MARK: Archiving while the app runs

/// The archive's lock taken before the app opens the database, and the log as it was.
pub struct Prepared {
    database: PathBuf,
    lock: File,
    left_over: Option<LeftOver>,
    archiving: Archiving,
}

/// What a second Wavelope on a database says, and a command that needs it quit.
const OPEN_ALREADY: &str = "Wavelope has this database open: quit it first";

/// How long a Wavelope starting waits for the one before it, which may still be archiving as it
/// quits.
const QUITTING: Duration = Duration::from_secs(5);

/// Ready to archive `database`, before the app opens (and writes to) it. Another Wavelope has it
/// open: an error. None if the archive can't be made (said in the log): the mail is there to be
/// read all the same.
pub fn prepare(database: &Path) -> Result<Option<Prepared>> {
    prepare_within(database, QUITTING)
}

fn prepare_within(database: &Path, quitting: Duration) -> Result<Option<Prepared>> {
    let database = crate::resolved(database);
    let lock = match Archive::of(&database).lock_within(quitting) {
        Ok(lock) => lock.context(OPEN_ALREADY)?,
        Err(error) => {
            log::error!("recovery: can't archive {}: {error:#}", database.display());
            return Ok(None);
        }
    };
    Ok(Some(Prepared {
        left_over: left_over(&database).ok().flatten(),
        database,
        lock,
        archiving: Archiving::new(),
    }))
}

/// What the log has from before the app started, and when it was last written.
fn left_over(database: &Path) -> Result<Option<LeftOver>> {
    let Some(wal) = wal::Wal::open(database)? else {
        return Ok(None);
    };
    let modified: DateTime<Utc> = fs::metadata(wal::path_of(database))?.modified()?.into();
    Ok(Some(LeftOver {
        salts: wal.header.salts,
        frames: wal.header.frames_in(wal.len()?),
        time: modified.timestamp_millis(),
    }))
}

/// The archiver's thread, and the flag that stops it. It ends with whether everything was
/// archived.
struct Running {
    stop: Arc<AtomicBool>,
    thread: JoinHandle<bool>,
    /// The archive's lock (its archiver's, shared): held till the app quits, whatever becomes of
    /// the archiver, so a restore or another Wavelope is refused all along.
    _lock: File,
}

static RUNNING: Mutex<Option<Running>> = Mutex::new(None);

/// The archiver started on a thread of its own, the database open, and the archive's upkeep on
/// another.
pub fn start(prepared: Prepared) {
    let archive = Archive::of(&prepared.database);
    match spawn(prepared) {
        Ok(running) => *locked(&RUNNING) = Some(running),
        Err(error) => log::error!("recovery: can't start: {error}"),
    }
    let upkeep = std::thread::Builder::new()
        .name("recovery upkeep".into())
        .spawn(move || upkeep(archive));
    if let Err(error) = upkeep {
        log::error!("recovery: can't start its upkeep: {error}");
    }
}

fn spawn(prepared: Prepared) -> std::io::Result<Running> {
    let stop = Arc::new(AtomicBool::new(false));
    let lock = prepared.lock.try_clone()?;
    let stopping = stop.clone();
    let thread = std::thread::Builder::new()
        .name("recovery".into())
        .spawn(move || run(prepared, &stopping))?;
    Ok(Running {
        stop,
        thread,
        _lock: lock,
    })
}

/// The archiver's thread: a pass after each commit (or each second), until it's stopped, then
/// everything left archived. Whether it was.
fn run(prepared: Prepared, stop: &AtomicBool) -> bool {
    let Prepared {
        database,
        lock,
        left_over,
        archiving: _archiving,
    } = prepared;
    let opened = Archiver::open(
        &database,
        lock,
        system_clock(),
        Thresholds::default(),
        left_over,
    );
    let mut archiver = match opened {
        Ok(archiver) => archiver,
        Err(error) => {
            log::error!("recovery: can't archive {}: {error:#}", database.display());
            return false;
        }
    };
    log::info!("recovery: archiving {}", database.display());
    let mut seen = *locked(&COMMITS);
    let mut failing = false;
    loop {
        wait(stop, &mut seen, failing);
        let stopping = stop.load(Ordering::SeqCst);
        let result = match stopping {
            true => archiver.flush(),
            false => archiver.pass(),
        };
        let done = result.is_ok();
        match result {
            Err(error) if !failing => log::error!("recovery: archiving failed: {error:#}"),
            Ok(()) if failing => log::info!("recovery: archiving again"),
            _ => {}
        }
        failing = !done;
        if stopping {
            return done;
        }
    }
}

/// Waits for a commit after `seen`, a second at most; or, with archiving `failing`, five seconds
/// whatever's committed. A stop ends either at once.
fn wait(stop: &AtomicBool, seen: &mut u64, failing: bool) {
    let longest = Duration::from_secs(if failing { 5 } else { 1 });
    let waited = WOKEN.wait_timeout_while(locked(&COMMITS), longest, |commits| {
        !stop.load(Ordering::SeqCst) && (failing || *commits == *seen)
    });
    *seen = *waited.unwrap_or_else(PoisonError::into_inner).0;
}

impl Running {
    /// Stops the archiver and waits for its thread to end, everything archived first: whether it
    /// was. One that never got going, or panicked, has ended already.
    fn stop(self) -> bool {
        {
            // Under the lock its wait looks at the flag with: not missed between the two.
            let _commits = locked(&COMMITS);
            self.stop.store(true, Ordering::SeqCst);
        }
        WOKEN.notify_all();
        self.thread.join().unwrap_or(false)
    }
}

/// The archiver stopped, everything archived first: as the app quits.
pub fn stop() {
    let running = locked(&RUNNING).take();
    match running.map(Running::stop) {
        Some(true) => log::info!("recovery: archived everything"),
        Some(false) => log::warn!("recovery: quit without archiving everything"),
        None => {}
    }
}

/// The archive's upkeep: a minute after the app starts, and every day. It's looked at each hour
/// whether a day has gone by: a thread's sleep doesn't count the time the Mac is asleep.
fn upkeep(archive: Archive) {
    std::thread::sleep(Duration::from_mins(1));
    let mut last = None;
    loop {
        let now = Utc::now();
        if upkeep_due(last, now) {
            last = Some(now);
            match maintain::maintain(&archive, now) {
                Ok(report) => log::info!(
                    "recovery: the archive takes {}, back to {}{}",
                    size(report.size),
                    report.oldest.map_or("nothing yet".into(), local),
                    done(&report)
                ),
                Err(error) => log::error!("recovery: keeping the archive failed: {error:#}"),
            }
        }
        std::thread::sleep(Duration::from_hours(1));
    }
}

/// Whether the upkeep, done `last`, is due `now`: a day after, or with the clock set back since.
fn upkeep_due(last: Option<DateTime<Utc>>, now: DateTime<Utc>) -> bool {
    last.is_none_or(|last| now < last || now - last >= TimeDelta::days(1))
}

fn done(report: &maintain::Report) -> String {
    let mut done = Vec::new();
    if report.merged > 0 {
        done.push(format!("{} days merged", report.merged));
    }
    if report.rolled > 0 {
        done.push(format!("{} bases rolled forward", report.rolled));
    }
    if report.removed > 0 {
        done.push(format!("{} generations removed", report.removed));
    }
    match done.is_empty() {
        true => String::new(),
        false => format!(" ({})", done.join(", ")),
    }
}

// MARK: From the command line

/// Holds the archive's lock and archives everything, for a command: refused while Wavelope has
/// the database open. `database` is where it really is (`crate::resolved`).
fn take_over(database: &Path, clock: Clock) -> Result<(Archiver, Archiving)> {
    if !database.exists() {
        bail!("there's no database at {}", database.display());
    }
    let lock = Archive::of(database).lock()?.context(OPEN_ALREADY)?;
    take_over_locked(database, lock, clock)
}

/// `take_over`, with the archive's `lock` held already.
fn take_over_locked(database: &Path, lock: File, clock: Clock) -> Result<(Archiver, Archiving)> {
    let archiving = Archiving::new();
    let left_over = left_over(database).ok().flatten();
    let mut archiver = Archiver::open(database, lock, clock, Thresholds::default(), left_over)?;
    archiver.flush()?;
    Ok((archiver, archiving))
}

/// Does `work` to `database` with Wavelope quit (refused while one has it open), every commit
/// it makes archived as the app's are: `--import`'s.
pub fn with_app_quit<T>(database: &Path, work: impl FnOnce() -> Result<T>) -> Result<T> {
    let (mut archiver, _archiving) = take_over(&crate::resolved(database), system_clock())?;
    let done = work();
    archiver.flush()?;
    done
}

/// What `--restore-points` says: what the archive can restore the database to.
pub fn restore_points(database: &Path) -> Result<String> {
    let database = &crate::resolved(database);
    let archive = Archive::of(database);
    let spans = restore::spans(&archive)?;
    let unread = restore::unread(&archive, &spans)?;
    let unread = unread.iter().map(|generation| {
        let name = &generation.name;
        format!(
            "{name}, in {}, can't be read: the log says why.",
            archive.dir.display()
        )
    });
    let Some(first) = spans.first() else {
        let unread: Vec<String> = unread.collect();
        if !unread.is_empty() {
            return Ok(unread.join("\n"));
        }
        return Ok(format!(
            "There's nothing in {}'s archive yet: Wavelope keeps it while it runs.",
            database.display()
        ));
    };
    let mut lines = vec![format!(
        "{} can be restored to any moment from {} on:",
        database.display(),
        local(first.start)
    )];
    for span in &spans {
        let changes = match span.commits {
            1 => "1 change".to_string(),
            n => format!("{n} changes"),
        };
        lines.push(format!(
            "  {} to {}  ({changes})",
            local(span.start),
            local(span.end)
        ));
    }
    if spans.len() > 1 {
        lines.push(
            "Between those it's as it was at the end of the one before (Wavelope wasn't \
             watching, or the database changed without it)."
                .into(),
        );
    }
    lines.extend(unread);
    lines.push(format!(
        "The archive ({}) takes {}.",
        archive.dir.display(),
        size(archive.size()?)
    ));
    Ok(lines.join("\n"))
}

/// `--restore-to TIME`: the database put back as it was then, in place. One that's missing or
/// damaged is replaced (`restore_over`).
pub fn restore_to(database: &Path, at: DateTime<Utc>, clock: Clock) -> Result<String> {
    let database = &crate::resolved(database);
    let archive = Archive::of(database);
    if !there(database) && !there(&archive.dir) {
        bail!(
            "there's no database at {}, nor an archive of one",
            database.display()
        );
    }
    let lock = archive.lock()?.context(OPEN_ALREADY)?;
    if let Some(why) = unusable(database)? {
        return restore_over(database, &why, at, lock, clock);
    }
    let (mut archiver, _archiving) = take_over_locked(database, lock, clock)?;
    let before = archiver.last().map(|(_, _, time)| time);
    let building = archive.restoring();
    // One cut short left its own: this one has the lock.
    restore::remove_built(&building);
    let result = (|| {
        let built = restore::build(&archive, at.timestamp_millis(), &building)?;
        restore::check(&building, Check::Whole)?;
        let unsent = restore::reconcile(&building, database, &archive, at.timestamp_millis())?;
        // Restoring to the last commit before it undoes it.
        archiver.next_is_later();
        restore::copy_into(&building, database)?;
        archiver.flush()?;
        Ok::<_, anyhow::Error>((built, unsent))
    })();
    restore::remove_built(&building);
    let (built, unsent) = result?;
    log::info!(
        "recovery: restored {} to how it was at {}",
        database.display(),
        local(built.time)
    );
    let mut said = restored(database, built.time, at, unsent);
    if let Some(before) = before {
        said.push_str(&format!("\nTo undo it: --restore-to '{}'", precise(before)));
    }
    Ok(said)
}

/// What's said of `database`, put back `at` as it was at `time`, with `unsent` messages to send
/// after all.
fn restored(database: &Path, time: i64, at: DateTime<Utc>, unsent: usize) -> String {
    let mut said = format!(
        "Restored {} to how it was at {} (the last change at or before {}).",
        database.display(),
        local(time),
        local(at.timestamp_millis())
    );
    if unsent > 0 {
        said.push_str(&match unsent {
            1 => "\n1 message waiting to be sent then never was: it's sent once Wavelope is open."
                .to_string(),
            n => format!(
                "\n{n} messages waiting to be sent then never were: they're sent once Wavelope is \
                 open."
            ),
        });
    }
    said
}

/// Why `database` can't be restored in place: it's missing, empty, or damaged. `None`: it can.
/// One that can't be read for another reason (no permission to) is an error, not a damaged one.
fn unusable(database: &Path) -> Result<Option<String>> {
    if !there(database) {
        return Ok(Some("it was missing".into()));
    }
    if fs::metadata(database)?.len() == 0 {
        return Ok(Some("it was empty".into()));
    }
    let checked = (|| {
        let connection = rusqlite::Connection::open(database)?;
        // Its log is left as it is, too.
        crate::store::never_checkpoint_on_close(&connection)?;
        let said = connection.query_row("PRAGMA quick_check(1)", [], |row| row.get::<_, String>(0));
        Ok::<_, anyhow::Error>(said?)
    })();
    match checked {
        Ok(said) if said == "ok" => Ok(None),
        Ok(said) => Ok(Some(format!("it was damaged ({said})"))),
        Err(error) => {
            use rusqlite::ErrorCode::{DatabaseCorrupt, NotADatabase};
            let code =
                (error.downcast_ref::<rusqlite::Error>()).and_then(|it| it.sqlite_error_code());
            match code {
                Some(DatabaseCorrupt | NotADatabase) => {
                    Ok(Some(format!("it was damaged ({error})")))
                }
                _ => Err(error.context(format!("reading {}", database.display()))),
            }
        }
    }
}

/// `restore_to` where the database can't be used, `why` said: what's there is moved aside, and
/// the one built takes its place, with its account and its queue. What was sent since, and what
/// the server had, are read from the last state the archive has, in place of the database's. A
/// last second may be missing from that, so whatever's queued is looked for on the server first.
fn restore_over(
    database: &Path,
    why: &str,
    at: DateTime<Utc>,
    lock: File,
    clock: Clock,
) -> Result<String> {
    let _archiving = Archiving::new();
    let archive = Archive::of(database);
    let building = archive.restoring();
    let latest = archive.dir.join("latest.sqlite");
    let clear = || {
        restore::remove_built(&building);
        restore::remove_built(&latest);
    };
    clear();
    let result = (|| {
        let built = restore::build(&archive, at.timestamp_millis(), &building)?;
        restore::check(&building, Check::Whole)?;
        let end = restore::spans(&archive)?
            .last()
            .map_or(built.time, |span| span.end);
        let last = restore::build(&archive, end, &latest)
            .and_then(|last| restore::check(&latest, Check::Whole).map(|()| last));
        if let Err(error) = &last {
            log::warn!("recovery: the archive's last state can't be built: {error:#}");
            restore::remove_built(&latest);
            fs::copy(&building, &latest)?;
        }
        let unsent = restore::reconcile(&building, &latest, &archive, at.timestamp_millis())?;
        restore::look_first(&building)?;
        Ok::<_, anyhow::Error>((built, unsent, last.ok()))
    })();
    let placed = result.and_then(|(built, unsent, last)| {
        let aside = set_aside(database, (clock)())?;
        let placed = (|| {
            fs::rename(&building, database)?;
            let mut archiver = Archiver::open(database, lock, clock, Thresholds::default(), None)?;
            archiver.flush()
        })();
        if let Err(error) = placed {
            // As it was found: nothing's lost, and nothing's half there.
            restore::remove_built(database);
            if let Some(aside) = &aside {
                aside.put_back()?;
            }
            return Err(error);
        }
        Ok((built, unsent, last, aside))
    });
    clear();
    let (built, unsent, last, aside) = placed?;
    log::info!(
        "recovery: built {} as it was at {}: {why}",
        database.display(),
        local(built.time)
    );
    let mut said = restored(database, built.time, at, unsent);
    said.push_str(&match aside {
        Some(aside) => format!(
            "\nThe one there couldn't be used, as {why}. It's kept as {}.",
            aside.to.display()
        ),
        None => format!("\nIt was built anew, as {why}."),
    });
    if let Some(last) = last.filter(|last| last.time > built.time) {
        said.push_str(&format!(
            "\nThe last the archive has of it: --restore-to '{}'",
            precise(last.time)
        ));
    }
    Ok(said)
}

/// A database moved aside, with what SQLite had beside it.
struct Aside {
    to: PathBuf,
    /// Each file moved: where it was, and where it is.
    moved: Vec<(PathBuf, PathBuf)>,
}

impl Aside {
    fn put_back(&self) -> Result<()> {
        for (from, to) in &self.moved {
            fs::rename(to, from).with_context(|| format!("putting back {}", from.display()))?;
        }
        Ok(())
    }
}

/// Moves `database`, and its log, aside as of `now` (`mail.sqlite.damaged-20261231-150405`), under
/// a name nothing has. `None`: there was nothing.
fn set_aside(database: &Path, now: DateTime<Utc>) -> Result<Option<Aside>> {
    let named = |path: &Path, suffix: &str| {
        let mut name = path.as_os_str().to_owned();
        name.push(suffix);
        PathBuf::from(name)
    };
    let stamp = now.with_timezone(&Local).format("%Y%m%d-%H%M%S");
    let mut to = named(database, &format!(".damaged-{stamp}"));
    while there(&to) {
        to = named(&to, "-again");
    }
    let mut aside = Aside {
        to: to.clone(),
        moved: Vec::new(),
    };
    for suffix in ["", "-wal", "-shm", "-journal"] {
        let (from, to) = (named(database, suffix), named(&to, suffix));
        if !there(&from) {
            continue;
        }
        if let Err(error) = fs::rename(&from, &to) {
            aside.put_back()?;
            return Err(error).with_context(|| format!("moving {} aside", from.display()));
        }
        aside.moved.push((from, to));
    }
    Ok((!aside.moved.is_empty()).then_some(aside))
}

/// `--restore-to TIME --into PATH`: how the database was then, written to a new file to look at.
/// It has no account and nothing queued, so it never syncs.
pub fn restore_copy(database: &Path, at: DateTime<Utc>, into: &Path) -> Result<String> {
    let database = &crate::resolved(database);
    if there(into) {
        bail!("{} is there already", into.display());
    }
    let archive = Archive::of(database);
    let building = free_beside(into);
    let result = (|| {
        let built = restore::build(&archive, at.timestamp_millis(), &building)?;
        restore::check(&building, Check::Whole)?;
        restore::detach(&building)?;
        fs::rename(&building, into)?;
        Ok::<_, anyhow::Error>(built)
    })();
    restore::remove_built(&building);
    let built = result?;
    log::info!(
        "recovery: wrote how {} was at {} to {}",
        database.display(),
        local(built.time),
        into.display()
    );
    Ok(format!(
        "Wrote how {} was at {} to {}. It has no account, so it never syncs: open it with --db.",
        database.display(),
        local(built.time),
        into.display()
    ))
}

/// Whether anything has the name `path`, a link that leads nowhere too.
fn there(path: &Path) -> bool {
    path.symlink_metadata().is_ok()
}

/// A name beside `path` that nothing has, to write a file under before it's `path`.
fn free_beside(path: &Path) -> PathBuf {
    let mut free = archive::tmp_of(path);
    while there(&free) {
        free = archive::tmp_of(&free);
    }
    free
}

/// `--vacuum`: the database vacuumed now, with Wavelope quit.
pub fn vacuum_now(database: &Path) -> Result<String> {
    let database = &crate::resolved(database);
    let (mut archiver, _archiving) = take_over(database, system_clock())?;
    let before = fs::metadata(database)?.len();
    vacuum(&crate::store::connect(database)?, database)?;
    archiver.flush()?;
    let after = fs::metadata(database)?.len();
    Ok(format!(
        "Vacuumed {}: {} to {}.",
        database.display(),
        size(before),
        size(after)
    ))
}

// MARK: Vacuum

/// A VACUUM gives back enough to be worth it (and worth the archive's copy of the whole
/// database) once this share of the file is free, and at least `VACUUM_MIN` bytes.
const VACUUM_SHARE: f64 = 0.25;
const VACUUM_MIN: u64 = 64 << 20;

/// How large the database is, and how much of it is free: what a vacuum would give back.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Due {
    pub size: u64,
    pub free: u64,
}

/// What a vacuum would give back, when it's worth it: a quarter of the file free and at least
/// 64 MiB, and the sync not still bringing in the account's mail, which would fill it again.
pub fn vacuum_due(store: &crate::store::Store) -> Result<Option<Due>> {
    let (pages, free, page_size) = store.free_pages()?;
    let due = Due {
        size: pages * page_size,
        free: free * page_size,
    };
    let worth = due.free >= VACUUM_MIN && due.free as f64 >= due.size as f64 * VACUUM_SHARE;
    if !worth || crate::sync::bringing_in(store)? {
        return Ok(None);
    }
    Ok(Some(due))
}

/// The databases being vacuumed in this process: their archivers wait till it's done, the write
/// lock being the vacuum's all along (`Archiver::pass`).
static VACUUMING: Mutex<Vec<PathBuf>> = Mutex::new(Vec::new());

/// What interrupts a vacuum (`vacuum`): `Connection::get_interrupt_handle`'s.
pub use rusqlite::InterruptHandle;

/// Whether `database` is being vacuumed (`vacuum`).
fn vacuuming(database: &Path) -> bool {
    locked(&VACUUMING).iter().any(|path| path == database)
}

/// VACUUM on `connection`, one of `store::connect`'s (so the archive has the database it
/// rewrites, as one commit), to `database`: its size after, in bytes. In WAL mode the file
/// itself shrinks once the log is checkpointed, after. Interrupted
/// (`Connection::get_interrupt_handle`), it's rolled back, and nothing changes.
pub fn vacuum(connection: &rusqlite::Connection, database: &Path) -> Result<u64> {
    locked(&VACUUMING).push(database.to_path_buf());
    // However it ends: left there, its archiver would wait for good.
    let running = DropGuard::new(database, |database| {
        let mut vacuuming = locked(&VACUUMING);
        if let Some(at) = vacuuming.iter().position(|path| path == database) {
            vacuuming.remove(at);
        }
    });
    let result = connection.execute_batch("VACUUM");
    drop(running);
    result?;
    let get = |pragma: &str| -> Result<u64> {
        Ok(connection.pragma_query_value(None, pragma, |row| row.get(0))?)
    };
    Ok(get("page_count")? * get("page_size")?)
}

// MARK: Words

/// A time as `--restore-to` takes it: `2026-12-17 14:30`, with seconds and their fraction or
/// not, on this Mac's clock; or RFC 3339.
pub fn parse_time(text: &str) -> Result<DateTime<Utc>> {
    let text = text.trim();
    if let Ok(at) = DateTime::parse_from_rfc3339(text) {
        return Ok(at.with_timezone(&Utc));
    }
    let text = text.replacen('T', " ", 1);
    let formats = ["%Y-%m-%d %H:%M:%S%.f", "%Y-%m-%d %H:%M"];
    let naive = formats
        .iter()
        .find_map(|format| NaiveDateTime::parse_from_str(&text, format).ok())
        .context("give the time as 2026-12-17 14:30, with its seconds or not")?;
    let at = Local
        .from_local_datetime(&naive)
        .earliest()
        .context("there's no such time on this Mac's clock")?;
    Ok(at.with_timezone(&Utc))
}

/// A moment (ms since 1970) as this Mac's clock says it: `2026-12-17 14:29:58`.
pub fn local(ms: i64) -> String {
    match Local.timestamp_millis_opt(ms).single() {
        Some(at) => at.format("%Y-%m-%d %H:%M:%S").to_string(),
        None => ms.to_string(),
    }
}

/// The same for a time to give `--restore-to`: to the millisecond, and with how far from UTC it
/// is, as a clock set back for the winter says an hour of times twice.
fn precise(ms: i64) -> String {
    match Local.timestamp_millis_opt(ms).single() {
        Some(at) => at.to_rfc3339_opts(SecondsFormat::Millis, false),
        None => ms.to_string(),
    }
}

/// Bytes as a person reads them: `640 MB`, `1.2 GB`.
pub fn size(bytes: u64) -> String {
    let bytes = bytes as f64;
    if bytes >= 1e9 {
        format!("{:.1} GB", bytes / 1e9)
    } else if bytes >= 1e6 {
        format!("{:.0} MB", bytes / 1e6)
    } else {
        format!("{:.0} KB", (bytes / 1e3).max(1.0))
    }
}
