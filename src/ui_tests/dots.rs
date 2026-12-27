//! The dots beside the toolbar's tabs (`root/dots.rs`): Inbox's yellow and red while anything's in
//! Sort through and Get back to, News's turquoise while anything's in Read later, and its blue one
//! until the latest news has been open for 3 seconds, wiped away clockwise meanwhile, on again as an
//! issue comes in. Spam's brown one, on its drawer under the Inbox and News, goes the same way, but
//! isn't on for what's moved there.

use std::time::Duration;

use super::{Checked, Ui};
use crate::store::Mailbox;

pub fn run(ui: &mut Ui) -> Checked {
    let ms = Duration::from_millis;
    ui.step("At launch, all five are on: four after their tabs' names, in the drawers' order, Spam's on its drawer");
    for mailbox in ["inbox", "later", "junk", "news", "read_later"] {
        let on = ui.log_has(&format!("dot {mailbox} on"));
        ui.check(&format!("{mailbox}'s is on"), on)?;
    }
    let row: Vec<_> = [
        "tab inbox",
        "dot inbox",
        "dot later",
        "tab writings",
        "tab news",
        "dot news",
        "dot read_later",
        "tab contacts",
    ]
    .map(|what| ui.at(what))
    .into_iter()
    .collect();
    let in_order = row.iter().all(Option::is_some) && row.is_sorted_by_key(|at| at.map(|at| at.0));
    ui.check(&format!("in their places: {row:?}"), in_order)?;
    for (first, second) in [("inbox", "later"), ("news", "read_later")] {
        let [first, second] = [first, second].map(|dot| ui.at(&format!("dot {dot}")).unwrap());
        // 8 across, 6 between their middles (each rounded to a point).
        ui.check(
            &format!("the first over the second: {first:?}, {second:?}"),
            (5..=7).contains(&(second.0 - first.0)) && first.1 == second.1,
        )?;
    }
    let on_drawer = ["drawer junk's left", "dot junk", "drawer junk's right"].map(|at| ui.at(at));
    let inside = on_drawer.iter().all(Option::is_some)
        && on_drawer.is_sorted_by_key(|at| at.map(|at| at.0))
        && on_drawer[1].map(|at| at.1) > row[0].map(|at| at.1 + 100);
    ui.check(&format!("Spam's on its drawer: {on_drawer:?}"), inside)?;
    ui.wait(ms(400));
    ui.shot("all-on");

    ui.step("The latest news left before 3 seconds isn't seen; open for them, its dot goes");
    ui.key_logs("#", "⇧3: News", "showed tab news")?;
    ui.wait(ms(500));
    ui.advance(ms(1_000));
    ui.shot("half-wiped");
    let (right, left) = sides(ui, "dot news");
    ui.check(
        &format!("half of it's wiped away, its right side: {right:?}, not {left:?}"),
        right[0] > left[0].saturating_add(60),
    )?;
    ui.advance(ms(500));
    ui.key_logs("!", "⇧1 after 2 seconds", "showed tab inbox")?;
    ui.wait(ms(500));
    let (right, left) = sides(ui, "dot news");
    ui.check(
        &format!("it's filled up again: {right:?}, {left:?}"),
        (0..3).all(|i| right[i].abs_diff(left[i]) <= 6),
    )?;
    ui.advance(ms(4_000));
    let saw = ui.log_since("saw the latest news");
    ui.check("it isn't seen", !saw)?;
    ui.key_logs("#", "⇧3: News again", "showed tab news")?;
    ui.advance(ms(2_000));
    let off = ui.log_since("dot news off");
    ui.check("the 3 seconds start over", !off)?;
    ui.advance(ms(1_100));
    let off = ui.log_since("saw the latest news") && ui.log_since("dot news off");
    ui.check("then its dot goes, the issues unread still", off)?;
    let later = ui.log_since("dot read_later off");
    ui.check("and Read later's stays", !later)?;
    ui.wait(ms(400));
    ui.shot("news-seen");

    ui.step("An issue that comes in puts it on, for 3 seconds with the list open");
    ui.log_mark();
    ui.deliver_to(Mailbox::News, "news@example.com", "An issue on the page");
    let on = ui.log_since("dot news on");
    ui.check("with the list open, it's on", on)?;
    ui.advance(ms(3_100));
    let off = ui.log_since("dot news off");
    ui.check("and off again", off)?;
    ui.key_logs("!", "⇧1: the Inbox", "showed tab inbox")?;
    ui.deliver_to(Mailbox::News, "news@example.com", "An issue elsewhere");
    let on = ui.log_since("dot news on");
    ui.check("with another tab open, it's on", on)?;
    ui.advance(ms(4_000));
    let off = ui.log_since("dot news off");
    ui.check("and stays", !off)?;

    ui.step("Get back to's and Read later's go as they're emptied, and are back undone");
    ui.key_logs("shift-d", "⇧D: Get back to", "showed tab later")?;
    ui.key_logs("a", "a archives the only thread in it", "dot later off")?;
    ui.wait(ms(1_500));
    ui.shot("get-back-to-empty");
    ui.key_logs("cmd-z", "⌘Z puts it back", "dot later on")?;
    ui.wait(ms(1_500));
    ui.key_logs("#", "⇧3: News", "showed tab news")?;
    ui.key_logs("shift-d", "⇧D: Read later", "showed tab read_later")?;
    ui.key_logs("a", "a archives the only issue in it", "dot read_later off")?;
    ui.wait(ms(1_500));
    ui.key_logs("cmd-z", "⌘Z puts it back", "dot read_later on")?;
    ui.wait(ms(1_500));

    ui.step("Spam's brown one too: left before 3 seconds it's on still; open for them, it goes");
    ui.key_logs("!", "⇧1: the Inbox", "showed tab inbox")?;
    ui.key_logs("shift-x", "⇧X: Spam", "showed tab junk")?;
    ui.wait(ms(500));
    ui.advance(ms(1_000));
    ui.shot("spam-half-wiped");
    let (right, left) = sides(ui, "dot junk");
    ui.check(
        &format!("half of it's wiped away, its right side: {right:?}, not {left:?}"),
        right[2] > left[2].saturating_add(60),
    )?;
    ui.key_logs(
        "shift-s",
        "⇧S before 3 seconds: Sort through",
        "showed tab inbox",
    )?;
    ui.wait(ms(500));
    let (right, left) = sides(ui, "dot junk");
    ui.check(
        &format!("it's filled up again: {right:?}, {left:?}"),
        (0..3).all(|i| right[i].abs_diff(left[i]) <= 6),
    )?;
    ui.advance(ms(4_000));
    let saw = ui.log_since("saw Spam");
    ui.check("it isn't seen", !saw)?;
    ui.key_logs("shift-x", "⇧X: Spam again", "showed tab junk")?;
    ui.advance(ms(3_100));
    let off = ui.log_since("saw Spam") && ui.log_since("dot junk off");
    ui.check("after 3 seconds its dot goes, the spam unread still", off)?;
    ui.wait(ms(400));
    ui.shot("spam-seen");

    ui.step("What x moves to Spam doesn't put it on; spam that comes in does, seen in News's too");
    ui.key_logs("shift-s", "⇧S: Sort through", "showed tab inbox")?;
    let offer = ui.deliver("offers@deals.example", "Limited offer");
    ui.key("g");
    let selected = ui.selected();
    ui.equals("a new sender's, unread", selected, Some(offer))?;
    ui.key_logs("x", "x: to Spam", &format!("moved email {offer} to spam"))?;
    ui.wait(ms(1_500));
    let on = ui.log_since("dot junk on");
    ui.check("the dot's off still", !on)?;
    ui.log_mark();
    let next = ui.deliver("offers@deals.example", "Last chance");
    let mailbox = ui.mailbox_of(next);
    ui.equals("the spammer's next is in Spam", mailbox.as_str(), "junk")?;
    let on = ui.log_since("dot junk on");
    ui.check("the dot's on", on)?;
    ui.key_logs("#", "⇧3: News", "showed tab news")?;
    ui.wait(ms(500));
    ui.shot("spam-on-under-news");
    let (right, left) = sides(ui, "dot junk");
    ui.check(
        &format!("it's on News's Spam drawer too: {right:?}, {left:?}"),
        right[0] > right[2].saturating_add(40) && left[0] > left[2].saturating_add(40),
    )?;
    ui.key_logs("shift-x", "⇧X: Spam, under News", "showed tab junk")?;
    ui.advance(ms(3_100));
    let off = ui.log_since("dot junk off");
    ui.check("seen there, it goes", off)
}

/// A dot's color right of its middle, near the top, and left of it.
fn sides(ui: &mut Ui, dot: &str) -> ([u8; 3], [u8; 3]) {
    let (x, y) = ui.at(dot).expect("the dot");
    (ui.color_at((x + 2, y - 1)), ui.color_at((x - 2, y - 1)))
}
