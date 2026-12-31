//! Power through (`p` and `P`): going through a list thread by thread. While it's on, sorting the
//! thread open goes on to the next one in the list, down it (toward older mail) or up it. Off,
//! sorting goes back to the list. Here is what its keys do and which thread is next; when it's
//! over, and how it shows, is the front end's.

use crate::store::EmailId;

/// Which way through the list.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Direction {
    /// From the top of the list, the newest thread, toward older ones.
    Down,
    /// From its bottom, the oldest, toward newer ones.
    Up,
}

impl Direction {
    /// As the log has it: `power through: down`.
    pub fn code(self) -> &'static str {
        match self {
            Direction::Down => "down",
            Direction::Up => "up",
        }
    }

    /// The thread it starts from in the list as it's `listed`: the first, or the last.
    pub fn start(self, listed: &[EmailId]) -> Option<EmailId> {
        match self {
            Direction::Down => listed.first(),
            Direction::Up => listed.last(),
        }
        .copied()
    }

    /// Its key pressed with a thread open and `on` on: on this way from that thread, turned round
    /// if it was on the other way, off if it was on this way already.
    pub fn pressed(self, on: Option<Direction>) -> Option<Direction> {
        (on != Some(self)).then_some(self)
    }

    /// Where it goes on to once the thread open is sorted (moved into another drawer or mailbox,
    /// or deleted), `sorted` every message of it: the thread that was listed next to it this way,
    /// in `before`, the list as it was (at `at`, the row it was opened from), still listed in
    /// `after`, the list as it is now. `None` past the end of the list: it doesn't start over
    /// with those skipped.
    pub fn next(
        self,
        before: &[EmailId],
        after: &[EmailId],
        sorted: &[EmailId],
        at: Option<EmailId>,
    ) -> Option<EmailId> {
        // Where it was: the row opened, or the first of its thread's.
        let place = at
            .filter(|at| sorted.contains(at))
            .and_then(|at| before.iter().position(|id| *id == at))
            .or_else(|| before.iter().position(|id| sorted.contains(id)))?;
        let left = |id: &&EmailId| !sorted.contains(id) && after.contains(id);
        match self {
            Direction::Up => before[..place].iter().rev().find(left).copied(),
            Direction::Down => {
                // Under the last loaded: the next page's first, read in since.
                let loaded = (after.iter()).rposition(|id| before.contains(id));
                let more = &after[loaded.map_or(0, |last| last + 1)..];
                (before[place + 1..].iter().find(left))
                    .or_else(|| more.iter().find(|id| !sorted.contains(id)))
                    .copied()
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::Direction::{Down, Up};
    use super::*;

    fn ids(ids: &[i64]) -> Vec<EmailId> {
        ids.iter().copied().map(EmailId).collect()
    }

    #[test]
    fn it_starts_at_the_top_going_down_and_at_the_bottom_going_up() {
        let listed = ids(&[1, 2, 3]);
        assert_eq!(Down.start(&listed), Some(EmailId(1)));
        assert_eq!(Up.start(&listed), Some(EmailId(3)));
        assert_eq!(Down.start(&[]), None);
        assert_eq!(Up.start(&[]), None);
    }

    #[test]
    fn its_key_turns_it_on_round_or_off() {
        for way in [Down, Up] {
            assert_eq!(way.pressed(None), Some(way));
            assert_eq!(way.pressed(Some(way)), None);
        }
        assert_eq!(Up.pressed(Some(Down)), Some(Up));
        assert_eq!(Down.pressed(Some(Up)), Some(Down));
    }

    #[test]
    fn a_thread_sorted_goes_on_to_the_one_next_to_it_and_not_past_the_end() {
        let next = |way: Direction, before: &[i64], after: &[i64], sorted: &[i64], at: i64| {
            let at = Some(EmailId(at));
            let next = way.next(&ids(before), &ids(after), &ids(sorted), at);
            next.map(|id| id.0)
        };
        let before = [1, 2, 3, 4, 5];
        // The one under it, or over it.
        assert_eq!(next(Down, &before, &[1, 2, 4, 5], &[3], 3), Some(4));
        assert_eq!(next(Up, &before, &[1, 2, 4, 5], &[3], 3), Some(2));
        // Others went with it (their sender blocked): past them.
        assert_eq!(next(Down, &before, &[1, 2, 5], &[3, 9], 3), Some(5));
        assert_eq!(next(Up, &before, &[1, 4, 5], &[3, 9], 3), Some(1));
        // Opened from a row of its thread's that isn't the current message: from that row.
        assert_eq!(next(Down, &before, &[1, 3, 4, 5], &[2, 9], 7), Some(3));
        assert_eq!(next(Up, &before, &[1, 3, 4, 5], &[2, 9], 7), Some(1));
        // Still listed (a search finds it anywhere): the one next to it all the same.
        assert_eq!(next(Down, &before, &before, &[3], 3), Some(4));
        assert_eq!(next(Up, &before, &before, &[3], 3), Some(2));
        assert_eq!(next(Down, &before, &before, &[5], 5), None);
        // The last that way: over, whatever was skipped on the way.
        assert_eq!(next(Down, &before, &[1, 2, 3, 4], &[5], 5), None);
        assert_eq!(next(Up, &before, &[2, 3, 4, 5], &[1], 1), None);
        // The last loaded, with more to load: the next page's first, read in as it reloaded.
        assert_eq!(next(Down, &before, &[1, 2, 3, 4, 6], &[5], 5), Some(6));
        assert_eq!(next(Down, &[3], &[6], &[3], 3), Some(6));
        // Not something that came in above it meanwhile.
        assert_eq!(next(Down, &before, &[8, 1, 2, 3, 4], &[5], 5), None);
        // Nothing left.
        assert_eq!(next(Down, &[3], &[], &[3], 3), None);
        assert_eq!(next(Up, &[3], &[], &[3], 3), None);
        // Not in the list any more (it changed meanwhile).
        assert_eq!(next(Down, &before, &[1, 2], &[8], 8), None);
        assert_eq!(next(Up, &before, &[1, 2], &[8], 8), None);
    }
}
