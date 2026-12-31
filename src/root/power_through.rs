//! Power through (`crate::power_through`): `p` on a list opens its first thread and goes down it,
//! `P` its last and goes up; on a thread, from there. Sorting the thread open then goes on to the
//! next (`Root::go_on`). It's on for as long as a thread of that list is open: back on the list
//! (Escape, or after the last), on another list or page, it's off.
//!
//! What says it's on is the open drawer (`references/power-through.html`, On the drawer, gold): a
//! ring around it, and before its name an arrow in a circle, pointing the way it goes, which
//! passes through the circle that way as it goes on. With the drawers away (a reply being
//! written), it's on still.

use std::time::{Duration, Instant};

use gpui::{Context, IntoElement, Window, div, prelude::*, px};

use super::{Page, Root};
use crate::debug_log;
use crate::flight::{self, ease_out};
use crate::layout;
use crate::mail_list::ListMode;
use crate::navigation::Drawer;
use crate::power_through::Direction;
use crate::switch::Switch;
use crate::theme::Theme;
use crate::ui::icon;

/// The arrow's circle, as wide as the drawers' counts, and the arrow in it.
const CIRCLE: f32 = 22.;
const ARROW: f32 = 14.;
/// The room before the circle, in place of what's before the drawer's name.
const LEFT: f32 = 6.;
/// The ring, outside the drawer's pill.
const RING: f32 = 2.;
/// How long the sign takes to come, or go.
const COMES: Duration = Duration::from_millis(200);
/// How long the arrow takes to pass into its circle, in ms, and from how far.
const PASSES: f32 = 320.;
const PASSES_FROM: f32 = 18.;

#[derive(Default)]
pub(super) struct PowerThrough {
    /// On, that way through that list.
    on: Option<(Direction, ListMode)>,
    /// The drawer its sign is on and the way the arrow points, or did last, as it goes.
    shown: Option<(Drawer, Direction)>,
    /// The sign on its way there or away.
    there: Switch,
    /// When it last went on to the next thread, or was turned round: the arrow passes.
    passed: Option<Instant>,
    /// What was logged of it last.
    logged: Option<(Drawer, Direction)>,
}

/// Its sign in this frame.
#[derive(Clone, Copy)]
pub(super) struct Sign {
    /// The drawer it's on, while that's pulled out.
    pub(super) drawer: Drawer,
    points: Direction,
    /// How much of it is there, from 0 to 1.
    there: f32,
    /// How far down from its place the arrow is.
    off: f32,
}

impl Sign {
    /// The room before what's in the drawer, `left` without it.
    pub(super) fn left(self, left: f32) -> f32 {
        left + (LEFT - left) * self.there
    }

    /// The arrow in its circle, for before the drawer's name, `gap` from it, `scale` times as
    /// big. It takes as much room as it's there.
    pub(super) fn arrow(self, gap: f32, scale: f32, theme: &Theme) -> impl IntoElement + use<> {
        let path = match self.points {
            Direction::Down => "icons/arrow-down-bold.svg",
            Direction::Up => "icons/arrow-up-bold.svg",
        };
        let size = scale * self.there;
        let inside = (CIRCLE - ARROW) / 2.;
        div()
            .relative()
            .flex_none()
            .size(px(CIRCLE * size))
            .mr(px(-gap * scale * (1. - self.there)))
            .rounded_full()
            .overflow_hidden()
            .bg(theme.power_through)
            .child(
                div()
                    .absolute()
                    .left(px(inside * size))
                    .top(px((inside + self.off) * size))
                    .child(icon(path, ARROW * size, theme.power_through_arrow)),
            )
            // Where it is, for the tests.
            .children(layout::logged("power through's arrow"))
    }

    /// The ring around the drawer's pill, laid over it.
    pub(super) fn ring(self, theme: &Theme) -> impl IntoElement + use<> {
        div()
            .absolute()
            .top(px(-RING))
            .bottom(px(-RING))
            .left(px(-RING))
            .right(px(-RING))
            .rounded_full()
            .border(px(RING))
            .border_color(theme.power_through.opacity(self.there))
    }
}

