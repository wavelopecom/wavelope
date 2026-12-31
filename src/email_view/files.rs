//! A message's attachments, in the box under its text: opening one, saving one or all of them to
//! Downloads, and their rows.

use std::path::Path;

use anyhow::Result;
use gpui::{
    AnyElement, App, AppContext as _, ClickEvent, Context, SharedString, div, prelude::*, px,
    relative,
};

use crate::attachments::{self, Opened};
use crate::debug_log;
use crate::downloads::Fetched;
use crate::format;
use crate::layout;
use crate::memo;
use crate::store::{Attachment, EmailId};
use crate::theme::{Theme, ui_px};
use crate::ui::{self, icon};

use super::{
    BOX_ABOVE, BOX_INSET, BOX_LINE, BOX_TOP, EmailView, LABEL_HEIGHT, LABEL_PADDING, Message,
    NESTED_INSET, ROW_BUTTON, ROW_BUTTON_OUT, ROW_GLYPH, ROW_PADDING, SHEET_PADDING, box_label,
    box_line,
};

/// An attachment's row, for its download to come up under the mouse (`group_hover`).
pub(super) const ATTACHMENT_ROW: &str = "attachment row";

/// A message's attachments as listed under it (`attachments::listed`): its files, and those of
/// its inline images that name their file or failed to load.
pub(super) fn listed_attachments(message: &Message) -> Vec<&Attachment> {
    let failed = message.texts.images.failed.borrow();
    (message.email.attachments.iter())
        .filter(|attachment| {
            attachments::listed(attachment, &message.texts.inline, failed.images())
        })
        .collect()
}

/// What became of saving each of a message's attachments.
type Outcome = Vec<(Attachment, Result<()>)>;

/// Copies the files that came (`fetched`) into a new folder in `dir` named after `subject`.
fn save_together(
    email_id: EmailId,
    fetched: Vec<(Attachment, Fetched)>,
    dir: &Path,
    subject: &str,
) -> Outcome {
    let folder = match fetched.iter().any(|(_, result)| result.is_ok()) {
        true => attachments::make_folder(dir, subject).map_err(|error| format!("{error:#}")),
        false => Err(String::new()),
    };
    let outcome: Outcome = (fetched.into_iter())
        .map(|(attachment, result)| {
            let saved = result
                .and_then(|path| folder.clone().map(|folder| (path, folder)))
                .map_err(anyhow::Error::msg)
                .and_then(|(path, folder)| {
                    attachments::save_copy(&path, &folder, &attachment.name)
                });
            (attachment, saved.map(|_| ()))
        })
        .collect();
    if let Ok(folder) = &folder {
        let count = outcome.iter().filter(|(_, saved)| saved.is_ok()).count();
        let count = format::counted(count, "attachment", "attachments");
        log::info!("saved {count} of email {email_id} to a folder in Downloads");
        debug_log(format_args!(
            "saved the attachments of email {email_id} in {}",
            folder.display()
        ));
    }
    outcome
}

impl EmailView {
    /// Attachment `id` of message `email_id`, as it is now.
    fn attachment(&self, email_id: EmailId, id: i64) -> Option<Attachment> {
        let message = &self.messages[self.position(email_id)?];
        let mut attachments = message.email.attachments.iter();
        attachments.find(|attachment| attachment.id == id).cloned()
    }

    /// Opens attachment `id` of message `email_id`, downloaded first if it isn't (from the
    /// server, in the background: its row shows how far it's come).
    pub(super) fn open_attachment(&mut self, email_id: EmailId, id: i64, cx: &mut Context<Self>) {
        let Some(attachment) = self.attachment(email_id, id) else {
            return;
        };
        self.forget_notice(email_id);
        let view = cx.entity().downgrade();
        let name = attachments::shown_name(&attachment.name);
        attachments::open(attachment, cx, move |opened, cx| {
            // Closed meanwhile: nothing to show it on.
            view.update(cx, |this, cx| {
                this.opened_attachment(email_id, &name, opened, cx)
            })
            .ok();
        });
        cx.notify();
    }

    /// What went wrong with message `email_id`'s files before isn't said any more.
    fn forget_notice(&mut self, email_id: EmailId) {
        if let Some(message) = self.message_mut(email_id) {
            message.notice = None;
        }
    }

    /// What became of opening the attachment `name` of message `email_id`: a notice if it
    /// failed or was only shown in the Finder, and its row as it is now (downloaded).
    pub(super) fn opened_attachment(
        &mut self,
        email_id: EmailId,
        name: &str,
        opened: Result<Opened>,
        cx: &mut Context<Self>,
    ) {
        let Some(message) = self.message_mut(email_id) else {
            return;
        };
        match opened {
            Ok(Opened::InItsApp) => {}
            Ok(Opened::InTheFinder) => {
                message.notice = Some(attachments::not_opened(name).into());
            }
            Err(error) => {
                log::error!("failed to open {name}: {error:#}");
                message.notice = Some(format!("Couldn't open {name}: {error:#}.").into());
            }
        }
        message.read_attachments(cx);
        cx.notify();
    }

