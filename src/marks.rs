//! Vim's combos in a list (TASK.md's "VIM inspired combos"): a count typed before a key, and rows
//! marked to do something to all of them at once.
//!
//! A count is digits on the number row, plain, before a key (`Count`): `4a` archives the row the
//! cursor's on and the three under it, `3j` goes three rows down, `5G` to the fifth. `0` alone is
//! the ⋮ menu, and after a digit a digit (`10j`). Any other key ends it, used or not. The tabs are
//! on `⇧1`…`⇧4`.
//!
//! Marking (`Marks`): `v` starts at the row the cursor's on, and every row between it and the
//! cursor is marked as the cursor moves (j and k, a count); `v` again stops, those rows staying
//! marked, so another stretch can be marked elsewhere. Marking, the mouse moving selects nothing,
//! and a click marks its row rather than opening it, or unmarks one that's marked (`Marks::click`),
//! the keys going on from there; a ⇧click, every row from the one selected last to it. Not marking,
//! a ⇧click starts at its row, as `v` does. `⇧V` unmarks the row the cursor's on (marking, it stops
//! there, the rest staying marked). Escape unmarks them all. A key that does something to a message
//! then does it to every row marked (`MailList::targets`), and they're unmarked. A marked row's
//! sheet is gold.

use std::fmt::Display;

use gpui::{App, Global};

pub use wavelope_core::marks::Marks;
use wavelope_core::marks::with_digit;

use crate::debug_log;

/// The rows marked last logged, for `note` to log them as they change.
pub struct Noted<K>(Vec<K>);

impl<K> Default for Noted<K> {
    fn default() -> Self {
        Self(Vec::new())
    }
}

impl<K: Display + PartialEq> Noted<K> {
    /// Logs `marked` if it isn't what was logged last: `marked emails: 4, 7`, or `none` (`what`:
    /// `emails`, `contacts`).
    pub fn note(&mut self, what: &str, marked: Vec<K>) {
        if marked == self.0 {
            return;
        }
        let ids: Vec<String> = marked.iter().map(ToString::to_string).collect();
        let ids = match ids.is_empty() {
            true => "none".to_string(),
            false => ids.join(", "),
        };
        debug_log(format_args!("marked {what}: {ids}"));
        self.0 = marked;
    }
}

/// A count typed on the number row, waiting for the key it's for. Set by `Root::number_row`; the
/// key's action takes it (`take`); any other key ends it (`init`).
#[derive(Default)]
pub struct Count {
    count: Option<usize>,
}

impl Global for Count {}

/// Every key that isn't a digit of the count ends it, after its action had the chance to take
/// it. gpui tells the observers of a key only if what took it let it go on, or if an action took
/// it: `Root::number_row` stops a digit of the count, so it doesn't end it. Nor does ⇧ alone (no
/// keystroke), before `G`.
pub fn init(cx: &mut App) {
    cx.set_global(Count::default());
    cx.observe_keystrokes(|_, window, cx| {
        if cx.global::<Count>().count.is_some() {
            cx.global_mut::<Count>().count = None;
            debug_log(format_args!("count ended"));
            // The page says it's waiting no more.
            window.refresh();
        }
    })
    .detach();
}

/// `digit` typed for a count: whether it went into it. `0` doesn't start one (it's the ⋮ menu).
pub fn type_digit(digit: u32, cx: &mut App) -> bool {
    let Some(count) = with_digit(cx.global::<Count>().count, digit) else {
        return false;
    };
    cx.global_mut::<Count>().count = Some(count);
    debug_log(format_args!("count {count}"));
    true
}

/// The count typed, if any, for the key it was for: it's used.
pub fn take(cx: &mut App) -> Option<usize> {
    // Read first: `global_mut` tells the global's observers it changed.
    cx.global::<Count>().count?;
    cx.global_mut::<Count>().count.take()
}

/// The count waiting for its key, for the page to show.
pub fn pending(cx: &App) -> Option<usize> {
    cx.try_global::<Count>().and_then(|count| count.count)
}
