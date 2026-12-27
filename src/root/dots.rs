//! The dots beside the toolbar's tabs (`references/tab-dots.html`, Beside), and Spam's on its
//! drawer, after its shield: which are on is the core's (`Store::has_dot`), here they're drawn,
//! growing in after the tab's name and shrinking away. The latest news, and Spam, is seen once its list has been open for `SEEN_AFTER`: its dot
//! is wiped away clockwise meanwhile, a faint one under it (`references/dot-gone.html`,
//! Countdown), and fills up again if the list is left sooner.

use std::collections::HashMap;
use std::f32::consts::TAU;
use std::time::{Duration, Instant};

use gpui::{
    Bounds, Context, Hsla, PathBuilder, Pixels, Task, Window, canvas, div, point, prelude::*, px,
};

use super::{Page, Root};
use crate::LogErr;
use crate::debug_log;
use crate::flight::ease_in_out;
use crate::layout;
use crate::navigation::{Drawer, Tab};
use crate::store::{EmailId, Mailbox, SEEN_AFTER, StoreContext as _};
use crate::switch::Switch;
use crate::theme::Theme;

/// Across.
const SIZE: f32 = 8.;
/// Between the name and the first, and between two.
const AFTER_NAME: f32 = 7.;
const APART: f32 = 3.;
/// How long one takes to grow in, or to go.
const GROW: Duration = Duration::from_millis(220);
/// How strong the faint dot is under one being wiped away, and how much of it is by then.
const UNDER: f32 = 0.22;
const UNDER_BY: f32 = 0.05;
/// How many points a whole dot's edge has.
const STEPS: f32 = 48.;

#[derive(Default)]
pub(super) struct Dots {
    on: HashMap<Mailbox, bool>,
    /// Each on its way on or off, as last drawn.
    drawn: HashMap<Mailbox, Switch>,
    /// The last message in the latest news, and in Spam, if any there hasn't been seen
    /// (`Store::to_see`).
    to_see: HashMap<Mailbox, EmailId>,
    looking: Option<Looking>,
    /// Of those two, as one can fill up again while the other's wiped.
    wipes: HashMap<Mailbox, Wipe>,
    /// The drawers' (`Drawer::DOTS`) in this frame, those there at all.
    on_drawers: Vec<Dot>,
}

/// The latest news, or Spam, is open, seen through this message once the timer's done.
struct Looking {
    mailbox: Mailbox,
    through: EmailId,
    since: Instant,
    _timer: Task<()>,
}

/// How much of a dot is wiped away, 0 to 1.
#[derive(Default)]
struct Wipe {
    /// As last drawn.
    gone: f32,
    /// Filling up again, from as much gone, since then.
    filling: Option<(f32, Instant)>,
}

impl Wipe {
    /// It fills up again from as it is, whether or not it's being wiped anew.
    fn fill(&mut self, now: Instant) {
        self.filling = (self.gone > 0.).then_some((self.gone, now));
    }

    /// How much is gone at `now`, its list looked at `since` then, if it is: as much of
    /// `SEEN_AFTER` as is over, or as is still to fill up from before. And whether it's
    /// changing.
    fn at(&mut self, since: Option<Instant>, now: Instant) -> (f32, bool) {
        let part = |since, over: Duration| {
            (now.saturating_duration_since(since).as_secs_f32() / over.as_secs_f32()).min(1.)
        };
        if since.is_none() && self.gone > 0. && self.filling.is_none() {
            self.fill(now);
        }
        let to_fill =
            (self.filling).map_or(0., |(from, at)| from * (1. - ease_in_out(part(at, GROW))));
        if to_fill <= 0. {
            self.filling = None;
        }
        self.gone = since
            .map_or(0., |since| part(since, SEEN_AFTER))
            .max(to_fill);
        (self.gone, since.is_some() || self.filling.is_some())
    }
}

/// A dot to draw: its mailbox's, how much of it is there, and how much of that is wiped away,
/// both 0 to 1.
pub(super) struct Dot {
    mailbox: Mailbox,
    part: f32,
    gone: f32,
}

impl Dots {
    /// The drawers' dots in this frame, whether or not the page shows them: drawn from
    /// `on_drawer`.
    pub(super) fn frame_drawers(&mut self, window: &Window, cx: &mut Context<Root>) {
        self.on_drawers = self.frame(&Drawer::DOTS, window, cx);
    }

    /// The dot on a drawer as `frame_drawers` has it: one, or none.
    pub(super) fn on_drawer(&self, drawer: Drawer) -> &[Dot] {
        let at = (self.on_drawers.iter()).position(|dot| drawer.dot() == Some(dot.mailbox));
        at.map_or(&[], |at| &self.on_drawers[at..=at])
    }

