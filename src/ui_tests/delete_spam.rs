//! `t` in Spam: deleted for good after asking (Escape, then Return), never moved to the Trash, ⌘Z
//! with nothing to put back. On a row, which goes; on an open thread, whose page goes on to the
//! next, powering through; on rows marked; and among a search's results, where the rest go to the
//! Trash. My reply in a thread there stays in Sent. In a window of its own it's the VM's.

use std::time::Duration;

use super::{Checked, Ui};
use crate::store::Mailbox;

const IN_SPAM: &str = "select count(*) from emails e join threads t on t.id = e.thread_id
                       where t.mailbox = 'junk'";

pub fn run(ui: &mut Ui) -> Checked {
    let ms = Duration::from_millis;
    let left = |ui: &Ui, id: i64| ui.sql(&format!("select count(*) from emails where id = {id}"));

    ui.step("t on a row in Spam asks, and deletes it for good, not to the Trash");
    ui.key_logs("shift-x", "⇧X shows Spam", "showed tab junk")?;
    let first = ui.selected().expect("a message selected");
    ui.wait(ms(300));
    let asked = format!("deleting email {first} from spam for good");
    ui.key_logs("t", "t asks first", &format!("asked about {asked}"))?;
    ui.wait(ms(400));
    let pointed = ui.log_since(&format!("question points at the row of email {first}"));
    ui.check("in a bubble under its row", pointed)?;
    ui.shot("question");
    ui.key_logs("escape", "Escape: no", &format!("cancelled {asked}"))?;
    ui.equals("it's still there", ui.mailbox_of(first).as_str(), "junk")?;
    ui.key_asked(
        "t",
        &asked,
        "deleted for good",
        "deleted 1 emails from spam for good",
    )?;
    let trashed = ui.log_since("to trash");
    ui.check("not moved to the Trash", !trashed)?;
    ui.equals("gone from the database", left(ui, first).as_str(), "0")?;
    ui.equals("the other three left", ui.sql(IN_SPAM).as_str(), "3")?;
    let next = ui.selected().filter(|&id| id != first);
    ui.check("the row that took its place selected", next.is_some())?;
    ui.log_mark();
    ui.key("cmd-z");
    let undid = ui.log_since("undid");
    ui.check("⌘Z has nothing to put back", !undid)?;
    ui.wait(ms(500));
    ui.shot("deleted");

    ui.step("t on a thread open from Spam: the page goes on to the next, my reply stays in Sent");
    let open = next.unwrap();
    ui.key_logs("enter", "Return opens it", &format!("opened email {open}"))?;
    ui.key_logs("p", "p: powering through", "power through: down")?;
    ui.wait(ms(400));
    let reply = ui.sql(&format!(
        "insert into emails (thread_id, role, subject, received_at, seen, from_address_id)
         select e.thread_id, 'sent', 'Re: ' || e.subject,
                strftime('%Y-%m-%dT%H:%M:%fZ', 'now'), 1,
                (select from_address_id from emails where role = 'sent' limit 1)
         from emails e where e.id = {open} returning id"
    ));
    let reply: i64 = reply.parse().expect("my reply's id");
    ui.log_mark();
    ui.key("t");
    let asked = ui.log_since(&format!(
        "asked about deleting email {open} from spam for good"
    ));
    ui.check("t asks first", asked)?;
    ui.wait(ms(400));
    let pointed = ui.log_since("question points at the subject");
    ui.check("in a bubble under the thread's subject", pointed)?;
    ui.shot("open-question");
    ui.key_logs(
        "enter",
        "Return: deleted for good",
        "deleted 1 emails from spam for good",
    )?;
    let on = ui.log_since("opened email ");
    ui.check("the page goes on to the next", on)?;
    ui.equals("gone from the database", left(ui, open).as_str(), "0")?;
    ui.equals("my reply's in Sent", ui.mailbox_of(reply).as_str(), "sent")?;
    ui.equals("two left in Spam", ui.sql(IN_SPAM).as_str(), "2")?;
    ui.wait(ms(700));
    ui.shot("went-on");
    ui.key_logs("escape", "Escape: Spam's list", "showed list")?;

    ui.step("Rows marked in Spam go together, asked about once");
    ui.key("g v j");
    ui.key_logs("t", "t asks about both", "asked about deleting 2 emails")?;
    ui.wait(ms(400));
    ui.shot("marked-question");
    ui.key_logs(
        "enter",
        "Return: both deleted for good",
        "deleted 2 emails from spam for good",
    )?;
    ui.equals("nothing left in Spam", ui.sql(IN_SPAM).as_str(), "0")?;
    let marks = ui.log_since("marked emails: none") || ui.log_since("loaded 0 emails in junk");
    ui.check("its list empty, nothing marked", marks)?;

    ui.step(
        "Marked in a search with other mail, what's in Spam goes for good, the rest to the Trash",
    );
    let spam = ui.deliver_to(
        Mailbox::Junk,
        "claims@lottery-intl.biz",
        "Zebra crossing prize",
    );
    let mail = ui.deliver("someone@example.com", "Zebra crossing plans");
    ui.key_logs("/", "/ searches", "showed search")?;
    ui.type_text("zebra");
    ui.key("down");
    ui.key("v j");
    ui.key_logs("t", "t asks about both", "asked about deleting 2 emails")?;
    ui.wait(ms(400));
    ui.shot("mixed-question");
    ui.key_logs(
        "enter",
        "Return: the spam deleted for good",
        "deleted 1 emails from spam for good",
    )?;
    ui.equals("gone from the database", left(ui, spam).as_str(), "0")?;
    ui.equals(
        "the other in the Trash",
        ui.mailbox_of(mail).as_str(),
        "trash",
    )?;
    ui.wait(ms(1_000));
    ui.shot("mixed-deleted");
    ui.key_logs("cmd-z", "⌘Z puts that one back", "undid Moved to Trash")?;
    ui.equals("in the inbox", ui.mailbox_of(mail).as_str(), "inbox")?;
    ui.equals("the spam still gone", left(ui, spam).as_str(), "0")
}
