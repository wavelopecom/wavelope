//! Company logos (`wavelope_core::logos`) in the app: the thread that looks them up started with
//! the database, woken as contacts change, and what it finds drawn (`avatars.rs`). Off screen it
//! never starts: the tests put logos in the database themselves (`changed`).

use std::path::PathBuf;

use gpui::{App, Global, Subscription, Task};
use wavelope_core::logos as core;
pub use wavelope_core::logos::PictureSource;

use crate::mail::{self, MailEvent};
use crate::store::StoreContext as _;

/// The app's hold on the thread: a gpui global.
struct Logos {
    running: core::Running,
    /// What hears from it, and what wakes it: gone with it.
    _heard: Task<()>,
    _poke: Subscription,
}

impl Global for Logos {}

/// Keeps the logos in the database at `path` from now on.
pub fn start(path: PathBuf, cx: &mut App) {
    let (running, heard) = core::start(path);
    let heard = cx.spawn(async move |cx| {
        while heard.recv().await.is_ok() {
            // As many as were found meanwhile are drawn together.
            while heard.try_recv().is_ok() {}
            cx.update(changed);
        }
    });
    // Someone approved, or given another address.
    let poke = cx.subscribe(&mail::mail(cx), |_, event, cx| {
        if !matches!(event, MailEvent::DraftChanged) {
            poke(cx);
        }
    });
    cx.set_global(Logos {
        running,
        _heard: heard,
        _poke: poke,
    });
}

fn poke(cx: &App) {
    if let Some(logos) = cx.try_global::<Logos>() {
        logos.running.poke();
    }
}

/// Logos were found, or are gone: pictures are drawn with those there are now.
pub fn changed(cx: &mut App) {
    crate::avatars::forget_logos(cx);
    cx.refresh_windows();
}

/// Whether logos are looked up and shown (Settings).
pub fn shown(cx: &App) -> bool {
    core::shows_logos(cx.store())
}

pub fn set_shown(on: bool, cx: &mut App) {
    core::set_shows_logos(on, cx.store());
    changed(cx);
    poke(cx);
}
