//! Landing on what was just done. ⌘Z and ⇧⌘Z from another page go to the list what they put back
//! (or did again) is in, it selected: a message archived, two marked, one marked read, a contact
//! moved; a message discarded as it was written is written on. Already on the page, the page
//! stays.

use std::time::Duration;

use super::{Checked, MAIL, Ui};

pub fn run(ui: &mut Ui) -> Checked {
    let ms = Duration::from_millis;
    let build = ui.id_of("[wavelope] Build failed on main");
    let q4 = ui.id_of("Q4 numbers");
    let row = |ui: &Ui, id: i64| ui.selected().is_some_and(|row| ui.same_thread(row, id));
    let went = |id: i64, to: &str| format!("went to email {id} in {to}");

    ui.step("Archived in Sort through, then ⌘Z from News: back to Sort through, it selected");
    let found = super::attachments::select(ui, build);
    ui.check("the build, in Sort through", found)?;
    ui.key_logs("a", "a archives it", &format!("archived email {build}"))?;
    ui.wait(ms(1300));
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
    ui.wait(ms(1300));

    ui.step("With another message open, ⌘Z goes from it to the list");
    ui.key_logs("a", "a archives it", &format!("archived email {build}"))?;
    ui.wait(ms(1300));
    let found = super::attachments::select(ui, q4);
    ui.check("the Q4 numbers", found)?;
    ui.key_logs("enter", "Return opens them", &format!("opened email {q4}"))?;
    ui.wait(ms(500));
    ui.key_logs("cmd-z", "⌘Z puts the build back", &went(build, "inbox"))?;
    ui.check("it selected in the list", row(ui, build))?;
    ui.wait(ms(1300));

    ui.step("On the page already, the page stays: in the list, and in its thread");
    ui.key_logs("a", "a archives it", &format!("archived email {build}"))?;
    ui.wait(ms(1300));
    ui.key_logs("cmd-z", "⌘Z in the list", "undid Archived")?;
    ui.check("the page stays", !ui.log_since("showed tab"))?;
    ui.wait(ms(1300));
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
    ui.wait(ms(1300));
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
    ui.wait(ms(1000));

    ui.step("A contact moved, ⌘Z from the Inbox: New senders' index, their card selected");
    ui.key_logs("$", "⇧4: Contacts", "showed tab contacts")?;
    ui.key_logs("shift-s", "⇧S: New senders", "showed drawer new senders")?;
    let contact = ui.selected_contact().expect("a new sender selected");
    ui.key_logs(
        "q",
        "q approves them",
        &format!("moved contact {contact} to drawer approved"),
    )?;
    ui.wait(ms(1300));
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
    ui.wait(ms(1300));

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
    ui.equals("whole, and gone on with", body, "Hello. Again.".into())
}
