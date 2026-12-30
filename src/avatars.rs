//! Contacts' pictures as they're drawn: their own, read from the database once
//! (`Store::contact_picture`), or without one their company's logo (`Store::logos`, found by
//! `logos.rs`), or without that their stand-in (`stand_in`): a spammer's, the same
//! for every spammer (a steaming pile, `assets/pictures/spammer.svg`), or anyone
//! else's face (`faces.rs`, in their colors). An AI agent's is its own mark (`assets/pictures/`).
//! Each is kept as gpui's image until it changes
//! (`forget`, as a contact is saved); who's a spammer, and who has a logo, is read again after
//! every change to the mail (`mail_changed`). Drawn in a circle by `margin::picture_of`: beside
//! their messages, on their rows in a list, on their card, on the index's, in the suggestions, on
//! their pills and in the memo.

use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use gpui::{App, Global, Image, ImageFormat};

use crate::LogErr;
use crate::agents::AgentKind;
use crate::debug_log;
use crate::faces;
use crate::logos::PictureSource;
use crate::store::{Contact, ContactId, Logo, StoreContext as _};

/// A spammer's picture: a steaming pile, brown in a dark outline under gray steam, on a
/// transparent ground so the picture's circle (`Theme::picture`) shows round it, light or
/// dark (`references/spammer-picture.html`, Classic). 192 points, as big as a face is drawn.
const SPAMMER: &[u8] = include_bytes!("../assets/pictures/spammer.svg");
/// The AI agents' marks, each on its ground to its corners (`assets/pictures/LICENSE.md`).
const CLAUDE: &[u8] = include_bytes!("../assets/pictures/claude.svg");
const CODEX: &[u8] = include_bytes!("../assets/pictures/codex.svg");

struct Avatars {
    /// Their own pictures (none: they have none).
    own: RefCell<HashMap<ContactId, Option<Arc<Image>>>>,
    /// The logo each contact's company has (`Store::logos`), read as it's next needed after a
    /// change, and each as it's drawn, by its domain.
    logos: RefCell<Option<HashMap<ContactId, Logo>>>,
    logo_images: RefCell<HashMap<String, Option<Arc<Image>>>>,
    /// Those last drawn with one, for the log to say when that changes.
    drawn_as_logos: RefCell<HashSet<ContactId>>,
    /// Their faces.
    faces: RefCell<HashMap<ContactId, Option<Arc<Image>>>>,
    /// Who's a spammer (`Store::spammers`), read as it's next needed after a change.
    spammers: RefCell<Option<HashSet<ContactId>>>,
    /// Those last drawn as one, for the log to say when that changes.
    drawn_as_spammers: RefCell<HashSet<ContactId>>,
    spammer: Arc<Image>,
    claude: Arc<Image>,
    codex: Arc<Image>,
    /// Me (`Contact::me`), read once: I'm always the same contact.
    me: RefCell<Option<Option<ContactId>>>,
}

impl Global for Avatars {}

pub fn init(cx: &mut App) {
    let svg = |svg: &[u8]| Arc::new(Image::from_bytes(ImageFormat::Svg, svg.to_vec()));
    cx.set_global(Avatars {
        own: RefCell::default(),
        logos: RefCell::default(),
        logo_images: RefCell::default(),
        drawn_as_logos: RefCell::default(),
        faces: RefCell::default(),
        spammers: RefCell::default(),
        drawn_as_spammers: RefCell::default(),
        spammer: svg(SPAMMER),
        claude: svg(CLAUDE),
        codex: svg(CODEX),
        me: RefCell::default(),
    });
}

/// Me (`Contact::me`): my picture beside my messages is mine.
pub fn me(cx: &App) -> Option<ContactId> {
    let avatars = cx.try_global::<Avatars>()?;
    *avatars.me.borrow_mut().get_or_insert_with(|| {
        let me = cx.store().me().log_err("read my card").flatten();
        me.map(|me| me.id)
    })
}

/// Contact `id`'s picture: their own, or without one their company's logo, or without that their
/// stand-in (none only for a contact who's gone, or who has no face).
pub fn of(id: ContactId, cx: &App) -> Option<Arc<Image>> {
    own(id, cx)
        .or_else(|| shown_logo(id, cx))
        .or_else(|| stand_in(id, cx))
}

/// Contact `id`'s picture beside a message that may not be theirs (`Store::doubt`): never the
/// logo, which would say it's their company's.
pub fn of_doubtful(id: ContactId, cx: &App) -> Option<Arc<Image>> {
    own(id, cx).or_else(|| stand_in(id, cx))
}

/// Where `contact`'s picture is from, for their page to say.
pub fn source(contact: &Contact, cx: &App) -> Option<PictureSource> {
    PictureSource::of(contact, logo(contact.id, cx).as_ref())
}

/// The logo contact `id`'s company has, shown or taken off them.
pub fn logo(id: ContactId, cx: &App) -> Option<Logo> {
    let avatars = cx.try_global::<Avatars>()?;
    let mut logos = avatars.logos.borrow_mut();
    let logos = logos.get_or_insert_with(|| {
        (cx.store().logos())
            .log_err("read who has a company logo")
            .unwrap_or_default()
    });
    logos.get(&id).cloned()
}