    /// Saves a copy of attachment `id` of message `email_id` to Downloads, downloading it first
    /// if it isn't, under a name that isn't taken there (`attachments::save_copy`).
    pub(super) fn save_attachment(&mut self, email_id: EmailId, id: i64, cx: &mut Context<Self>) {
        let Some(attachment) = self.attachment(email_id, id) else {
            return;
        };
        self.forget_notice(email_id);
        let view = cx.entity().downgrade();
        let dir = attachments::downloads_dir(cx);
        crate::downloads::fetch(&attachment.clone(), cx, move |result, cx| {
            let result = result.clone();
            let copy = move || {
                let saved = (result.map_err(anyhow::Error::msg))
                    .and_then(|path| attachments::save_copy(&path, &dir, &attachment.name));
                if let Ok(path) = &saved {
                    log::info!("saved attachment {id} to Downloads");
                    debug_log(format_args!("saved attachment {id} as {}", path.display()));
                }
                vec![(attachment, saved.map(|_| ()))]
            };
            Self::copy_out_of_the_way(view, email_id, copy, cx);
        });
        cx.notify();
    }

    /// Saves all the attachments of message `email_id` (as listed: `listed_attachments`) to a new
    /// folder in Downloads named after its subject (`attachments::make_folder`), downloading
    /// those that aren't first. The folder is made once they've come, if any has.
    pub(super) fn save_all_attachments(&mut self, email_id: EmailId, cx: &mut Context<Self>) {
        self.forget_notice(email_id);
        let Some(index) = self.position(email_id) else {
            return;
        };
        let message = &self.messages[index];
        let subject = message.email.subject.clone();
        let listed: Vec<Attachment> = listed_attachments(message).into_iter().cloned().collect();
        let view = cx.entity().downgrade();
        let dir = attachments::downloads_dir(cx);
        crate::downloads::fetch_each(listed, cx, move |fetched, cx| {
            let copy = move || save_together(email_id, fetched, &dir, &subject);
            Self::copy_out_of_the_way(view, email_id, copy, cx);
        });
        cx.notify();
    }

    /// Makes the copies of attachments of message `email_id` off the main thread (they may be
    /// large, and Downloads on a slow disk or a network), then each row says what became of it.
    fn copy_out_of_the_way(
        view: gpui::WeakEntity<Self>,
        email_id: EmailId,
        copy: impl FnOnce() -> Outcome + Send + 'static,
        cx: &mut App,
    ) {
        let copying = cx.background_spawn(async move { copy() });
        cx.spawn(async move |cx| {
            let outcome = copying.await;
            cx.update(|cx| Self::saved_attachments(view, email_id, outcome, cx));
        })
        .detach();
    }

    /// What became of saving attachments of message `email_id` to Downloads: each row saved
    /// says so, and those that weren't, why, under them.
    pub(super) fn saved_attachments(
        view: gpui::WeakEntity<Self>,
        email_id: EmailId,
        outcome: Outcome,
        cx: &mut App,
    ) {
        let updated = view.update(cx, |this, cx| {
            let Some(message) = this.message_mut(email_id) else {
                return;
            };
            let mut failed = Vec::new();
            for (attachment, saved) in outcome {
                match saved {
                    Ok(()) => {
                        message.saved.insert(attachment.id);
                    }
                    Err(error) => {
                        let name = attachments::shown_name(&attachment.name);
                        log::error!("failed to save {name}: {error:#}");
                        failed.push(format!("Couldn't save {name}: {error:#}."));
                    }
                }
            }
            if !failed.is_empty() {
                message.notice = Some(failed.join(" ").into());
            }
            message.read_attachments(cx);
            cx.notify();
        });
        // Closed meanwhile: nothing to show it on.
        updated.ok();
    }

