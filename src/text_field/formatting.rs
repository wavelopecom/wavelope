//! Rich text's formats: styles, headings, lists and quotes, from their keys and a toolbar's
//! buttons.

use std::ops::Range;

use gpui::{Context, Window};

use super::{
    Indent, Outdent, TextField, TextFieldEvent, ToggleBold, ToggleCode, ToggleItalic,
    ToggleStrikethrough,
};
use crate::rich::{self, Kind, Paragraph, Rich};

impl TextField {
    /// Changes how the text looks, not what it says: a step of its own to undo.
    pub(super) fn restyle(&mut self, cx: &mut Context<Self>, change: impl FnOnce(&mut Rich)) {
        self.start_undo_step();
        change(&mut self.content);
        self.revision += 1;
        cx.emit(TextFieldEvent::Changed);
        cx.notify();
    }

    /// The paragraph at `offset` a little less formatted (`Rich::unformat`). Returns whether
    /// there was something to take off.
    pub(super) fn unformat_paragraph(
        &mut self,
        offset: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let line = self.content.line_at(offset);
        if self.content.paragraphs[line] == Paragraph::default() {
            return false;
        }
        self.change_paragraphs(window, cx, |rich| rich.unformat(line));
        true
    }

    /// Changes paragraphs' kinds or quotes (an edit ⌘Z undoes), which moves the text.
    fn change_paragraphs(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
        change: impl FnOnce(&mut Rich),
    ) {
        self.restyle(cx, change);
        window.notify_text_input_changed(&self.focus_handle);
    }

    /// The paragraphs the selection is in.
    fn selected_lines(&self) -> Range<usize> {
        let selected = &self.selected_range;
        self.content.line_at(selected.start)..self.content.line_at(selected.end) + 1
    }

    /// ⌘B, ⌘I, ⌘⇧X, ⌘E: the selection (or what's typed next) bold, italic, struck through or
    /// monospaced, or not any more.
    fn toggle_style(&mut self, style: rich::Style, cx: &mut Context<Self>) {
        if !self.rich || self.read_only {
            cx.propagate();
            return;
        }
        let range = self.selected_range.clone();
        if range.is_empty() {
            let mut styles = self
                .typing_styles
                .clone()
                .unwrap_or_else(|| self.content.typing_styles(range.start));
            match styles.iter().position(|other| *other == style) {
                Some(at) => {
                    styles.remove(at);
                }
                None => styles.push(style),
            }
            self.typing_styles = Some(styles);
            cx.notify();
            return;
        }
        self.restyle(cx, |rich| rich.toggle_style(range, style));
    }

    pub(super) fn toggle_bold(&mut self, _: &ToggleBold, _: &mut Window, cx: &mut Context<Self>) {
        self.toggle_style(rich::Style::Bold, cx);
    }

    pub(super) fn toggle_italic(
        &mut self,
        _: &ToggleItalic,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.toggle_style(rich::Style::Italic, cx);
    }

    pub(super) fn toggle_strikethrough(
        &mut self,
        _: &ToggleStrikethrough,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.toggle_style(rich::Style::Strike, cx);
    }

    pub(super) fn toggle_code(&mut self, _: &ToggleCode, _: &mut Window, cx: &mut Context<Self>) {
        self.toggle_style(rich::Style::Mono, cx);
    }

    /// Formats the selection (or the paragraphs it's in) as `format`'s key does: a rich text
    /// field's keys, and a toolbar's buttons for the field (which keep the keyboard in it).
    pub fn apply(&mut self, format: Format, window: &mut Window, cx: &mut Context<Self>) {
        if !self.rich || self.read_only {
            return;
        }
        crate::debug_log(format_args!("format: {format:?}"));
        let lines = self.selected_lines();
        match format {
            Format::Bold => self.toggle_style(rich::Style::Bold, cx),
            Format::Italic => self.toggle_style(rich::Style::Italic, cx),
            Format::Strike => self.toggle_style(rich::Style::Strike, cx),
            Format::Mono => self.toggle_style(rich::Style::Mono, cx),
            Format::Link => self.open_link_popup(true, window, cx),
            Format::Heading(level) => {
                let kind = match level {
                    0 => Kind::Text,
                    level => Kind::Heading(level),
                };
                self.change_paragraphs(window, cx, |rich| rich.toggle_kind(lines, &kind));
            }
            Format::List { numbered } => {
                let kind = Kind::item(numbered);
                self.change_paragraphs(window, cx, |rich| rich.toggle_kind(lines, &kind));
            }
            Format::Quote => {
                self.change_paragraphs(window, cx, |rich| rich.toggle_quote(lines));
            }
            Format::Plain => self.plain(cx),
        }
    }

