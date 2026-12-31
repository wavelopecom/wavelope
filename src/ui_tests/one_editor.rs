//! One editor for each draft: a reply left open on a page gone from is saved, and closes there, as
//! its draft is opened again, from Drafts or from its message. Back on that page, nothing written
//! since is written over, and what's been sent isn't there to send again.

use std::time::Duration;

use super::{Checked, MAIL, Ui};

/// The mouse's back button (⌘[ is the text's own) till the page is message `id`'s, from a list.
fn back_to(ui: &mut Ui, id: i64) -> Checked {
    ui.log_mark();
    let back = format!("went back to email {id}");
    for _ in 0..6 {
        ui.side_button(false);
        if ui.log_since(&back) {
            break;
        }
    }
    let there = ui.log_since(&back);
    ui.check("back, to its message as it was left", there)?;
    ui.wait(Duration::from_millis(1300));
    Ok(())
}

pub fn run(ui: &mut Ui) -> Checked {
    let ms = Duration::from_millis;
    let dinner = ui.id_of("Večera v sobotu?");
    let started = |ui: &Ui, id: i64| {
        let text = ui.sql(&format!("select body from emails where id = {id}"));
        text.split("\n\n").next().unwrap_or_default().to_string()
    };
    ui.load_spelling();

    ui.step("A reply begun, and left open for another tab: saved");
    let found = ui.select(dinner);
    ui.check("Jana's message", found)?;
    ui.key_logs(
        "enter",
        "Return opens it",
        &format!("opened email {dinner}"),
    )?;
    ui.key_logs("r", "r starts a reply", "opened compose (Reply")?;
    ui.wait(ms(500));
    ui.type_text("One.");
    // Its text has the keyboard: the tab is the mouse's to go to.
    let tab = ui.at("tab writings").expect("the Writings tab");
    ui.log_mark();
    ui.click(tab);
    let sent = ui.log_since("showed tab sent");
    ui.check("a click on Writings leaves it", sent)?;
    let draft: i64 = ui
        .sql(&format!(
            "select id from emails where role = 'draft' and in_reply_to = {dinner}"
        ))
        .parse()
        .unwrap();
    ui.equals("saved as it's left", started(ui, draft), "One.".into())?;

    ui.step("Gone on with from Drafts, then back to the page it was begun on");
    ui.key_logs("shift-d", "⇧D: Drafts", "showed tab drafts")?;
    let found = ui.select(draft);
    ui.check("the reply, there", found)?;
    let on = format!("opened compose (Draft({draft}))");
    ui.key_logs("enter", "Return goes on with it", &on)?;
    ui.wait(ms(800));
    // The keyboard's in it: the one closing elsewhere hasn't taken it.
    ui.type_text(" Two.");
    ui.advance(ms(1000));
    ui.equals("written on", started(ui, draft), "One. Two.".into())?;
    back_to(ui, dinner)?;
    ui.shot("back-where-it-began");
    let line = ui.at(&format!("draft {draft} under email {dinner} it answers"));
    ui.check("no reply open there: its draft's line", line.is_some())?;
    ui.key("r");
    ui.wait(ms(500));
    ui.type_text(" Three.");
    ui.advance(ms(1000));
    ui.equals(
        "written on there, nothing written since is lost",
        started(ui, draft),
        "One. Two. Three.".into(),
    )?;
    ui.shot("written-on");

    ui.step("Sent from Drafts, it isn't open on the page it was left on, to send again");
    let tab = ui.at("tab writings").expect("the Writings tab");
    ui.click(tab);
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
    back_to(ui, dinner)?;
    ui.shot("back-after-sending");
    ui.log_mark();
    ui.key("cmd-enter");
    let again = ui.log_since("sent email");
    ui.check("⌘Return there sends nothing", !again)?;
    let kept = ui.sql(&format!(
        "select count(*) from {MAIL} where in_reply_to = {dinner} and role = 'draft'"
    ));
    ui.equals("no draft of it kept", kept, "0".into())?;
    ui.key_logs("r", "r there", "opened compose (Reply")?;
    ui.wait(ms(500));
    ui.key_logs("escape", "a new reply, closed", "closed compose")?;

    ui.step("Left open on a page gone from, it's gone on with in the message's own window");
    ui.key_logs("r", "r there", "opened compose (Reply")?;
    ui.wait(ms(500));
    ui.type_text("Four.");
    ui.advance(ms(1000));
    let elsewhere = ui.replying_elsewhere(dinner);
    ui.check("not while it's on the page", !elsewhere)?;
    let tab = ui.at("tab writings").expect("the Writings tab");
    ui.click(tab);
    let elsewhere = ui.replying_elsewhere(dinner);
    ui.check("once it isn't", elsewhere)?;
    let kept = ui.sql(&format!(
        "select count(*) || ' ' || substr(max(body), 1, 5) from {MAIL}
         where in_reply_to = {dinner} and role = 'draft'"
    ));
    ui.equals("one draft of it, as it was written", kept, "1 Four.".into())
}
