//! Rows of a list marked to do something to all of them at once, and a count typed before a key:
//! what's marked, whatever the front end draws. How it's used is `marks.rs`'s in the Mac app.

use std::collections::HashSet;
use std::hash::Hash;
use std::ops::Range;

/// Rows marked, by what each is (`K`: a thread, a contact), as `v` marks them.
#[derive(Clone, Debug)]
pub struct Marks<K> {
    /// Marked by the stretches before.
    marked: HashSet<K>,
    /// Marking: from this row to the cursor.
    from: Option<K>,
    /// That row itself isn't: a click unmarked it.
    without: bool,
}

impl<K> Default for Marks<K> {
    fn default() -> Self {
        Self {
            marked: HashSet::new(),
            from: None,
            without: false,
        }
    }
}

impl<K: Clone + Eq + Hash> Marks<K> {
    /// `v` is on: the cursor marks as it goes.
    pub fn marking(&self) -> bool {
        self.from.is_some()
    }

    /// Nothing's marked, and `v` is off.
    pub fn is_empty(&self) -> bool {
        self.marked.is_empty() && self.from.is_none()
    }

    /// `v`: marking from `cursor`, or, marking, stopped, the stretch staying marked (`order` is
    /// the list's rows, in order).
    pub fn toggle(&mut self, cursor: Option<&K>, order: &[K]) {
        if self.marking() {
            self.marked = self.all(cursor, order).into_iter().collect();
            self.from = None;
        } else {
            self.from = cursor.cloned();
        }
        self.without = false;
    }

    /// A click on `clicked`, the cursor still where it was, on `cursor`: marking, that row's marked
    /// too, what was staying marked, or unmarked if it was; with `shift`, it's marked, and so are
    /// those between the two (but `cursor`'s, if a click just unmarked it). Marking goes on from
    /// it. Not marking, one with `shift` starts it, as `v` on that row would. Whether it's
    /// marking then: a click does what it does otherwise if not.
    pub fn click(&mut self, clicked: &K, shift: bool, cursor: Option<&K>, order: &[K]) -> bool {
        if !self.marking() {
            self.from = shift.then(|| clicked.clone());
            return shift;
        }
        self.marked = self.all(cursor, order).into_iter().collect();
        let (before, without) = (self.from.replace(clicked.clone()), self.without);
        self.without = !shift && self.marked.remove(clicked);
        if shift && let Some(last) = cursor.or(before.as_ref()) {
            let unmarked = (without && before.as_ref() == Some(last)).then_some(last);
            let stretch = &order[stretch(last, Some(clicked), order)];
            let taken = stretch.iter().filter(|key| Some(*key) != unmarked);
            self.marked.extend(taken.cloned());
        }
        true
    }

    /// `⇧V`: the row the cursor's on unmarked; marking, it stops there, the rest of the stretch
    /// staying marked. Whether that row was marked.
    pub fn unmark(&mut self, cursor: Option<&K>, order: &[K]) -> bool {
        let Some(cursor) = cursor else {
            return false;
        };
        if !self.all(Some(cursor), order).contains(cursor) {
            return false;
        }
        if self.marking() {
            self.toggle(Some(cursor), order);
        }
        self.marked.remove(cursor)
    }

    /// Only those of `keep` marked (now, with the stretch the cursor's at), `v` off.
    pub fn narrow(&mut self, keep: &[K], cursor: Option<&K>, order: &[K]) {
        let keep: HashSet<&K> = keep.iter().collect();
        self.marked = (self.all(cursor, order).into_iter())
            .filter(|key| keep.contains(key))
            .collect();
        self.from = None;
        self.without = false;
    }

    /// Escape, or done: none marked, `v` off. Whether any were.
    pub fn clear(&mut self) -> bool {
        let any = !self.is_empty();
        self.marked.clear();
        self.from = None;
        self.without = false;
        any
    }

