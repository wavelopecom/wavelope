//! The host a link opens, said after it where its text says another (`domains::misleads`).

use std::ops::Range;

use super::{Rich, Style};
use crate::domains;

impl Rich {
    /// Puts the host each link opens after it where its text says another, as ` (host)`, not part
    /// of the link: `www.bank.example (elsewhere.example)`. An image's alt text is a link's text
    /// too where chips show it (`chips`), not where the image is drawn. Returns where they are.
    pub(crate) fn say_hosts(&mut self, chips: bool) -> Vec<Range<usize>> {
        let mut images = (self.spans.iter())
            .filter(|span| matches!(span.style, Style::Image(_)))
            .map(|span| &span.range)
            .peekable();
        let mut edits: Vec<(Range<usize>, String)> = Vec::new();
        for span in &self.spans {
            let Style::Link(url) = &span.style else {
                continue;
            };
            let text = &self.text[span.range.clone()];
            // In order, both.
            while images
                .next_if(|image| image.end <= span.range.start)
                .is_some()
            {}
            let drawn = !chips
                && images
                    .peek()
                    .is_some_and(|image| image.start < span.range.end);
            if drawn {
                continue;
            }
            if let Some(host) = domains::misleads(text, url) {
                let end = span.range.start + text.trim_end().len();
                edits.push((end..end, format!(" ({host})")));
            }
        }
        // Links are in order of where they start; none is in another.
        edits.dedup_by_key(|(at, _)| at.start);
        self.splice(&edits);
        let mut before = 0;
        (edits.iter())
            .map(|(at, said)| {
                // Past the space.
                let start = at.start + before + 1;
                before += said.len();
                start..at.start + before
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::super::{TextFormat, from_html, from_text};
    use super::*;

    fn said(rich: &mut Rich) -> Vec<String> {
        let hosts = rich.say_hosts(true);
        (hosts.into_iter())
            .map(|range| rich.text[range].to_string())
            .collect()
    }

    fn links(rich: &Rich) -> Vec<&str> {
        (rich.spans.iter())
            .filter(|span| matches!(span.style, Style::Link(_)))
            .map(|span| &rich.text[span.range.clone()])
            .collect()
    }

    #[test]
    fn a_plain_text_link_that_says_another_address_has_its_own_after_it() {
        let text = "Log in at www.bank.example <https://elsewhere.example/a>, today.\n\
                    Or read https://news.example/today today: Help <https://help.example/>.";
        let mut rich = from_text(text, TextFormat::default());
        assert_eq!(said(&mut rich), ["(elsewhere.example)"]);
        assert_eq!(
            rich.text,
            "Log in at www.bank.example (elsewhere.example), today.\n\
             Or read https://news.example/today today: Help."
        );
        // Not in the link.
        assert_eq!(
            links(&rich),
            [
                "Log in at www.bank.example",
                "https://news.example/today",
                "Help"
            ]
        );
    }

    #[test]
    fn an_html_link_does_too_each_of_them() {
        let html = r#"<p><b>See <a href="https://a.example/">bank.example</a></b> and
            <a href="https://b.example/">shop.example </a>now, or
            <a href="https://www.shop.example/">shop.example</a>.</p>
            <table><tr><td><a href="https://c.example/">x.example</a></td><td>2</td></tr></table>"#;
        let mut rich = from_html(html);
        assert_eq!(
            said(&mut rich),
            ["(a.example)", "(b.example)", "(c.example)"]
        );
        assert!(rich.text.starts_with(
            "See bank.example (a.example) and shop.example (b.example) now, or shop.example."
        ));
        assert_eq!(rich.paragraphs.len(), rich.lines().count());
    }

    #[test]
    fn an_images_alt_text_says_one_only_as_a_chip() {
        let html = r#"<p><a href="https://a.example/"><img src="https://a.example/1.png"
            alt="www.bank.example"></a></p>"#;
        let mut rich = from_html(html);
        assert!(rich.clone().say_hosts(false).is_empty());
        assert_eq!(said(&mut rich), ["(a.example)"]);
    }
}
