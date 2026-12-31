//! Under a message I sent an AI agent, till it answers: "Waiting for Claude to respond…", its
//! picture before it and for how many seconds after; or why it didn't, and Try again. A line for
//! each agent it went to. Once it answers, its message is there instead.

use std::time::Duration;

use gpui::{AnyElement, ClickEvent, Context, div, prelude::*, px};

use super::EmailView;
use crate::agents;
use crate::layout;
use crate::margin;
use crate::store::{AgentQuestion, ContactId, StoreContext as _, ThreadId};
use crate::theme::{Theme, ui_px};
use crate::ui::{self, ButtonKind};
use crate::{LogErr, avatars};

/// Over the lines, under the sheet; and between them.
const ABOVE: f32 = 16.;
const BETWEEN: f32 = 8.;
const PICTURE: f32 = 26.;
const SIZE: f32 = 15.;

/// What an agent hasn't answered, and its contact, whose picture is shown.
pub(super) struct Question {
    asked: AgentQuestion,
    contact: Option<ContactId>,
}

/// What the agents haven't answered in `thread`.
pub(super) fn questions(thread: ThreadId, cx: &gpui::App) -> Vec<Question> {
    let store = cx.store();
    (store.agent_questions_in(thread))
        .log_err("read what the agents are asked")
        .unwrap_or_default()
        .into_iter()
        .map(|asked| Question {
            contact: (store.agent_contact(asked.agent))
                .log_err("read an agent")
                .flatten(),
            asked,
        })
        .collect()
}

/// How long it's been, as it's said: `12 s`, `2 min 5 s`.
fn for_how_long(waited: Duration) -> String {
    match (waited.as_secs() / 60, waited.as_secs() % 60) {
        (0, seconds) => format!("{seconds} s"),
        (minutes, seconds) => format!("{minutes} min {seconds} s"),
    }
}

impl EmailView {
    /// While an agent's asked, the page is drawn again as another second has gone by.
    pub(super) fn count_seconds(&mut self, cx: &mut Context<Self>) {
        if self.counting {
            return;
        }
        let since = (self.questions.iter().map(|question| &question.asked))
            .filter(|question| question.error.is_none())
            .find_map(|question| agents::asked_at(question.email, question.agent, cx));
        let Some(since) = since else {
            return;
        };
        let into = crate::now(cx)
            .saturating_duration_since(since)
            .subsec_millis();
        self.counting = true;
        cx.spawn(async move |this, cx| {
            let next = Duration::from_millis(u64::from(1000 - into));
            cx.background_executor().timer(next).await;
            this.update(cx, |this, cx| {
                this.counting = false;
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    /// What's under the message at `index`: a line for each agent that hasn't answered it.
    pub(super) fn render_waiting(
        &self,
        index: usize,
        theme: &Theme,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let id = self.messages[index].email.id;
        let lines: Vec<AnyElement> = (self.questions.iter())
            .filter(|question| question.asked.email == id)
            .map(|question| self.render_question(question, theme, cx))
            .collect();
        (!lines.is_empty()).then(|| {
            div()
                .pt(px(ABOVE))
                .flex()
                .flex_col()
                .gap(px(BETWEEN))
                .children(lines)
                .into_any_element()
        })
    }

    fn render_question(
        &self,
        Question { asked, contact }: &Question,
        theme: &Theme,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let (id, kind) = (asked.email, asked.agent);
        let code = kind.code();
        let picture = contact.and_then(|contact| avatars::of(contact, cx));
        let line = div()
            .relative()
            .flex()
            .items_center()
            .justify_center()
            .gap(px(9.))
            .text_size(ui_px(SIZE))
            .text_color(theme.secondary_text)
            .child(margin::picture_of(PICTURE, picture, theme));
        let Some(why) = &asked.error else {
            let since = agents::asked_at(id, kind, cx);
            let waited = since.map_or_default(|since| {
                for_how_long(crate::now(cx).saturating_duration_since(since))
            });
            let words = div()
                .flex()
                .child(div().mr(px(4.)).child("Waiting for"))
                .child(
                    div()
                        .font_weight(gpui::FontWeight::SEMIBOLD)
                        .child(agents::name(kind.name(), theme)),
                )
                .child(div().ml(px(4.)).child("to respond…"));
            let what = format!("waiting for {code} under email {id}: {waited}");
            return line
                .child(words)
                .child(div().text_color(theme.placeholder).child(waited))
                .children(layout::logged(what))
                .into_any_element();
        };
        let again = ui::text_button(
            ("ask again", id.0 as u64),
            "Try again",
            ButtonKind::Plain,
            theme,
        )
        .relative()
        .on_click(cx.listener(move |_, _: &ClickEvent, _, cx| {
            cx.stop_propagation();
            // It has the view read its questions again, which is being updated here.
            cx.defer(move |cx| agents::try_again(id, kind, cx));
        }))
        .children(layout::logged(format!(
            "ask {code} again button of email {id}"
        )));
        line.child(div().min_w_0().text_color(theme.danger).child(why.clone()))
            .child(div().flex_none().child(again))
            .children(layout::logged(format!(
                "no answer from {code} under email {id}"
            )))
            .into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_wait_is_said_in_seconds_and_past_a_minute_in_minutes_too() {
        let said = |seconds| for_how_long(Duration::from_secs(seconds));
        assert_eq!(said(0), "0 s");
        assert_eq!(said(59), "59 s");
        assert_eq!(said(125), "2 min 5 s");
    }
}