impl Root {
    /// `p` (`Down`) or `P` (`Up`). On a list: its first thread, or its last, with it on. On a
    /// thread: on from there, turned round, or off. Not in Drafts: what's there is written on, not
    /// sorted.
    pub(super) fn press_power_through(
        &mut self,
        way: Direction,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.open_menu = None;
        match &self.page {
            Page::List if !self.list.read(cx).shows_drafts() => {
                let first = (self.list).update(cx, |list, cx| list.power_through_from(way, cx));
                let Some(first) = first else {
                    return;
                };
                self.open_email(first, window, cx);
                if matches!(self.page, Page::Email(_)) {
                    self.set_power_through(Some(way), cx);
                }
            }
            Page::Email(_) => {
                let on = self.powering_through(cx);
                let now_on = way.pressed(on);
                self.set_power_through(now_on, cx);
                if on.is_some() && now_on.is_some() {
                    self.power_through.passed = Some(crate::now(cx));
                }
            }
            _ => {}
        }
    }

    /// The way it goes, on: a thread of the list it goes through is open (or under a message being
    /// written on a page of its own).
    pub(super) fn powering_through(&self, cx: &gpui::App) -> Option<Direction> {
        let (way, through) = self.power_through.on.as_ref()?;
        let still =
            matches!(self.page.settled(), Page::Email(_)) && self.list.read(cx).mode() == through;
        still.then_some(*way)
    }

    /// On, through the list the thread open is of, or off. Logged `power through: down`, `up` or
    /// `off`, as that changes.
    pub(super) fn set_power_through(&mut self, way: Option<Direction>, cx: &mut Context<Self>) {
        let on = way.map(|way| (way, self.list.read(cx).mode().clone()));
        if self.power_through.on == on {
            return;
        }
        log::debug!("power through: {}", way.map_or("off", Direction::code));
        self.power_through.on = on;
        cx.notify();
    }

    /// Gone on to the next thread with it on: its arrow passes.
    pub(super) fn power_through_went_on(&mut self, cx: &mut Context<Self>) {
        self.power_through.passed = Some(crate::now(cx));
    }

    /// Each frame: off, if the page has left the list's threads; and its sign, coming, there or
    /// going. Logged `power through's arrow down on drawer CODE`, or `power through's arrow gone`.
    pub(super) fn power_through_frame(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<Sign> {
        let way = self.powering_through(cx);
        if way.is_none() {
            self.set_power_through(None, cx);
        }
        let out = (self.drawers_shown(cx)).and_then(|tab| self.pulled_out(tab, cx));
        let now = crate::now(cx);
        let moves = !cx.reduce_motion();
        let power = &mut self.power_through;
        let on = out.zip(way);
        if power.logged != on {
            match on {
                Some((drawer, way)) => debug_log(format_args!(
                    "power through's arrow {} on drawer {}",
                    way.code(),
                    drawer.code()
                )),
                None => debug_log(format_args!("power through's arrow gone")),
            }
            power.logged = on;
        }
        power.shown = on.or(power.shown);
        let (there, coming) = (power.there).go(on.is_some(), moves.then_some(COMES), now);
        let passed = (power.passed.filter(|_| moves))
            .map(|at| flight::elapsed(at, now) / PASSES)
            .filter(|&part| part < 1.);
        if passed.is_none() {
            power.passed = None;
        }
        if coming || passed.is_some() {
            window.request_animation_frame();
        }
        let (drawer, points) = power.shown.filter(|_| there > 0.)?;
        // From behind: going down, from over its place.
        let from = match points {
            Direction::Down => -PASSES_FROM,
            Direction::Up => PASSES_FROM,
        };
        let off = passed.map_or(0., |part| from * (1. - ease_out(part)));
        Some(Sign {
            drawer,
            points,
            there,
            off,
        })
    }
}
