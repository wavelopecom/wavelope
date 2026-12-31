//! A message's HTML parsed as a browser does, within bounds: HTML's rules let a few kilobytes ask
//! for any amount of memory or time. Formatting left open is opened again in every paragraph, each
//! of a tag's attributes is compared with those before it, and each tag with all that's open. Mail
//! is parsed as it comes in, from anyone, so there's a limit to each. No ordinary message gets
//! near any of them.

use std::cell::Cell;

use ego_tree::NodeId;
use html5ever::TokenizerResult;
use html5ever::tendril::StrTendril;
use html5ever::tokenizer::{
    BufferQueue, CharacterTokens, EOFToken, NullCharacterToken, ParseError, StartTag, Tag,
    TagToken, Token, TokenSink, TokenSinkResult, Tokenizer,
};
use html5ever::tree_builder::{Tracer, TreeBuilder, TreeSink};
use scraper::node::Element;
use scraper::{Html, HtmlTreeSink, Node};

/// The most nodes in a message's tree, four attributes counted as one: some 3 MB of dense HTML.
const MOST_NODES: usize = 500_000;
/// The most elements open at once, and formatting to be opened again. A reply in a reply is four
/// or so deeper, so it's far over what a long thread has.
const MOST_OPEN: usize = 1_000;
/// The most steps taken through what's open, some nanoseconds each: a megabyte of a newsletter
/// takes four million.
const MOST_STEPS: usize = 60_000_000;
/// The attributes a tag keeps, and has before the rest isn't read: each is compared with all those
/// before it.
const ATTRIBUTES_KEPT: usize = 128;
const MOST_ATTRIBUTES: usize = 2_000;
/// Read this much at a time at the most, and a tag this long has its attributes counted.
const PIECE: usize = 16 * 1024;
const LONG_TAG: usize = 32 * 1024;

/// `html` as a tree, and whether that's all of it: past any of the limits, the rest isn't read.
pub fn parsed(html: &str) -> (Html, bool) {
    let builder = TreeBuilder::new(HtmlTreeSink::new(Html::new_document()), Default::default());
    let tokenizer = Tokenizer::new(Bounded::new(builder), Default::default());
    let bounded = &tokenizer.sink;
    let input = BufferQueue::default();
    let mut read = 0;
    // Where the tag being read starts, or something before it that isn't in one; and how long it
    // is when its attributes are counted next.
    let mut tag = 0;
    let mut counted_at = LONG_TAG;
    for piece in pieces(html) {
        bounded.heard.set(Heard::Nothing);
        input.push_back(StrTendril::from_slice(piece));
        // It stops at a script and an encoding, neither of which means anything here.
        while !matches!(tokenizer.feed(&input), TokenizerResult::Done) {}
        let before = read;
        read += piece.len();
        match bounded.heard.get() {
            Heard::Nothing => {}
            Heard::Text => (tag, counted_at) = (before, LONG_TAG),
            Heard::Markup => (tag, counted_at) = (read, LONG_TAG),
        }
        if read - tag > counted_at {
            counted_at *= 2;
            if attributes(&html[tag..read]) > MOST_ATTRIBUTES {
                bounded.over.set(true);
            }
        }
        if bounded.over.get() {
            break;
        }
    }
    let whole = !bounded.over.get();
    // It adds what a page always has, if it's missing: its `<html>`.
    tokenizer.end();
    (tokenizer.sink.builder.sink.finish(), whole)
}

/// `html` cut before each `<`, after each `>`, and every `PIECE` bytes: what's in a tag is in
/// pieces of its own.
fn pieces(html: &str) -> impl Iterator<Item = &str> {
    let mut rest = html;
    std::iter::from_fn(move || {
        let end = (rest.bytes().take(PIECE).enumerate())
            .find_map(|(at, byte)| match byte {
                b'<' if at > 0 => Some(at),
                b'>' => Some(at + 1),
                _ => None,
            })
            .unwrap_or_else(|| rest.floor_char_boundary(PIECE));
        let (piece, after) = rest.split_at(end);
        rest = after;
        (!piece.is_empty()).then_some(piece)
    })
}

/// How many attributes the first tag in `html` has, up to its end if it's there. In a comment,
/// none.
fn attributes(html: &str) -> usize {
    let separates = |c: char| c.is_ascii_whitespace() || c == '/';
    let Some(tag) = html.find('<').map(|at| &html[at + 1..]) else {
        return 0;
    };
    let tag = tag.trim_prefix('/');
    if !tag.starts_with(|c: char| c.is_ascii_alphabetic()) {
        return 0;
    }
    let mut rest = tag.trim_start_matches(|c| !separates(c) && c != '>');
    let mut count = 0;
    loop {
        rest = rest.trim_start_matches(separates);
        let mut chars = rest.chars();
        // Its first character is of its name, whatever it is.
        if matches!(chars.next(), None | Some('>')) {
            return count;
        }
        count += 1;
        let after = chars.as_str();
        let after = after.trim_start_matches(|c| !separates(c) && !matches!(c, '=' | '>'));
        rest = after.trim_start_matches(|c: char| c.is_ascii_whitespace());
        let Some(value) = rest.strip_prefix('=') else {
            continue;
        };
        let value = value.trim_start_matches(|c: char| c.is_ascii_whitespace());
        rest = match value.chars().next() {
            Some(quote @ ('"' | '\'')) => {
                (value[1..].split_once(quote)).map_or("", |(_, after)| after)
            }
            _ => value.trim_start_matches(|c: char| !c.is_ascii_whitespace() && c != '>'),
        };
    }
}

