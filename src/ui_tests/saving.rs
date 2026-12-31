//! What's written is saved, and only that: typed without a pause it's saved all the same; a reply
//! or a forward emptied again is as one that was only opened, with no draft kept, but for a file
//! attached to it; a draft opened and closed again isn't written, and stays where it is.

use std::time::Duration;

use super::attachments::{PHOTOS, photo_files, select};
use super::{Checked, MAIL, Ui};
use crate::compose::PanelFiles;

fn drafts(ui: &Ui) -> String {
    ui.sql(&format!(
        "select count(*) from {MAIL} where mailbox = 'drafts'"
    ))
}

pub fn run(ui: &mut Ui) -> Checked {
    let ms = Duration::from_millis;
    let dinner = ui.id_of("Večera v sobotu?");
    let before = drafts(ui);

    ui.step("Typed without a pause, it's saved every few seconds");
    ui.key_logs("cmd-n", "⌘N starts a new message", "opened compose (New)")?;
    ui.wait(ms(500));
    ui.key("tab");
    ui.type_text("Nonstop");
    ui.key("tab");
    for word in 0..20 {
        ui.type_text(&format!("word{word} "));
        ui.advance(ms(300));
    }
    let saved = ui.sql("select body from emails where subject = 'Nonstop'");
    ui.check("most of it is saved", saved.contains("word10"))?;
    ui.key_logs("escape", "Escape closes it", "closed compose")?;
    let saved = ui.sql("select body from emails where subject = 'Nonstop'");
    ui.check("all of it, closed", saved.contains("word19"))?;
    ui.wait(ms(1300));

    ui.step("A draft with no text, opened and closed: not written again");
    let id = ui.id_of("Nonstop");
    let row = |ui: &Ui| {
        ui.sql(&format!(
            "select received_at, html, rich is null from emails where id = {id}"
        ))
    };
    // As one from the server is, written in another app some time ago.
    ui.execute(&format!(
        "update emails set body = '', rich = null, html = '<p></p>',
           received_at = strftime('%Y-%m-%dT%H:%M:%fZ', received_at, '-1 day') where id = {id}"
    ));
    let was = row(ui);
    ui.key_logs("shift-1", "⇧1 goes to the Inbox", "open tab: inbox")?;
    ui.key_logs("@", "⇧2: Writings", "showed tab sent")?;
    ui.key_logs("shift-d", "⇧D: Drafts", "showed tab drafts")?;
    let found = select(ui, id);
    ui.check("the draft, there", found)?;
    let on = format!("opened compose (Draft({id}))");
    ui.key_logs("enter", "Return opens it", &on)?;
    ui.wait(ms(1000));
    ui.key_logs("escape", "Escape closes it", "closed compose")?;
    ui.equals("as it was", row(ui), was)?;
    ui.wait(ms(1300));
    ui.key_logs("shift-1", "⇧1 goes to the Inbox", "open tab: inbox")?;
    let before = (before.parse::<i64>().unwrap() + 1).to_string();
    ui.equals("one more draft than there were", drafts(ui), before.clone())?;

    ui.step("A reply emptied again is as one only opened: no draft of it");
    let found = select(ui, dinner);
    ui.check("Jana's message", found)?;
    ui.key_logs(
        "enter",
        "Return opens it",
        &format!("opened email {dinner}"),
    )?;
    // Emptied before it's saved, then once it was.
    for saved in [false, true] {
        ui.key_logs("r", "r starts a reply", "opened compose (Reply")?;
        ui.wait(ms(500));
        ui.type_text("A");
        if saved {
            ui.advance(ms(1000));
            let draft = ui.log_since("saved draft ");
            ui.check("saved", draft)?;
        }
        ui.key("backspace");
        ui.key_logs("escape", "Escape closes it", "closed compose")?;
        ui.equals("no draft kept", drafts(ui), before.clone())?;
        let flew = ui.log_since("flew ");
        ui.check("no envelope flies to Drafts", !flew)?;
        ui.wait(ms(300));
    }
    ui.shot("reply-emptied");

    ui.step("Nor of a forward; but one with a file attached is kept");
    ui.key_logs("escape", "Escape: the list", "showed list")?;
    let files = photo_files();
    let (photos, _) = ui.deliver_html("maria@acme-design.com", "Site photos", PHOTOS, &files);
    let found = select(ui, photos);
    ui.check("Maria's photos", found)?;
    ui.key_logs("f", "f forwards them", "opened compose (Forward")?;
    ui.wait(ms(500));
    ui.type_text("jana");
    ui.advance(ms(1000));
    ui.key("backspace backspace backspace backspace");
    ui.key_logs("escape", "Escape closes it", "closed compose")?;
    ui.equals("no draft kept", drafts(ui), before.clone())?;
    ui.wait(ms(300));
    let plan = ui.file("floor-plan.pdf");
    std::fs::write(&plan, b"%PDF-1.4 the floor plan").unwrap();
    ui.cx.update(|cx| cx.set_global(PanelFiles(vec![plan])));
    ui.key_logs("f", "f forwards them", "opened compose (Forward")?;
    ui.wait(ms(500));
    ui.key("cmd-shift-a");
    ui.key_logs("escape", "Escape closes it", "closed compose")?;
    let kept = ui.sql(
        "select group_concat(name, ', ') from attachments where email_id =
           (select id from emails where subject = 'Fwd: Site photos')",
    );
    ui.equals(
        "kept, with all of its files",
        kept,
        "IMG_4278.jpg, plan.png, logo.png, notes.pdf, floor-plan.pdf".into(),
    )
}
