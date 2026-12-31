//! Attachments download only when you open one. Until then the database has just their name,
//! type and size. The first open downloads it to the Attachments folder next to the database;
//! later ones open that copy.
//!
//! The sample's mail has its blobs in the database (`Store::mock_blob`); mail from the server has
//! them there, downloaded in the background (`downloads.rs`).
//!
//! One can be saved to the Downloads folder too, or all of a message's in a folder there: the
//! core's `attachments`, which says what each file is as well.

use std::path::PathBuf;

use anyhow::Result;
use gpui::App;

use crate::store::{Attachment, StoreContext as _};
pub use wavelope_core::attachments::*;

/// What became of a file to open.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Opened {
    InItsApp,
    /// It could run (`runs`), so it's shown in the Finder.
    InTheFinder,
}

/// Opens `attachment` in its app, downloaded first if it isn't, then tells `done` what came of
/// it. What macOS would run is shown in the Finder, never opened.
pub fn open(
    attachment: Attachment,
    cx: &mut App,
    done: impl FnOnce(Result<Opened>, &mut App) + 'static,
) {
    crate::downloads::fetch(&attachment.clone(), cx, move |fetched, cx| {
        let opening = (fetched.clone())
            .map_err(anyhow::Error::msg)
            .and_then(|path| Ok(path.canonicalize()?))
            // Downloaded by an older Wavelope, it isn't marked yet.
            .and_then(|path| crate::quarantine::mark(&path).map(|()| path))
            .map(|path| match runs(&path) {
                true => (
                    Opened::InTheFinder,
                    crate::opening::in_the_finder(&path, cx),
                ),
                false => (Opened::InItsApp, crate::opening::file(&path, None, cx)),
            });
        cx.spawn(async move |cx| {
            let opened = match opening {
                Ok((how, opening)) => opening.await.map(|()| how),
                Err(error) => Err(error),
            };
            match &opened {
                Ok(Opened::InItsApp) => log::info!("opened attachment {}", attachment.id),
                Ok(Opened::InTheFinder) => {
                    log::info!(
                        "attachment {} could run: shown in the Finder",
                        attachment.id
                    )
                }
                Err(_) => {}
            }
            cx.update(|cx| done(opened, cx));
        })
        .detach();
    });
}

/// The icon for `attachment`'s kind.
pub fn kind_icon(attachment: &Attachment) -> &'static str {
    match kind(attachment) {
        Kind::Picture => "icons/file-image.svg",
        Kind::Archive => "icons/file-archive.svg",
        Kind::Document => "icons/file-text.svg",
        Kind::Other => "icons/file.svg",
    }
}

/// Where a copy is saved: the Downloads folder (off screen, under the tests, one beside the
/// database, so they never reach the Mac's).
pub fn downloads_dir(cx: &App) -> PathBuf {
    if crate::off_screen() {
        return cx.store().attachments_dir().with_file_name("Downloads");
    }
    let home = PathBuf::from(std::env::var_os("HOME").unwrap_or_default());
    home.join("Downloads")
}
