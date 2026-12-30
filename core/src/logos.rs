//! Company logos, for approved contacts who have no picture of their own: the one their domain
//! publishes for its mail (BIMI, `logos/bimi.rs`), found by DNS (`logos/dns.rs`), fetched and
//! drawn small, and kept in the database by domain (`store/logos.rs`). A picture of theirs always
//! goes before it, and their drawn face stands in where there's no logo.
//!
//! They're looked up on a thread of its own with a connection of its own (`start`), one domain at
//! a time: as someone's approved or gets another address (`Running::poke`), and again every week,
//! or month where there was none. What couldn't be found out (offline, a server's error) leaves a
//! logo there is as it was, and is tried again within the hour, then less and less often. Nothing
//! of a contact goes out but their domain, to DNS; the logo comes from where its record says.
//!
//! Settings can turn them off, which forgets those there are. They're this Mac's, never on the
//! server: neither a contact's record nor their card has one.

pub mod bimi;
mod dns;

use std::collections::HashMap;
use std::io::{Cursor, Read as _};
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel};
use std::time::Duration;

use anyhow::Result;
use chrono::{DateTime, TimeDelta, Utc};
use image::{DynamicImage, ImageFormat};

use crate::contact_picture::SIDE;
use crate::store::{Contact, ContactStatus, Logo, Store};
use crate::{LogErr as _, debug_log, images};

/// The setting that says whether logos are looked up and shown. It's this Mac's, as the theme is.
const SETTING: &str = "company_logos";

/// The most a logo may be, in bytes, as it comes, and unpacked (an SVGZ).
const LARGEST: u64 = 1024 * 1024;
const LARGEST_UNPACKED: u64 = 4 * 1024 * 1024;

/// A name that has TXT records whenever DNS answers at all, asked for by the Mac itself all day.
/// Without a network, the resolver says of any name that it has none.
const HAS_RECORDS: &str = "apple.com";

/// Between one domain and the next.
const PAUSE: Duration = Duration::from_millis(50);
/// This many in a row not found out: the network's gone, so the rest wait this long.
const GIVES_UP_AFTER: usize = 4;
const AWAY: Duration = Duration::from_secs(5 * 60);
/// It looks for what's due this often at the least: a sleeping Mac's clock stops.
const LONGEST_WAIT: Duration = Duration::from_secs(60 * 60);

/// Whether logos are looked up and shown. They are unless turned off.
pub fn shows_logos(store: &Store) -> bool {
    let setting = store.setting(SETTING);
    let setting = setting
        .log_err("read whether company logos are shown")
        .flatten();
    setting.as_deref() != Some("off")
}

/// Turned off, those there are go.
pub fn set_shows_logos(on: bool, store: &Store) {
    let on_or_off = if on { "on" } else { "off" };
    store
        .set_setting(SETTING, on_or_off)
        .log_err("save whether company logos are shown");
    if !on {
        store.forget_logos().log_err("forget the company logos");
    }
    log::info!("company logos: {on_or_off}");
}

/// Where a contact's picture is from, for their page to say.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PictureSource {
    /// One of their own: set here, on another Mac, or on their card in the address book.
    Set,
    /// Their company's logo, by this domain's record.
    Logo(String),
    /// A spammer's, the same for all.
    Spammer,
    /// The face drawn for them.
    Drawn,
}

impl PictureSource {
    /// `contact`'s, `logo` being the one shown for them (`Store::logos`): none for an AI agent,
    /// whose mark is its own.
    pub fn of(contact: &Contact, logo: Option<&Logo>) -> Option<Self> {
        Some(match (contact.status(), logo) {
            (ContactStatus::Agent, _) => return None,
            _ if contact.has_picture => Self::Set,
            (ContactStatus::Spammer, _) => Self::Spammer,
            (_, Some(logo)) if !logo.off => Self::Logo(logo.found_at.clone()),
            _ => Self::Drawn,
        })
    }