    /// Every row marked, in the list's order, the cursor on `cursor`.
    pub fn all(&self, cursor: Option<&K>, order: &[K]) -> Vec<K> {
        let stretch = match &self.from {
            Some(from) => stretch(from, cursor, order),
            None => 0..0,
        };
        let unmarked = self.from.as_ref().filter(|_| self.without);
        (order.iter().enumerate())
            .filter(|(index, key)| {
                stretch.contains(index) && Some(*key) != unmarked || self.marked.contains(key)
            })
            .map(|(_, key)| key.clone())
            .collect()
    }

    /// The list was read again, its rows `before` now `after`, with the cursor on `cursor`: what
    /// was marked stays marked, less what's gone, and nothing else is. Marking, the stretch goes by
    /// where its two ends are, so a row that moved (its thread was answered) or an end that's gone
    /// would mark others, or none: it's kept as it was, and marking goes on from the cursor.
    pub fn relist(&mut self, cursor: Option<&K>, before: &[K], after: &[K]) {
        if self.marking() {
            let marked: HashSet<K> = self.all(cursor, before).into_iter().collect();
            let now: HashSet<K> = self.all(cursor, after).into_iter().collect();
            if marked != now {
                self.without = cursor.is_some_and(|cursor| !marked.contains(cursor));
                self.marked = marked;
                self.from = cursor.cloned();
            }
        }
        self.keep(after);
    }

    /// The rows listed now: what's gone isn't marked, and marking from a row that's gone stops.
    fn keep(&mut self, order: &[K]) {
        if self.is_empty() {
            return;
        }
        let order: HashSet<&K> = order.iter().collect();
        self.marked.retain(|key| order.contains(key));
        if self.from.as_ref().is_some_and(|from| !order.contains(from)) {
            self.from = None;
            self.without = false;
        }
    }
}

/// The rows from `from` to `cursor`, either way, both in (`from` alone without a cursor), by
/// their places in `order`.
fn stretch<K: PartialEq>(from: &K, cursor: Option<&K>, order: &[K]) -> Range<usize> {
    let place = |of: &K| order.iter().position(|key| key == of);
    let Some(start) = place(from) else {
        return 0..0;
    };
    let end = cursor.and_then(place).unwrap_or(start);
    start.min(end)..start.max(end) + 1
}

/// As high as a count goes: past any list.
const MOST: usize = 9999;

