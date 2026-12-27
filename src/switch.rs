//! Something that shows or doesn't, on its way from one to the other: the tabs back in the
//! toolbar in place of a thread's subject (`root/toolbar.rs`), what a thread says of its sender
//! (`email_view/sender_line.rs`).

use std::time::{Duration, Instant};

/// On or off, since when it's been on its way there, for how long it goes, and from how far.
#[derive(Default)]
pub struct Switch {
    on: bool,
    from: f32,
    since: Option<(Instant, Duration)>,
}

impl Switch {
    /// How far on it is at `now`, from 0 to 1.
    pub fn at(&self, now: Instant) -> f32 {
        let to = if self.on { 1. } else { 0. };
        let Some((since, over)) = self.since else {
            return to;
        };
        let part = now.saturating_duration_since(since).as_secs_f32() / over.as_secs_f32();
        self.from + (to - self.from) * part.min(1.)
    }

    /// `on` from `now`, or not, from as far as it is, in `over`; at once without one. Returns how
    /// far on it is, and whether it's still on its way.
    pub fn go(&mut self, on: bool, over: Option<Duration>, now: Instant) -> (f32, bool) {
        if self.on != on {
            self.from = self.at(now);
            self.on = on;
            self.since = over.map(|over| (now, over));
        }
        if (self.since).is_some_and(|(since, over)| now.saturating_duration_since(since) >= over) {
            self.since = None;
        }
        (self.at(now), self.since.is_some())
    }
}

#[cfg(test)]
#[allow(clippy::disallowed_methods)] // Instant::now: a time to start the tests' clocks from.
mod tests {
    use super::*;

    #[test]
    fn it_goes_on_and_back_from_as_far_as_it_is() {
        let start = Instant::now();
        let after = |ms| start + Duration::from_millis(ms);
        let over = Some(Duration::from_millis(100));
        let mut switch = Switch::default();
        assert_eq!(switch.go(false, over, start), (0., false));
        assert_eq!(switch.go(true, over, start), (0., true));
        assert_eq!(switch.go(true, over, after(50)), (0.5, true));
        // Back halfway there, from there.
        assert_eq!(switch.go(false, over, after(50)), (0.5, true));
        assert_eq!(switch.at(after(100)), 0.25);
        assert_eq!(switch.go(false, over, after(150)), (0., false));
        // At once.
        assert_eq!(switch.go(true, None, after(200)), (1., false));
    }
}