/// What the last of a piece's tokens was: whether what follows it is outside any tag.
#[derive(Clone, Copy)]
enum Heard {
    Nothing,
    /// Text, maybe with a tag begun after it in the same piece.
    Text,
    /// A tag or a comment, which ends with its piece.
    Markup,
}

/// Builds the tree from what's read, till it's over one of the limits: from there on, only its end.
struct Bounded {
    builder: TreeBuilder<NodeId, HtmlTreeSink>,
    heard: Cell<Heard>,
    over: Cell<bool>,
    /// How many elements are open, and formatting kept to be opened again.
    open: Cell<usize>,
    steps: Cell<usize>,
    /// Nodes seen in the tree, and what they count for with their attributes.
    seen: Cell<usize>,
    size: Cell<usize>,
    /// The attributes of every `<html>` and `<body>`, which are all put on the first.
    merged: Cell<usize>,
}

impl Bounded {
    fn new(builder: TreeBuilder<NodeId, HtmlTreeSink>) -> Self {
        Self {
            builder,
            heard: Cell::new(Heard::Nothing),
            over: Cell::new(false),
            open: Cell::new(0),
            steps: Cell::new(0),
            seen: Cell::new(0),
            size: Cell::new(0),
            merged: Cell::new(0),
        }
    }

    /// The steps reading `tag` takes, at most.
    fn steps_of(&self, tag: &Tag) -> usize {
        let attributes = tag.attrs.len();
        let compared = attributes * attributes / 2;
        match &*tag.name {
            // It's compared with each like it, their attributes copied and put in order; its end
            // goes through what's open eight times.
            name if is_formatting(name) => {
                let kept = self.held(|element| is_formatting(element.name()));
                compared + self.open.get() * 8 + kept * attributes * 32
            }
            "html" | "body" if tag.kind == StartTag => {
                self.merged.update(|merged| merged + attributes);
                compared + self.merged.get() * attributes
            }
            _ => compared + self.open.get(),
        }
    }

    /// How many elements that `are` are open, or kept to be opened again; twice where they're both.
    fn held(&self, are: impl Fn(&Element) -> bool) -> usize {
        let tree = &self.builder.sink.0.borrow().tree;
        let held = Held {
            count: Cell::new(0),
            are: |id: &NodeId| {
                let element = tree.get(*id).and_then(|node| node.value().as_element());
                element.is_some_and(&are)
            },
        };
        self.builder.trace_handles(&held);
        held.count.get()
    }

    /// Counts what's new in the tree, and what's open after a `tag`: text opens nothing for long.
    fn count(&self, tag: bool) {
        let mut tree = self.builder.sink.0.borrow_mut();
        // One for each character, maybe, and no one's to read.
        tree.errors.clear();
        let nodes = tree.tree.nodes();
        let new = nodes.len() - self.seen.replace(nodes.len());
        let size: usize = (nodes.rev().take(new))
            .map(|node| match node.value() {
                Node::Element(element) => 1 + element.attrs.len() / 4,
                _ => 1,
            })
            .sum();
        self.size.update(|all| all + size);
        drop(tree);
        if tag {
            self.open.set(self.held(|_| true));
        }
        if self.size.get() > MOST_NODES
            || self.open.get() > MOST_OPEN
            || self.steps.get() > MOST_STEPS
        {
            self.over.set(true);
        }
    }
}

impl TokenSink for Bounded {
    type Handle = NodeId;

    fn process_token(&self, mut token: Token, line: u64) -> TokenSinkResult<NodeId> {
        if self.over.get() && token != EOFToken {
            return TokenSinkResult::Continue;
        }
        let tag = matches!(token, TagToken(_));
        let steps = match &mut token {
            // It's no token of the page's.
            ParseError(_) => return self.builder.process_token(token, line),
            TagToken(tag) => {
                let steps = self.steps_of(tag);
                tag.attrs.truncate(ATTRIBUTES_KEPT);
                steps
            }
            _ => self.open.get(),
        };
        self.heard.set(match token {
            CharacterTokens(_) | NullCharacterToken => Heard::Text,
            _ => Heard::Markup,
        });
        self.steps.update(|all| all + steps);
        let next = self.builder.process_token(token, line);
        self.count(tag);
        next
    }

    fn end(&self) {
        self.builder.end();
    }

    fn adjusted_current_node_present_but_not_in_html_namespace(&self) -> bool {
        self.builder
            .adjusted_current_node_present_but_not_in_html_namespace()
    }
}

