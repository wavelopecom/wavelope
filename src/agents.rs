//! The AI agents on this Mac (`wavelope_core::agents`) in the app: looked for in the background as
//! it starts, each a contact in Contacts' Agents once it's found, and asked what I send them, one
//! thread a question. The answer comes in as mail does (`MailEvent::Changed`); till then what's
//! under the message sent says who it waits for, and for how long (`email_view/waiting.rs`). What
//! was asked as the app quit is asked again as it starts.
//!
//! They're told by the colors of the rainbow: the outline of their pill in To, Cc and Bcc
//! (`outline`), and of the "AI" after their name beside what they wrote and in a memo (`badge`);
//! and their name itself in Contacts and where they're waited for (`name`).

use std::collections::HashMap;
use std::path::PathBuf;
use std::time::Instant;

use gpui::{
    App, Bounds, Div, FontWeight, Global, HighlightStyle, Hsla, PathBuilder, Pixels, SharedString,
    StyledText, Subscription, Window, canvas, div, fill, linear_color_stop, linear_gradient, point,
    prelude::*, px, size,
};

use crate::LogErr;
use crate::mail::{self, MailEvent};
use crate::store::{EmailId, StoreContext as _};
use crate::theme::{Theme, ui_px};
pub use wavelope_core::agents::AgentKind;
use wavelope_core::agents::{self as core, Agent};

/// What an agent is, where anyone else's address is.
pub const WHAT: &str = "AI agent on this Mac";

/// The app's agents: a gpui global.
struct Agents {
    /// Those found on this Mac. None: they're still being looked for, and nothing's asked yet.
    found: Option<Vec<Agent>>,
    /// What they're being asked, and since when.
    asking: HashMap<(EmailId, AgentKind), Instant>,
    /// Asks them what's sent.
    _mail: Subscription,
}

impl Global for Agents {}

/// The one folder the agents are looked for in (`--agents`): the VM's tests', with a `claude` and
/// a `codex` of its own.
struct OnlyIn(PathBuf);

impl Global for OnlyIn {}

pub fn look_only_in(folder: PathBuf, cx: &mut App) {
    cx.set_global(OnlyIn(folder));
}

/// Looks for the agents. Off screen, where nothing is run, the tests say which there are
/// (`found`).
pub fn start(cx: &mut App) {
    let only = cx.try_global::<OnlyIn>().map(|only| only.0.clone());
    let mail = mail::mail(cx);
    let asks = cx.subscribe(&mail, |_, event: &MailEvent, cx| {
        if matches!(event, MailEvent::Sent { .. }) {
            ask_waiting(cx);
        }
    });
    cx.set_global(Agents {
        found: None,
        asking: HashMap::new(),
        _mail: asks,
    });
    if crate::off_screen() {
        return;
    }
    let looked = cx.background_spawn(async move { core::detect(only.as_deref()) });
    cx.spawn(async move |cx| {
        let agents = looked.await;
        let kinds: Vec<AgentKind> = agents.iter().map(|agent| agent.kind).collect();
        cx.update(|cx| found(&kinds, agents, cx));
    })
    .detach();
}

/// The agents on this Mac are `kinds`, run as `agents`: they're contacts, and asked what waits
/// for them. `found agents claude, codex`, or `found no agents`.
pub fn found(kinds: &[AgentKind], agents: Vec<Agent>, cx: &mut App) {
    let codes: Vec<&str> = kinds.iter().map(|kind| kind.code()).collect();
    match codes.is_empty() {
        true => log::info!("found no agents"),
        false => log::info!("found agents {}", codes.join(", ")),
    }
    let changed = cx.store().set_agents(kinds).log_err("add the agents");
    cx.global_mut::<Agents>().found = Some(agents);
    if changed == Some(true) {
        mail::changed_on_server(cx);
    }
    ask_waiting(cx);
}

/// Asks what isn't answered nor being asked yet: `asking claude about email N`.
fn ask_waiting(cx: &mut App) {
    if cx.global::<Agents>().found.is_none() {
        return;
    }
    let questions = (cx.store().agent_questions())
        .log_err("read what the agents are asked")
        .unwrap_or_default();
    for question in questions {
        let (id, kind) = (question.email, question.agent);
        let now = crate::now(cx);
        let agents = cx.global_mut::<Agents>();
        if agents.asking.contains_key(&(id, kind)) {
            continue;
        }
        agents.asking.insert((id, kind), now);
        let agent = (agents.found.iter().flatten())
            .find(|agent| agent.kind == kind)
            .cloned();
        log::info!("asking {} about email {id}", kind.code());
        if crate::off_screen() {
            continue;
        }
        let Some(agent) = agent else {
            let gone = format!("{} isn't on this Mac.", kind.name());
            answered(id, kind, Err(gone), cx);
            continue;
        };
        let asked = match cx.store().agent_question(id, kind) {
            Ok(Some(asked)) => asked,
            Ok(None) => {
                cx.global_mut::<Agents>().asking.remove(&(id, kind));
                continue;
            }
            Err(error) => {
                log::error!("failed to put a question to an agent: {error:#}");
                let why = format!("{} couldn't be asked.", kind.name());
                answered(id, kind, Err(why), cx);
                continue;
            }
        };
        // It takes as long as it takes: a thread of its own, not one of the app's few.
        let (tell, told) = async_channel::bounded(1);
        std::thread::spawn(move || {
            let answer = agent.ask(&asked).map_err(|error| format!("{error:#}"));
            tell.send_blocking(answer).ok();
        });
        cx.spawn(async move |cx| {
            let answer = (told.recv().await)
                .unwrap_or_else(|_| Err(format!("{} couldn't be asked.", kind.name())));
            // Stopped as the app quits: it didn't refuse, and is asked again at the next launch.
            if core::stopped() {
                return;
            }
            cx.update(|cx| answered(id, kind, answer, cx));
        })
        .detach();
    }
}

