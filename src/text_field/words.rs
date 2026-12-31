//! Words: misspelled ones, and the diacritics put on one as it's finished.

use std::ops::Range;

use gpui::{App, Context, Window};

use super::TextField;
use super::editing::EditKind;
use crate::rich;
use crate::spelling::{self, Language, Spelling, word_finished_at, words_to_check};

impl TextField {
    /// The word that a space, a punctuation mark or Return typed at `end` finishes, and where it
    /// is: what `add_diacritics` is given once that's typed.
    pub(super) fn word_finished_at(&self, end: usize) -> Option<(String, Range<usize>)> {
        let range = word_finished_at(&self.content.text, end)?;
        Some((self.content.text[range.clone()].to_string(), range))
    }

    /// Tab, ⇧Tab or Return leaving the field (compose's `next_field`): the word being typed at
    /// the cursor is finished, as a space would finish it, and gets its diacritics. Only a word
    /// just typed (not one the cursor is merely at the end of), and only up to the cursor.
    pub fn finish_word(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let cursor = self.cursor_offset();
        if !self.selected_range.is_empty()
            || self.typing_offset != Some(cursor)
            || self.content.text[cursor..]
                .chars()
                .next()
                .is_some_and(char::is_alphanumeric)
        {
            return;
        }
        if let Some(word) = self.word_finished_at(cursor) {
            self.add_diacritics(word, window, cx);
        }
    }

    /// Puts the diacritics on `word`, just finished, if they're on (Settings), the word is still
    /// where it was and misspelled (learned and ignored words aren't), it isn't monospaced or a
    /// link, and it's clearly one word but for them (see `Spelling::diacritics_fix`). That's a
    /// step of its own to undo: ⌘Z takes them off again, and leaves the space, punctuation mark
    /// or Return that finished the word.
    pub(super) fn add_diacritics(
        &mut self,
        (word, range): (String, Range<usize>),
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        // Autoformatting (`- ` starting a list) may have changed the text before the cursor.
        if !self.spellcheck
            || self.read_only
            || !spelling::adds_diacritics(cx)
            || self.content.text.get(range.clone()) != Some(word.as_str())
            || self.content.spans.iter().any(|span| {
                matches!(span.style, rich::Style::Mono | rich::Style::Link(_))
                    && span.range.start < range.end
                    && range.start < span.range.end
            })
        {
            return;
        }
        let Some(fixed) = cx
            .try_global::<Spelling>()
            .and_then(|spelling| spelling.diacritics_fix(self.language, &word))
        else {
            return;
        };
        crate::debug_log(format_args!("added diacritics: {word} → {fixed}"));
        let (selection, reversed) = (self.selected_range.clone(), self.selection_reversed);
        let typing_styles = self.typing_styles.take();
        self.replace_word(range.clone(), &fixed, window, cx);
        self.typing_styles = typing_styles;
        let shift = |offset: usize| {
            if offset >= range.end {
                offset - range.len() + fixed.len()
            } else {
                offset
            }
        };
        self.selected_range = shift(selection.start)..shift(selection.end);
        self.selection_reversed = reversed;
        window.notify_text_selection_changed(&self.focus_handle);
    }

    /// Puts `text` in place of the word at `range`, as it looks: with the styles over all of it
    /// (bold, say, and a link), not those of what's before it, which is what's typed there.
    pub(super) fn replace_word(
        &mut self,
        range: Range<usize>,
        text: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let over =
            |span: &&rich::Span| span.range.start <= range.start && range.end <= span.range.end;
        let styles = (self.content.spans.iter().filter(over)).map(|span| span.style.clone());
        self.typing_styles = Some(styles.collect());
        self.edit(range, text, EditKind::Other, window, cx);
        self.typing_styles = None;
    }

    /// Re-checks the text if anything it depends on changed. Runs right after every edit (so the
    /// ranges never go stale) and on render (dictionaries loaded, a word was learned elsewhere).
    pub(super) fn refresh_spelling(&mut self, cx: &mut Context<Self>) {
        if !self.spellcheck {
            return;
        }
        let Some(spelling) = cx.try_global::<Spelling>() else {
            return;
        };
        let key = SpellKey {
            content_version: self.content_version,
            language: self.language,
            spelling_generation: spelling.generation(),
            typing_offset: self.typing_offset,
        };
        if self.spell_key.as_ref() == Some(&key) {
            return;
        }
        // Looked up in another language, or before a word was learned: not to go by.
        let same_words = self.spell_key.as_ref().is_some_and(|before| {
            before.language == key.language && before.spelling_generation == key.spelling_generation
        });
        if !same_words {
            self.checked_words.clear();
        }
        let being_typed = (self.typing_offset).filter(|_| self.selected_range.is_empty());
        let mut misspelled = words_to_check(&self.content.text);
        misspelled.retain(|range| {
            if Some(range.end) == being_typed {
                return false;
            }
            let word = &self.content.text[range.clone()];
            let correct = self.checked_words.get(word).copied().unwrap_or_else(|| {
                let correct = spelling.is_correct(self.language, word);
                self.checked_words.insert(word.to_string(), correct);
                correct
            });
            !correct
        });
        self.misspelled = misspelled;
        self.spell_key = Some(key);
    }

    /// Every misspelled word, including the one being typed: what ⌘S goes through.
    pub fn misspellings(&self, cx: &App) -> Vec<Range<usize>> {
        let Some(spelling) = cx.try_global::<Spelling>().filter(|_| self.spellcheck) else {
            return Vec::new();
        };
        let mut words = words_to_check(&self.content.text);
        words
            .retain(|range| !spelling.is_correct(self.language, &self.content.text[range.clone()]));
        words
    }
}

#[derive(Clone, PartialEq)]
pub(super) struct SpellKey {
    pub(super) content_version: usize,
    pub(super) language: Language,
    spelling_generation: usize,
    pub(super) typing_offset: Option<usize>,
}