    /// What it's called, and what more there is to say.
    pub fn says(&self) -> (&'static str, String) {
        match self {
            Self::Set => (
                "Photo",
                "Chosen by you, here or in your address book.".to_string(),
            ),
            Self::Logo(domain) => ("Company logo", format!("Published by {domain}.")),
            Self::Spammer => ("Spammer's picture", "The same for every one.".to_string()),
            Self::Drawn => (
                "Drawn face",
                "Made by Wavelope in place of a photo.".to_string(),
            ),
        }
    }
}

/// What looking up a domain's logo came to.
#[derive(Debug)]
pub enum Found {
    Logo {
        /// The domain whose record it is: the one asked for, or its organization's.
        at: String,
        url: String,
        /// A PNG, `SIDE` pixels square.
        picture: Vec<u8>,
    },
    /// It has none, or none that can be used.
    None,
    /// It couldn't be found out: tried again.
    Failed(anyhow::Error),
}

/// Why a logo wasn't fetched.
#[derive(Debug)]
pub enum Unfetched {
    /// It isn't there, or can't be used: asking again brings no more.
    Gone(String),
    Failed(anyhow::Error),
}

/// What's asked of the network, for the tests to stand in for.
pub trait Network {
    /// The TXT records at a name.
    fn txt(&mut self, name: &str) -> Result<Vec<String>>;
    /// What's at an `https` URL.
    fn get(&mut self, url: &str) -> Result<Vec<u8>, Unfetched>;
}

/// The network itself.
struct Real;

impl Network for Real {
    fn txt(&mut self, name: &str) -> Result<Vec<String>> {
        dns::txt(name)
    }

    fn get(&mut self, url: &str) -> Result<Vec<u8>, Unfetched> {
        images::fetch_https(url, LARGEST).map_err(|error| {
            let gone = error.is::<images::TooBig>()
                || matches!(
                    error.downcast_ref::<ureq::Error>(),
                    Some(
                        ureq::Error::StatusCode(400..=407 | 409..=428 | 430..=499)
                        | ureq::Error::RequireHttpsOnly(_)
                        | ureq::Error::BadUri(_),
                    )
                );
            match gone {
                true => Unfetched::Gone(format!("{error:#}")),
                false => Unfetched::Failed(error),
            }
        })
    }
}

/// A logo as it came, drawn: `SIDE` pixels square, whole, on white. Only an SVG is one, packed
/// (SVGZ) or not.
fn drawn(bytes: &[u8]) -> Result<Vec<u8>> {
    let mut unpacked = Vec::new();
    let svg = if bytes.starts_with(&[0x1f, 0x8b]) {
        flate2::read::GzDecoder::new(bytes)
            .take(LARGEST_UNPACKED + 1)
            .read_to_end(&mut unpacked)?;
        anyhow::ensure!(
            unpacked.len() as u64 <= LARGEST_UNPACKED,
            "too big unpacked"
        );
        &unpacked
    } else {
        bytes
    };
    let image = images::svg_on_white(svg, SIDE)?;
    let mut png = Vec::new();
    DynamicImage::ImageRgba8(image)
        .into_rgb8()
        .write_to(&mut Cursor::new(&mut png), ImageFormat::Png)?;
    Ok(png)
}

/// Domains' logos looked up, one after another: a logo many have the same (a company's domains)
/// is fetched once.
struct Lookup<'a> {
    network: &'a mut dyn Network,
    fetched: HashMap<String, Option<Vec<u8>>>,
    /// A record was found for this domain, whatever it says: DNS answers.
    answered: bool,
}

impl<'a> Lookup<'a> {
    fn new(network: &'a mut dyn Network) -> Self {
        Self {
            network,
            fetched: HashMap::new(),
            answered: false,
        }
    }

    fn txt(&mut self, name: &str) -> Result<Vec<String>> {
        let texts = self.network.txt(name)?;
        self.answered |= !texts.is_empty();
        Ok(texts)
    }