/// `kind` answered message `id`, in HTML, or didn't, and why: `claude answered email N with email
/// M`, or `claude didn't answer email N`.
pub fn answered(id: EmailId, kind: AgentKind, answer: Result<String, String>, cx: &mut App) {
    cx.global_mut::<Agents>().asking.remove(&(id, kind));
    let store = cx.store();
    let code = kind.code();
    let done = match answer {
        Ok(html) => (store.agent_answered(id, kind, &html, chrono::Utc::now())).map(|answer| {
            if let Some(answer) = answer {
                log::info!("{code} answered email {id} with email {answer}");
            }
        }),
        Err(why) => {
            // Not why: it may have said what it was asked.
            log::warn!("{code} didn't answer email {id}");
            store.agent_failed(id, kind, &why)
        }
    };
    if let Err(error) = done {
        log::error!("failed to keep an agent's answer: {error:#}");
        let why = format!("{}'s answer couldn't be kept.", kind.name());
        (cx.store().agent_failed(id, kind, &why)).log_err("say so");
    }
    mail::changed_on_server(cx);
}

/// Asks `kind` about message `id` again, after it failed.
pub fn try_again(id: EmailId, kind: AgentKind, cx: &mut App) {
    (cx.store().ask_agent_again(id, kind)).log_err("ask an agent again");
    ask_waiting(cx);
    mail::changed_on_server(cx);
}

/// Since when `kind` has been asked about message `id`. None: it isn't being asked yet.
pub fn asked_at(id: EmailId, kind: AgentKind, cx: &App) -> Option<Instant> {
    (cx.try_global::<Agents>()?.asking.get(&(id, kind))).copied()
}

/// An agent's name, each letter in the next of the rainbow's colors.
pub fn name(name: impl Into<SharedString>, theme: &Theme) -> StyledText {
    let name = name.into();
    let letters = name.chars().count();
    let colors: Vec<_> = (name.char_indices().enumerate())
        .map(|(index, (at, letter))| {
            let color = theme.rainbow(index, letters);
            (at..at + letter.len_utf8(), HighlightStyle::color(color))
        })
        .collect();
    StyledText::new(name).with_highlights(colors)
}

/// The rainbow outline's line, and how many pieces its top and bottom are in: gpui's gradients go
/// from one color to another, and the rainbow has more.
const LINE: f32 = 1.5;
const PIECES: usize = 6;
/// The badge's corners.
const BADGE_RADIUS: f32 = 5.;

/// "AI", in a small rounded outline in the rainbow's colors, from its left end to its right.
pub fn badge(theme: &Theme) -> Div {
    div()
        .relative()
        .flex_none()
        .px(px(6.))
        .py(px(2.))
        .text_size(ui_px(11.))
        .line_height(ui_px(14.))
        .font_weight(FontWeight::BOLD)
        .text_color(theme.heading)
        .child("AI")
        .child(outline(BADGE_RADIUS, theme).top_0().left_0().size_full())
}

/// An outline in the rainbow's colors, its corners `radius` round (or as round as it's tall): the
/// caller puts it over what it's around.
pub fn outline(radius: f32, theme: &Theme) -> impl Styled + IntoElement + use<> {
    let colors: Vec<Hsla> = (0..=PIECES)
        .map(|at| theme.rainbow(at, PIECES + 1))
        .collect();
    canvas(
        |_, _, _| {},
        move |bounds, _, window, _| paint_outline(bounds, px(radius), &colors, window),
    )
    .absolute()
}

/// The outline, just inside `bounds`: an end with its two corners on each side, and between them
/// the pieces of its top and bottom, each going from one of `colors` to the next.
fn paint_outline(bounds: Bounds<Pixels>, radius: Pixels, colors: &[Hsla], window: &mut Window) {
    let line = px(LINE);
    let radius = radius.min((bounds.size.height - line) / 2.);
    let (left, right) = (bounds.left() + line / 2., bounds.right() - line / 2.);
    let (top, bottom) = (bounds.top() + line / 2., bounds.bottom() - line / 2.);
    let (from, to) = (left + radius, right - radius);
    let piece = (to - from) / PIECES as f32;
    for (at, &[first, second]) in colors.array_windows().enumerate() {
        let gradient = linear_gradient(
            90.,
            linear_color_stop(first, 0.),
            linear_color_stop(second, 1.),
        );
        for y in [bounds.top(), bounds.bottom() - line] {
            let origin = point(from + piece * at as f32, y);
            window.paint_quad(fill(Bounds::new(origin, size(piece, line)), gradient));
        }
    }
    // The ends over the pieces' own, a hair further in: no seam where they meet.
    let hair = px(0.5);
    let radii = point(radius, radius);
    for (side, corner, inner, sweep, color) in [
        (left, from, from + hair, false, colors[0]),
        (right, to, to - hair, true, colors[colors.len() - 1]),
    ] {
        let mut end = PathBuilder::stroke(line);
        end.move_to(point(inner, top));
        end.line_to(point(corner, top));
        end.arc_to(radii, px(0.), false, sweep, point(side, top + radius));
        end.line_to(point(side, bottom - radius));
        end.arc_to(radii, px(0.), false, sweep, point(corner, bottom));
        end.line_to(point(inner, bottom));
        if let Ok(end) = end.build() {
            window.paint_path(end, color);
        }
    }
}
