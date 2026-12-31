//! A message in a window of its own (O, ⌘O or ⌘-click, from any list): handy for reading the
//! news alongside the inbox. The same keys work in it (on the current message of its thread);
//! archiving the message, deleting it, or anything else that moves it, closes the window (not
//! taking it out of Spam).
//! Escape closes it too. ⌘F finds in its thread, in a field in the toolbar (`find_bar.rs`), which
//! Escape closes first. A thread has one such window: opened again, that comes forward. As in the
//! main window, it's marked read once it's been open a while.
//! A reply is written at the bottom of the thread, here; a forward in the main window. ⌘Z undoes
//! only what's typed here: what was done to mail, in any window, is the main window's to undo.

use gpui::{
    App, AppContext, Context, Entity, Focusable, KeyDownEvent, Subscription, Window, WindowBounds,
    WindowHandle, WindowOptions, div, prelude::*, px, size,
};

use crate::LogErr;
use crate::compose::{ComposeKind, save_before_leaving};
use crate::confirm::{self, About, Asking, Asks};
use crate::email_view::{EmailView, Rising};
use crate::find_bar::{FindBar, FindsInThread};
use crate::hover_card::HoverCard;
use crate::keys::*;
use crate::mail::{self, MailAction, MailEvent, SpamDeletion};
use crate::root;
use crate::sender_fade::SenderFade;
use crate::store::{EmailId, StoreContext as _};
use crate::text_field;
use crate::theme::{self, theme};
use crate::ui;
use crate::wheel::Wheel;

/// A message's window: as wide as the widest sheet and a little room, with the buttons beside
/// it by their keys only (`layout::Layout`).
pub const SIZE: (f32, f32) = (1000., 820.);

/// Opens message `id` in a window of its own; gone, nothing. Its thread in one already, that comes
/// forward, as it was left.
pub fn open(id: EmailId, cx: &mut App) {
    if let Some(window) = window_of(id, cx) {
        let result = window.update(cx, |_, window, _| {
            if !crate::off_screen() {
                window.activate_window();
            }
        });
        if result.log_err("bring a window forward").is_some() {
            log::debug!("the thread of email {id} has a window: brought forward");
        }
        return;
    }
    let Some(view) = EmailView::open(id, cx) else {
        return;
    };
    let bounds = gpui::Bounds::centered(None, size(px(SIZE.0), px(SIZE.1)), cx);
    let result = cx.open_window(
        crate::place_window(WindowOptions {
            window_min_size: Some(size(px(520.), px(400.))),
            ..ui::window_options(None, WindowBounds::Windowed(bounds))
        }),
        |window, cx| {
            theme::scale_window(window);
            window.on_window_should_close(cx, |window, cx| save_before_leaving(Some(window), cx));
            cx.new(|cx| EmailWindow::new(id, view, window, cx))
        },
    );
    if result.log_err("open a window").is_some() {
        log::debug!("opened email {id} in a new window");
    }
}

/// The window message `id`'s thread is open in.
fn window_of(id: EmailId, cx: &App) -> Option<WindowHandle<EmailWindow>> {
    let thread = (cx.store().thread_of(id))
        .log_err("read a message's thread")
        .flatten()?;
    (cx.windows().into_iter())
        .filter_map(|window| window.downcast::<EmailWindow>())
        .find(|window| {
            window
                .read(cx)
                .is_ok_and(|window| window.view.read(cx).thread_id() == thread)
        })
}

pub struct EmailWindow {
    id: EmailId,
    view: Entity<EmailView>,
    title_bar: ui::TitleBar,
    /// The color at its top, a new or blocked sender's thread open, or spam.
    sender_fade: SenderFade,
    /// A question over the page (`confirm.rs`: before something that lasts), with the keyboard.
    asking: Option<Asking>,
    /// Finding in the thread (⌘F).
    find: FindBar,
    /// Someone's card over the page, as the mouse rests on their name (`hover_card.rs`).
    hover_card: Entity<HoverCard>,
    /// The mouse wheel's notches, scrolled smoothly (`wheel.rs`).
    wheel: Wheel,
    _subscriptions: Vec<Subscription>,
}

