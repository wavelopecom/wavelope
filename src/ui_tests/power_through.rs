//! Power through (`root/power_through.rs`): p on a list opening its first thread and going down it,
//! P its last and going up, sorting going on to the next until the end; its ring and arrow on the
//! open drawer; turned round, ended by its key and by Escape, on a thread skipped with h and l,
//! under a reply, and back with ⌘Z. With it off, sorting goes back to the list.

use std::time::Duration;

use super::{Checked, Ui};
use crate::store::Mailbox;

pub fn run(ui: &mut Ui) -> Checked {
    let ms = Duration::from_millis;
    let listed: Vec<i64> = list_of(ui);
    let last = listed.len() - 1;
    let arrow = |way: &str, drawer: &str| format!("power through's arrow {way} on drawer {drawer}");
    let opened = |id: i64| format!("opened email {id}");

    ui.step(
        "p on a list opens its first thread, whichever is selected, and its drawer has the arrow",
    );
    ui.key("j j");
    ui.equals("j, twice: the third", ui.selected(), Some(listed[2]))?;
    ui.key_logs("p", "p opens the first", &opened(listed[0]))?;
    let on = ui.log_since("power through: down");
    ui.check("powering through, down", on)?;
    let shows = ui.log_since(&arrow("down", "inbox"));
    ui.check("an arrow down on Sort through's drawer", shows)?;
    ui.wait(ms(500));
    ui.shot("down");

    ui.step("Sorting goes on to the thread under it, sliding up into place; l skips one");
    ui.log_mark();
    ui.key("a");
    ui.wait(ms(120));
    ui.shot("going-on");
    ui.wait(ms(500));
    let archived = ui.log_since(&format!("archived email {}", listed[0]));
    ui.check("a archives the first", archived)?;
    let next = ui.log_since(&opened(listed[1]));
    ui.check("and goes on to the second", next)?;
    let rose = ui.rose(&format!("date of email {}", listed[1]));
    ui.check("which slides up from below", rose)?;
    let gone = ui.log_since("power through's arrow gone");
    ui.check("the arrow stays", !gone)?;
    ui.key_logs("l", "l: the third, the second skipped", &opened(listed[2]))?;
    ui.key_logs("d", "d puts that aside", &opened(listed[3]))?;
    let off = ui.log_since("power through: off");
    ui.check("on to the fourth, still powering through", !off)?;

    ui.step("While I write a reply, the drawers are away and it's on still");
    ui.key_logs("r", "r: a reply", "opened compose (Reply")?;
    ui.wait(ms(400));
    let gone = ui.log_since("power through's arrow gone");
    ui.check("no arrow, with no drawers", gone)?;
    ui.key_logs("escape", "Escape closes it", &arrow("down", "inbox"))?;
    let off = ui.log_has("power through: off");
    ui.check("the arrow's back: it was never off", !off)?;

    ui.step("Its key again ends it there; sorting goes back to the list then");
    ui.key_logs("p", "p: off", "power through: off")?;
    let left = ui.log_since("showed list");
    ui.check("still on the thread", !left)?;
    ui.wait(ms(500));
    ui.shot("off");
    ui.key_logs("a", "a: back to the list", "showed list")?;
    let selected = ui.selected();
    ui.equals("the one under it selected", selected, Some(listed[4]))?;
    let next = ui.log_since("opened email");
    ui.check("not opened", !next)?;
    ui.wait(ms(120));
    ui.shot("back-to-the-list");
    ui.land();
    ui.key_logs("cmd-z", "⌘Z: on its page again", &opened(listed[3]))?;
    let on = ui.log_since("power through: ");
    ui.check("not powering through, as it wasn't", !on)?;
    ui.land();
    ui.key_logs("escape", "Escape: the list", "showed list")?;

    ui.step(
        "P opens the last and goes up, the next coming down from above; the other key turns it",
    );
    ui.key_logs("shift-p", "P opens the last", &opened(listed[last]))?;
    let shows = ui.log_since(&arrow("up", "inbox"));
    ui.check("an arrow up on the drawer", shows)?;
    ui.wait(ms(500));
    ui.shot("up");
    ui.log_mark();
    ui.key("a");
    ui.wait(ms(500));
    let next = ui.log_since(&opened(listed[last - 1]));
    ui.check("a goes on to the one above it", next)?;
    let came_down = ui.came_down(&format!("date of email {}", listed[last - 1]));
    ui.check("which slides down from above", came_down)?;
    ui.key_logs("p", "p turns it round", "power through: down")?;
    let shows = ui.log_since(&arrow("down", "inbox"));
    ui.check("the arrow down", shows)?;
    let moved = ui.log_since("opened email");
    ui.check("on the same thread", !moved)?;

    ui.step("After the last thread that way it's over, others left or not; ⌘Z has it on again");
    ui.log_mark();
    ui.key("a");
    let list = ui.log_since("showed list");
    ui.check("a on the last, going down: the list", list)?;
    let off = ui.log_since("power through: off");
    ui.check("not powering through any more", off)?;
    let gone = ui.log_since("power through's arrow gone");
    ui.check("the arrow gone", gone)?;
    ui.land();
    ui.key_logs("cmd-z", "⌘Z: its page again", &opened(listed[last - 1]))?;
    let on = ui.log_since("power through: down");
    ui.check("powering through again, as it was", on)?;
    ui.land();
    ui.key_logs("escape", "Escape: the list", "showed list")?;
    let off = ui.log_since("power through: off");
    ui.check("which ends it", off)?;

    ui.step("⌘Z after skipping on goes back to the thread sorted last");
    let listed = list_of(ui);
    ui.key_logs("p", "p: the first", &opened(listed[0]))?;
    ui.key_logs("a", "a archives it", &opened(listed[1]))?;
    ui.key_logs("l", "l skips one", &opened(listed[2]))?;
    ui.key_logs("cmd-z", "⌘Z: the first again", &opened(listed[0]))?;
    let off = ui.log_since("power through: off");
    ui.check("powering through still", !off)?;
    ui.land();

    ui.step("Another list ends it; the archive's last is the oldest there is; Drafts has none");
    ui.key_logs("shift-a", "⇧A: the archive", "power through: off")?;
    ui.log_mark();
    ui.key("shift-p");
    let oldest = ui.sql(
        "select e.id from emails e join threads t on t.id = e.thread_id
         where t.mailbox = 'archive' order by e.received_at limit 1",
    );
    let open = ui.log_since("opened email ");
    ui.check("P opens a thread", open)?;
    let same = ui.same_thread(ui.selected().unwrap_or(0), oldest.parse().unwrap_or(0));
    ui.check("the oldest, past the page that was loaded", same)?;
    let shows = ui.log_since(&arrow("up", "archive"));
    ui.check("the arrow on the archive's drawer", shows)?;
    ui.key("@");
    ui.key_logs("shift-d", "⇧D in Writings: Drafts", "showed tab drafts")?;
    ui.key_logs("p", "p there", "key p")?;
    let on = ui.log_since("power through: down") || ui.log_since("opened ");
    ui.check("does nothing", !on)?;

    ui.step("In Spam, q goes on too rather than stay with what it takes out");
    ui.key("!");
    ui.key_logs("shift-x", "⇧X: Spam", "showed tab junk")?;
    let spam = list_of(ui);
    ui.key_logs("p", "p: the first there", &opened(spam[0]))?;
    ui.wait(ms(400));
    ui.shot("spam");
    ui.key_logs(
        "q",
        "q: not spam",
        &format!("marked email {} not spam", spam[0]),
    )?;
    let next = ui.log_since(&opened(spam[1]));
    ui.check("on to the next", next)?;
    let stayed = ui.log_since("stayed with email");
    ui.check("not staying with it", !stayed)?;
    ui.land();
    ui.key_logs("cmd-z", "⌘Z: back on it, in Spam", &opened(spam[0]))?;
    ui.equals("there", ui.mailbox_of(spam[0]).as_str(), "junk")?;
    ui.land();

    ui.step("Mail deleted for good in the Trash goes on too");
    let first = ui.deliver_to(Mailbox::Trash, "someone@example.com", "Old plans");
    let second = ui.deliver_to(Mailbox::Trash, "someone@example.com", "Older plans");
    ui.key_logs("shift-t", "⇧T: the Trash", "showed tab trash")?;
    let trash = list_of(ui);
    ui.check(
        "both there",
        trash.contains(&first) && trash.contains(&second),
    )?;
    ui.key_logs("p", "p: the first there", &opened(trash[0]))?;
    ui.wait(ms(400));
    let delete = ui.at(&format!("delete thread button of email {}", trash[0]));
    ui.check("with its button to delete it", delete.is_some())?;
    ui.click(delete.unwrap());
    ui.wait(ms(400));
    ui.key_logs("enter", "Return: yes", &opened(trash[1]))?;

    ui.step("With Reduce Motion, the next is there at once, the arrow still");
    ui.key("escape shift-s");
    ui.reduce_motion(true);
    let listed = list_of(ui);
    ui.key_logs("p", "p: the first", &opened(listed[0]))?;
    ui.log_mark();
    ui.key("a");
    ui.wait(ms(300));
    let next = ui.log_since(&opened(listed[1]));
    ui.check("a goes on", next)?;
    let places = ui.positions_since(&format!("date of email {}", listed[1]));
    ui.equals("nothing sliding", places.len(), 1)?;
    let arrows = ui.positions_since("power through's arrow");
    ui.check("nor the arrow's circle", arrows.len() <= 1)?;

    ui.step("In dark, its gold is lighter (see the picture)");
    ui.key("0 j j");
    ui.key_logs("enter", "the menu's Dark", "appearance: dark")?;
    ui.wait(ms(400));
    ui.key_logs("shift-p", "P turns it round", "power through: up")?;
    ui.wait(ms(400));
    ui.shot("dark");
    Ok(())
}

/// The messages in the list open, from its first row to its last: g, then j until it stays.
fn list_of(ui: &mut Ui) -> Vec<i64> {
    ui.key("g");
    let mut listed: Vec<i64> = ui.selected().into_iter().collect();
    loop {
        ui.key("j");
        match ui.selected() {
            Some(id) if listed.last() != Some(&id) => listed.push(id),
            _ => break,
        }
    }
    ui.key("g");
    listed
}