/// `logo` as it's drawn.
pub fn logo_image(logo: &Logo, cx: &App) -> Option<Arc<Image>> {
    let avatars = cx.try_global::<Avatars>()?;
    if let Some(kept) = avatars.logo_images.borrow().get(&logo.domain) {
        return kept.clone();
    }
    let image = (cx.store().logo(&logo.domain))
        .log_err("read a company logo")
        .flatten()
        .map(|png| Arc::new(Image::from_bytes(ImageFormat::Png, png)));
    (avatars.logo_images.borrow_mut()).insert(logo.domain.clone(), image.clone());
    image
}

/// Contact `id`'s logo, unless it was taken off. As that changes for them, `picture of contact N
/// is a company logo` or `… isn't a company logo any more`.
fn shown_logo(id: ContactId, cx: &App) -> Option<Arc<Image>> {
    let avatars = cx.try_global::<Avatars>()?;
    let image = logo(id, cx)
        .filter(|logo| !logo.off)
        .and_then(|logo| logo_image(&logo, cx));
    let mut drawn = avatars.drawn_as_logos.borrow_mut();
    if image.is_some() && drawn.insert(id) {
        debug_log(format_args!("picture of contact {id} is a company logo"));
    } else if image.is_none() && drawn.remove(&id) {
        debug_log(format_args!(
            "picture of contact {id} isn't a company logo any more"
        ));
    }
    image
}

/// The picture contact `id` has of their own.
fn own(id: ContactId, cx: &App) -> Option<Arc<Image>> {
    let avatars = cx.try_global::<Avatars>()?;
    let kept = avatars.own.borrow().get(&id).cloned();
    match kept {
        Some(own) => own,
        None => {
            let own = cx
                .store()
                .contact_picture(id)
                .log_err(format_args!("read the picture of contact {id}"))
                .flatten()
                .map(|png| {
                    debug_log(format_args!("loaded the picture of contact {id}"));
                    Arc::new(Image::from_bytes(ImageFormat::Png, png))
                });
            avatars.own.borrow_mut().insert(id, own.clone());
            own
        }
    }
}

/// Contact `id`'s picture where they have none of their own, nor a logo (the editor shows it
/// where there's none): a spammer's is the spammer's, not a face made for them; anyone else's,
/// their face. As that changes for them, `picture of contact N is a spammer's` or `… is their
/// face again`.
pub fn stand_in(id: ContactId, cx: &App) -> Option<Arc<Image>> {
    let avatars = cx.try_global::<Avatars>()?;
    let spammer = {
        let mut spammers = avatars.spammers.borrow_mut();
        let spammers = spammers.get_or_insert_with(|| {
            (cx.store().spammers())
                .log_err("read the spammers")
                .unwrap_or_default()
        });
        spammers.contains(&id)
    };
    let mut drawn = avatars.drawn_as_spammers.borrow_mut();
    if spammer && drawn.insert(id) {
        debug_log(format_args!("picture of contact {id} is a spammer's"));
    } else if !spammer && drawn.remove(&id) {
        debug_log(format_args!("picture of contact {id} is their face again"));
    }
    if spammer {
        return Some(avatars.spammer.clone());
    }
    face(id, cx)
}

/// Contact `id`'s face, as it's made for them (`faces.rs`), or an agent's mark.
fn face(id: ContactId, cx: &App) -> Option<Arc<Image>> {
    let avatars = cx.try_global::<Avatars>()?;
    if let Some(kept) = avatars.faces.borrow().get(&id) {
        return kept.clone();
    }
    let agent = (cx.store().contact(id))
        .log_err(format_args!("read contact {id}"))
        .flatten()
        .and_then(|contact| contact.agent);
    let mark = agent.map(|agent| match agent {
        AgentKind::Claude => avatars.claude.clone(),
        AgentKind::Codex => avatars.codex.clone(),
    });
    let made = || {
        cx.store()
            .contact_face(id)
            .log_err(format_args!("read the face of contact {id}"))
            .flatten()
            .map(|face| Arc::new(Image::from_bytes(ImageFormat::Png, face.png(faces::SIDE))))
    };
    let face = mark.or_else(made);
    avatars.faces.borrow_mut().insert(id, face.clone());
    face
}

/// Contact `id`'s picture changed: it's read again when it's drawn next.
pub fn forget(id: ContactId, cx: &App) {
    if let Some(avatars) = cx.try_global::<Avatars>() {
        avatars.own.borrow_mut().remove(&id);
        avatars.logos.borrow_mut().take();
        avatars.faces.borrow_mut().remove(&id);
    }
}

/// Pictures and faces changed on another Mac or on a card, whoever's: all are read again when
/// they're drawn next.
pub fn forget_all(cx: &App) {
    if let Some(avatars) = cx.try_global::<Avatars>() {
        avatars.own.borrow_mut().clear();
        avatars.faces.borrow_mut().clear();
    }
}

/// Company logos were found, or are gone: they're read again when they're drawn next.
pub fn forget_logos(cx: &App) {
    if let Some(avatars) = cx.try_global::<Avatars>() {
        avatars.logos.borrow_mut().take();
        avatars.logo_images.borrow_mut().clear();
    }
}

/// The mail changed, and who's a spammer, or approved and so has a logo, may have: it's read
/// again as a picture's next drawn.
pub fn mail_changed(cx: &App) {
    if let Some(avatars) = cx.try_global::<Avatars>() {
        avatars.spammers.borrow_mut().take();
        avatars.logos.borrow_mut().take();
    }
}
