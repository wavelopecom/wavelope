//! A draft whose message changes under its editor: deleted on the server while it's written, the
//! band says so, what goes on being written is kept as a new draft (⌘W closes it, the second
//! ⌘Return sends it), and one there's nothing left of to discard just closes. Sent from another
//! window, ⇧⌘⌫ leaves the sent message alone. A forward whose files can't be kept isn't saved
//! without them, nor sent: ⌘Return again sends it with them all. One of a message whose file is
//! nowhere any more says so before it goes.

use std::time::Duration;

use super::attachments::{PHOTOS, photo_files};
use super::{Checked, MAIL, Ui};
use crate::store::{JmapEmailId, StoreContext as _};

/// Starts a message to Marek about `subject`, saying `Hello`, saved: its draft.
fn write(ui: &mut Ui, subject: &str) -> Result<i64, super::Failed> {
    ui.key_logs("cmd-n", "⌘N starts a new message", "opened compose (New)")?;
    ui.wait(Duration::from_millis(500));
    ui.type_text("marek@vesely.sk");
    // Past Cc and Bcc, hidden, to the subject.
    ui.key("tab");
    ui.type_text(subject);
    ui.key("tab");
    ui.type_text("Hello");
    ui.advance(Duration::from_millis(1000));
    Ok(ui.id_of(subject))
}

/// The server had draft `id`, all of it, and deletes it.
fn delete_on_server(ui: &mut Ui, id: i64) {
    ui.execute(&format!(
        "update emails set jmap_id = 'gone{id}' where id = {id};
         delete from pending_changes where email_id = {id};"
    ));
    let gone: JmapEmailId = format!("gone{id}").parse().unwrap();
    ui.cx.update(|cx| {
        let deleted = cx.store().server_destroyed(&gone);
        assert!(deleted.unwrap(), "the draft is still here");
        crate::mail::changed_on_server(cx);
    });
    ui.settle();
}

