//! The message a forward forwards, while it's written: under the signature, in the box it's in
//! once it's sent and read (`email_view::forward_box`; the operator's pick in
//! `references/forward-writing.html`, As it's read), what it forwards in turn in a box under it,
//! and the message's files in the last one (`files.rs`). It isn't edited: what's kept in the
//! draft and sent is the text it started with (`Rich::split_forward`), whatever's shown of it.
//!
//! Its images are drawn where the original's load now (`images_load`), as mine will show them in
//! Sent, and are chips elsewhere, or with the original not here to ask.
//!
//! The keyboard stays with what's written: the mouse selects in the forward, opens its links and
//! their menus, without its texts taking it (`TextField::leave_keyboard`). ⌘C copies what's
//! selected, till something's written or clicked.

use gpui::{
    AnyElement, App, Context, MouseButton, MouseDownEvent, Subscription, Window, prelude::*, px,
};

use super::ComposeView;
use crate::LogErr;
use crate::debug_log;
use crate::email_view::{
    self, BOX_INSET, ForwardText, Images, SHEET_PADDING, forward_box, images_load,
};
use crate::mail::{self, MailEvent};
use crate::rich::{Forward, Rich};
use crate::store::{Email, EmailId, StoreContext as _};
use crate::text_field::Copy;
use crate::theme::Theme;

pub(super) struct Forwarded {
    /// As it's kept in the draft and sent: the line that says so, its header and its text.
    pub(super) rich: Rich,
    /// It as it's read, then what it forwards in turn.
    texts: Vec<ForwardText>,
    images: Images,
    /// Its images load, and up to how big its square ones are left out, as it was shown last.
    shown: (bool, u32),
    _changes: [Subscription; 2],
}

impl ComposeView {
    /// Shows `rich`, the message forwarded (`Rich::as_forwards` reads it).
    pub(super) fn forward(&mut self, rich: Rich, cx: &mut Context<Self>) {
        let _changes = [
            // Its sender approved or blocked, it in Spam: its images. A contact's name: its memo.
            cx.subscribe(&mail::mail(cx), |this, _, event, cx| {
                if matches!(event, MailEvent::Changed) {
                    this.refresh_forwarded(cx);
                }
            }),
            crate::images::observe_small_squares(cx, |this: &mut Self, cx| {
                this.refresh_forwarded(cx)
            }),
        ];
        // Whose attachments its inline images are.
        let images = Images::of(self.forward_of.unwrap_or(EmailId(0)));
        self.forwarded = Some(Forwarded {
            rich,
            texts: Vec::new(),
            images,
            shown: (false, 0),
            _changes,
        });
        self.show_forwarded(cx);
    }

    /// The message it forwards, if it's still here.
    fn original(&self, cx: &App) -> Option<Email> {
        (cx.store().email(self.forward_of?))
            .log_err("read what's forwarded")
            .flatten()
    }

    fn show_forwarded(&mut self, cx: &mut Context<Self>) {
        let original = self.original(cx).filter(|it| images_load(cx.store(), it));
        let small_squares = crate::images::small_squares(cx);
        let Some(forwarded) = &mut self.forwarded else {
            return;
        };
        forwarded.shown = (original.is_some(), small_squares);
        let read = forwards(&forwarded.rich, original.is_some(), small_squares);
        email_view::show_forwards(
            &mut forwarded.texts,
            read,
            &forwarded.images,
            original.as_ref(),
            small_squares,
            cx,
        );
        for text in &forwarded.texts {
            text.body.update(cx, |field, _| field.leave_keyboard());
        }
        self.read_forwarded_memos(cx);
        cx.notify();
    }

    /// Shows it again if its images load now, or don't any more; its memos either way.
    fn refresh_forwarded(&mut self, cx: &mut Context<Self>) {
        let loads = (self.original(cx)).is_some_and(|original| images_load(cx.store(), &original));
        let now = (loads, crate::images::small_squares(cx));
        if (self.forwarded.as_ref()).is_some_and(|forwarded| forwarded.shown != now) {
            debug_log(format_args!(
                "compose: the forward's images {}",
                if loads { "load" } else { "don't load" }
            ));
            self.show_forwarded(cx);
        } else {
            self.read_forwarded_memos(cx);
        }
    }