    fn find(&mut self, domain: &str) -> Found {
        self.answered = false;
        match self.record(domain) {
            Err(error) => Found::Failed(error),
            // Nothing at all: the domain has none, or there's no DNS to say so.
            Ok(None) if !self.answered => match self.txt(HAS_RECORDS) {
                Ok(_) if self.answered => Found::None,
                Ok(_) => Found::Failed(anyhow::anyhow!("there's no DNS")),
                Err(error) => Found::Failed(error),
            },
            Ok(None) => Found::None,
            Ok(Some((at, url))) => match self.picture(&url) {
                Err(error) => Found::Failed(error),
                Ok(None) => Found::None,
                Ok(Some(picture)) => Found::Logo { at, url, picture },
            },
        }
    }

    /// The logo `domain`'s record names, or its organization's, and whose it is.
    fn record(&mut self, domain: &str) -> Result<Option<(String, String)>> {
        let own = bimi::record(&self.txt(&bimi::logo_name(domain))?);
        let up = bimi::up_from(domain);
        // Nothing over it to have one.
        if own.is_none() && up.len() == 1 {
            return Ok(None);
        }
        if own == Some(bimi::Record::Declined) {
            return Ok(None);
        }
        let mut policies = Vec::new();
        for name in up {
            let policy = bimi::policy(&self.txt(&bimi::dmarc_name(name))?);
            policies.push((name, policy));
        }
        let Some(organization) = bimi::protected(&policies) else {
            return Ok(None);
        };
        let (at, record) = match own {
            Some(record) => (domain, Some(record)),
            None if organization == domain => return Ok(None),
            None => {
                let texts = self.txt(&bimi::logo_name(organization))?;
                (organization, bimi::record(&texts))
            }
        };
        Ok(match record {
            Some(bimi::Record::Logo(url)) => Some((at.to_string(), url)),
            Some(bimi::Record::Declined) | None => None,
        })
    }

    /// The logo at `url`, drawn; none, if there's none to use.
    fn picture(&mut self, url: &str) -> Result<Option<Vec<u8>>> {
        if let Some(fetched) = self.fetched.get(url) {
            return Ok(fetched.clone());
        }
        let https = (url.get(..8)).is_some_and(|start| start.eq_ignore_ascii_case("https://"));
        let picture = if !https {
            Err("not over HTTPS".to_string())
        } else {
            match self.network.get(url) {
                Ok(bytes) => drawn(&bytes).map_err(|error| format!("{error:#}")),
                Err(Unfetched::Gone(why)) => Err(why),
                Err(Unfetched::Failed(error)) => return Err(error),
            }
        };
        let picture = picture
            .map_err(|why| debug_log(format_args!("no logo at {url}: {why}")))
            .ok();
        self.fetched.insert(url.to_string(), picture.clone());
        Ok(picture)
    }
}

/// When a domain is looked up again: a week on with a logo, a month without; failed, in an hour,
/// then twice as long each time, a day at most. A little later by its name, so those looked up
/// together don't all come due together.
pub(crate) fn due_after(
    found: &Found,
    failures: u32,
    domain: &str,
    now: DateTime<Utc>,
) -> DateTime<Utc> {
    let hours = match found {
        Found::Logo { .. } => 7 * 24,
        Found::None => 30 * 24,
        Found::Failed(_) => (1_i64 << failures.saturating_sub(1).min(5)).min(24),
    };
    let sum = (domain.bytes()).fold(0_i64, |sum, byte| (sum * 31 + i64::from(byte)) % 1000);
    // Up to a seventh more.
    now + TimeDelta::minutes(hours * 60 + hours * 60 * sum / 7000)
}

/// How a pass went (`pass`).
#[derive(Debug, Default, PartialEq, Eq)]
struct Passed {
    looked_up: usize,
    with_logo: usize,
    failed: usize,
    /// The network's gone: the rest are for later.
    away: bool,
}

