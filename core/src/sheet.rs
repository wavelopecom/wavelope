//! What a message's sheet shows of it: its text without the quote at its end, what it forwards
//! apart, each with its signature faint, and what's left out where its images don't load.

use std::collections::HashMap;
use std::ops::Range;
use std::time::Duration;

use crate::LogErr;
use crate::address::{self, Address};
use crate::format;
use crate::rich::{self, Forward, Rich};
use crate::store::{Email, EmailId, Mailbox, RemoteContent, Sender, Store};

/// How long after the bottom of its sheet is on the page an unread message is marked read
/// (`mark_read_after`).
pub const MARK_READ_AFTER: Duration = Duration::from_millis(2350);
/// The same for a long one, read on the way down to its end.
pub const MARK_LONG_READ_AFTER: Duration = Duration::from_millis(1250);
/// How long a long message is stayed on, for each page of it, to have been read on the way down,
/// not only scrolled through.
pub const READING_A_PAGE: Duration = Duration::from_secs(3);

/// A text on a sheet.
#[derive(Debug, PartialEq)]
pub struct Text {
    pub body: Rich,
    /// Its signature, and the line that signs it off (`signature`); and the hosts said after links
    /// whose text says another (`Rich::say_hosts`).
    pub faint: Vec<Range<usize>>,
}

impl Text {
    /// `body`, by someone who signs with one of `names`.
    fn of(mut body: Rich, names: &[String], images_load: bool) -> Self {
        let hosts = body.say_hosts(!images_load);
        let mut faint = signature(&body, names);
        for host in hosts {
            let in_it = |part: &Range<usize>| part.start <= host.start && host.end <= part.end;
            if !faint.iter().any(in_it) {
                faint.push(host);
            }
        }
        Self { body, faint }
    }
}

/// A message as its sheet shows it.
#[derive(Debug)]
pub struct Sheet {
    /// Its own text.
    pub own: Text,
    /// The messages forwarded in it, in order, each one's text apart from its header.
    pub forwards: Vec<(Forward, Text)>,
    /// Its images load (`images_load`): drawn, not chips.
    pub images_load: bool,
    /// The inline images (`cid:`) it shows, forwards and quote included, decoration too, whether
    /// they load or not: their content ids, with their alt text (`Rich::inline_images`).
    pub inline: HashMap<String, String>,
    /// How many square images were left out for being small.
    pub left_out: usize,
    /// It has a quote at the end, shown or not.
    pub has_quote: bool,
    /// The line its quote folds at, the same hidden or shown (`Rich::end_quote_fold`).
    pub fold: Option<usize>,
    /// Its own text with the quote at its end, where that's hidden.
    pub with_quote: Option<String>,
}

impl Sheet {
    /// What `email`'s sheet shows, with the quote at the end of a reply if `quote`. Without its
    /// decoration where its images don't load, nor square images up to `small_squares` big
    /// (social networks' icons) where its HTML says how big they are.
    pub fn read(email: &Email, store: &Store, quote: bool, small_squares: u32) -> Self {
        let images_load = images_load(store, email);
        let all = rich::shown(email);
        let inline = all.inline_images();
        let (shown, left_out) = without_left_out(all, images_load, small_squares);
        // The quote at the end is looked for in its own text, without what it forwards.
        let (own, forwards) = shown.split_forwards(&email.subject);
        let own = some_paragraph(own);
        // Folded in an answer: any other's may be what it's about.
        let folds = email.answers || format::says_reply(&email.subject) || own.end_quote_says_who();
        let without = own.without_end_quote().filter(|_| folds);
        let has_quote = without.is_some();
        let fold = own.end_quote_fold().filter(|_| folds);
        let (body, with_quote) = match without.filter(|_| !quote) {
            Some(body) => (body, Some(own)),
            None => (own, None),
        };
        let with_quote = with_quote.map(|mut whole| {
            whole.say_hosts(!images_load);
            whole.text
        });
        Self {
            own: Text::of(body, &sender_names(&email.from, store), images_load),
            forwards: apart(forwards, store, images_load),
            images_load,
            inline,
            left_out,
            has_quote,
            fold,
            with_quote,
        }
    }

