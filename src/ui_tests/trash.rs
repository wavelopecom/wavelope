//! The Trash: Permanently delete this thread, under a thread there, and Permanently delete all,
//! under its list, each clicked, or the list's with ⌘⌫, asking first (Escape, then Return). A new
//! sender going with the last of their mail, the page back from theirs. What's been there 30 days
//! going as the app starts is the VM's (a relaunch).

use std::time::Duration;

use super::{Checked, MAIL, Ui};

pub fn run(ui: &mut Ui) -> Checked {
    ui.key_logs("@", "Writings, on Sent", "showed tab sent")?;
    ui.key_logs("shift-d", "⇧D: Drafts", "showed tab drafts")?;
    let draft = ui.selected().expect("a draft");
    ui.key_logs(
        "t enter",
        "Delete an unrelated draft",
        &format!("deleted draft {draft} for good"),
    )?;
    let lunch = ui.id_of("Lunch moved to Thursday");
    let in_trash = format!("select count(*) from {MAIL} where mailbox = 'trash'");

    ui.step(
        "Permanently delete this thread, under a thread in the Trash, deletes it for good, after asking",
    );
    ui.key_logs("!", "⇧1: the Inbox", "showed tab inbox")?;
    ui.key_logs("shift-t", "⇧T shows the Trash", "showed tab trash")?;
    let mailbox = ui.mailbox_of(lunch);
    ui.equals("the sample's lunch is there", mailbox.as_str(), "trash")?;
    ui.key("shift-g");
    let selected = ui.selected();
    ui.equals("G: the lunch, the oldest", selected, Some(lunch))?;
    ui.key_logs("enter", "Return opens it", &format!("opened email {lunch}"))?;
    let button = format!("delete thread button of email {lunch}");
    let shown = ui.log_since(&format!("{button} at "));
    ui.check("Permanently delete this thread is on the page", shown)?;
    let centered = ui.centered_under(&button, &format!("text of email {lunch}"));
    ui.check("under it, in the middle", centered)?;
    ui.wait(Duration::from_millis(800));
    ui.shot("delete-thread");
    ui.log_mark();
    ui.key("cmd-backspace");
    ui.wait(Duration::from_millis(300));
    let asked = ui.log_since("asked about");
    ui.check("⌘⌫ on a thread asks nothing: it's the list's", !asked)?;
    let position = ui.at(&button).expect("the button's place");
    ui.log_mark();
    ui.click(position);
    let asked = ui.log_since(&format!("asked about deleting the thread of email {lunch}"));
    ui.check("it asks first", asked)?;
    ui.wait(Duration::from_millis(400));
    let pointed = ui.log_since("question points at the subject");
    ui.check("in a bubble under the thread's subject", pointed)?;
    ui.shot("delete-thread-question");
    ui.key_logs(
        "escape",
        "Escape: no",
        &format!("cancelled deleting the thread of email {lunch}"),
    )?;
    let mailbox = ui.mailbox_of(lunch);
    ui.equals("it's still there", mailbox.as_str(), "trash")?;
    ui.log_mark();
    ui.click(position);
    let asked = ui.log_since(&format!("asked about deleting the thread of email {lunch}"));
    ui.check("it asks again", asked)?;
    ui.key_logs(
        "enter",
        "Return: deleted for good",
        &format!("deleted the thread of email {lunch} for good: 1 emails"),
    )?;
    let count = ui.sql(&format!("select count(*) from emails where id = {lunch}"));
    ui.equals("gone from the database", count.as_str(), "0")?;
    let list = ui.log_since("showed list");
    ui.check("the page goes back to the Trash's list", list)?;
    let selected = ui.selected().expect("a message selected");
    let mailbox = ui.mailbox_of(selected);
    ui.equals(
        "with the row before it selected, the last now",
        mailbox.as_str(),
        "trash",
    )?;

    ui.step(
        "The Trash keeps mail 30 days; Permanently delete all, under it, deletes all of it for good, after asking",
    );
    ui.key_logs("shift-t", "⇧T shows the Trash", "showed tab trash")?;
    let title = ui.log_has("title trash at ");
    ui.check("its name over it", title)?;
    let note = ui.log_has("note of trash at ");
    ui.check("and how long it keeps mail under that", note)?;
    let trashed: usize = ui.sql(&in_trash).parse().unwrap();
    ui.check("with mail in it", trashed > 0)?;
    ui.key("shift-g");
    let last = ui.selected().expect("a message selected");
    let shown = ui.log_has("empty trash button at ");
    ui.check("Permanently delete all is on the page", shown)?;
    let centered = ui.centered_under("empty trash button", &format!("email {last} in the list"));
    ui.check("under the last, in the middle", centered)?;
    ui.wait(Duration::from_millis(800));
    ui.shot("trash");
    let position = ui.at("empty trash button").expect("the button's place");
    ui.log_mark();
    ui.click(position);
    let asked = ui.log_since("asked about emptying the trash");
    ui.check("it asks first", asked)?;
    ui.wait(Duration::from_millis(400));
    ui.shot("empty-trash-question");
    ui.key_logs("escape", "Escape: no", "cancelled emptying the trash")?;
    let count: usize = ui.sql(&in_trash).parse().unwrap();
    ui.equals("the Trash keeps it all", count, trashed)?;
    ui.key_logs(
        "cmd-backspace",
        "⌘⌫ asks the same",
        "asked about emptying the trash",
    )?;
    ui.wait(Duration::from_millis(400));
    let pointed = ui.log_since("question points at the empty-trash button");
    ui.check("beside the button too", pointed)?;
    ui.key_logs(
        "cmd-backspace",
        "⌘⌫ again answers nothing",
        "key cmd-backspace",
    )?;
    let count: usize = ui.sql(&in_trash).parse().unwrap();
    ui.equals("the Trash still keeps it all", count, trashed)?;
    ui.key_logs(
        "enter",
        "Return: everything in it deleted for good",
        &format!("emptied the trash: {trashed} emails"),
    )?;
    let count: usize = ui.sql(&in_trash).parse().unwrap();
    ui.equals("nothing left in it", count, 0)?;
    let drawn = ui.log_since("drawing of empty trash at ");
    ui.check("its list says so, with its drawing", drawn)?;
    ui.wait(Duration::from_millis(800));
    ui.shot("trash-emptied");
    ui.key_logs(
        "cmd-z",
        "Emptying Trash preserves draft undo",
        &format!("undid Deleted the draft of email {draft}"),
    )?;
    let mailbox = ui.mailbox_of(draft);
    ui.equals("Restored to Drafts", mailbox.as_str(), "drafts")?;
    a_new_sender_goes(ui)
}