/// Looks up every domain that's due, `changed` called as what's shown changes, till `stopped`.
fn pass(
    store: &Store,
    network: &mut dyn Network,
    pause: Duration,
    stopped: &dyn Fn() -> bool,
    changed: &mut dyn FnMut(),
) -> Result<Passed> {
    let mut passed = Passed::default();
    let mut in_a_row = 0;
    let mut lookup = Lookup::new(network);
    for domain in store.due_logos(Utc::now())? {
        if stopped() {
            break;
        }
        let found = lookup.find(&domain);
        passed.looked_up += 1;
        match &found {
            Found::Logo { at, .. } => {
                passed.with_logo += 1;
                in_a_row = 0;
                debug_log(format_args!("found the logo of {domain}, by {at}"));
            }
            Found::None => in_a_row = 0,
            Found::Failed(error) => {
                passed.failed += 1;
                in_a_row += 1;
                debug_log(format_args!("couldn't look up {domain}'s logo: {error:#}"));
            }
        }
        if store.logo_checked(&domain, &found, Utc::now())? {
            changed();
        }
        if in_a_row == GIVES_UP_AFTER {
            passed.away = true;
            break;
        }
        std::thread::sleep(pause);
    }
    Ok(passed)
}

/// A front end's hold on the thread (`start`): dropped, it stops after the domain it's on.
pub struct Running {
    wake: Sender<()>,
    stop: Arc<AtomicBool>,
}

impl Running {
    /// Contacts may have changed: whoever's new is looked up.
    pub fn poke(&self) {
        self.wake.send(()).ok();
    }
}

impl Drop for Running {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        self.poke();
    }
}

/// Keeps the logos in the database at `path`, on a thread of its own: a hold on it, and a word
/// each time what's shown changes, for the front end's main thread. Off screen, or with
/// `WAVELOPE_LOGOS=off` (the end-to-end tests), nothing is looked up: it says nothing.
pub fn start(path: PathBuf) -> (Running, async_channel::Receiver<()>) {
    let (wake, woken) = channel();
    let (says, heard) = async_channel::unbounded();
    let stop = Arc::new(AtomicBool::new(false));
    let running = Running {
        wake,
        stop: stop.clone(),
    };
    let off = std::env::var_os("WAVELOPE_LOGOS").is_some_and(|value| value == "off");
    if !off && !crate::off_screen() {
        std::thread::Builder::new()
            .name("logos".into())
            .spawn(move || run(path, &woken, &stop, &says))
            .expect("failed to start looking up logos");
    }
    (running, heard)
}

#[allow(clippy::disallowed_methods)] // Real time: a thread's, and nothing on screen.
fn run(path: PathBuf, woken: &Receiver<()>, stop: &AtomicBool, says: &async_channel::Sender<()>) {
    let Some(store) = Store::open(&path).log_err("open the database for company logos") else {
        return;
    };
    let stopped = || stop.load(Ordering::Relaxed);
    while !stopped() {
        let passed = pass(&store, &mut Real, PAUSE, &stopped, &mut || {
            says.try_send(()).ok();
        })
        .log_err("look up company logos")
        .unwrap_or(Passed {
            away: true,
            ..Passed::default()
        });
        if passed.looked_up > 0 {
            log::info!(
                "looked up {} domains' logos: {} have one, {} failed",
                passed.looked_up,
                passed.with_logo,
                passed.failed
            );
        }
        if passed.away {
            // Whatever wakes it meanwhile: the network's no nearer.
            let until = std::time::Instant::now() + AWAY;
            while !stopped() {
                let left = until.saturating_duration_since(std::time::Instant::now());
                if woken.recv_timeout(left) == Err(RecvTimeoutError::Timeout) {
                    break;
                }
            }
            continue;
        }
        let due = (store.next_logo_due())
            .log_err("read when a logo is due")
            .flatten()
            .and_then(|due| (due - Utc::now()).to_std().ok())
            .map_or(LONGEST_WAIT, |wait| wait.min(LONGEST_WAIT));
        woken.recv_timeout(due.max(Duration::from_secs(1))).ok();
        // As many as came while it worked are one.
        while woken.try_recv().is_ok() {}
    }
}

#[cfg(test)]
mod tests;
