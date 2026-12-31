//! Landing on what was just done. ⌘Z and ⇧⌘Z from another page go to the list what they put back
//! (or did again) is in, it selected: a message archived, two marked, one marked read, a contact
//! moved; a message discarded as it was written is written on. Already on the page, the page
//! stays. A reply closed is a line under the message it answers, and `r` or a click on it goes on
//! with it, never a second one; one opened from Drafts and sent is under Sent. A thread an answer
//! came in to since stays where that took it, and ⌘Z says so.

use std::time::Duration;

use super::{Checked, MAIL, Ui};

fn drafts(ui: &Ui) -> String {
    ui.sql(&format!(
        "select count(*) from {MAIL} where mailbox = 'drafts'"
    ))
}

pub fn run(ui: &mut Ui) -> Checked {
    let ms = Duration::from_millis;
    let build = ui.id_of("[wavelope] Build failed on main");
    let q4 = ui.id_of("Q4 numbers");
    let row = |ui: &Ui, id: i64| ui.selected().is_some_and(|row| ui.same_thread(row, id));
    let went = |id: i64, to: &str| format!("went to email {id} in {to}");

    ui.step("Archived in Sort through, then ⌘Z from News: back to Sort through, it selected");
    let found = ui.select(build);
    ui.check("the build, in Sort through", found)?;
    ui.key_logs("a", "a archives it", &format!("archived email {build}"))?;
    ui.land();
    ui.key_logs("#", "⇧3: News", "showed tab news")?;
    ui.wait(ms(600));
    ui.key_logs("cmd-z", "⌘Z puts it back", &went(build, "inbox"))?;
    let tab = ui.log_since("showed tab inbox");
    ui.check("the page in Sort through", tab)?;
    ui.check("it selected", row(ui, build))?;
    let back = ui.log_since(&format!("flew email {build} back from archive"));
    ui.check("its envelope flies back to its row", back)?;
    ui.wait(ms(250));
    ui.shot("back-from-news");
    ui.wait(ms(1050));
    ui.shot("back-in-sort-through");
    ui.key_logs("cmd-[", "⌘[ goes back to News", "went back to list news")?;
    ui.key_logs(
        "cmd-shift-z",
        "⇧⌘Z from there archives it again, and goes to the Archive",
        &went(build, "archive"),
    )?;
    ui.check("it selected there", row(ui, build))?;
    ui.equals("archived", ui.mailbox_of(build), "archive".into())?;
    ui.wait(ms(600));
    ui.shot("redone-in-the-archive");
    ui.key_logs(
        "cmd-z",
        "⌘Z there takes it out: to Sort through again",
        &went(build, "inbox"),
    )?;
    ui.land();

    ui.step("With another message open, ⌘Z goes from it to the list");
    ui.key_logs("a", "a archives it", &format!("archived email {build}"))?;
    ui.wait(ms(1300));
    let found = ui.select(q4);
    ui.check("the Q4 numbers", found)?;
    ui.key_logs("enter", "Return opens them", &format!("opened email {q4}"))?;
    ui.wait(ms(500));
    ui.key_logs("cmd-z", "⌘Z puts the build back", &went(build, "inbox"))?;
    ui.check("it selected in the list", row(ui, build))?;
    ui.land();

    ui.step("On the page already, the page stays: in the list, and in its thread");
    ui.key_logs("a", "a archives it", &format!("archived email {build}"))?;
    ui.land();
    ui.key_logs("cmd-z", "⌘Z in the list", "undid Archived")?;
    ui.check("the page stays", !ui.log_since("showed tab"))?;
    ui.land();
    ui.key_logs("enter", "Return opens it", &format!("opened email {build}"))?;
    ui.key_logs("m", "m marks it", &format!("marked email {build}"))?;
    ui.key_logs("cmd-z", "⌘Z on its page", "undid Marked")?;
    let left = ui.log_since("showed tab") || ui.log_since("showed list");
    ui.check("the page stays", !left)?;
    ui.key_logs("m", "m marks it again", &format!("marked email {build}"))?;
    ui.key_logs("#", "⇧3: News", "showed tab news")?;
    ui.key_logs(
        "cmd-z",
        "⌘Z from News, nothing having moved, goes to it all the same",
        &went(build, "inbox"),
    )?;
    let flew = ui.log_since("flew email");
    ui.check("with nothing flying", !flew)?;

    ui.step("Two marked and archived, ⌘Z from Contacts: both back, the higher one selected");
    ui.key("g v j");
    ui.log_mark();
    ui.key("a");
    let two = (ui.lines_since().iter())
        .filter(|line| line.starts_with("archived email "))
        .count();
    ui.equals("two archived", two, 2)?;
    ui.land();
    ui.key_logs("$", "⇧4: Contacts", "showed tab contacts")?;
    ui.key_logs("cmd-z", "⌘Z puts them back", "went to email ")?;
    let first = ui.sql(&format!(
        "select id from {MAIL} where mailbox = 'inbox' order by received_at desc limit 1"
    ));
    ui.check("the first selected", row(ui, first.parse().unwrap()))?;
    let back = ui.log_since("back from archive");
    ui.check("their envelopes fly back", back)?;
    ui.wait(ms(300));
    ui.shot("two-back");
    ui.land();

    ui.step("A contact moved, ⌘Z from the Inbox: New senders' index, their card selected");
    ui.key_logs("$", "⇧4: Contacts", "showed tab contacts")?;
    ui.key_logs("shift-s", "⇧S: New senders", "showed drawer new senders")?;
    let contact = ui.selected_contact().expect("a new sender selected");
    ui.key_logs(
        "q",
        "q approves them",
        &format!("moved contact {contact} to drawer approved"),
    )?;
    ui.land();
    ui.key_logs("!", "⇧1: the Inbox", "showed tab inbox")?;
    ui.key_logs(
        "cmd-z",
        "⌘Z: a new sender again",
        &format!("undid moving contact {contact} to drawer approved"),
    )?;
    let index = ui.log_since("showed drawer new senders");
    ui.check("the page goes to New senders", index)?;
    let back = ui.log_since(&format!("flew contact {contact} back from approved"));
    ui.check("their picture flies back to their card", back)?;
    ui.wait(ms(1300));
    let selected = ui.selected_contact();
    ui.equals("their card selected", selected, Some(contact.clone()))?;
    ui.shot("contact-back");
    ui.key_logs("!", "⇧1: the Inbox", "showed tab inbox")?;
    ui.key_logs(
        "cmd-shift-z",
        "⇧⌘Z from there approves them again: Approved's index",
        "showed drawer approved",
    )?;
    let selected = ui.selected_contact();
    ui.equals("their card selected there", selected, Some(contact))?;
    ui.key_logs("cmd-z", "⌘Z", "showed drawer new senders")?;
    ui.land();

    ui.step("A new message discarded over the Inbox, ⌘Z: on with writing it");
    ui.key_logs("!", "⇧1: the Inbox", "showed tab inbox")?;
    ui.key_logs("w", "w starts one", "opened compose (New)")?;
    ui.wait(ms(500));
    ui.type_text("nobody@example.com");
    ui.key("tab");
    ui.type_text("Second thoughts");
    ui.key("tab");
    ui.type_text("Hello.");
    ui.advance(ms(1000));
    let draft = ui.id_of("Second thoughts");
    ui.key("cmd-shift-backspace");
    ui.wait(ms(350));
    ui.key_logs(
        "enter",
        "⇧⌘⌫ and Return discard it",
        &format!("discarded draft {draft}"),
    )?;
    ui.wait(ms(300));
    ui.key_logs(
        "cmd-z",
        "⌘Z writes on",
        &format!("opened compose (Draft({draft}))"),
    )?;
    ui.wait(ms(500));
    ui.shot("writing-again");
    ui.type_text(" Again.");
    ui.key_logs("escape", "Escape keeps it", "closed compose")?;
    let body = ui.sql(&format!("select body from emails where id = {draft}"));
    ui.equals("whole, and gone on with", body, "Hello. Again.".into())?;

    ui.step("An answer comes in to an archived thread: ⌘Z leaves it there, and says so");
    ui.key_logs("!", "⇧1: Inbox", "showed tab inbox")?;
    let found = ui.select(q4);
    ui.check("Q4 numbers, in Sort through", found)?;
    ui.key_logs("d", "d puts it in Get back to", "to later")?;
    ui.land();
    ui.key_logs("shift-d", "⇧D: Get back to", "showed tab later")?;
    let found = ui.select(q4);
    ui.check("it's there", found)?;
    ui.key_logs("a", "a archives it", "archived email")?;
    ui.land();
    let answer = ui.deliver_reply(q4, "sarah.chen@northwind.io", "Re: Q4 numbers", "One more.");
    ui.equals("in Sort through", ui.mailbox_of(answer), "inbox".into())?;
    ui.key_logs(
        "cmd-z",
        "⌘Z leaves it",
        &format!("left email {q4} in thread"),
    )?;
    ui.equals("in Sort through still", ui.mailbox_of(q4), "inbox".into())?;
    let went = ui.log_since(&format!("went to email {answer} in inbox"));
    ui.check("the page goes there, it selected", went)?;
    ui.wait(ms(500));
    ui.shot("left-where-it-is");
    ui.key_logs(
        "enter",
        "Return: OK",
        "closed this thread stays where it is",
    )?;
    ui.log_mark();
    ui.key("cmd-shift-z");
    let redone = ui.log_since("redid");
    ui.check("nothing to do again", !redone)?;
    ui.key_logs(
        "cmd-z",
        "⌘Z again undoes the one before it",
        &format!("undid Moved to Get back to of email {q4}"),
    )?;
    ui.land();
    Ok(())
}

