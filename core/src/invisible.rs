//! Characters that show as nothing, or turn the text around them the other way: in a name, an
//! address or a file's name they only hide what it is (`gro.knab` read as `bank.org`), and in a
//! newsletter's text they pad its preview line. One table of them, for all three.

/// Zero-width and other characters that take no room: what pads a preview line.
pub(crate) fn is_padding(c: char) -> bool {
    matches!(
        c,
        '\u{ad}' | '\u{34f}' | '\u{200b}' | '\u{2060}' | '\u{feff}'
    )
}

/// Characters no name needs: padding, the marks and controls for text's direction, Hangul's
/// fillers, and what's for programs alone (invisible operators, annotations). Not the joiners,
/// nor what picks how the character before it is drawn (`shows`).
fn is_invisible(c: char) -> bool {
    is_padding(c)
        || matches!(c, '\u{61c}' | '\u{115f}' | '\u{1160}' | '\u{180e}' | '\u{200e}' | '\u{200f}'
            | '\u{202a}'..='\u{202e}' | '\u{2061}'..='\u{2064}' | '\u{2066}'..='\u{206f}'
            | '\u{3164}' | '\u{ffa0}' | '\u{fff9}'..='\u{fffb}')
}

/// The zero-width joiner and non-joiner: nothing in an address, but part of a name in Persian or
/// Hindi, and of an emoji (`👩‍💻`).
fn is_joiner(c: char) -> bool {
    matches!(c, '\u{200c}' | '\u{200d}')
}

/// Picks how the character before it is drawn: as an emoji, or a Japanese name's variant.
fn is_selector(c: char) -> bool {
    matches!(c, '\u{fe00}'..='\u{fe0f}' | '\u{e0100}'..='\u{e01ef}')
}

/// Spells a region's flag after a black one (England's).
fn is_tag(c: char) -> bool {
    matches!(c, '\u{e0000}'..='\u{e007f}')
}

/// Whether a joiner after `c` joins emoji.
pub(crate) fn is_pictographic(c: char) -> bool {
    matches!(c, '\u{1f000}'..='\u{1faff}' | '\u{2600}'..='\u{27bf}' | '\u{fe0f}')
}

/// Whether anything in `text` can't be seen, for what has no use for any of it: an address.
pub(crate) fn hides_something(text: &str) -> bool {
    text.chars()
        .any(|c| c.is_control() || is_invisible(c) || is_joiner(c) || is_selector(c) || is_tag(c))
}

/// Each character of `text`, a name, and whether it's of any use in it: what's invisible is where
/// it's part of an emoji or of a letter, and nowhere else.
pub(crate) fn shows(text: &str) -> impl Iterator<Item = (char, bool)> {
    let mut chars = text.chars().peekable();
    let mut previous = ' ';
    // In a flag that's spelled out.
    let mut flag = false;
    std::iter::from_fn(move || {
        let c = chars.next()?;
        flag = c == '\u{1f3f4}' || (flag && is_tag(c));
        let shows = if is_selector(c) {
            // Not one after another, which would hide any number of them.
            let ideograph = matches!(previous, '\u{2e80}'..='\u{9fff}' | '\u{20000}'..='\u{3ffff}');
            let symbol = !previous.is_alphanumeric()
                && !previous.is_whitespace()
                && !is_joiner(previous)
                && !is_selector(previous);
            // The last is a key's cap, `1️⃣`.
            ideograph || symbol || chars.peek() == Some(&'\u{20e3}')
        } else if is_tag(c) {
            flag
        } else {
            !is_invisible(c) && !c.is_control()
        };
        if shows {
            previous = c;
        }
        Some((c, shows))
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_name_keeps_what_its_emoji_and_letters_are_made_of() {
        let shown = |name: &str| -> String {
            shows(name)
                .filter(|(_, shows)| *shows)
                .map(|(c, _)| c)
                .collect()
        };
        for name in [
            "Jana Nováková",
            "Jana ❤\u{fe0f}",
            "👩\u{200d}💻 Zoja",
            "Tím 1\u{fe0f}\u{20e3}",
            "🏴\u{e0067}\u{e0062}\u{e0065}\u{e006e}\u{e0067}\u{e007f} Eva",
            // Persian, and a Japanese name with its own form of a character.
            "علی\u{200c}رضا",
            "葛\u{e0100}城",
        ] {
            assert_eq!(shown(name), name);
        }
        assert_eq!(shown("Ja\u{fe0f}na"), "Jana");
        assert_eq!(shown("❤\u{fe0f}\u{fe0f}\u{fe01}"), "❤\u{fe0f}");
        assert_eq!(shown("Eva\u{e0041}\u{e0042}"), "Eva");
        for hidden in [
            '\u{ad}',
            '\u{34f}',
            '\u{61c}',
            '\u{115f}',
            '\u{1160}',
            '\u{180e}',
            '\u{200b}',
            '\u{200e}',
            '\u{202e}',
            '\u{2060}',
            '\u{2061}',
            '\u{2064}',
            '\u{2066}',
            '\u{206a}',
            '\u{206f}',
            '\u{3164}',
            '\u{fe00}',
            '\u{feff}',
            '\u{ffa0}',
            '\u{fff9}',
            '\u{fffb}',
            '\u{e0001}',
            '\u{e007f}',
            '\u{e0100}',
            '\0',
            '\u{7f}',
        ] {
            assert_eq!(shown(&format!("Ja{hidden}na")), "Jana", "{hidden:?}");
            assert!(hides_something(&format!("ja{hidden}na@example.sk")));
        }
    }
}