    /// What the selection has on (`Formats`).
    pub fn formats(&self) -> Formats {
        if !self.rich {
            return Formats::default();
        }
        let rich = &self.content;
        let range = self.selected_range.clone();
        let styles = if range.is_empty() {
            self.typing_styles
                .clone()
                .unwrap_or_else(|| rich.typing_styles(range.start))
        } else {
            [
                rich::Style::Bold,
                rich::Style::Italic,
                rich::Style::Strike,
                rich::Style::Mono,
            ]
            .into_iter()
            .filter(|style| rich.has_style(range.clone(), style))
            .collect()
        };
        let link = if range.is_empty() {
            self.link_around(range.start).is_some()
        } else {
            self.content.spans.iter().any(|span| {
                matches!(span.style, rich::Style::Link(_))
                    && span.range.start < range.end
                    && range.start < span.range.end
            })
        };
        let lines = self.selected_lines();
        let paragraphs = &rich.paragraphs[lines];
        let all = |kind: &dyn Fn(&Kind) -> bool| {
            !paragraphs.is_empty() && paragraphs.iter().all(|paragraph| kind(&paragraph.kind))
        };
        let heading = (1..=3)
            .find(|level| all(&|kind| *kind == Kind::Heading(*level)))
            .unwrap_or(0);
        let list = [true, false].into_iter().find(|numbered| {
            all(&|kind| matches!(kind, Kind::Item { numbered: n, .. } if n == numbered))
        });
        Formats {
            bold: styles.contains(&rich::Style::Bold),
            italic: styles.contains(&rich::Style::Italic),
            strike: styles.contains(&rich::Style::Strike),
            mono: styles.contains(&rich::Style::Mono),
            link,
            heading,
            list,
            quote: !paragraphs.is_empty() && paragraphs.iter().all(|p| p.quote > 0),
        }
    }

    /// ⌘\: the selection's bold, italic, struck through, monospaced and links taken off; with
    /// nothing selected, what's typed next is plain.
    pub(super) fn plain(&mut self, cx: &mut Context<Self>) {
        let range = self.selected_range.clone();
        if range.is_empty() {
            self.typing_styles = Some(Vec::new());
            cx.notify();
            return;
        }
        let mut plain = self.content.clone();
        plain.unstyle(range.clone());
        if plain.spans == self.content.spans {
            return;
        }
        self.restyle(cx, |rich| rich.unstyle(range));
    }

    /// Tab and ⇧Tab in a list's items: a level deeper or shallower. Anywhere else, the key goes
    /// on (to the next field).
    pub(super) fn indent(&mut self, _: &Indent, window: &mut Window, cx: &mut Context<Self>) {
        self.change_depth(true, window, cx);
    }

    pub(super) fn outdent(&mut self, _: &Outdent, window: &mut Window, cx: &mut Context<Self>) {
        self.change_depth(false, window, cx);
    }

    fn change_depth(&mut self, deeper: bool, window: &mut Window, cx: &mut Context<Self>) {
        let lines = self.selected_lines();
        let in_list = self.rich
            && !self.read_only
            && self.spelling_menu_word().is_none()
            && (self.content.paragraphs[lines.clone()].iter())
                .all(|paragraph| matches!(paragraph.kind, Kind::Item { .. }));
        if !in_list {
            cx.propagate();
            return;
        }
        self.change_paragraphs(window, cx, |rich| rich.indent(lines, deeper));
    }
}

/// What a rich text field's formatting does, from its keys or from a toolbar's buttons
/// (`TextField::apply`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Format {
    /// ⌘B, ⌘I, ⌘⇧X, ⌘E: the selection (or what's typed next) so, or not any more.
    Bold,
    Italic,
    Strike,
    Mono,
    /// ⌘K: the selection a link to the URL copied, or the link taken off.
    Link,
    /// ⌘⌥1–3 a heading (again: text), and ⌘⌥0 a paragraph of text.
    Heading(u8),
    /// ⌘⇧7 numbered, ⌘⇧8 bulleted (again: text).
    List {
        numbered: bool,
    },
    /// ⌘⇧9: a quote, or out of one.
    Quote,
    /// ⌘\: bold, italic, struck through, monospaced and links taken off the selection (or off
    /// what's typed next). A heading, a list or a quote stays.
    Plain,
}

/// What the selection has on, for a toolbar's buttons (`TextField::formats`): a style while all
/// of it has it (or, with nothing selected, while what's typed next will), a paragraph's kind or
/// a quote while every paragraph it's in is so. Each is what its key would take off again.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Formats {
    pub bold: bool,
    pub italic: bool,
    pub strike: bool,
    pub mono: bool,
    pub link: bool,
    /// 1–3: every paragraph that heading; 0 otherwise.
    pub heading: u8,
    /// Every paragraph an item of a numbered list (`Some(true)`), or of a bulleted one.
    pub list: Option<bool>,
    pub quote: bool,
}

impl Formats {
    pub fn has(&self, format: Format) -> bool {
        match format {
            Format::Bold => self.bold,
            Format::Italic => self.italic,
            Format::Strike => self.strike,
            Format::Mono => self.mono,
            Format::Link => self.link,
            Format::Heading(level) => self.heading == level,
            Format::List { numbered } => self.list == Some(numbered),
            Format::Quote => self.quote,
            Format::Plain => false,
        }
    }
}