    /// The attachments of the message at `index` (not the inline images its text draws), in a
    /// hairline box as a forward's (`references/attachments-outline.html`, Rows): how many on its
    /// top line at the left, "Save all to Downloads" at its right (into a folder named after its
    /// subject); a row each, hairlines between them, its kind's icon, name, size and state, and
    /// what went wrong under them. A row is no button: a double-click downloads and opens it, as
    /// a file in Finder, and the mouse over it brings up the download at its right (a copy to
    /// Downloads). Let out into the sheet's padding as a forward's box is; `nested` in the last
    /// forward's (they came with it), its line `NESTED_INSET` in from that one's.
    pub(super) fn render_attachments(
        &self,
        index: usize,
        nested: bool,
        theme: &Theme,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let message = &self.messages[index];
        let listed = listed_attachments(message);
        if listed.is_empty() {
            return None;
        }
        let id = message.email.id;
        let count = listed.len();
        let words = format::counted(count, "attachment", "attachments");
        let mut rows = Vec::new();
        for (at, attachment) in listed.into_iter().enumerate() {
            if at > 0 {
                rows.push(memo::hairline(theme));
            }
            let saved = message.saved.contains(&attachment.id);
            let state = match message.downloaded.contains(&attachment.id) {
                _ if saved => "Saved to Downloads",
                true => "Downloaded",
                false => "Not downloaded",
            };
            rows.push(render_attachment_row(id, attachment, state, theme, cx));
        }
        // Its sides, the line's included: the files where the text is (nested, in from it).
        let inside = SHEET_PADDING - BOX_INSET;
        let out = match nested {
            true => inside - NESTED_INSET,
            false => inside,
        };
        let save_all = div()
            .id(("save all attachments", id.0 as u64))
            .absolute()
            .top(px((BOX_LINE - LABEL_HEIGHT) / 2.))
            .right(px(inside - LABEL_PADDING))
            .h(px(LABEL_HEIGHT))
            .px(px(LABEL_PADDING))
            .flex()
            .items_center()
            .bg(theme.sheet)
            .text_size(ui_px(13.))
            .font_weight(gpui::FontWeight::SEMIBOLD)
            .text_color(theme.accent)
            .cursor_pointer()
            .on_click(cx.listener(move |this, event: &ClickEvent, _, cx| {
                if event.click_count() == 1 {
                    this.save_all_attachments(id, cx);
                }
            }))
            .child("Save all to Downloads")
            .children(layout::logged(format!(
                "save all attachments of email {id}"
            )));
        let notice = message.notice.clone().map(|notice| {
            div()
                .mt(px(12.))
                .text_size(ui_px(13.))
                .text_color(theme.danger)
                .child(notice)
        });
        Some(
            div()
                .relative()
                .mt(px(BOX_ABOVE))
                .mx(px(-out))
                .when(nested, |this| this.mb(px(-out)))
                .px(px(inside))
                .pt(px(BOX_LINE + BOX_TOP))
                .pb(px(inside))
                .child(box_line(theme))
                .child(box_label("icons/paperclip.svg", words, inside, theme))
                .child(save_all)
                .child(div().flex().flex_col().children(rows))
                .children(notice)
                .into_any_element(),
        )
    }
}

/// The row of `attachment`, message `email_id`'s: its kind's icon, its name over its size and
/// `state` (whether it's downloaded, or saved), and along its foot, while it downloads, how
/// far it's come. A double-click downloads and opens it; the mouse over it brings up the
/// download at its right.
fn render_attachment_row(
    email_id: EmailId,
    attachment: &Attachment,
    state: &'static str,
    theme: &Theme,
    cx: &mut Context<EmailView>,
) -> AnyElement {
    let progress = crate::downloads::progress(attachment.id, cx);
    let state: SharedString = match progress {
        Some(bytes) if attachment.size > 0 => {
            format!("Downloading… {}%", (bytes * 100 / attachment.size).min(99)).into()
        }
        Some(_) => "Downloading…".into(),
        None => state.into(),
    };
    let come = progress
        .filter(|_| attachment.size > 0)
        .map(|bytes| (bytes as f32 / attachment.size as f32).clamp(0., 1.));
    let id = attachment.id;
    let hover = theme.hover;
    let save = div()
        .id(("save attachment", id as u64))
        .flex_none()
        .size(px(ROW_BUTTON))
        .mr(px(-ROW_BUTTON_OUT))
        .flex()
        .items_center()
        .justify_center()
        .rounded(px(7.))
        .cursor_pointer()
        .hover(move |style| style.bg(hover))
        .invisible()
        .group_hover(ATTACHMENT_ROW, |style| style.visible())
        .tooltip(ui::tooltip_text("Save to Downloads"))
        .on_click(cx.listener(move |this, event: &ClickEvent, _, cx| {
            // Not the row's: a second click there would open it.
            cx.stop_propagation();
            if event.click_count() == 1 {
                this.save_attachment(email_id, id, cx);
            }
        }))
        .child(icon("icons/download.svg", ROW_GLYPH, theme.accent))
        .children(
            // Never "… attachment {id} at": the tests find a row by that, in any line.
            layout::logged(format!("attachment {id}'s download")),
        );
    div()
        .id(("attachment", id as u64))
        .group(ATTACHMENT_ROW)
        .relative()
        .flex()
        .items_center()
        .gap(px(12.))
        .py(px(ROW_PADDING))
        .on_click(cx.listener(move |this, event: &ClickEvent, _, cx| {
            if event.click_count() == 2 {
                this.open_attachment(email_id, id, cx);
            }
        }))
        // Where it is, for the tests to double-click (logged once per position).
        .children(layout::logged(format!("attachment {id}")))
        .child(icon(attachments::kind_icon(attachment), 20., theme.icon))
        .child(
            div()
                .flex_1()
                .min_w_0()
                .flex()
                .flex_col()
                .child(
                    div()
                        .text_size(ui_px(14.))
                        .font_weight(gpui::FontWeight::MEDIUM)
                        .truncate()
                        .text_ellipsis_middle()
                        .child(attachments::shown_name(&attachment.name)),
                )
                .child(
                    div()
                        .text_size(ui_px(12.))
                        .text_color(theme.secondary_text)
                        .child(format!("{} · {state}", format::size(attachment.size))),
                ),
        )
        .child(save)
        .children(come.map(|come| {
            div()
                .absolute()
                .left_0()
                .bottom_0()
                .h(px(2.))
                .w(relative(come))
                .rounded(px(1.))
                .bg(theme.accent)
        }))
        .into_any_element()
}
