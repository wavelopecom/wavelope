//! A new sender's message: the window's top fading in purple and what it says of them under the
//! subject, both gone once they're approved; its images chips until the sender's approved, marked
//! read 2.35 seconds (on gpui's clock) after its end is on the page, its corner unfolding; its date
//! in the margin, a click showing it in full and back; approving the sender by key and by the
//! button there, ⌘Z after each; the Spam button and `x` moving it to Spam without asking, the page
//! going back to the list, its sender a spammer; `q` on the row of a thread replied to (my reply,
//! once it's read) approving its new sender; and one left before its 2.35 seconds are up, still
//! unread. A domain that looks like another has its `xn--` form beside it, and a link that says
//! another address its own after it, where ⌘F finds it. Selecting a word with a double-click (macOS
//! counts the clicks) and copying it to the pasteboard are the VM's.

use std::time::Duration;

use super::{Checked, MAIL, Ui};

pub fn run(ui: &mut Ui) -> Checked {
    let ms = Duration::from_millis;
    let ui_height = ui.height();
    let recruiter = ui.id_of("5 Rust roles that match your profile");
    let approved = "select c.approved from contacts c
         join contact_addresses a on a.contact_id = c.id where a.address = 'emma@talenthub.io'";
    let full_dates = "select value from settings where key = 'full_dates'";

    ui.step(
        "A message from a new sender: a line under its subject says so, with the address and the buttons, the window's top purple; remote content is blocked until it's approved, and its images are chips",
    );
    ui.key("g j j j");
    let selected = ui.selected();
    ui.equals(
        "g and j three times: the new sender's",
        selected,
        Some(recruiter),
    )?;
    ui.key_logs(
        "enter",
        "Return opens it",
        &format!("opened email {recruiter}"),
    )?;
    let pulled_out = ui.pulled_out();
    ui.equals(
        "Sort through's drawer stays pulled out, the message in it",
        pulled_out.as_str(),
        "inbox",
    )?;
    let band = format!("band of email {recruiter}");
    let shown = ui.at(&band).is_some();
    ui.check("what's said of the new sender is on the page", shown)?;
    let above = ui.above(&band, recruiter);
    ui.check("over the message, under its subject", above)?;
    ui.wait(ms(300));
    let logo = ui.log_has("drew image cid:logo@talenthub.io");
    ui.check(
        "its logo isn't drawn: a chip, until its sender's approved",
        !logo,
    )?;
    let marking = ui.log_has(&format!("marking email {recruiter} as read"));
    ui.check(
        "short, it's on the page to its end: it starts marking it read",
        marking,
    )?;
    let seen = ui.seen_of(recruiter);
    ui.equals("but it's unread for now", seen.as_str(), "0")?;
    ui.wait(ms(800));
    ui.shot("new-sender-marking");
    ui.advance(ms(1700));
    let seen = ui.log_has(&format!("email {recruiter} seen after 2.35 s"));
    ui.check("after 2.35 seconds open (on gpui's clock), it's read", seen)?;
    let seen = ui.seen_of(recruiter);
    ui.equals("in the database too", seen.as_str(), "1")?;
    let edge = ui.on_bottom_edge(recruiter);
    ui.check("it counted down on its sheet's bottom edge, centred", edge)?;
    ui.wait(ms(150));
    let unfolded = ui.log_has(&format!("unfolded the corner of email {recruiter}"));
    ui.check("its folded corner unfolds", unfolded)?;
    ui.shot("new-sender-unfolding");
    ui.wait(ms(600));
    ui.shot("new-sender");
    let purple = |[r, g, b]: [u8; 3]| b > r && r > g && b - g > 20;
    let (top, bottom) = (ui.color_at((400, 4)), ui.color_at((20, ui_height / 2)));
    ui.check(
        &format!("purple at the window's top edge, {top:?}, and not further down, {bottom:?}"),
        purple(top) && !purple(bottom),
    )?;
    // Where the page starts under the toolbar, the fade goes on as it was: no edge.
    let (over, under) = (ui.color_at((20, 54)), ui.color_at((20, 58)));
    ui.check(
        &format!("no edge between the toolbar and the page: {over:?}, {under:?}"),
        (0..3).all(|i| over[i].abs_diff(under[i]) <= 3),
    )?;

    ui.step(
        "Who wrote it is beside the sheet, on the left, and when, as how long ago; a click shows it in full",
    );
    let date = ui.at(&format!("date of email {recruiter}"));
    ui.check("its date is on the page", date.is_some())?;
    let beside = ui.in_left_margin(recruiter);
    ui.check("in the margin on the left of the sheet", beside)?;
    ui.log_mark();
    ui.click(date.unwrap());
    let full = ui.log_since("showed dates in full");
    ui.check("a click shows dates in full", full)?;
    let remembered = ui.sql(full_dates);
    ui.equals("which is remembered", remembered.as_str(), "1")?;
    ui.wait(ms(400));
    ui.shot("full-date");
    ui.log_mark();
    ui.click(date.unwrap());
    let ago = ui.log_since("showed dates as time ago");
    ui.check("another click, how long ago again", ago)?;
    let remembered = ui.sql(full_dates);
    ui.equals("remembered too", remembered.as_str(), "0")?;

    ui.step(
        "q approves the sender, and its button does too, ⌘Z taking each back; the Spam button and x move a new sender's message to Spam without asking",
    );
    ui.key_logs(
        "q",
        "q approves the sender",
        "approved sender emma@talenthub.io",
    )?;
    let flag = ui.sql(approved);
    ui.equals("in the database", flag.as_str(), "1")?;
    let (_, before) = ui.at(&format!("date of email {recruiter}")).unwrap();
    ui.wait(ms(100));
    ui.shot("approving");
    ui.wait(ms(300));
    let (_, after) = ui.at(&format!("date of email {recruiter}")).unwrap();
    ui.check(
        &format!("the line and the buttons fold away, the sheet coming up: {before}, {after}"),
        after < before - 60,
    )?;
    let top = ui.color_at((400, 4));
    ui.check(&format!("no purple left: {top:?}"), !purple(top))?;
    let logo = ui.log_since("drew image cid:logo@talenthub.io");
    ui.check("its logo is drawn now, in its text", logo)?;
    ui.shot("approved");
    ui.key_logs(
        "cmd-z",
        "⌘Z takes the approval back",
        "undid Approved emma@talenthub.io",
    )?;
    let flag = ui.sql(approved);
    ui.equals("in the database too", flag.as_str(), "0")?;
    ui.wait(ms(400));
    let top = ui.color_at((400, 4));
    ui.check(&format!("purple again: {top:?}"), purple(top))?;
    let button = ui.at("approve button");
    ui.check("the Approve button is on the page", button.is_some())?;
    ui.log_mark();
    ui.click(button.unwrap());
    let clicked = ui.log_since("approved sender emma@talenthub.io");
    ui.check("a click on it approves the sender too", clicked)?;
    ui.key_logs(
        "cmd-z",
        "⌘Z takes that back",
        "undid Approved emma@talenthub.io",
    )?;
    let flag = ui.sql(approved);
    ui.equals("in the database", flag.as_str(), "0")?;
    ui.wait(ms(400));
    let (block, spam) = (ui.at("block button"), ui.at("spam button"));
    ui.check(
        &format!("a Spam button on the right of Block: {block:?}, {spam:?}"),
        matches!((block, spam), (Some(block), Some(spam)) if spam.0 > block.0 && spam.1 == block.1),
    )?;
    ui.shot("spam-button");
    ui.log_mark();
    ui.click(spam.unwrap());
    ui.wait(ms(350));
    let moved = ui.log_since(&format!("moved email {recruiter} to spam"));
    ui.check("a click on it moves the message to Spam", moved)?;
    let asked = ui.log_has(&format!("asked about moving email {recruiter}"));
    ui.check("without asking", !asked)?;
    let mailbox = ui.mailbox_of(recruiter);
    ui.equals("in the database", mailbox.as_str(), "junk")?;
    ui.wait(ms(1000));
    ui.log_mark();
    ui.key("cmd-z");
    ui.wait(ms(1500));
    let back = ui.log_since(&format!("opened email {recruiter}"));
    ui.check("⌘Z: back on the message", back)?;
    let mailbox = ui.mailbox_of(recruiter);
    ui.equals("in Sort through", mailbox.as_str(), "inbox")?;
    ui.log_mark();
    ui.key("x");
    ui.wait(ms(350));
    ui.shot("spam-flying");
    let moved = ui.log_since(&format!("moved email {recruiter} to spam"));
    ui.check("x moves it to spam, without asking: a new sender's", moved)?;
    let asked = ui.log_has(&format!("asked about moving email {recruiter}"));
    ui.check("no question", !asked)?;
    let mailbox = ui.mailbox_of(recruiter);
    ui.equals("it's in Spam", mailbox.as_str(), "junk")?;
    let flew = ui.log_since(&format!("flew email {recruiter} to junk"));
    ui.check("and flies to the Spam drawer, turning red", flew)?;
    let invoice = ui.id_of("Faktúra 2026/11");
    let list = ui.log_since("showed list");
    ui.check("the page goes back to Sort through", list)?;
    ui.equals(
        "the message under it selected, the invoice",
        ui.selected(),
        Some(invoice),
    )?;
    let change = ui.sql(&format!(
        "select change from pending_changes where email_id = {recruiter} order by id desc limit 1"
    ));
    ui.equals(
        "the change waits to be sent to the server",
        change.as_str(),
        "mailbox=junk",
    )?;
    let spammer = ui.log_since("marked sender emma@talenthub.io spammer");
    ui.check("a new sender's, she's a spammer now", spammer)?;

    ui.step(
        "Replied to, a new sender's thread is read, its row my reply: q on that row in Sort \
         through approves them",
    );
    let partnership = ui.id_of("Partnership opportunity");
    ui.key("g");
    for _ in 0..12 {
        if ui.selected() == Some(partnership) {
            break;
        }
        ui.key("j");
    }
    ui.equals(
        "Lukas's, a new sender's, selected",
        ui.selected(),
        Some(partnership),
    )?;
    ui.key_logs(
        "enter",
        "Return opens it",
        &format!("opened email {partnership}"),
    )?;
    ui.key_logs("r", "r starts a reply", "opened compose (Reply")?;
    ui.wait(ms(300));
    ui.type_text("Happy to talk.");
    ui.log_mark();
    ui.key("cmd-enter");
    let mine: i64 = ui
        .sql(&format!(
            "select max(id) from {MAIL} where mailbox = 'sent' and subject like '%Partnership%'"
        ))
        .parse()
        .unwrap_or(0);
    let sent = ui.log_since(&format!("sent email {mine}"));
    ui.check("⌘Return sends my reply", sent)?;
    ui.key_logs("escape", "back to Sort through", "showed list")?;
    ui.key_logs(
        "m",
        "m marks the thread read, as reading it would",
        &format!("marked email {partnership} read"),
    )?;
    ui.wait(ms(300));
    ui.equals("its row, my reply now, selected", ui.selected(), Some(mine))?;
    let lukas = "select c.approved from contacts c join contact_addresses a on a.contact_id = c.id
         where a.address = 'lukas@bergerconsulting.de'";
    ui.equals("Lukas not approved yet", ui.sql(lukas).as_str(), "0")?;
    ui.key_logs(
        "q",
        "q on the row approves him",
        "approved sender lukas@bergerconsulting.de",
    )?;
    ui.equals("in the database", ui.sql(lukas).as_str(), "1")?;
    ui.key_logs(
        "cmd-z",
        "⌘Z takes that back",
        "undid Approved lukas@bergerconsulting.de",
    )?;
    ui.equals("a new sender again", ui.sql(lukas).as_str(), "0")?;

    ui.step("Left before its 2.35 seconds are up, a message isn't marked read; back on it, they start over");
    let note = ui.deliver("someone@example.com", "Just a note");
    ui.key("g");
    let selected = ui.selected();
    ui.equals("g: a message just in", selected, Some(note))?;
    let marking = format!("marking email {note} as read");
    ui.key("enter");
    ui.wait(ms(500));
    let started = ui.log_since(&marking);
    ui.check("opened, its 2.35 seconds start", started)?;
    ui.key_logs("escape", "Escape: the list", "showed list")?;
    ui.wait(ms(100));
    ui.advance(Duration::from_secs(5));
    ui.wait(ms(100));
    ui.equals("5 seconds on, unread", ui.seen_of(note).as_str(), "0")?;
    ui.log_mark();
    ui.side_button(false);
    ui.wait(ms(500));
    let back = ui.log_since(&format!("went back to email {note}"));
    ui.check("the mouse's back button: its page again", back)?;
    let started = ui.log_since(&marking);
    ui.check("its 2.35 seconds start over", started)?;
    ui.advance(ms(1750));
    ui.equals(
        "2.25 seconds on, unread still",
        ui.seen_of(note).as_str(),
        "0",
    )?;
    ui.advance(ms(300));
    ui.equals("and it's read", ui.seen_of(note).as_str(), "1")?;

    ui.step(
        "A domain with a Cyrillic letter has its xn-- form beside the address; a link that says another address has its own after it",
    );
    let html = r#"<p>Your parcel is waiting. Pay the fee at
        <a href="https://elsewhere.example/fee">www.parcel-desk.example</a>, or read
        <a href="https://help.parcel-desk.example/">parcel-desk.example</a>.</p>"#;
    let from = "support@p\u{430}rcel-desk.example";
    let (parcel, _) = ui.deliver_html(from, "Your parcel is waiting", html, &[]);
    ui.key("escape");
    let found = ui.select(parcel);
    ui.check("the message, in the inbox", found)?;
    ui.key_logs(
        "enter",
        "Return opens it",
        &format!("opened email {parcel}"),
    )?;
    ui.wait(ms(500));
    let form = ui.at(&format!("other form of the address of email {parcel}"));
    ui.check(
        "the domain's other form is beside the address",
        form.is_some(),
    )?;
    ui.shot("lookalike-domain");
    let other = format!("other form of the address of email {recruiter}");
    ui.check("the recruiter's address had none", ui.at(&other).is_none())?;
    ui.key("cmd-f");
    ui.type_text("elsewhere.example");
    ui.wait(ms(300));
    let found = ui.log_since("found 1 in the thread for \"elsewhere.example\"");
    ui.check("the link's host is in the text, once", found)?;
    ui.shot("link-elsewhere");
    Ok(())
}