/// Elements opened again in the next paragraph when a paragraph ends before them.
fn is_formatting(name: &str) -> bool {
    matches!(
        name,
        "a" | "b"
            | "big"
            | "code"
            | "em"
            | "font"
            | "i"
            | "nobr"
            | "s"
            | "small"
            | "strike"
            | "strong"
            | "tt"
            | "u"
    )
}

/// Counts the nodes the tree builder keeps hold of that `are`.
struct Held<F> {
    count: Cell<usize>,
    are: F,
}

impl<F: Fn(&NodeId) -> bool> Tracer for Held<F> {
    type Handle = NodeId;

    fn trace_handle(&self, node: &NodeId) {
        if (self.are)(node) {
            self.count.update(|count| count + 1);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A tree as the library makes it, of all of `html` at once.
    fn at_once(html: &str) -> Html {
        let mut tree = Html::parse_document(html);
        tree.errors.clear();
        tree
    }

    #[test]
    fn ordinary_html_is_the_tree_a_browser_makes_of_it() {
        // Bits of mail put together at random, always the same way.
        const BITS: [&str; 44] = [
            "text ",
            "ľščť ",
            "a < b > c",
            "<",
            ">",
            "&amp;",
            "&nbsp",
            "&",
            "\r\n",
            "\0",
            "<p>",
            "</p>",
            "<br/>",
            "<b>",
            "</b>",
            "<a href='https://x.sk/?a>b&amp;c'>",
            "</a>",
            "<i class=\"x\">",
            "</i>",
            "<table>",
            "<tr>",
            "<td width=1>",
            "</td>",
            "</table>",
            "<div style='a:b'>",
            "</div>",
            "<!-- <p> > -->",
            "<!--",
            "-->",
            "<style>p > a { b: \"<\" }</style>",
            "<script>if (a < b) '<p>'</script>",
            "<title>a <b></title>",
            "<body bgcolor=x>",
            "<!DOCTYPE html>",
            "<html lang=sk>",
            "<head>",
            "<svg><path d='M0'/>",
            "</svg>",
            "<img alt='<' src=x>",
            "<pre>\n",
            "<o:p></o:p>",
            "<![if !mso]>",
            "<select><option>",
            "<form><input x=\"",
        ];
        let mut seed = 7_u32;
        for _ in 0..1_000 {
            let mut html = String::new();
            for _ in 0..30 {
                seed = seed.wrapping_mul(1_103_515_245).wrapping_add(12_345);
                html.push_str(BITS[(seed >> 16) as usize % BITS.len()]);
            }
            let (tree, whole) = parsed(&html);
            assert!(whole && tree == at_once(&html), "{html}");
        }
        // Longer than it's read at a time, in a letter of more bytes than one too.
        let long = format!("<p title='{0}'>{0}</p>", "aľ".repeat(PIECE));
        assert!(parsed(&long) == (at_once(&long), true));
        assert!(parsed("") == (at_once(""), true));
    }

    #[test]
    fn a_small_message_takes_no_more_than_the_limits() {
        let numbered = |count: usize, each: &dyn Fn(usize) -> String| -> String {
            (0..count).map(each).collect()
        };
        let attributes = numbered(50, &|n| format!("a{n} "));
        let messages = [
            // Every paragraph opens the formatting before it again: 60 million elements.
            numbered(300, &|n| format!("<b a={n}>")) + &"<p>x".repeat(200_000),
            "<div>".repeat(200_000),
            // Each compared with all those before it.
            format!("<p {}>x", numbered(100_000, &|n| format!("a{n} "))),
            // The same, after a quote that's only in another, and a `<` that starts no tag.
            format!(
                "<x a='<y b=\"1'><<p {}>x",
                numbered(100_000, &|n| format!("a{n}/"))
            ),
            format!(
                "<x a=\"<y b=\"1 c><p {}>x",
                numbered(100_000, &|n| format!("a{n}/"))
            ),
            numbered(900, &|n| format!("<b {attributes} z={n}>"))
                + &format!("<b {attributes} y></b>").repeat(2_000),
            numbered(20_000, &|n| format!("<body a{n} b{n} c{n} d{n} e{n}>")),
        ];
        for html in messages {
            let start = &html[..30];
            let (tree, whole) = parsed(&html);
            assert!(!whole, "{start}");
            let nodes = tree.tree.nodes().len();
            assert!(nodes < MOST_NODES + MOST_OPEN, "{start}: {nodes}");
            // There's a page all the same, whatever wasn't read.
            assert_eq!(tree.root_element().value().name(), "html", "{start}");
        }
    }

    #[test]
    fn a_tags_attributes_are_counted_as_a_browser_tells_them_apart() {
        for (html, count) in [
            ("<p>a b c", 0),
            ("text <p a b=1 c = '2 3' d=\"4 > 5\"e/f/>x y", 6),
            ("</p a =b =c d", 3),
            ("<p a=b/c d", 2),
            ("<!-- <p a b c>", 0),
            ("a b c", 0),
            ("<img src='data:image/png;base64,a/b/c d", 1),
        ] {
            assert_eq!(super::attributes(html), count, "{html}");
        }
    }
}
