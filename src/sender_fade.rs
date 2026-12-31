//! The color fading in from the top of a window whose thread is a new sender's, a blocked one's
//! or spam (`references/sender-fade.html`): purple, gray or red at the window's top edge, behind
//! the toolbar, gone into the page's color `REACH` down. It's the window's, not the page's: it
//! stays as the thread scrolls. The line under the subject says it in words
//! (`email_view/sender_line.rs`).
//!
//! The page is cut off at the toolbar and has a ground of its own, so it's drawn twice, behind
//! the toolbar and on the page, each its part of the same fade (`Fade::ground`).

use std::time::{Duration, Instant};

use gpui::{App, ColorSpace, Div, Hsla, Window, div, linear_color_stop, linear_gradient};
use gpui::{prelude::*, px};

use crate::debug_log;
use crate::mail::SenderNotice;
use crate::theme::{Theme, theme};
use crate::ui;

/// How far down the window it goes.
const REACH: f32 = 340.;
/// How long it takes to come, go, or turn from one color to another.
pub const TURNS: Duration = Duration::from_millis(260);

/// A window's: what it's about, and the color it comes from while it turns.
#[derive(Default)]
pub struct SenderFade {
    notice: Option<SenderNotice>,
    from: Option<(Hsla, Instant)>,
}

/// It as it is in a frame.
#[derive(Clone, Copy)]
pub struct Fade {
    /// At the window's top edge, not see-through; none with no fade.
    top: Option<Hsla>,
    page: Hsla,
}

impl SenderFade {
    /// About `notice` from now on, turning there from what it is; as it is in this frame.
    pub fn frame(&mut self, notice: Option<SenderNotice>, window: &Window, cx: &App) -> Fade {
        let (theme, now) = (theme(cx), crate::now(cx));
        if self.notice != notice {
            debug_log(format_args!(
                "the window's top fades in: {}",
                notice.map_or("nothing", SenderNotice::name)
            ));
            let from = self.top(theme, now);
            self.notice = notice;
            self.from = (!cx.reduce_motion()).then_some((from, now));
        }
        if (self.from).is_some_and(|(_, since)| now.saturating_duration_since(since) >= TURNS) {
            self.from = None;
        }
        if self.from.is_some() {
            window.request_animation_frame();
        }
        let shows = self.notice.is_some() || self.from.is_some();
        Fade {
            top: shows.then(|| self.top(theme, now)),
            page: theme.background,
        }
    }

    /// The color at the window's top edge at `now`.
    fn top(&self, theme: &Theme, now: Instant) -> Hsla {
        let to = (self.notice).map_or(theme.background, |notice| theme.sender_notice(notice).fade);
        let Some((from, since)) = self.from else {
            return to;
        };
        let part = now.saturating_duration_since(since).as_secs_f32() / TURNS.as_secs_f32();
        from.blend(to.opacity(ease_out_gently(part.min(1.))))
    }
}

/// Fast, then slower and slower: less so than `flight::ease_out`.
pub fn ease_out_gently(part: f32) -> f32 {
    1. - (1. - part) * (1. - part)
}

impl Fade {
    /// The part of it from `above` down the window, to lie at the top of what starts there, under
    /// all that's on it. It takes no clicks.
    pub fn ground(&self, above: f32) -> Option<Div> {
        let top = self.top?;
        let fade = linear_gradient(
            180.,
            linear_color_stop(top, 0.),
            linear_color_stop(self.page, 1.),
        );
        Some(
            div()
                .absolute()
                .top(px(-above))
                .left_0()
                .right_0()
                .h(px(REACH))
                .bg(fade.color_space(ColorSpace::Oklab)),
        )
    }

    /// What's scrolled under the toolbar fading out along the page's top: into the color there.
    pub fn under_toolbar(&self) -> Div {
        ui::toolbar_fade(self.at(ui::TOOLBAR_HEIGHT))
    }

    /// The window's color `y` down it.
    fn at(&self, y: f32) -> Hsla {
        match self.top {
            Some(top) => top.blend(self.page.opacity((y / REACH).min(1.))),
            None => self.page,
        }
    }

    /// `theme` for what's on the toolbar: under the mouse, a button there is a darker shade of
    /// the fade (the theme's own would be a patch of the page's color).
    pub fn on_toolbar(&self, mut theme: Theme) -> Theme {
        if self.top.is_some() {
            theme.toolbar_hover = theme.text.opacity(0.08);
        }
        theme
    }
}

#[cfg(test)]
#[allow(clippy::disallowed_methods)] // Instant::now: a time to start the tests' clocks from.
mod tests {
    use super::*;

    #[test]
    fn it_turns_from_the_pages_color_to_its_own_and_is_the_pages_again_at_its_end() {
        let theme = Theme::light(crate::theme::ThemeMode::Light);
        let now = Instant::now();
        let mut fade = SenderFade::default();
        assert_eq!(fade.top(&theme, now), theme.background);
        fade.notice = Some(SenderNotice::NewSender);
        let purple = theme.sender_notice(SenderNotice::NewSender).fade;
        assert_eq!(fade.top(&theme, now), purple);
        fade.from = Some((theme.background, now));
        let close = |a: Hsla, b: Hsla| (a.l - b.l).abs() < 0.002;
        assert!(close(fade.top(&theme, now), theme.background));
        assert!(close(fade.top(&theme, now + TURNS), purple));
        let shown = Fade {
            top: Some(purple),
            page: theme.background,
        };
        assert!(close(shown.at(0.), purple));
        assert!(close(shown.at(REACH), theme.background));
        assert!(close(shown.at(2. * REACH), theme.background));
    }
}