pub fn run(ui: &mut Ui) -> Checked {
    let ms = Duration::from_millis;
    let drafts = |ui: &Ui, subject: &str| {
        ui.sql(&format!(
            "select body from {MAIL} where mailbox = 'drafts' and subject = '{subject}'"
        ))
    };

    ui.step("Deleted on the server while it's written: what's written is kept as a new draft");
    let id = write(ui, "Plans")?;
    delete_on_server(ui, id);
    ui.equals("gone from here too", drafts(ui, "Plans"), String::new())?;
    let said = ui.at_since("draft gone note").is_some();
    ui.check("said over the band", said)?;
    ui.shot("draft-gone");
    ui.type_text(" again");
    ui.key_logs("cmd-w", "⌘W closes it", "closed compose")?;
    ui.equals("kept, whole", drafts(ui, "Plans"), "Hello again".into())?;
    ui.wait(ms(1300));

    ui.step("Deleted there with nothing written since: there's none to keep, or to discard");
    let id = write(ui, "Nothing more")?;
    delete_on_server(ui, id);
    ui.key_logs("cmd-w", "⌘W closes it", "closed compose")?;
    let kept = drafts(ui, "Nothing more");
    ui.equals("it stays deleted", kept, String::new())?;
    ui.wait(ms(1300));
    let id = write(ui, "Discarded")?;
    delete_on_server(ui, id);
    ui.type_text(" and more");
    ui.key_logs(
        "cmd-shift-backspace",
        "⇧⌘⌫ asks: what's written since is lost",
        &format!("asked about discarding draft {id}"),
    )?;
    ui.wait(ms(400));
    ui.shot("discard-lost");
    ui.key_logs("enter", "Return discards it", "showed list")?;
    let kept = drafts(ui, "Discarded");
    ui.equals("and it stays deleted", kept, String::new())?;

    ui.step("Sent from another window: ⇧⌘⌫ closes it, the sent message left alone");
    let id = write(ui, "Sent elsewhere")?;
    ui.execute(&format!("update emails set role = 'sent' where id = {id}"));
    ui.key_logs("cmd-shift-backspace", "⇧⌘⌫", "showed list")?;
    ui.equals("still sent", ui.mailbox_of(id), "sent".into())?;

    ui.step(
        "Gone from the server (sent in another app, maybe): ⌘Return points at that first, then sends it",
    );
    let id = write(ui, "Sent anyway")?;
    delete_on_server(ui, id);
    ui.type_text(" there");
    ui.advance(ms(1000));
    ui.key_logs(
        "cmd-enter",
        "⌘Return doesn't send it",
        "refused sending: its draft is gone",
    )?;
    ui.wait(ms(80));
    ui.shot("draft-gone-pointed-at");
    ui.wait(ms(500));
    let kept = drafts(ui, "Sent anyway");
    ui.equals("a draft still, whole", kept, "Hello there".into())?;
    ui.key_logs("cmd-enter", "⌘Return again sends it", "sent email")?;
    let sent = ui.id_of("Sent anyway");
    ui.equals("in Sent", ui.mailbox_of(sent), "sent".into())?;
    ui.wait(ms(1300));

    ui.step("A subject another app left a line break in is one line here, and can be sent");
    let id = write(ui, "Two lines")?;
    ui.key_logs("cmd-w", "⌘W closes it", "closed compose")?;
    ui.wait(ms(1300));
    ui.execute(&format!(
        "update emails set subject = 'Two' || char(10) || 'lines' where id = {id}"
    ));
    let found = ui.select(id);
    ui.check("in Drafts", found)?;
    ui.key_logs("enter", "Return opens it", "opened compose")?;
    ui.wait(ms(500));
    ui.key_logs("cmd-enter", "⌘Return sends it", "sent email")?;
    let subject = ui.sql(&format!("select subject from emails where id = {id}"));
    ui.equals("its subject on one line", subject, "Two lines".into())?;
    ui.wait(ms(1300));

    ui.step("A forward whose files can't be kept isn't saved or sent without them");
    let files = photo_files();
    let (photos, _) = ui.deliver_html("maria@acme-design.com", "Site photos", PHOTOS, &files);
    ui.key_logs("shift-1", "⇧1 goes to the Inbox", "open tab: inbox")?;
    ui.wait(ms(300));
    let found = ui.select(photos);
    ui.check("Maria's photos, in the inbox", found)?;
    ui.execute(
        "CREATE TRIGGER reject_files BEFORE INSERT ON attachments
         BEGIN SELECT RAISE(ABORT, 'test write failure'); END;",
    );
    ui.key_logs("f", "f forwards them", "opened compose (Forward")?;
    ui.wait(ms(500));
    ui.type_text("tom@acme-design.com");
    ui.log_mark();
    ui.key("cmd-enter");
    let sent = ui.log_since("sent email");
    ui.check("⌘Return doesn't send it", !sent)?;
    let count = |ui: &Ui| ui.sql("select count(*) from emails where subject = 'Fwd: Site photos'");
    ui.equals("nor is it kept without them", count(ui), "0".into())?;
    ui.shot("forward-not-saved");
    ui.execute("DROP TRIGGER reject_files");
    ui.key_logs("cmd-enter", "⌘Return again sends it", "sent email")?;
    let names = ui.sql(
        "select group_concat(name, ', ') from attachments where email_id =
           (select id from emails where subject = 'Fwd: Site photos')",
    );
    ui.equals(
        "with all of its files",
        names,
        "IMG_4278.jpg, plan.png, logo.png, notes.pdf".into(),
    )?;
    ui.wait(ms(1300));

    ui.step("A file to forward that's nowhere any more is said before the message goes, not after");
    let (lost, ids) = ui.deliver_html("maria@acme-design.com", "Lost notes", PHOTOS, &files);
    let notes = ids[3];
    ui.execute(&format!(
        "update attachments set path = null, blob_id = null where id = {notes}"
    ));
    let refused = "refused sending: a file it had is gone";
    // Saved first by Send itself, then as it's written, the file missed under the forward.
    for at_once in [true, false] {
        ui.key_logs("shift-1", "⇧1 goes to the Inbox", "open tab: inbox")?;
        ui.wait(ms(300));
        let found = ui.select(lost);
        ui.check("Maria's notes, in the inbox", found)?;
        ui.key_logs("f", "f forwards them", "opened compose (Forward")?;
        ui.wait(ms(500));
        ui.type_text("tom@acme-design.com");
        if !at_once {
            ui.advance(ms(1000));
        }
        ui.key_logs("cmd-enter", "⌘Return says it's gone", refused)?;
        let sent = ui.log_since("sent email");
        ui.check("and doesn't send it", !sent)?;
        // Past when a save still to come would have been: what it says stays.
        ui.wait(ms(900));
        ui.shot("file-lost");
        ui.key_logs("cmd-enter", "⌘Return again, knowing", "sent email")?;
        ui.wait(ms(1300));
    }
    Ok(())
}