    /// Nothing's written in it but what it forwards.
    pub fn only_forwards(&self) -> bool {
        !self.forwards.is_empty() && !self.own.body.has_text()
    }

    /// Nothing in it shows as text (a picture, say), and `email`'s original has it.
    pub fn only_original(&self, email: &Email) -> bool {
        self.forwards.is_empty() && email.has_html && !self.own.body.has_text()
    }
}

/// What a message being written forwards (`forwarded`, as it's kept in the draft), as it's read
/// once it's sent (`Sheet::read`).
pub fn forwards(
    forwarded: &Rich,
    store: &Store,
    images_load: bool,
    small_squares: u32,
) -> Vec<(Forward, Text)> {
    let (shown, _) = without_left_out(forwarded.clone(), images_load, small_squares);
    apart(shown.as_forwards().unwrap_or_default(), store, images_load)
}

/// `rich` without what isn't shown of it, and how many small squares that took out.
fn without_left_out(rich: Rich, images_load: bool, small_squares: u32) -> (Rich, usize) {
    let images = |rich: &Rich| {
        (rich.spans.iter())
            .filter(|span| matches!(span.style, rich::Style::Image(_)))
            .count()
    };
    let shown = match images_load {
        true => rich,
        false => rich.without_decoration(),
    };
    let before = images(&shown);
    let shown = shown.without_small_squares(small_squares);
    let left_out = before - images(&shown);
    (shown, left_out)
}

/// Each of `forwards` with its text apart from its header.
fn apart(forwards: Vec<Forward>, store: &Store, images_load: bool) -> Vec<(Forward, Text)> {
    (forwards.into_iter())
        .map(|mut forward| {
            let body = some_paragraph(std::mem::take(&mut forward.body));
            let names = (address::parse_list(&forward.from).first())
                .map_or_default(|from| sender_names(from, store));
            (forward, Text::of(body, &names, images_load))
        })
        .collect()
}

/// `rich`, or with no paragraph at all (all of a message forwarded, a forward with no text), an
/// empty one: what a text field and the quote's search take.
fn some_paragraph(rich: Rich) -> Rich {
    match rich.paragraphs.is_empty() {
        true => Rich::plain(""),
        false => rich,
    }
}

/// Whether a message's images load: an approved sender's, or mine with nothing in it of anyone
/// else's that wouldn't (`Store::remote_content`, as its original's do). Anyone else's never load
/// anything.
pub fn images_load(store: &Store, email: &Email) -> bool {
    store.remote_content(email) == RemoteContent::Allowed
}

/// Whether `email` has an original to show: an HTML part, and a sender who isn't blocked.
pub fn has_original(email: &Email, sender: Option<&Sender>) -> bool {
    email.has_html && !sender.is_some_and(|sender| sender.blocked)
}

/// Whether the original of message `id`, opened with what it has on the web `loaded` or not, may
/// stay open: not once its sender is blocked, nor with that loaded once it wouldn't be (it's in
/// Spam now, say). Nor once it's gone, or can't be read.
pub fn original_stays(store: &Store, id: EmailId, loaded: RemoteContent) -> bool {
    let email = store.email(id).log_err("read a message").flatten();
    let sender = store.sender_of(id).log_err("read a message's sender");
    let (Some(email), Some(sender)) = (email, sender) else {
        return false;
    };
    has_original(&email, sender.as_ref())
        && (loaded == RemoteContent::Blocked || images_load(store, &email))
}

/// How long after the bottom of its sheet is on the page an unread message is marked read.
/// `scrolled`: that was under the page's before. `stayed`: how long the message was the current
/// one till then. `pages`: how many pages tall its sheet is. Sooner for a long one stayed on for
/// as long as it takes to read (`READING_A_PAGE` for each page, and for less than one).
pub fn mark_read_after(scrolled: bool, stayed: Duration, pages: f32) -> Duration {
    let reading = READING_A_PAGE.as_secs_f32() * pages.max(1.);
    if scrolled && stayed.as_secs_f32() >= reading {
        MARK_LONG_READ_AFTER
    } else {
        MARK_READ_AFTER
    }
}

