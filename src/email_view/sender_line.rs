//! Under the subject, what a thread says of its sender (`SenderNotice`; `references/
//! sender-fade.html`): "New sender: address" in a plain line, or Blocked, or Spam, and under it
//! the buttons, Approve, Block and Spam, Stop blocking, or Not spam. The window's top fades in, in
//! the same color (`sender_fade.rs`). Approved, say, with the thread still on the page, it folds
//! away and the sheets come up; undone, it's back.

use std::cell::Cell;
use std::rc::Rc;

use gpui::{Action, AnyElement, ClickEvent, Context, Window, div, prelude::*, px};

use super::{BAND_GAP, EmailView, HEADING_GAP};
use crate::domains;
use crate::keys::{ApproveSender, Block, Spam};
use crate::layout;
use crate::mail::SenderNotice;
use crate::sender_fade::{TURNS, ease_out_gently};
use crate::store::EmailId;
use crate::switch::Switch;
use crate::theme::{Theme, ui_px};
use crate::ui::{self, ButtonKind};

/// Between the subject and the line, and the line and the buttons.
const LINE_ABOVE: f32 = 7.;
const BUTTONS_ABOVE: f32 = 14.;

/// What's under the subject, coming and going.
#[derive(Default)]
pub(super) struct SenderLine {
    /// Whose message it's about, and what it says: kept while it folds away.
    says: Option<(EmailId, SenderNotice)>,
    /// How much of it shows: none until the thread's drawn first, then all of it at once.
    shows: Option<Switch>,
    /// How far out it is in this frame, eased.
    out: f32,
    /// How tall it was drawn, whole.
    height: Rc<Cell<f32>>,
}

impl EmailView {
    /// Whose message in the thread it says something of, by its place, and what: the first that
    /// came in from a sender who isn't approved, or in Spam the first that came in.
    fn noticed(&self) -> Option<(usize, SenderNotice)> {
        (self.messages.iter().enumerate()).find_map(|(index, message)| {
            Some((
                index,
                SenderNotice::of(&message.email, message.sender.as_ref())?,
            ))
        })
    }

    /// What the thread says of its sender, for the window's fade.
    pub fn sender_notice(&self) -> Option<SenderNotice> {
        self.noticed().map(|(_, notice)| notice)
    }

    /// Before a frame's drawn: what's under the subject now, and how much of it shows.
    pub(super) fn follow_sender_line(&mut self, window: &Window, cx: &Context<Self>) {
        let noticed = (self.noticed()).map(|(index, says)| (self.messages[index].email.id, says));
        let line = &mut self.sender_line;
        let over = (line.shows.is_some() && !cx.reduce_motion()).then_some(TURNS);
        let switch = line.shows.get_or_insert_default();
        let (shown, moving) = switch.go(noticed.is_some(), over, crate::now(cx));
        line.out = ease_out_gently(shown);
        if moving {
            window.request_animation_frame();
        }
        match noticed {
            Some(_) => line.says = noticed,
            None if !moving => line.says = None,
            None => {}
        }
    }