/// A reply kept: shown in its thread, gone on with, sent.
pub fn kept_reply(ui: &mut Ui) -> Checked {
    let ms = Duration::from_millis;
    let dinner = ui.id_of("Večera v sobotu?");
    let before: i64 = drafts(ui).parse().unwrap();
    ui.load_spelling();

    ui.step("A reply closed is a line under the message it answers");
    let found = ui.select(dinner);
    ui.check("Jana's message", found)?;
    ui.key_logs(
        "enter",
        "Return opens it",
        &format!("opened email {dinner}"),
    )?;
    ui.key_logs("r", "r starts a reply", "opened compose (Reply")?;
    ui.wait(ms(500));
    ui.type_text("See you there.");
    ui.advance(ms(1000));
    let draft: i64 = ui
        .sql(&format!(
            "select id from emails where role = 'draft' and in_reply_to = {dinner}"
        ))
        .parse()
        .unwrap();
    let line = format!("draft {draft} under email {dinner} it answers");
    let shown = ui.at_since(&line).is_some();
    ui.check("no line while it's written", !shown)?;
    ui.key_logs("escape", "Escape closes it", "closed compose")?;
    ui.wait(ms(1300));
    let shown = ui.at_since(&line).is_some();
    ui.check("Draft, and what's written, under Jana's message", shown)?;
    ui.shot("draft-line");

    ui.step("r goes on with it, not another; so does a click on the line");
    let on = format!("opened compose (Draft({draft}))");
    ui.key_logs("r", "r on her message", &on)?;
    ui.wait(ms(500));
    ui.shot("reply-again");
    ui.type_text(" Promise.");
    ui.advance(ms(1000));
    ui.key_logs("escape", "Escape", "closed compose")?;
    ui.equals("one draft still", drafts(ui), (before + 1).to_string())?;
    let body = ui.sql(&format!("select body from emails where id = {draft}"));
    let whole = body.starts_with("See you there. Promise.") && body.contains("\n> Ahoj,");
    ui.check("gone on with, its quote under it", whole)?;
    ui.wait(ms(1300));
    let at = ui.at(&line).expect("the line drawn");
    ui.log_mark();
    ui.click(at);
    ui.check("a click goes on with it too", ui.log_since(&on))?;
    ui.key_logs("escape", "Escape", "closed compose")?;
    ui.key_logs("escape", "Escape: the list", "showed list")?;
    ui.key_logs("r", "r on her row, in the list, too", &on)?;
    ui.wait(ms(500));

    ui.step("Written here, it isn't written in another window as well");
    ui.key_logs("escape", "Escape", "closed compose")?;
    ui.land();
    ui.key_logs("r", "r", &on)?;
    let elsewhere = ui.replying_elsewhere(dinner);
    ui.check("not from her message's own window", !elsewhere)?;
    let said = ui.log_has(&format!("draft {draft} is being written in another window"));
    ui.check("which leaves it to the one it's in", said)?;
    ui.key_logs("escape", "Escape", "closed compose")?;
    ui.land();

    ui.step("Discarded and brought back with ⌘Z, it's written on, in its thread");
    ui.key_logs("r", "r", &on)?;
    ui.key("cmd-shift-backspace");
    ui.wait(ms(350));
    ui.key_logs("enter", "discarded", &format!("discarded draft {draft}"))?;
    ui.wait(ms(300));
    let gone = ui.at_since(&line).is_none();
    ui.check("no line for it", gone)?;
    ui.key_logs("cmd-z", "⌘Z", &on)?;
    let page = ui.log_since("showed compose");
    ui.check("not on a page of its own", !page)?;
    ui.key_logs("escape", "Escape", "closed compose")?;
    ui.land();

    ui.step("Opened from Drafts and sent, it's in its thread still, under Sent");
    ui.key_logs("@", "⇧2: Writings", "showed tab sent")?;
    ui.key_logs("shift-d", "⇧D: Drafts", "showed tab drafts")?;
    let found = ui.select(draft);
    ui.check("the reply, there", found)?;
    ui.key_logs("enter", "Return goes on with it", &on)?;
    ui.wait(ms(800));
    ui.key_logs(
        "cmd-enter",
        "⌘Return sends it",
        &format!("sent email {draft}"),
    )?;
    ui.wait(ms(1300));
    ui.equals("under Sent now", ui.pulled_out(), "sent".into())?;
    let left = ui.log_since("showed list") || ui.log_since("showed tab");
    ui.check("the page still its thread", !left)?;
    let line = ui.at_since(&line).is_some();
    ui.check("no line under Jana's message", !line)?;
    ui.shot("sent-from-drafts");
    ui.key_logs("escape", "Escape: Sent's list", "showed list")?;
    ui.equals("it selected", ui.selected(), Some(draft))?;
    ui.key_logs(
        "cmd-[",
        "⌘[: its thread again",
        &format!("went back to email {draft}"),
    )?;
    ui.key_logs("cmd-[", "⌘[: Drafts, before it", "went back to list drafts")?;
    ui.equals("none kept", drafts(ui), before.to_string())
}
