//! Where a list is scrolled, in its rows' terms, and ⌃D and ⌃U on it (the mail list, the
//! contacts' index): half a page down or up, the selection going as far, as Neovim's cursor does.
//! A list's rows are given by where each starts, down from the top of the first, and where the
//! last one ends (`tops`).

use gpui::{App, ListOffset, ListState, Pixels, Point, Window, px};

use crate::debug_log as log;
use crate::glide::{Glide, StillMouse};

/// A list on its way half a page down or up (⌃D, ⌃U), and the mouse it goes by under, which picks
/// nothing till it's moved (`StillMouse`).
#[derive(Default)]
pub struct Gliding {
    /// The glide, and how far down it's going (`scroll_of`).
    glide: Option<(Glide, f32)>,
    still_mouse: StillMouse,
}

impl Gliding {
    /// Scrolled some other way: it stops where it is.
    pub fn stop(&mut self) {
        self.glide = None;
    }

    /// Where a list scrolled `scroll` down goes on from: where it was going, so a few add up.
    pub fn going_to(&self, scroll: f32) -> f32 {
        self.glide.map_or(scroll, |(_, target)| target)
    }

    /// Takes `list`, its rows at `tops`, to `to`, `down` or up: a glide, or at once with Reduce
    /// Motion.
    pub fn go(
        &mut self,
        list: &ListState,
        tops: &[f32],
        to: f32,
        down: bool,
        window: &Window,
        cx: &App,
    ) {
        log(format_args!(
            "scrolled half a page {}",
            if down { "down" } else { "up" }
        ));
        self.still_mouse.hold(window.mouse_position());
        if cx.reduce_motion() {
            self.stop();
            list.scroll_to(list_offset(tops, to));
        } else {
            let now = scroll_of(tops, list.logical_scroll_top());
            self.glide = Some((Glide::new(now, to, crate::now(cx)), to));
        }
    }

    /// Whether it's on its way: each frame then takes it on (`frame`).
    pub fn is_going(&self) -> bool {
        self.glide.is_some()
    }

    /// A frame of it: `list` goes on as far as it's got by now, its rows at `tops`.
    pub fn frame(&mut self, list: &ListState, tops: &[f32], window: &mut Window, cx: &App) {
        let Some((glide, target)) = self.glide else {
            return;
        };
        let now = crate::now(cx);
        list.scroll_to(list_offset(tops, glide.offset(target, now)));
        if glide.is_over(now) {
            self.stop();
        } else {
            window.request_animation_frame();
        }
    }

    /// Whether the mouse, at `position` now, picks what's under it again.
    pub fn mouse_moved(&mut self, position: Point<Pixels>) -> bool {
        self.still_mouse.moved(position)
    }
}

/// Where each of rows `heights` tall starts, down from the top of the first, and where the last
/// one ends.
pub fn tops(heights: impl IntoIterator<Item = f32>) -> Vec<f32> {
    let mut tops = vec![0.];
    let mut top = 0.;
    for height in heights {
        top += height;
        tops.push(top);
    }
    tops
}

/// How many rows `tops` are of.
fn rows(tops: &[f32]) -> usize {
    tops.len().saturating_sub(1)
}

/// How far down a list is scrolled: from the top of its first row to the top of the page, under
/// the room at its top. gpui's list keeps it as `offset`, a row and how far down into it (and
/// draws that row's top `ui::PAGE_TOP` below the page's, less that).
pub fn scroll_of(tops: &[f32], offset: ListOffset) -> f32 {
    tops[offset.item_ix.min(rows(tops))] + offset.offset_in_item.as_f32()
}

/// gpui's offset for a list scrolled `scroll` down (`scroll_of`).
pub fn list_offset(tops: &[f32], scroll: f32) -> ListOffset {
    let item_ix = tops[..rows(tops)]
        .iter()
        .rposition(|top| *top <= scroll)
        .unwrap_or(0);
    ListOffset {
        item_ix,
        offset_in_item: px((scroll - tops[item_ix]).max(0.)),
    }
}

/// ⌃D (`down`) or ⌃U: how far down (`scroll_of`) a list scrolled `scroll` down, on a `page` that
/// tall (under the room at its top), with `bottom` under its last row, goes: half a page down or
/// up, as far as it goes.
pub fn half_page(tops: &[f32], scroll: f32, page: f32, bottom: f32, down: bool) -> f32 {
    let end = (tops[rows(tops)] + bottom - page).max(0.);
    let half = if down { page / 2. } else { -page / 2. };
    (scroll + half).clamp(0., end)
}

/// ⌃D (`down`) or ⌃U: the row selected (its place) as a list scrolled `scroll` down on a `page`
/// that tall goes half a page down or up from there, of the rows that can be (`selectable`, each
/// `height` tall at its top). The selection goes as far as the page does, from the middle of the
/// selected row (`selected`), to the one whose middle is nearest there: it keeps its place on the
/// page, and where the list can't go as far (at its top or end) it goes on towards the first or
/// the last. A selection off the page (scrolled away from) goes from the page's nearest edge;
/// none, from its top. None with none to select.
pub fn selected_after_half_page(
    tops: &[f32],
    selectable: impl IntoIterator<Item = usize>,
    height: f32,
    selected: Option<usize>,
    scroll: f32,
    page: f32,
    down: bool,
) -> Option<usize> {
    let middle = |row: usize| tops[row] + height / 2.;
    let from = selected
        .map_or(scroll, middle)
        .clamp(scroll, scroll + page.max(0.));
    let to = if down {
        from + page / 2.
    } else {
        from - page / 2.
    };
    selectable
        .into_iter()
        .min_by(|a, b| (middle(*a) - to).abs().total_cmp(&(middle(*b) - to).abs()))
}
