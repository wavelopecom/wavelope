//! The server's push stream (RFC 8620 §7.3), listened to on a thread of its own, which wakes the
//! sync at each change. A stream that ended, went silent, or tells of nothing though it pings
//! is started again; without one the sync looks every `POLL`.

use std::mem::DropGuard;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicI64, Ordering};
use std::sync::mpsc::Sender;
use std::time::Duration;

use anyhow::Result;
use chrono::Utc;

use super::{Engine, Wake};
use crate::jmap::Client;

/// How long it waits for a wake before looking anyway: with the push stream, and without.
pub(super) const POLL_WITH_PUSH: Duration = Duration::from_mins(5);
pub(super) const POLL: Duration = Duration::from_secs(30);
/// The push stream's ping, in seconds; a stream silent for three of them is taken for dead.
pub(super) const PING: u32 = 30;
/// How long, in seconds, a change sent from here waits for the push stream to tell of it, as a
/// stream tells of every change, before the stream is taken for deaf: one that only pings, as
/// Fastmail's did for half an hour (2026-12-21), is started again.
pub(super) const ECHO: i64 = 60;

/// The push stream's thread, as the sync sees it, and as it says itself.
#[derive(Clone)]
pub(super) struct Push {
    /// It's still reading the stream.
    pub(super) running: Arc<AtomicBool>,
    /// When it last heard from the server (a ping or a change), in seconds since the epoch.
    pub(super) heard: Arc<AtomicI64>,
    /// When it last told of a change (when it started, before it has), in seconds since the
    /// epoch.
    pub(super) changed: Arc<AtomicI64>,
    /// Set when another stream takes its place: its thread lets it go at its next event.
    pub(super) retired: Arc<AtomicBool>,
}

impl Push {
    /// One started at `now`.
    pub(super) fn new(now: i64) -> Self {
        Push {
            running: Arc::new(AtomicBool::new(true)),
            heard: Arc::new(AtomicI64::new(now)),
            changed: Arc::new(AtomicI64::new(now)),
            retired: Arc::new(AtomicBool::new(false)),
        }
    }

    /// Its thread is to let it go: another takes its place, or none does.
    pub(super) fn retire(&self) {
        self.retired.store(true, Ordering::Relaxed);
    }

    /// Whether it's running and was heard from lately: silent for three pings, it's dead.
    fn fresh(&self, now: i64) -> bool {
        self.running.load(Ordering::Relaxed)
            && now - self.heard.load(Ordering::Relaxed) < 3 * i64::from(PING)
    }

    /// Whether it's deaf to a change sent from here at `sent`: it hasn't told of one since,
    /// `ECHO` seconds on, though it's running.
    pub(super) fn deaf(&self, sent: Option<i64>, now: i64) -> bool {
        self.running.load(Ordering::Relaxed)
            && sent.is_some_and(|sent| {
                self.changed.load(Ordering::Relaxed) < sent && now - sent >= ECHO
            })
    }

    /// Reads the stream till it ends, `stop` is set or another takes its place, and wakes the
    /// sync at each change.
    fn read(&self, client: &Client, stop: &AtomicBool, wake: &Sender<Wake>) -> Result<()> {
        const TYPES: [&str; 3] = ["Email", "Mailbox", "ContactCard"];
        let types = match client.session.contacts_account() {
            Some(_) => &TYPES[..],
            None => &TYPES[..2],
        };
        let Some(mut events) = client.events(&types.join(","), PING)? else {
            return Ok(());
        };
        log::info!("sync: listening for the server's changes");
        // What came since the pass that started it, it doesn't tell of.
        if wake.send(Wake::Server).is_err() {
            return Ok(());
        }
        while let Some(event) = events.next()? {
            // Stopped, or another stream took its place: this one goes (within a ping).
            if stop.load(Ordering::Relaxed) || self.retired.load(Ordering::Relaxed) {
                return Ok(());
            }
            let now = Utc::now().timestamp();
            self.heard.store(now, Ordering::Relaxed);
            let told = event.is_some_and(|change| {
                (change.changed.values())
                    .any(|types| TYPES.iter().any(|it| types.contains_key(*it)))
            });
            if told {
                self.changed.store(now, Ordering::Relaxed);
                if wake.send(Wake::Server).is_err() {
                    return Ok(());
                }
            }
        }
        Ok(())
    }

    pub(super) fn should_wait(&self, now: i64) -> bool {
        // A failed stream wakes the sync. Let polling take over before reconnecting.
        let failed = !self.running.load(Ordering::Relaxed);
        let quiet = now - self.heard.load(Ordering::Relaxed);
        self.fresh(now) || (failed && quiet < POLL.as_secs() as i64)
    }
}

impl Engine {
    /// How long it waits for a wake before looking anyway: longer while the push stream is
    /// heard from.
    pub(super) fn poll(&self) -> Duration {
        let now = Utc::now().timestamp();
        let pushing = !self.deaf() && self.push.as_ref().is_some_and(|push| push.fresh(now));
        if pushing { POLL_WITH_PUSH } else { POLL }
    }

    /// Lets go of the change sent from here (`echo`) once the push stream has told of a change
    /// since, or when there's no stream to tell of it.
    pub(super) fn heard_echo(&mut self) {
        let told = match &self.push {
            Some(push) if push.running.load(Ordering::Relaxed) => {
                (self.echo).is_some_and(|sent| push.changed.load(Ordering::Relaxed) >= sent)
            }
            _ => true,
        };
        if told {
            self.echo = None;
        }
    }

    /// Whether the push stream is deaf to what was sent from here (`Push::deaf`).
    pub(super) fn deaf(&self) -> bool {
        let now = Utc::now().timestamp();
        (self.push.as_ref()).is_some_and(|push| push.deaf(self.echo, now))
    }

    /// The push stream, listened to on a thread of its own, started again if it ended or went
    /// quiet.
    pub(super) fn listen(&mut self, client: &Arc<Client>) {
        let now = Utc::now().timestamp();
        if client.session.event_source_url.is_empty() {
            return;
        }
        if let Some(push) = &self.push {
            if push.deaf(self.echo, now) {
                log::warn!(
                    "sync: the push stream told of no change in {ECHO} s, only pinged: \
                     starting it again"
                );
            } else if push.should_wait(now) {
                return;
            }
            // Silent, its thread may still be reading: it's let go too.
            push.retire();
        }
        // What was sent before a new stream is no stream's to tell of: the pass that starts it
        // has asked the server.
        self.echo = None;
        let push = Push::new(now);
        let (stream, wake) = (push.clone(), self.wake.clone());
        let (stop, client) = (self.stop.clone(), client.clone());
        let started = std::thread::Builder::new()
            .name("sync push".into())
            .spawn(move || {
                // However it ends, a panic too, the sync is told, so it starts it again (or looks
                // without it), unless another took its place.
                let _ended = DropGuard::new((stream.clone(), wake.clone()), |(stream, wake)| {
                    stream.running.store(false, Ordering::Relaxed);
                    if !stream.retired.load(Ordering::Relaxed) {
                        wake.send(Wake::Server).ok();
                    }
                });
                if let Err(error) = stream.read(&client, &stop, &wake) {
                    log::warn!("sync: the push stream ended: {error:#}");
                }
            });
        if started.is_ok() {
            self.push = Some(push);
        }
    }
}
