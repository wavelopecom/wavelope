//! A reply begun and closed is kept as a draft: under the message it answers, a line says so,
//! "Draft" and what's written in it, and a click goes on with it, as `r` on that message does
//! (`EmailView::reply`). Not while a reply's being written at the bottom of the thread.

use gpui::{AnyElement, ClickEvent, Context, FontWeight, div, prelude::*, px};

use super::EmailView;
use crate::LogErr;
use crate::compose::ComposeKind;
use crate::layout;
use crate::store::{KeptReply, StoreContext as _, ThreadId};
use crate::theme::{Theme, ui_px};
use crate::ui::icon;

/// Over the line, under the sheet (or what the agents haven't answered), clear of the pill that's
/// marking the message read, half under the sheet's edge.
const ABOVE: f32 = 24.;
const SIZE: f32 = 15.;
const ICON: f32 = 16.;

/// The replies kept in `thread`.
pub(super) fn replies(thread: ThreadId, cx: &gpui::App) -> Vec<KeptReply> {
    (cx.store().kept_replies(thread))
        .log_err("read the replies kept")
        .unwrap_or_default()
}

impl EmailView {
    /// Reads them again: one was saved, or closed.
    pub(super) fn read_kept_replies(&mut self, cx: &mut Context<Self>) {
        let kept = replies(self.thread, cx);
        if kept != self.kept_replies {
            self.kept_replies = kept;
            cx.notify();
        }
    }

    /// Under the message at `index`: the reply to it that's kept.
    pub(super) fn render_kept_reply(
        &self,
        index: usize,
        theme: &Theme,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let id = self.messages[index].email.id;
        if self.reply.is_some() {
            return None;
        }
        let kept = self.kept_replies.iter().find(|kept| kept.answers == id)?;
        let draft = kept.draft;
        let line = div()
            .id(("kept reply", draft.0 as u64))
            .relative()
            .min_w_0()
            .flex()
            .items_center()
            .gap(px(8.))
            .cursor_pointer()
            .text_size(ui_px(SIZE))
            .child(icon("icons/square-pen.svg", ICON, theme.accent))
            .child(
                div()
                    .flex_none()
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(theme.accent)
                    .child("Draft"),
            )
            .when(!kept.text.is_empty(), |line| {
                line.child(
                    div()
                        .min_w_0()
                        .truncate()
                        .text_color(theme.secondary_text)
                        .child(kept.text.clone()),
                )
            })
            .children(layout::logged(format!(
                "draft {draft} under email {id} it answers"
            )))
            .on_click(cx.listener(move |this, _: &ClickEvent, window, cx| {
                cx.stop_propagation();
                this.reply(ComposeKind::Draft(draft), window, cx)
                    .log_err("go on with a reply");
            }));
        Some(
            div()
                .pt(px(ABOVE))
                .flex()
                .justify_center()
                .child(line)
                .into_any_element(),
        )
    }
}