/// A count with `digit` typed after it: none for a `0` that would start it (it's the ⋮ menu).
pub fn with_digit(count: Option<usize>, digit: u32) -> Option<usize> {
    match (count, digit) {
        (None, 0) => None,
        (None, digit) => Some(digit as usize),
        (Some(count), digit) => Some((count * 10 + digit as usize).min(MOST)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn v_marks_a_stretch_and_again_keeps_it_for_another() {
        let order = [1, 2, 3, 4, 5, 6];
        let mut marks = Marks::default();
        assert!(marks.is_empty());
        marks.toggle(Some(&2), &order);
        assert!(marks.marking());
        assert_eq!(marks.all(Some(&2), &order), [2]);
        // The cursor down two: those between are marked; back up past where it started, the
        // stretch turns round.
        assert_eq!(marks.all(Some(&4), &order), [2, 3, 4]);
        assert_eq!(marks.all(Some(&1), &order), [1, 2]);
        marks.toggle(Some(&3), &order);
        assert!(!marks.marking());
        assert_eq!(marks.all(Some(&6), &order), [2, 3]);
        // Another stretch, further down: both, in the list's order.
        marks.toggle(Some(&6), &order);
        assert_eq!(marks.all(Some(&5), &order), [2, 3, 5, 6]);
        assert!(marks.clear());
        assert!(marks.all(Some(&5), &order).is_empty());
        assert!(!marks.clear());
    }

    #[test]
    fn shift_v_unmarks_the_cursors_row_and_stops_marking_there() {
        let order = [1, 2, 3, 4, 5, 6];
        let mut marks = Marks::default();
        // Marking from 2 down to 4: 4 unmarked, the rest kept, marking stopped.
        marks.toggle(Some(&2), &order);
        assert!(marks.unmark(Some(&4), &order));
        assert!(!marks.marking());
        assert_eq!(marks.all(Some(&6), &order), [2, 3]);
        // One in the middle of what's kept; then one that isn't marked: nothing.
        marks.toggle(Some(&5), &order);
        marks.toggle(Some(&6), &order);
        assert!(marks.unmark(Some(&5), &order));
        assert_eq!(marks.all(Some(&5), &order), [2, 3, 6]);
        assert!(!marks.unmark(Some(&4), &order));
        assert!(!marks.unmark(None, &order));
        assert_eq!(marks.all(Some(&4), &order), [2, 3, 6]);
        // The last one unmarked: none are, as after Escape.
        for key in [2, 3, 6] {
            assert!(marks.unmark(Some(&key), &order));
        }
        assert!(marks.is_empty());
        // Marking from where the cursor is, not moved yet: nothing left.
        marks.toggle(Some(&1), &order);
        assert!(marks.unmark(Some(&1), &order));
        assert!(marks.is_empty());
    }

    #[test]
    fn marking_a_click_marks_its_row_and_a_shift_click_those_up_to_it() {
        let order = [1, 2, 3, 4, 5, 6, 7, 8];
        let mut marks = Marks::default();
        // Not marking: the click's not for it.
        assert!(!marks.click(&3, false, Some(&1), &order));
        assert!(marks.is_empty());
        // From 1 down to 2, then 4 clicked: 3 isn't marked.
        marks.toggle(Some(&1), &order);
        assert!(marks.click(&4, false, Some(&2), &order));
        assert!(marks.marking());
        assert_eq!(marks.all(Some(&4), &order), [1, 2, 4]);
        // ⇧click on 6: from 4, the last selected, to it; then up, to 3.
        assert!(marks.click(&6, true, Some(&4), &order));
        assert_eq!(marks.all(Some(&6), &order), [1, 2, 4, 5, 6]);
        assert!(marks.click(&3, true, Some(&6), &order));
        assert_eq!(marks.all(Some(&3), &order), [1, 2, 3, 4, 5, 6]);
        // The keys go on from the row clicked last.
        assert!(marks.click(&7, false, Some(&3), &order));
        assert_eq!(marks.all(Some(&8), &order), order);
    }

    #[test]
    fn marking_a_click_on_a_marked_row_unmarks_it() {
        let order = [1, 2, 3, 4, 5, 6];
        let mut marks = Marks::default();
        marks.toggle(Some(&1), &order);
        // In the stretch the cursor's at: it alone goes, marking still on.
        assert!(marks.click(&2, false, Some(&4), &order));
        assert!(marks.marking());
        assert_eq!(marks.all(Some(&2), &order), [1, 3, 4]);
        // Nothing for ⇧V there. The keys mark on from it, not it; back on it, as it was.
        assert!(!marks.unmark(Some(&2), &order));
        assert!(marks.marking());
        assert_eq!(marks.all(Some(&5), &order), [1, 3, 4, 5]);
        assert_eq!(marks.all(Some(&2), &order), [1, 3, 4]);
        // Clicked again, it's marked; and again, not.
        assert!(marks.click(&2, false, Some(&2), &order));
        assert_eq!(marks.all(Some(&2), &order), [1, 2, 3, 4]);
        assert!(marks.click(&2, false, Some(&2), &order));
        // ⇧click from it: those after it, up to the one clicked, which stays marked if it was.
        assert!(marks.click(&5, true, Some(&2), &order));
        assert_eq!(marks.all(Some(&5), &order), [1, 3, 4, 5]);
        assert!(marks.click(&4, true, Some(&5), &order));
        assert_eq!(marks.all(Some(&4), &order), [1, 3, 4, 5]);
        // The last one unmarked: none are, marking still; `v` stops it with nothing left.
        for key in [1, 3, 4, 5] {
            assert!(marks.click(&key, false, None, &order));
        }
        assert!(marks.all(Some(&5), &order).is_empty());
        assert!(marks.marking());
        marks.toggle(Some(&5), &order);
        assert!(marks.is_empty());
    }

    #[test]
    fn a_shift_click_starts_marking_at_its_row() {
        let order = [1, 2, 3, 4, 5, 6];
        let mut marks = Marks::default();
        // That row alone, wherever the cursor was; the next, up to it.
        assert!(marks.click(&3, true, Some(&1), &order));
        assert!(marks.marking());
        assert_eq!(marks.all(Some(&3), &order), [3]);
        assert!(marks.click(&5, true, Some(&3), &order));
        assert_eq!(marks.all(Some(&5), &order), [3, 4, 5]);
        // Stopped, those kept, another starts elsewhere.
        marks.toggle(Some(&5), &order);
        assert!(marks.click(&1, true, Some(&5), &order));
        assert_eq!(marks.all(Some(&1), &order), [1, 3, 4, 5]);
    }

    #[test]
    fn narrowed_to_those_refused_v_off() {
        let order = [1, 2, 3, 4];
        let mut marks = Marks::default();
        marks.toggle(Some(&1), &order);
        marks.toggle(Some(&2), &order);
        marks.toggle(Some(&4), &order);
        marks.narrow(&[2, 4], Some(&4), &order);
        assert!(!marks.marking());
        assert_eq!(marks.all(Some(&1), &order), [2, 4]);
        marks.narrow(&[], None, &order);
        assert!(marks.is_empty());
    }

    #[test]
    fn what_leaves_the_list_is_unmarked() {
        let mut marks = Marks::default();
        marks.toggle(Some(&1), &[1, 2, 3]);
        marks.toggle(Some(&2), &[1, 2, 3]);
        marks.toggle(Some(&3), &[1, 2, 3]);
        marks.keep(&[2, 4]);
        assert!(!marks.marking());
        assert_eq!(marks.all(Some(&4), &[2, 4]), [2]);
    }

    #[test]
    fn a_list_read_again_marks_nothing_more_and_keeps_what_was() {
        let before = ['a', 'b', 'c', 'd', 'e'];
        let marking = || {
            let mut marks = Marks::default();
            marks.toggle(Some(&'d'), &before);
            assert_eq!(marks.all(Some(&'e'), &before), ['d', 'e']);
            marks
        };
        // The first one's thread is answered, and goes to the top: not those it's passed.
        let mut marks = marking();
        let after = ['d', 'a', 'b', 'c', 'e'];
        marks.relist(Some(&'e'), &before, &after);
        assert!(marks.marking());
        assert_eq!(marks.all(Some(&'e'), &after), ['d', 'e']);
        // The cursor goes on from where it is.
        assert_eq!(marks.all(Some(&'c'), &after), ['d', 'c', 'e']);
        // The first one gone: the rest stays, and marking goes on.
        let mut marks = marking();
        let after = ['a', 'b', 'c', 'e'];
        marks.relist(Some(&'e'), &before, &after);
        assert!(marks.marking());
        assert_eq!(marks.all(Some(&'e'), &after), ['e']);
        // The cursor's gone: the row selected in its place isn't marked, and marking stops.
        let mut marks = marking();
        let after = ['a', 'b', 'c', 'd'];
        marks.relist(Some(&'e'), &before, &after);
        assert!(!marks.marking());
        assert_eq!(marks.all(Some(&'c'), &after), ['d']);
        // Nothing moved but outside the stretch: as it was.
        let mut marks = marking();
        let after = ['x', 'a', 'b', 'c', 'd', 'e'];
        marks.relist(Some(&'e'), &before, &after);
        assert_eq!(marks.all(Some(&'c'), &after), ['c', 'd']);
    }

    #[test]
    fn a_count_is_its_digits_0_alone_none() {
        assert_eq!(with_digit(None, 0), None);
        assert_eq!(with_digit(None, 4), Some(4));
        assert_eq!(with_digit(Some(1), 0), Some(10));
        assert_eq!(with_digit(Some(12), 5), Some(125));
        assert_eq!(with_digit(Some(9999), 9), Some(MOST));
    }
}
