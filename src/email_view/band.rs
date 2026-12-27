//! The band over a message that may not be from the approved sender it names; a sender's address;
//! and the line saying which thread a message held out of one was written in.

use gpui::{AnyElement, ClickEvent, Context, Hsla, canvas, div, prelude::*, px};

use crate::LogErr;
use crate::layout;
use crate::mail;
use crate::root;
use crate::store::{RemoteContent, StoreContext as _};
use crate::theme::{Theme, ui_px};
use crate::ui::{self, ButtonKind, icon};

use super::{BAND_GAP, EmailView};

/// The band's border.
const BAND_BORDER: f32 = 1.;

impl EmailView {
    /// Over the sheet of the message at `index` that says it's an approved sender's, or mine, and
    /// may not be (`Store::doubt`), in red: who it says it is, that the server couldn't confirm
    /// it, and Load images, for this message alone. Over its own sheet, not the thread's top:
    /// forged into a thread of theirs, it's the last.
    pub(super) fn render_doubt(
        &self,
        index: usize,
        theme: &Theme,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let message = &self.messages[index];
        let load = message.doubt?;
        let email = &message.email;
        let id = email.id;
        let domain = email.from.email.rsplit('@').next().unwrap_or_default();
        let loads = match load {
            RemoteContent::Allowed => "You had its images load.",
            RemoteContent::Blocked => "Nothing remote loads from it.",
        };
        let note = format!(
            "This may not be from them: Fastmail couldn't confirm that {domain} sent it. {loads}"
        );
        // With no HTML there's nothing to load.
        let button = (load == RemoteContent::Blocked && email.has_html).then(|| {
            ui::pill_button("load images", ButtonKind::Plain, false, theme)
                .flex_none()
                .child("Load images")
                .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                    this.select(index, false, cx);
                    let loaded = cx.store().load_remote(id);
                    if loaded.log_err("load a message's images").is_some() {
                        log::info!("loading the images of email {id}, not confirmed as theirs");
                        mail::message_changed(cx);
                    }
                }))
                .child(layout::logged("load images button"))
        });
        let address = self.render_address(index);
        // Its border takes its width from the padding.
        let padding = |side: f32| px(side - BAND_BORDER);
        let band = div()
            .id(("sender-band", id.0 as u64))
            .relative()
            .mb(px(BAND_GAP))
            .pl(padding(18.))
            .pr(padding(16.))
            .py(padding(14.))
            .rounded(px(12.))
            .bg(theme.danger_background)
            .border(px(BAND_BORDER))
            .border_color(theme.danger_border)
            .flex()
            .items_center()
            .gap(px(14.))
            .child(icon("icons/shield-alert.svg", 22., theme.danger))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .gap(px(2.))
                    .child(
                        div()
                            .flex()
                            .flex_wrap()
                            .items_center()
                            .gap_x(px(7.))
                            .text_size(ui_px(16.))
                            .line_height(ui_px(22.))
                            .child(
                                div()
                                    .flex_none()
                                    .font_weight(gpui::FontWeight::SEMIBOLD)
                                    .text_color(theme.danger)
                                    .child("Unconfirmed sender"),
                            )
                            .child(ui::name_dot(theme))
                            .child(div().min_w_0().text_size(ui_px(15.)).child(address)),
                    )
                    .child(
                        div()
                            .text_size(ui_px(14.))
                            .line_height(ui_px(20.))
                            .text_color(theme.secondary_text)
                            .child(note),
                    ),
            )
            .children(button)
            .child(layout::logged(format!("doubt about email {id}")));
        Some(band.into_any_element())
    }

    /// The address of who wrote the message at `index`, whole, to select and copy: a click shows
    /// its contact's page, and their card's up while the mouse rests on it.
    pub(super) fn render_address(&self, index: usize) -> AnyElement {
        let message = &self.messages[index];
        let id = message.email.id;
        let address = message.texts.address.clone();
        let theirs = message.email.from.email.clone();
        div()
            .id("sender's address")
            .on_hover(move |hovered: &bool, window, cx| {
                crate::hover_card::over_address(&theirs, *hovered, window, cx)
            })
            .relative()
            .min_w_0()
            .child(address.clone())
            // Where its link is, for the tests to click: known once it's drawn.
            .child(
                canvas(
                    move |_, window, cx| match address.read(cx).first_link_position() {
                        Some(at) => layout::log_position(format!("address of email {id}"), at),
                        None => window.request_animation_frame(),
                    },
                    |_, _, _, _| {},
                )
                .absolute()
                .top_0()
                .left_0()
                .size_full(),
            )
            .into_any_element()
    }

    /// Held out of the thread it was written in (Spam and Blocked are about who sent it): "Wrote
    /// in *subject*", in `color`, a click opening that thread in the main window.
    pub(super) fn render_written_in(&self, color: Hsla, theme: &Theme) -> Option<AnyElement> {
        let (open, subject) = self.written_in.clone()?;
        let id = self.id();
        let link = div()
            .id("written-in")
            .relative()
            .min_w_0()
            .text_color(theme.text)
            .underline()
            .cursor_pointer()
            .on_click(move |_, _, cx| {
                cx.defer(move |cx| root::show_in_main_window(open, cx));
            })
            .child(subject)
            // Where it is, for the e2e test to click: `written in link of email N`.
            .child(layout::logged(format!("written in link of email {id}")));
        Some(
            div()
                .flex()
                .flex_wrap()
                .gap_x(px(5.))
                .text_size(ui_px(14.))
                .line_height(ui_px(20.))
                .text_color(color)
                .child("Wrote in")
                .child(link)
                .into_any_element(),
        )
    }
}