/// The last of a new sender's mail deleted for good from their page, they go with it, and the
/// page goes back to where theirs was opened from.
fn a_new_sender_goes(ui: &mut Ui) -> Checked {
    let nora = "nora@example.org";
    let count = format!("select count(*) from contact_addresses where address = '{nora}'");
    for from_index in [true, false] {
        ui.step(match from_index {
            true => "A new sender goes with the last of their mail deleted for good: from their page, opened from New senders, back to it",
            false => "Written again, they're a new sender again; opened from their message, back to Sort through",
        });
        let id = ui.deliver(nora, "Hello from Nora");
        let contact = ui.sql(&format!(
            "select contact_id from contact_addresses where address = '{nora}'"
        ));
        let shown = format!("showed contact {contact}");
        if from_index {
            ui.key_logs("$", "⇧4: Contacts", "showed tab contacts")?;
            ui.key_logs("shift-s", "⇧S: New senders", "showed drawer new senders")?;
            for _ in 0..20 {
                if ui.selected_contact().as_deref() != Some(contact.as_str()) {
                    ui.key("j");
                }
            }
            ui.key_logs("enter", "Return on them: their page", &shown)?;
        } else {
            ui.key_logs("!", "⇧1: the Inbox", "showed tab inbox")?;
            ui.key("g");
            ui.key_logs("enter", "their message", &format!("opened email {id}"))?;
            let name = ui.at(&format!("name of email {id}")).expect("their name");
            ui.log_mark();
            ui.click(name);
            let page = ui.log_since(&shown);
            ui.check("a click on their name: their page", page)?;
        }
        ui.key_asked(
            "t",
            &format!("moving email {id} to trash"),
            "t on their page: their message to the Trash",
            &format!("moved email {id} to trash"),
        )?;
        ui.equals("they're still there", ui.sql(&count).as_str(), "1")?;
        ui.wait(Duration::from_millis(1300));
        ui.key_logs("enter", "Return opens it", &format!("opened email {id}"))?;
        let button = ui.at(&format!("delete thread button of email {id}"));
        ui.log_mark();
        ui.click(button.expect("the button's place"));
        ui.key_logs(
            "enter",
            "Permanently delete this thread, Return: they go with it",
            &format!("deleted contact {contact}, a new sender with no mail left"),
        )?;
        ui.equals("their address too", ui.sql(&count).as_str(), "0")?;
        let back = ui.log_since(&format!("went back from contact {contact}"));
        let index = ui.log_since("showed contacts");
        ui.equals("back to the index only if from there", index, from_index)?;
        ui.equals("or to the list their message was in", back, !from_index)?;
        ui.wait(Duration::from_millis(800));
        ui.shot(match from_index {
            true => "new-sender-gone-to-index",
            false => "new-sender-gone-to-inbox",
        });
        ui.log_mark();
        ui.key("cmd-[");
        let theirs = ui.log_since(&format!("went back to contact {contact}"));
        ui.check("⌘[ passes over their page", !theirs)?;
    }
    Ok(())
}