    /// These mailboxes' dots (a tab's: `Tab::dots`) in this frame, those there at all. The first
    /// time, they're there at once.
    pub(super) fn frame(
        &mut self,
        mailboxes: &[Mailbox],
        window: &Window,
        cx: &mut Context<Root>,
    ) -> Vec<Dot> {
        let now = crate::now(cx);
        let mut dots = Vec::new();
        for &mailbox in mailboxes {
            let on = self.on.get(&mailbox).copied().unwrap_or(false);
            let over = (self.drawn.contains_key(&mailbox) && !cx.reduce_motion()).then_some(GROW);
            let (part, moving) = self.drawn.entry(mailbox).or_default().go(on, over, now);
            if moving {
                window.request_animation_frame();
            }
            let gone = if cx.reduce_motion() {
                0.
            } else {
                self.wiped(mailbox, on, part, window, now)
            };
            if part > 0. {
                let part = ease_in_out(part);
                dots.push(Dot {
                    mailbox,
                    part,
                    gone,
                });
            }
        }
        dots
    }

    /// How much of a mailbox's dot is wiped away in this frame, `part` of it there: off, it goes
    /// as it was. Nothing of one that doesn't go by what's been seen: it's never looked at.
    fn wiped(
        &mut self,
        mailbox: Mailbox,
        on: bool,
        part: f32,
        window: &Window,
        now: Instant,
    ) -> f32 {
        let wipe = self.wipes.entry(mailbox).or_default();
        if !on {
            if part <= 0. {
                *wipe = Wipe::default();
            }
            return wipe.gone;
        }
        let since = (self.looking.as_ref())
            .filter(|looking| looking.mailbox == mailbox)
            .map(|looking| looking.since);
        let (gone, moving) = wipe.at(since, now);
        if moving {
            window.request_animation_frame();
        }
        gone
    }
}

/// What's left of a dot `radius` in radius, `gone` of it wiped away clockwise from its top: its
/// outline, from its middle to where it's wiped to, and round clockwise to the top.
fn sector(radius: f32, gone: f32) -> Vec<(f32, f32)> {
    let steps = ((1. - gone) * STEPS).ceil().max(1.) as usize;
    let edge = (0..=steps).map(|step| {
        let turn = (gone + (1. - gone) * step as f32 / steps as f32) * TAU;
        (radius * turn.sin(), -radius * turn.cos())
    });
    std::iter::once((0., 0.)).chain(edge).collect()
}

fn paint_sector(bounds: Bounds<Pixels>, gone: f32, color: Hsla, window: &mut Window) {
    let center = bounds.center();
    let points: Vec<_> = sector(bounds.size.width.as_f32() / 2., gone)
        .into_iter()
        .map(|(x, y)| center + point(px(x), px(y)))
        .collect();
    let mut path = PathBuilder::fill();
    path.add_polygon(&points, true);
    if let Ok(path) = path.build() {
        window.paint_path(path, color);
    }
}

/// A tab's dots after its name, or a drawer's after its icon, in a row, `scale` times their size as
/// the tab or drawer is.
pub(super) fn render(dots: &[Dot], scale: f32, theme: &Theme) -> Vec<impl IntoElement + use<>> {
    // As much nearer the one before as that's there.
    let mut before = 0.;
    dots.iter()
        .map(|dot| {
            let &Dot {
                mailbox,
                part,
                gone,
            } = dot;
            let gap = AFTER_NAME + (APART - AFTER_NAME) * before;
            before = part;
            let color = theme.section(mailbox);
            // The faint one's there a moment after it starts, and goes with the dot.
            let under = color.opacity(UNDER * (gone / UNDER_BY).min(1.) * part);
            div()
                .relative()
                .flex_none()
                .ml(px(gap * part * scale))
                .size(px(SIZE * part * scale))
                .rounded_full()
                .bg(if gone > 0. { under } else { color })
                .children((gone > 0. && gone < 1.).then(|| {
                    canvas(
                        |_, _, _| {},
                        move |bounds, _, window, _| paint_sector(bounds, gone, color, window),
                    )
                    .size_full()
                }))
                // Where it is, for the tests.
                .child(layout::logged(format!("dot {}", mailbox.code())))
        })
        .collect()
}