    /// It, from the subject to the first sheet: the line, the thread it was written in if it's
    /// held out of one, and the buttons. A button acts on the sender's message (it becomes the
    /// current one). The address (the first thing to check on spam: C copies it) is the whole of
    /// it; a click shows its contact's page. Folding away, none of it can be clicked. None with
    /// nothing to say.
    pub(super) fn render_sender_line(
        &self,
        theme: &Theme,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let SenderLine {
            says, out, height, ..
        } = &self.sender_line;
        let (id, notice) = (*says)?;
        let index = (self.messages.iter()).position(|message| message.email.id == id)?;
        let live = self.sender_notice().is_some();
        let color = theme.sender_notice(notice).text;
        let line = div()
            .max_w_full()
            .flex()
            .flex_wrap()
            .justify_center()
            .gap_x(px(5.))
            .text_size(ui_px(18.))
            .line_height(ui_px(25.75))
            .child(
                div()
                    .flex_none()
                    .font_weight(gpui::FontWeight::SEMIBOLD)
                    .text_color(color)
                    .child(format!("{}:", notice.name())),
            )
            .child(self.render_address(index))
            .children(self.render_other_form(index, theme));
        let buttons = (self.sender_buttons(id, notice, live, theme, cx).into_iter())
            .fold(div().flex().gap(px(8.)), |row, button| row.child(button));
        let whole = div()
            .relative()
            .flex_none()
            .w_full()
            .pt(px(LINE_ABOVE))
            .pb(px(BAND_GAP))
            .flex()
            .flex_col()
            .items_center()
            .child({
                let height = height.clone();
                layout::on_drawn(move |bounds, _, _| height.set(bounds.size.height.as_f32()))
            })
            .child(line)
            .children(self.render_written_in(theme.heading, theme))
            .child(div().pt(px(BUTTONS_ABOVE)).child(buttons))
            // Where it is, for the e2e test.
            .when(live, |this| {
                this.children(layout::logged(format!("band of email {id}")))
            });
        if *out >= 1. {
            return Some(whole.into_any_element());
        }
        // On its way: as tall as it's out, from the room there is without it.
        let tall = HEADING_GAP + (height.get() - HEADING_GAP) * out;
        Some(
            div()
                .h(px(tall.max(0.)))
                .overflow_hidden()
                .flex()
                .flex_col()
                .opacity(*out)
                .child(whole)
                .into_any_element(),
        )
    }

    /// The domain's `xn--` form beside an address whose letters may look like another's
    /// (`domains::lookalike`).
    fn render_other_form(&self, index: usize, theme: &Theme) -> Option<impl IntoElement> {
        let email = &self.messages[index].email;
        let form = domains::lookalike(&email.from.email)?;
        let logged = layout::logged(format!("other form of the address of email {}", email.id));
        Some(
            div()
                .relative()
                .min_w_0()
                .text_color(theme.secondary_text)
                .child(form)
                .children(logged),
        )
    }

    /// The buttons: what `q` does (`SenderNotice::way_out`), and for a new sender, Block and
    /// Spam (`x`: this thread, and they're a spammer).
    /// (`e` blocks from Spam too, without a button. In Blocked it does nothing.)
    fn sender_buttons(
        &self,
        email: EmailId,
        notice: SenderNotice,
        live: bool,
        theme: &Theme,
        cx: &mut Context<Self>,
    ) -> Vec<AnyElement> {
        let button = |id: &'static str, label, key, kind, action: Box<dyn Action>| {
            ui::key_button(id, label, key, kind, theme)
                .relative()
                .when(live, |this| {
                    this.on_click(cx.listener(move |this, _: &ClickEvent, window, cx| {
                        // Gone meanwhile, it isn't done to another in its place.
                        if this.pick(email, cx) {
                            window.dispatch_action(action.boxed_clone(), cx);
                        }
                    }))
                    // Where it is, for the e2e test to click: `approve button`, `block button`,
                    // `spam button`, `stop blocking button`, `not spam button`.
                    .children(layout::logged(format!("{id} button")))
                })
                .into_any_element()
        };
        let id = match notice {
            SenderNotice::NewSender => "approve",
            SenderNotice::Blocked => "stop blocking",
            SenderNotice::Spam => "not spam",
        };
        let way_out = button(
            id,
            notice.way_out(),
            "Q",
            ButtonKind::Plain,
            Box::new(ApproveSender),
        );
        let mut buttons = vec![way_out];
        if notice == SenderNotice::NewSender {
            buttons.push(button(
                "block",
                "Block",
                "E",
                ButtonKind::Danger,
                Box::new(Block),
            ));
            buttons.push(button(
                "spam",
                "Spam",
                "X",
                ButtonKind::Danger,
                Box::new(Spam),
            ));
        }
        buttons
    }
}