impl EmailWindow {
    fn new(
        id: EmailId,
        view: Entity<EmailView>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let subject = view.read(cx).email().subject.clone();
        window.set_window_title(&subject);
        window.focus(&view.focus_handle(cx), cx);
        let subscriptions = vec![
            // A draft saved doesn't change a thread (it shows no drafts); a reply sent does.
            cx.subscribe_in(&mail::mail(cx), window, |this, _, event, window, cx| {
                let (MailEvent::Changed | MailEvent::Sent { .. }) = event else {
                    return;
                };
                if this.view.update(cx, |view, cx| view.reload(cx)) {
                    confirm::mail_changed(this, cx);
                } else if save_before_leaving(Some(window), cx) {
                    window.remove_window();
                }
            }),
            window.observe_window_appearance(theme::appearance_changed),
            // The shortcuts need something with the keyboard: what had it may go with its
            // message, held out of the thread from the main window.
            cx.on_focus_lost(window, |this, window, cx| this.focus_page(window, cx)),
        ];
        Self {
            id,
            view,
            title_bar: ui::TitleBar::default(),
            sender_fade: SenderFade::default(),
            asking: None,
            find: FindBar::new(window, cx),
            hover_card: cx.new(|cx| HoverCard::new(window, cx)),
            wheel: Wheel::default(),
            _subscriptions: subscriptions,
        }
    }

    /// The message the keys act on: the current one of its thread.
    fn current(&self, cx: &App) -> EmailId {
        self.view.read(cx).id()
    }

    /// Does `action` to the current message (once asked, if it asks first, as in the main
    /// window).
    fn act(&mut self, action: MailAction, window: &mut Window, cx: &mut Context<Self>) {
        let id = self.current(cx);
        confirm::act(self, action, id, window, cx);
    }

    /// "Permanently delete this thread", under its thread in the Trash: after asking, it's deleted
    /// for good, and the window closes as it reloads (`MailEvent::Changed`).
    fn delete_thread(&mut self, _: &DeleteThread, window: &mut Window, cx: &mut Context<Self>) {
        let id = self.current(cx);
        confirm::delete_thread(self, id, window, cx, move |_, _, cx| {
            let result = mail::mail(cx).update(cx, |mail, cx| mail.delete_thread(id, cx));
            result.log_err("delete a thread");
        });
    }

    fn close(&mut self, _: &CloseWindow, window: &mut Window, cx: &mut Context<Self>) {
        if !save_before_leaving(Some(window), cx) {
            return;
        }
        log::debug!("closed the window of email {}", self.id);
        window.remove_window();
    }

    /// A reply at the bottom of the thread here; anything else in the main window.
    fn write(&mut self, kind: ComposeKind, window: &mut Window, cx: &mut Context<Self>) {
        if let ComposeKind::Reply(_) = kind {
            let result = self
                .view
                .update(cx, |view, cx| view.reply(kind, window, cx));
            result.log_err("start a reply");
            return;
        }
        root::write_in_main_window(kind, cx);
    }
}

impl FindsInThread for EmailWindow {
    fn find_bar(&self) -> &FindBar {
        &self.find
    }

    fn find_bar_mut(&mut self) -> &mut FindBar {
        &mut self.find
    }

    fn thread_shown(&self) -> Option<Entity<EmailView>> {
        Some(self.view.clone())
    }
}

impl Asks for EmailWindow {
    fn asking(&mut self) -> &mut Option<Asking> {
        &mut self.asking
    }

    fn focus_page(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        window.focus(&self.view.focus_handle(cx), cx);
    }

    fn still_shows(&self, about: About, cx: &App) -> bool {
        match about {
            About::Sender(id) => self.view.read(cx).shows(id),
            About::Button(_) => true,
            About::Subject | About::Row(_) | About::Marks | About::Contact(_) => false,
        }
    }

