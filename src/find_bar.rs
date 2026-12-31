//! Finding words in the thread open (⌘F; `email_view/finding.rs` finds and marks them): a field
//! in the toolbar (in the main window in the tabs' place, as Search's is), saying which match is
//! gone to of how many, with ˄ and ˅ for the one before and the next, and × to close it. Return, ↓
//! and ⌘G go to the next, ⇧Return, ↑ and ⇧⌘G to the one before; Escape closes it (the marks go,
//! the message gone to stays the current one). ⌘F with it open selects its words, to type over;
//! ⌘G with it closed opens it again, with the words looked for last. The main window has one, and
//! so does a message's own (`FindsInThread`), each with words of its own. On any other page of the
//! main window ⌘F searches, as `/` does (`Root::find_or_search`).

use gpui::{
    AnyElement, ClickEvent, Context, Entity, Focusable, MouseButton, Transformation, WeakEntity,
    Window, div, prelude::*, px, radians, svg, transparent_black,
};

use crate::confirm::Asks;
use crate::debug_log;
use crate::email_view::EmailView;
use crate::keys::{FindHere, FindNext, FindPrevious};
use crate::layout;
use crate::mail_list::COLUMN_WIDTH;
use crate::text_field::{self, TextField, TextFieldEvent};
use crate::theme::{Theme, ui_px};
use crate::ui::{self, icon};

/// A window's find: its field, and the thread it's open on.
pub struct FindBar {
    field: Entity<TextField>,
    /// None: closed.
    finding: Option<WeakEntity<EmailView>>,
}

impl FindBar {
    /// The field for finding in a thread of `T`'s window, and what it does as it's typed in.
    pub fn new<T: FindsInThread>(window: &mut Window, cx: &mut Context<T>) -> Self {
        let field = cx.new(|cx| TextField::new("Find in this thread", window, cx).on_toolbar());
        cx.subscribe_in(
            &field,
            window,
            |this, field, event, window, cx| match event {
                TextFieldEvent::Changed => {
                    if let Some(view) = this.finding_view() {
                        let query = field.read(cx).text().to_string();
                        view.update(cx, |view, cx| view.find(&query, cx));
                        cx.notify();
                    }
                }
                TextFieldEvent::ExitDown => this.find_step(true, window, cx),
                TextFieldEvent::ExitUp => this.find_step(false, window, cx),
                TextFieldEvent::SpellingResolved { .. }
                | TextFieldEvent::OpenLink(_)
                | TextFieldEvent::OpenPicture(_)
                | TextFieldEvent::PictureFailed(_)
                | TextFieldEvent::ImageChosen { .. } => {}
            },
        )
        .detach();
        Self {
            field,
            finding: None,
        }
    }
}

/// A window whose threads can be looked through: the main one, and a message's own.
pub trait FindsInThread: Asks {
    fn find_bar(&self) -> &FindBar;
    fn find_bar_mut(&mut self) -> &mut FindBar;
    /// The thread on its page, if it's on one.
    fn thread_shown(&self) -> Option<Entity<EmailView>>;

    /// The thread the find is open on: the page's, while its field is in the toolbar.
    fn finding_view(&self) -> Option<Entity<EmailView>> {
        let view = self.thread_shown()?;
        let finding = self.find_bar().finding.as_ref()?;
        (*finding == view.downgrade()).then_some(view)
    }

    /// ⌘F on a thread: its find, opened with the words looked for last (found again at once) and
    /// selected, to type over; open, its words selected.
    fn find_here(&mut self, _: &FindHere, window: &mut Window, cx: &mut Context<Self>) {
        let Some(view) = self.thread_shown() else {
            return;
        };
        let open = self.finding_view().is_some();
        // Left open on another thread: it ends there, or its marks would stay with no field to
        // close them from.
        let bar = self.find_bar_mut();
        let field = bar.field.clone();
        if let Some(other) = bar.finding.replace(view.downgrade())
            && other != view.downgrade()
        {
            other.update(cx, |other, cx| other.end_find(cx)).ok();
        }
        window.focus(&field.focus_handle(cx), cx);
        field.update(cx, |field, cx| field.select_all_text(window, cx));
        if open {
            debug_log(format_args!("selected the words to find"));
        } else {
            debug_log(format_args!("showed find in the thread"));
            let query = field.read(cx).text().to_string();
            view.update(cx, |view, cx| view.find(&query, cx));
        }
        cx.notify();
    }

    fn find_next(&mut self, _: &FindNext, window: &mut Window, cx: &mut Context<Self>) {
        self.find_step(true, window, cx);
    }

    fn find_previous(&mut self, _: &FindPrevious, window: &mut Window, cx: &mut Context<Self>) {
        self.find_step(false, window, cx);
    }