/// The drawer a thread in `mailbox` is in, the Inbox's or News's. None for a thread in no drawer
/// (mine, in Sent).
pub fn drawer_of(mailbox: Option<Mailbox>) -> Option<Mailbox> {
    mailbox.filter(|mailbox| Mailbox::DRAWERS.contains(mailbox) || mailbox.is_news())
}

/// A text's signature: from its `-- ` line to the end, or to the quote at the end when it's shown
/// under it (`Rich::end_quote`), and the line that signs it off with its sender's name
/// (`Rich::sign_off`; `names`, theirs: `sender_names`).
fn signature(rich: &Rich, names: &[String]) -> Vec<Range<usize>> {
    let lines: Vec<Range<usize>> = rich.lines().collect();
    let sign_off = (rich.sign_off(names)).and_then(|index| lines.get(index).cloned());
    let signature = (lines.iter())
        .position(|line| rich.text[line.clone()].trim_end() == "--")
        .map(|index| {
            // Above the quote: to its last line before the quote (`Rich::end_quote_fold`).
            let fold = rich.end_quote_fold().filter(|&fold| fold > index);
            lines[index].start..fold.map_or(rich.text.len(), |fold| lines[fold - 1].end)
        });
    sign_off.into_iter().chain(signature).collect()
}

/// The names `from` may sign a message with (`Rich::sign_off`): the From's, and their contact's.
fn sender_names(from: &Address, store: &Store) -> Vec<String> {
    let contact = (store.sender(&from.email))
        .log_err("read a sender's name")
        .flatten()
        .map(|sender| sender.name);
    std::iter::once(from.name.clone())
        .chain(contact)
        .filter(|name| !name.trim().is_empty())
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sample;

    fn seeded() -> Store {
        let store = Store::open_in_memory().unwrap();
        sample::seed(&store).unwrap();
        store
    }

    fn written(from: &str, subject: &str, body: Rich) -> Email {
        let store = seeded();
        let id = store.emails(Mailbox::Inbox, 1).unwrap()[0].id;
        Email {
            from: Address::new("", from),
            subject: subject.into(),
            rich: Some(body.to_json()),
            has_html: true,
            ..store.email(id).unwrap().unwrap()
        }
    }

    #[test]
    fn a_reply_hides_the_quote_at_its_end_until_its_asked_for() {
        let store = seeded();
        let text = "Yes.\n\nOn Friday, Jana wrote:\n> Lunch?";
        let reply = written(
            "sarah@millerlabs.io",
            "Re: Lunch",
            rich::from_text(text, Default::default()),
        );
        let hidden = Sheet::read(&reply, &store, false, 0);
        assert!(!hidden.own.body.text.contains("Lunch?"));
        assert!(hidden.with_quote.as_ref().unwrap().contains("Lunch?"));
        let shown = Sheet::read(&reply, &store, true, 0);
        assert!(shown.own.body.text.contains("Lunch?"));
        assert_eq!(shown.with_quote, None);
        // Either way it has one, which folds at the same line.
        assert!(hidden.has_quote && shown.has_quote);
        assert!(hidden.fold.is_some());
        assert_eq!(hidden.fold, shown.fold);
    }

    #[test]
    fn a_quote_that_ends_a_message_that_answers_none_is_there_to_be_read() {
        let store = seeded();
        let read = |answers: bool, subject: &str, text: &str| {
            let body = rich::from_text(text, Default::default());
            let email = Email {
                answers,
                ..written("sarah@millerlabs.io", subject, body)
            };
            let sheet = Sheet::read(&email, &store, false, 0);
            assert_eq!(sheet.has_quote, sheet.fold.is_some());
            assert_eq!(sheet.has_quote, sheet.with_quote.is_some());
            assert_eq!(sheet.has_quote, !sheet.own.body.text.contains("last line"));
            sheet.has_quote
        };
        let poem = "I thought of you.\n\nIt goes like this:\n\n> The first line,\n> the last line.";
        assert!(!read(false, "A poem", poem));
        assert!(read(true, "A poem", poem), "it answers one");
        assert!(read(false, "Re: A poem", poem), "its subject says so");
        // Who wrote it says it's a message's, whatever else is known of it.
        let wrote = "Yes.\n\nOn Friday, Jana wrote:\n> The first line,\n> the last line.";
        assert!(read(false, "A poem", wrote));
        let outlooks = "Yes.\n\n________________________________\nFrom: Jana <jana@example.com>\n\
                        Sent: Friday\nTo: Me\nSubject: Poem\n\nThe first line,\nthe last line.";
        assert!(read(false, "A poem", outlooks));
    }

    #[test]
    fn a_link_that_says_another_address_has_its_own_after_it_faint() {
        let store = seeded();
        let text = "Log in at www.bank.example <https://elsewhere.example/>.\n\n-- \nTom\n\
                    bank.example <https://t.example/>\n\nOn Friday, Jana wrote:\n\
                    > shop.example <https://t.example/>";
        let email = written(
            "sarah@millerlabs.io",
            "Re: Bank",
            rich::from_text(text, Default::default()),
        );
        let sheet = Sheet::read(&email, &store, false, 0);
        let faint = |text: &Text| {
            (text.faint.iter())
                .map(|range| text.body.text[range.clone()].to_string())
                .collect::<Vec<_>>()
        };
        // What's in the signature is faint with it.
        assert_eq!(
            faint(&sheet.own),
            ["-- \nTom\nbank.example (t.example)", "(elsewhere.example)"]
        );
        // The text with its quote is the same, so what's found in it is where it shows.
        let whole = sheet.with_quote.unwrap();
        assert!(whole.starts_with(sheet.own.body.text.trim_end()));
        assert!(whole.contains("shop.example (t.example)"));
        let shown = Sheet::read(&email, &store, true, 0);
        assert_eq!(shown.own.body.text, whole);
        // What's kept of the message is as it came: a reply quotes that.
        assert!(!rich::shown(&email).text.contains("elsewhere"));
    }

    #[test]
    fn a_message_with_no_text_has_its_original() {
        let store = seeded();
        let picture = written("sarah@millerlabs.io", "Plans", Rich::plain(" "));
        let shown = Sheet::read(&picture, &store, false, 0);
        assert!(shown.only_original(&picture) && !shown.only_forwards());
        let said = written("sarah@millerlabs.io", "Plans", Rich::plain("Here."));
        assert!(!Sheet::read(&said, &store, false, 0).only_original(&said));
        let plain = Email {
            has_html: false,
            ..picture
        };
        assert!(!Sheet::read(&plain, &store, false, 0).only_original(&plain));
    }

    #[test]
    fn a_blocked_senders_original_isnt_shown() {
        let store = seeded();
        let sarah = store.sender("sarah@millerlabs.io").unwrap().unwrap();
        let mut email = written("sarah@millerlabs.io", "Plans", Rich::plain("Here."));
        assert!(has_original(&email, Some(&sarah)));
        assert!(has_original(&email, None));
        let blocked = Sender {
            blocked: true,
            ..sarah.clone()
        };
        assert!(!has_original(&email, Some(&blocked)));
        email.has_html = false;
        assert!(!has_original(&email, Some(&sarah)));
    }

    #[test]
    fn an_open_original_goes_once_it_wouldnt_open_as_it_is() {
        let store = seeded();
        let (id, sender) = (store.emails(Mailbox::Inbox, 100).unwrap().into_iter())
            .filter_map(|row| store.email(row.id).unwrap())
            .filter(|email| email.has_html && images_load(&store, email))
            .find_map(|email| Some((email.id, store.sender_of(email.id).unwrap()?.contact_id)))
            .expect("an approved sender's mail with an original");
        let stays = |loaded| original_stays(&store, id, loaded);
        assert!(stays(RemoteContent::Allowed) && stays(RemoteContent::Blocked));
        // No longer approved, what's loaded wouldn't be.
        store.set_sender_approved(sender, false).unwrap();
        assert!(!stays(RemoteContent::Allowed) && stays(RemoteContent::Blocked));
        // Blocked, they have none.
        store.set_sender_blocked(sender, true).unwrap();
        assert!(!stays(RemoteContent::Blocked));
        // Nor has one that's gone.
        assert!(!original_stays(&store, EmailId(0), RemoteContent::Blocked));
    }

    #[test]
    fn a_long_message_read_on_the_way_down_is_marked_read_sooner() {
        let seconds = Duration::from_secs_f32;
        // Its end there all along, however long it's been open.
        assert_eq!(mark_read_after(false, seconds(60.), 1.), MARK_READ_AFTER);
        // Scrolled through, not read; then stayed on for just long enough.
        assert_eq!(mark_read_after(true, seconds(5.9), 2.), MARK_READ_AFTER);
        assert_eq!(mark_read_after(true, seconds(6.), 2.), MARK_LONG_READ_AFTER);
        // The longer it is, the longer that takes.
        assert_eq!(mark_read_after(true, seconds(6.), 4.), MARK_READ_AFTER);
        assert_eq!(
            mark_read_after(true, seconds(12.), 4.),
            MARK_LONG_READ_AFTER
        );
        // One shorter than the page, its end under it, takes as long as a page.
        assert_eq!(mark_read_after(true, seconds(2.), 0.5), MARK_READ_AFTER);
        assert_eq!(
            mark_read_after(true, seconds(3.), 0.5),
            MARK_LONG_READ_AFTER
        );
    }

    #[test]
    fn a_thread_is_in_the_drawer_it_is_in() {
        for mailbox in Mailbox::DRAWERS.into_iter().chain(Mailbox::NEWS) {
            assert_eq!(drawer_of(Some(mailbox)), Some(mailbox));
        }
        // In none: mine in no drawer.
        assert_eq!(drawer_of(None), None);
    }

    #[test]
    fn a_body_mutes_its_signature() {
        let muted = |text: &str, names: &[&str]| {
            let body = rich::from_text(text, Default::default());
            let names: Vec<String> = names.iter().map(|name| name.to_string()).collect();
            (signature(&body, &names).iter())
                .map(|range| body.text[range.clone()].to_string())
                .collect::<Vec<_>>()
        };
        assert_eq!(
            muted("Hi,\n\nYes.\n> Can you?\n\n-- \nMe\n\n", &[]),
            ["-- \nMe"]
        );
        assert!(muted("No -- signature", &[]).is_empty());
        // The line that signs it off with the sender's name, and the signature under it.
        let signed = "Hi,\n\nYes.\n—Tom\n\n-- \nTom Baker\nAcme";
        assert_eq!(
            muted(signed, &["Tom Baker"]),
            ["—Tom", "-- \nTom Baker\nAcme"]
        );
        assert_eq!(muted(signed, &["Jana"]), ["-- \nTom Baker\nAcme"]);
        // Above the quote at the end, shown: to the quote, not into it. Under it, to the end.
        let reply = "Yes.\n\n-- \nMe\n\nOn Friday, Jana wrote:\n> Lunch?\n>\n> -- \n> Jana";
        assert_eq!(muted(reply, &["Me"]), ["-- \nMe"]);
        let under = "Yes.\n\nOn Friday, Jana wrote:\n> Lunch?\n\n-- \nMe";
        assert_eq!(muted(under, &["Me"]), ["-- \nMe"]);
    }

    #[test]
    fn a_sender_signs_off_with_the_froms_name_or_their_contacts() {
        let store = seeded();
        let names = |name: &str, email: &str| sender_names(&Address::new(name, email), &store);
        // A From with no name: their contact's.
        assert_eq!(names("", "sarah@millerlabs.io"), ["Sarah Miller"]);
        assert_eq!(
            names("S. M.", "sarah@millerlabs.io"),
            ["S. M.", "Sarah Miller"]
        );
        // No contact: the From's alone, or none.
        assert_eq!(names("Pat Doe", "pat@example.com"), ["Pat Doe"]);
        assert!(names(" ", "pat@example.com").is_empty());
    }
}