    /// Done, a message moved out of sight closes its window. Taken out of Spam, it stays.
    fn act_on(
        &mut self,
        action: MailAction,
        id: EmailId,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let result = mail::mail(cx).update(cx, |mail, cx| mail.perform(action, id, cx));
        // Held out of the thread here, the thread stays.
        let Some(Some(done)) = result.log_err(format_args!("change message {id}")) else {
            return;
        };
        if done.followed {
            // Back in the thread it was held out of: that's the page now.
            if done.thread_id != self.view.read(cx).thread_id()
                && let Some(view) = EmailView::open(id, cx)
            {
                window.focus(&view.focus_handle(cx), cx);
                self.view = view;
                cx.notify();
            }
        } else if done.moved() && !done.held_out {
            self.close(&CloseWindow, window, cx);
        }
    }

    /// Deleted for good, its window closes, with mine left in the thread too.
    fn delete_spam(&mut self, spam: &SpamDeletion, window: &mut Window, cx: &mut Context<Self>) {
        let result = mail::mail(cx).update(cx, |mail, cx| mail.delete_spam(spam, cx));
        if (result.log_err("delete from spam")).is_some_and(|kept| kept.is_empty()) {
            self.close(&CloseWindow, window, cx);
        }
    }
}

impl Render for EmailWindow {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = theme(cx).clone();
        let notice = self.view.read(cx).sender_notice();
        let fade = self.sender_fade.frame(notice, window, cx);
        let find = (self.finding_view()).map(|view| self.render_find(&view, &theme, window, cx));
        self.wheel
            .on(div())
            .key_context("Mail EmailWindow")
            .on_action(cx.listener(Self::close))
            .on_action(
                cx.listener(|this, _: &text_field::DismissMenu, window, cx| {
                    match this.finding_view() {
                        Some(_) => this.close_find(window, cx),
                        None => this.close(&CloseWindow, window, cx),
                    }
                }),
            )
            .on_action(cx.listener(Self::find_here))
            .on_action(cx.listener(Self::find_next))
            .on_action(cx.listener(Self::find_previous))
            .on_action(
                cx.listener(|this, _: &GoBack, window, cx| this.close(&CloseWindow, window, cx)),
            )
            // ⌘[ where another layout has it (`keys::history_key`).
            .on_key_down(cx.listener(|this, event: &KeyDownEvent, window, cx| {
                let key_equivalents = crate::keys::key_equivalents(cx);
                if history_key(&event.keystroke, key_equivalents) == Some(false) {
                    this.close(&CloseWindow, window, cx);
                }
            }))
            .map(|this| on_mail_actions(this, cx, Self::act))
            .on_action(cx.listener(Self::delete_thread))
            .on_action(cx.listener(|this, _: &CopySenderAddress, _, cx| {
                mail::copy_sender_address(this.current(cx), cx);
            }))
            .on_action(cx.listener(|this, _: &Reply, window, cx| {
                this.write(ComposeKind::Reply(this.current(cx)), window, cx)
            }))
            .on_action(cx.listener(|this, _: &Forward, window, cx| {
                this.write(ComposeKind::Forward(this.current(cx)), window, cx)
            }))
            .relative()
            .size_full()
            .flex()
            .flex_col()
            .bg(theme.background)
            .font_family(theme::SANS)
            .text_color(theme.text)
            .children(fade.ground(0.))
            .child(
                div()
                    .id("toolbar")
                    .flex_none()
                    .h(px(ui::TOOLBAR_HEIGHT))
                    .flex()
                    .items_center()
                    .justify_center()
                    .px(px(ui::TRAFFIC_LIGHTS_WIDTH))
                    .map(|toolbar| self.title_bar.on(toolbar))
                    .children(find),
            )
            .child(
                div()
                    .relative()
                    .flex_1()
                    .min_h_0()
                    .overflow_hidden()
                    .bg(theme.background)
                    .children(fade.ground(ui::TOOLBAR_HEIGHT))
                    .child(self.view.clone())
                    .child(fade.under_toolbar())
                    .children(self.asking.as_ref().map(Asking::render))
                    .child(self.hover_card.clone()),
            )
            // The toolbar's empty till the thread's subject goes up into it, but for the find.
            .child(Rising {
                view: self.view.clone(),
                sides: px(ui::TRAFFIC_LIGHTS_WIDTH),
                shown: 1.,
                toolbar_risen: None,
                clicks: true,
            })
    }
}
