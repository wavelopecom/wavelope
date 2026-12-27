//! The dots beside the toolbar's tabs (`references/tab-dots.html`, Beside): which are on is the
//! core's (`Store::has_dot`), here they're drawn, growing in after the tab's name and shrinking
//! away, and the latest news is seen once its list has been open for `NEWS_SEEN_AFTER`.

use std::collections::HashMap;
use std::time::Duration;

use gpui::{Context, Task, Window, div, prelude::*, px};

use super::{Page, Root};
use crate::LogErr;
use crate::debug_log;
use crate::flight::ease_in_out;
use crate::layout;
use crate::navigation::Tab;
use crate::store::{EmailId, Mailbox, NEWS_SEEN_AFTER, StoreContext as _};
use crate::switch::Switch;
use crate::theme::Theme;

/// Across.
const SIZE: f32 = 7.;
/// Between the name and the first, and between two.
const AFTER_NAME: f32 = 7.;
const APART: f32 = 3.;
/// How long one takes to grow in, or to go.
const GROW: Duration = Duration::from_millis(220);

#[derive(Default)]
pub(super) struct Dots {
    on: HashMap<Mailbox, bool>,
    /// Each on its way on or off, as last drawn.
    drawn: HashMap<Mailbox, Switch>,
    /// The last message in the latest news, if any there hasn't been seen (`Store::news_to_see`).
    news: Option<EmailId>,
    looking: Option<Looking>,
}

/// The latest news is open, seen through this message once the timer's done.
struct Looking {
    through: EmailId,
    _timer: Task<()>,
}

/// A dot to draw: its mailbox's, and how much of it is there, 0 to 1.
pub(super) type Dot = (Mailbox, f32);

impl Dots {
    /// A tab's dots in this frame, those there at all. The first time, they're there at once.
    pub(super) fn frame(&mut self, tab: Tab, window: &Window, cx: &mut Context<Root>) -> Vec<Dot> {
        let now = crate::now(cx);
        let mut dots = Vec::new();
        for &mailbox in tab.dots() {
            let on = self.on.get(&mailbox).copied().unwrap_or(false);
            let over = (self.drawn.contains_key(&mailbox) && !cx.reduce_motion()).then_some(GROW);
            let (part, moving) = self.drawn.entry(mailbox).or_default().go(on, over, now);
            if moving {
                window.request_animation_frame();
            }
            if part > 0. {
                dots.push((mailbox, ease_in_out(part)));
            }
        }
        dots
    }
}

/// A tab's dots after its name, in a row, `scale` times their size as the tab is.
pub(super) fn render(dots: &[Dot], scale: f32, theme: &Theme) -> Vec<impl IntoElement + use<>> {
    // As much nearer the one before as that's there.
    let mut before = 0.;
    dots.iter()
        .map(|&(mailbox, part)| {
            let gap = AFTER_NAME + (APART - AFTER_NAME) * before;
            before = part;
            div()
                .relative()
                .flex_none()
                .ml(px(gap * part * scale))
                .size(px(SIZE * part * scale))
                .rounded_full()
                .bg(theme.section(mailbox))
                // Where it is, for the tests.
                .child(layout::logged(format!("dot {}", mailbox.code())))
        })
        .collect()
}

impl Root {
    /// Which dots are on, read again as mail changes. `dot CODE on` or `off`, as one changes.
    pub(super) fn refresh_dots(&mut self, cx: &mut Context<Self>) {
        let store = cx.store();
        for &mailbox in Tab::ALL.into_iter().flat_map(Tab::dots) {
            let on = store
                .has_dot(mailbox)
                .log_err("read a dot")
                .unwrap_or(false);
            if self.dots.on.insert(mailbox, on) != Some(on) {
                let on = if on { "on" } else { "off" };
                debug_log(format_args!("dot {} {on}", mailbox.code()));
            }
        }
        self.dots.news = store
            .news_to_see()
            .log_err("read the news to see")
            .flatten();
        cx.notify();
    }

    /// Each frame: with something new in the latest news, its list open in the window in front,
    /// it's seen in `NEWS_SEEN_AFTER`, from the start again if more comes meanwhile. Left sooner,
    /// it isn't.
    pub(super) fn look_at_news(&mut self, window: &Window, cx: &mut Context<Self>) {
        let open = matches!(self.page, Page::List)
            && self.tab == Mailbox::News
            && !self.searching
            && !self.in_contacts
            && (window.is_window_active() || crate::off_screen());
        let Some(through) = self.dots.news.filter(|_| open) else {
            self.dots.looking = None;
            return;
        };
        if (self.dots.looking.as_ref()).is_some_and(|looking| looking.through >= through) {
            return;
        }
        let timer = cx.spawn(async move |this, cx| {
            cx.background_executor().timer(NEWS_SEEN_AFTER).await;
            this.update(cx, |this, cx| {
                cx.store().see_news(through).log_err("see the latest news");
                log::debug!("saw the latest news, through email {through}");
                this.refresh_dots(cx);
            })
            .ok();
        });
        self.dots.looking = Some(Looking {
            through,
            _timer: timer,
        });
    }
}