impl Root {
    /// Which dots are on, read again as mail changes. `dot CODE on` or `off`, as one changes.
    pub(super) fn refresh_dots(&mut self, cx: &mut Context<Self>) {
        let store = cx.store();
        let on_tabs = Tab::ALL.into_iter().flat_map(Tab::dots);
        for &mailbox in on_tabs.chain(&Drawer::DOTS) {
            let on = store
                .has_dot(mailbox)
                .log_err("read a dot")
                .unwrap_or(false);
            if self.dots.on.insert(mailbox, on) != Some(on) {
                let on = if on { "on" } else { "off" };
                debug_log(format_args!("dot {} {on}", mailbox.code()));
            }
            let to_see = store
                .to_see(mailbox)
                .log_err("read what's to see")
                .flatten();
            match to_see {
                Some(through) => self.dots.to_see.insert(mailbox, through),
                None => self.dots.to_see.remove(&mailbox),
            };
        }
        cx.notify();
    }

    /// Each frame: with something new in the latest news, or in Spam (under either tab), its list
    /// open in the window in front, it's seen in `SEEN_AFTER`, from the start again if more comes
    /// meanwhile. Left sooner, it isn't.
    pub(super) fn look_at_new(&mut self, window: &Window, cx: &mut Context<Self>) {
        let mailbox = self.tab;
        let open = matches!(self.page, Page::List)
            && !self.searching
            && !self.in_contacts
            && (window.is_window_active() || crate::off_screen());
        let to_see = self.dots.to_see.get(&mailbox).copied();
        let Some(through) = to_see.filter(|_| open) else {
            self.dots.looking = None;
            return;
        };
        if (self.dots.looking.as_ref())
            .is_some_and(|looking| looking.mailbox == mailbox && looking.through >= through)
        {
            return;
        }
        let timer = cx.spawn(async move |this, cx| {
            cx.background_executor().timer(SEEN_AFTER).await;
            this.update(cx, |this, cx| {
                this.dots.wipes.entry(mailbox).or_default().gone = 1.;
                cx.store().see(mailbox, through).log_err("see what's new");
                let list = match mailbox {
                    Mailbox::News => "the latest news",
                    _ => mailbox.name(),
                };
                log::debug!("saw {list}, through email {through}");
                this.refresh_dots(cx);
            })
            .ok();
        });
        // More came meanwhile: it fills up as it starts again.
        let wipe = self.dots.wipes.entry(mailbox).or_default();
        wipe.fill(crate::now(cx));
        self.dots.looking = Some(Looking {
            mailbox,
            through,
            since: crate::now(cx),
            _timer: timer,
        });
    }
}

#[cfg(test)]
#[allow(clippy::disallowed_methods)] // Instant::now: a time to start the tests' clocks from.
mod tests {
    use super::*;

    #[test]
    fn a_dot_is_wiped_over_the_3_seconds_and_fills_up_again_left_sooner() {
        let start = Instant::now();
        let after = |ms| start + Duration::from_millis(ms);
        let mut wipe = Wipe::default();
        assert_eq!(wipe.at(None, start), (0., false));
        assert_eq!(wipe.at(Some(start), after(1_500)), (0.5, true));
        // Left: from half gone back to whole.
        assert_eq!(wipe.at(None, after(1_500)), (0.5, true));
        let (gone, moving) = wipe.at(None, after(1_610));
        assert!((gone - 0.25).abs() < 0.001 && moving, "{gone}");
        assert_eq!(wipe.at(None, after(1_720)), (0., false));
        // Looked at anew with more come in: it fills up first, then it's as much as is over.
        wipe.at(Some(after(2_000)), after(4_000));
        wipe.fill(after(4_000));
        let (gone, _) = wipe.at(Some(after(4_000)), after(4_050));
        assert!(gone > 0.6, "{gone}");
        let (gone, _) = wipe.at(Some(after(4_000)), after(4_300));
        assert!((gone - 0.1).abs() < 0.001, "{gone}");
        assert_eq!(wipe.at(Some(after(4_000)), after(9_000)), (1., true));
    }

    #[test]
    fn whats_left_of_a_dot_is_from_where_its_wiped_to_round_to_its_top() {
        let near = |a: (f32, f32), b: (f32, f32)| (a.0 - b.0).hypot(a.1 - b.1) < 0.001;
        // A quarter gone: from the right, by the bottom and the left, to the top.
        let left = sector(4., 0.25);
        assert_eq!(left[0], (0., 0.));
        assert!(near(left[1], (4., 0.)), "{left:?}");
        assert!(near(left[left.len() - 1], (0., -4.)), "{left:?}");
        assert!(left.iter().any(|&at| near(at, (0., 4.))), "{left:?}");
        // Nothing of it in the quarter that's gone.
        let gone = left.iter().any(|&(x, y)| x > 0.01 && y < -0.01);
        assert!(!gone, "{left:?}");
        // Nearly all gone, there's still an outline to fill.
        assert_eq!(sector(4., 0.999).len(), 3);
    }
}