    /// The next match (`forward`) or the one before. With the field closed on a thread and words
    /// looked for before, it opens again, at the first match on the page or after it.
    fn find_step(&mut self, forward: bool, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(view) = self.finding_view() {
            view.update(cx, |view, cx| view.find_step(forward, cx));
            cx.notify();
        } else if !self.find_bar().field.read(cx).text().trim().is_empty() {
            self.find_here(&FindHere, window, cx);
        }
    }

    /// Escape or ×: the field closes and the marks go; the keyboard goes back to the thread, on
    /// the message gone to.
    fn close_find(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(view) = self.finding_view() else {
            return;
        };
        self.find_bar_mut().finding = None;
        view.update(cx, |view, cx| view.end_find(cx));
        self.focus_page(window, cx);
        cx.notify();
    }

    /// The find's field, for the toolbar: what's looked for, which match is gone to of how
    /// many (or that there's none), ˄, ˅ and ×.
    fn render_find(
        &self,
        view: &Entity<EmailView>,
        theme: &Theme,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let field = self.find_bar().field.clone();
        let focused = field.focus_handle(cx).is_focused(window);
        let typed = !field.read(cx).text().trim().is_empty();
        let status = view.read(cx).find_status().filter(|_| typed);
        let count = status.map(|status| match status.current {
            Some(current) => {
                let wrapped = match status.wrapped {
                    Some(true) => "from the top  ",
                    Some(false) => "from the end  ",
                    None => "",
                };
                let what = format!("{wrapped}{} of {}", current + 1, status.total);
                (what, theme.toolbar_text.opacity(0.7))
            }
            None => ("No matches".to_string(), theme.danger),
        });
        let some = status.is_some_and(|status| status.total > 0);
        let id = view.entity_id();
        div()
            .id("find")
            .key_context("FindInThread")
            .flex_1()
            .min_w_0()
            .max_w(px(COLUMN_WIDTH - 160.))
            .h(px(38.))
            .flex()
            .items_center()
            .gap(px(10.))
            .pl(px(12.))
            .pr(px(6.))
            .rounded(px(10.))
            .bg(theme.toolbar_field)
            .border_1()
            .border_color(if focused {
                theme.toolbar_text.opacity(0.5)
            } else {
                transparent_black()
            })
            .cursor_text()
            // Beside the words (or on a button): the keyboard to the field.
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, _, window, cx| {
                    window.focus(&this.find_bar().field.focus_handle(cx), cx);
                    cx.stop_propagation();
                }),
            )
            .on_action(cx.listener(|this, _: &text_field::Newline, window, cx| {
                this.find_step(true, window, cx)
            }))
            .child(icon("icons/search.svg", 17., theme.toolbar_text))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .text_size(ui_px(ui::TOOLBAR_TEXT))
                    .line_height(ui_px(21.))
                    .text_color(theme.toolbar_text)
                    .child(field),
            )
            .children(count.map(|(what, color)| {
                div()
                    .flex_none()
                    .text_size(ui_px(14.))
                    .text_color(color)
                    .child(what)
            }))
            .child(
                div()
                    .flex_none()
                    .w(px(1.))
                    .h(px(20.))
                    .bg(theme.toolbar_text.opacity(0.2)),
            )
            .child(
                find_button("find previous", "icons/chevron-down.svg", true, some, theme).on_click(
                    cx.listener(|this, _: &ClickEvent, window, cx| {
                        this.find_step(false, window, cx)
                    }),
                ),
            )
            .child(
                find_button("find next", "icons/chevron-down.svg", false, some, theme).on_click(
                    cx.listener(|this, _: &ClickEvent, window, cx| {
                        this.find_step(true, window, cx)
                    }),
                ),
            )
            .child(
                find_button("close find", "icons/x.svg", false, true, theme).on_click(cx.listener(
                    move |this, _: &ClickEvent, window, cx| {
                        if (this.finding_view()).is_some_and(|view| view.entity_id() == id) {
                            this.close_find(window, cx)
                        }
                    },
                )),
            )
            .into_any_element()
    }
}

/// One of the find's buttons, round, its icon (`up`: turned over) grayed while it does nothing;
/// logged where it is for the tests (`find next button`).
fn find_button(
    what: &'static str,
    path: &'static str,
    up: bool,
    active: bool,
    theme: &Theme,
) -> gpui::Stateful<gpui::Div> {
    let color = match active {
        true => theme.toolbar_text,
        false => theme.toolbar_text.opacity(0.35),
    };
    let turn = if up { std::f32::consts::PI } else { 0. };
    ui::nav_button(what)
        .flex_none()
        .size(px(28.))
        .justify_center()
        .rounded_full()
        .when(active, |this| {
            this.hover(|style| style.bg(theme.toolbar_hover))
        })
        .relative()
        .child(
            svg()
                .path(path)
                .size(px(if up || path.ends_with("down.svg") {
                    17.
                } else {
                    14.
                }))
                .flex_none()
                .text_color(color)
                .with_transformation(Transformation::rotate(radians(turn))),
        )
        .children(layout::logged(format!("{what} button")))
}