    /// Its memos: a subject only where it isn't the message's, as that's written now.
    pub(super) fn read_forwarded_memos(&mut self, cx: &mut Context<Self>) {
        let subject = self.subject.read(cx).text().to_string();
        if let Some(forwarded) = &mut self.forwarded {
            email_view::read_memos(&mut forwarded.texts, "compose", &subject, cx);
            cx.notify();
        }
    }

    /// Takes the inline image `content_id` out of it: its file was taken off the message.
    pub(super) fn leave_out_image(&mut self, content_id: &str, cx: &mut Context<Self>) {
        if let Some(forwarded) = &mut self.forwarded {
            forwarded.rich =
                (forwarded.rich).with_inline_images(|id, _| (id == content_id).then(String::new));
            self.show_forwarded(cx);
            self.edited(cx);
        }
    }

    /// The mouse pressed in it, to select there: nothing is selected in the field with the
    /// keyboard any more, so ⌘C copies this and typing replaces nothing.
    fn press_forwarded(&mut self, event: &MouseDownEvent, _: &mut Window, cx: &mut Context<Self>) {
        if event.button == MouseButton::Left {
            for field in self.fields() {
                field.update(cx, |field, cx| field.collapse_selection(cx));
            }
        }
    }

    /// Nothing selected in it: something was written, or clicked.
    pub(super) fn unselect_forwarded(&self, cx: &mut Context<Self>) {
        for text in self.forwarded.iter().flat_map(|forwarded| &forwarded.texts) {
            (text.body).update(cx, |field, cx| field.collapse_selection(cx));
        }
    }

    /// ⌘C with something selected in it, and nothing in the field with the keyboard.
    pub(super) fn copy_forwarded(&mut self, _: &Copy, window: &mut Window, cx: &mut Context<Self>) {
        let in_field = (self.text_in_use(window, cx))
            .or_else(|| (self.focused_field(window, cx)).map(|field| self.field(field).clone()))
            .is_some_and(|field| !field.read(cx).selection().is_empty());
        let selected = (self.forwarded.iter().flat_map(|forwarded| &forwarded.texts))
            .find(|text| !text.body.read(cx).selection().is_empty())
            .filter(|_| !in_field);
        if let Some(text) = selected {
            (text.body.clone()).update(cx, |field, cx| field.copy_selection(cx));
            debug_log(format_args!("compose: copied from the forward"));
            cx.stop_propagation();
        }
    }

    /// Its boxes, under the signature, `files` in the last.
    pub(super) fn render_forwarded(
        &self,
        mut files: Option<AnyElement>,
        theme: &Theme,
        cx: &mut Context<Self>,
    ) -> Vec<AnyElement> {
        let Some(forwarded) = &self.forwarded else {
            return Vec::new();
        };
        let last = forwarded.texts.len();
        let email = forwarded.images.email_id.get();
        (forwarded.texts.iter().enumerate())
            .map(|(index, text)| {
                let number = index + 1;
                let last = number == last;
                let notice = last
                    .then(|| email_view::image_notice(&forwarded.images.notice, theme))
                    .flatten();
                forward_box(text, number, "compose", email, theme)
                    // Out in the sheet's padding, its text where what's written is.
                    .mx(px(BOX_INSET - SHEET_PADDING))
                    .cursor_default()
                    // Not the sheet's: a click here doesn't take the cursor to the text's end.
                    .on_mouse_down(MouseButton::Left, |_, window, cx| {
                        window.prevent_default();
                        cx.stop_propagation();
                    })
                    .capture_any_mouse_down(cx.listener(Self::press_forwarded))
                    .children(notice)
                    .children(files.take_if(|_| last))
                    .into_any_element()
            })
            .collect()
    }
}

/// The forwards in `rich` as they're read: without decoration where their images don't load, nor
/// the small squares their HTML gives a size (`Texts::show`).
fn forwards(rich: &Rich, images_load: bool, small_squares: u32) -> Vec<Forward> {
    let shown = match images_load {
        true => rich.clone(),
        false => rich.without_decoration(),
    };
    (shown.without_small_squares(small_squares))
        .as_forwards()
        .unwrap_or_default()
}
