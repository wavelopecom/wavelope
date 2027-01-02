//! A message with a picture taller than the page, whose HTML doesn't say how big it is: it takes
//! no room until it's loaded, so the bottom of its sheet is on the page for a moment as it opens.
//! It isn't counted down for that, only once it's scrolled to its end. The same with the picture
//! in a message it forwards, or in the message above it in its thread. A picture that can't be
//! loaded holds nothing up. Stayed on for as long as it takes to read, the long message is counted
//! down sooner at its end, but not for the time spent on it before its page was left.

use std::io::Cursor;
use std::time::Duration;

use super::{Checked, Ui};

const LONG: &str = r#"<p>The whole page, as it is now:</p>
<p><img src="cid:page@acme-design.com" alt="The page"></p>"#;

const FORWARDED: &str = r#"<p>See the page below.</p>
<div class="gmail_quote"><div dir="ltr" class="gmail_attr">---------- Forwarded message ---------<br>
From: Tom Baker &lt;tom@acme-design.com&gt;<br>Date: Mon, Dec 7, 2026 at 4:12 PM<br>
Subject: The page<br>To: Maria Chen &lt;maria@acme-design.com&gt;<br></div>
<p>As it is now:</p><p><img src="cid:page@acme-design.com" alt="The page"></p></div>"#;

const FROM: &str = "maria@acme-design.com";

/// Opens message `id` from the inbox.
fn open(ui: &mut Ui, id: i64) -> Checked {
    let found = ui.select(id);
    ui.check("the message, in the inbox", found)?;
    ui.log_mark();
    ui.key_logs("enter", "Return opens it", &format!("opened email {id}"))
}

/// Message `id`, open with its end under the page's: not counted down, however long it's there,
/// until it's scrolled to its end; then read after `lasts` seconds: 2.35 where it's several pages
/// tall, as 4 seconds aren't enough to have read it, 1.25 where it's short.
fn read_at_its_end(ui: &mut Ui, id: i64, lasts: f32) -> Checked {
    let marking = format!("marking email {id} as read");
    let pill = format!("countdown of email {id}");
    ui.wait(Duration::from_secs(4));
    let below = ui.at(&pill).is_some_and(|(_, y)| y > ui.height());
    ui.check("its end is under the page's", below)?;
    let started = ui.log_since(&marking);
    ui.check("it isn't being marked read", !started)?;
    let seen = ui.seen_of(id);
    ui.equals("nor read after 4 seconds", seen.as_str(), "0")?;
    scroll_to_end(ui, id)?;
    ui.wait(Duration::from_secs_f32(lasts));
    let seen = ui.seen_of(id);
    ui.equals(
        &format!("and read {lasts} seconds later"),
        seen.as_str(),
        "1",
    )?;
    let seen = ui.log_since(&format!("email {id} seen after {lasts} s"));
    ui.check("not sooner, nor later", seen)
}

/// Scrolls message `id` to its end, at once: it's being marked read, for less than half a second.
fn scroll_to_end(ui: &mut Ui, id: i64) -> Checked {
    let middle = (ui.width() / 2, ui.height() / 2);
    ui.scroll(middle, -400, 12, 16);
    ui.wait(Duration::from_millis(300));
    let started = ui.log_since(&format!("marking email {id} as read"));
    ui.check("scrolled to its end, it is", started)
}

pub fn run(ui: &mut Ui) -> Checked {
    let mut page = Cursor::new(Vec::new());
    image::RgbaImage::from_pixel(300, 2400, image::Rgba([120, 160, 200, 255]))
        .write_to(&mut page, image::ImageFormat::Png)
        .expect("make a long picture");
    let page = page.into_inner();
    let long = [(
        "page.png",
        "image/png",
        page.as_slice(),
        Some("page@acme-design.com"),
    )];

    ui.step("A picture taller than the page: read once it's scrolled to its end, not as it loads");
    let (id, _) = ui.deliver_html(FROM, "The page", LONG, &long);
    open(ui, id)?;
    ui.wait(Duration::from_millis(300));
    let drawn = ui.log_since("drew image cid:page@acme-design.com");
    ui.check("the picture is drawn", drawn)?;
    ui.shot("long-picture");
    read_at_its_end(ui, id, 2.35)?;
    ui.key("escape");

    ui.step("Stayed on for 20 seconds before its end, it's read 1.25 seconds after that");
    let (id, _) = ui.deliver_html(FROM, "The page, to read", LONG, &long);
    open(ui, id)?;
    ui.wait(Duration::from_millis(300));
    ui.advance(Duration::from_secs(20));
    scroll_to_end(ui, id)?;
    ui.advance(Duration::from_millis(700));
    let seen = ui.seen_of(id);
    ui.equals("a second later, not read yet", seen.as_str(), "0")?;
    ui.advance(Duration::from_millis(550));
    let seen = ui.seen_of(id);
    ui.equals("then it is", seen.as_str(), "1")?;
    let seen = ui.log_since(&format!("email {id} seen after 1.25 s"));
    ui.check("after 1.25 seconds", seen)?;
    ui.key("escape");

    ui.step("Left after 20 seconds and gone back to, it's read from the start: 2.35 seconds");
    let (id, _) = ui.deliver_html(FROM, "The page, later", LONG, &long);
    open(ui, id)?;
    ui.wait(Duration::from_millis(300));
    ui.advance(Duration::from_secs(20));
    ui.key_logs("escape", "Escape: the list", "showed list")?;
    ui.wait(Duration::from_millis(300));
    ui.log_mark();
    ui.side_button(false);
    ui.wait(Duration::from_millis(500));
    let back = ui.log_since(&format!("went back to email {id}"));
    ui.check("the mouse's back button: its page again", back)?;
    scroll_to_end(ui, id)?;
    ui.advance(Duration::from_millis(1250));
    let seen = ui.seen_of(id);
    ui.equals("1.25 seconds later, not read", seen.as_str(), "0")?;
    ui.advance(Duration::from_millis(1100));
    let seen = ui.log_since(&format!("email {id} seen after 2.35 s"));
    ui.check("read after 2.35", seen)?;
    ui.key("escape");

    ui.step("In a message it forwards, the same");
    let (id, _) = ui.deliver_html(FROM, "Fwd: The page", FORWARDED, &long);
    open(ui, id)?;
    ui.wait(Duration::from_millis(300));
    let forward = ui.log_has(&format!("forward 1 of email {id}"));
    ui.check("the picture is in the forward", forward)?;
    read_at_its_end(ui, id, 2.35)?;
    ui.key("escape");

    ui.step("A picture that can't be decoded: the message is short, and read as any other");
    let broken = [(
        "page.png",
        "image/png",
        b"not a picture".as_slice(),
        Some("page@acme-design.com"),
    )];
    let (id, _) = ui.deliver_html(FROM, "The page, again", LONG, &broken);
    open(ui, id)?;
    ui.wait(Duration::from_millis(300));
    let started = ui.log_since(&format!("marking email {id} as read"));
    ui.check("it's being marked read", started)?;
    ui.wait(Duration::from_millis(2350));
    let seen = ui.seen_of(id);
    ui.equals("and is, 2.35 seconds later", seen.as_str(), "1")?;
    ui.key("escape");

    ui.step("In the message above it in its thread: it moves the current one, which waits for it");
    let (above, _) = ui.deliver_html(FROM, "The new page", LONG, &long);
    ui.execute(&format!("update emails set seen = 1 where id = {above}"));
    let id = ui.deliver_reply(above, FROM, "Re: The new page", "What do you think?");
    let found = ui.select(id);
    ui.check("the thread, in the inbox", found)?;
    ui.log_mark();
    // The thread is there, at the message opened, before the picture above it is.
    ui.key_before_loading("enter", 8);
    let first = ui.first_at(&format!("countdown of email {id}"));
    let on_page = first.is_some_and(|(_, y)| y < ui.height());
    ui.check(
        "its end is on the page before the picture is there",
        on_page,
    )?;
    // Short itself, it's had time to be read by then.
    read_at_its_end(ui, id, 1.25)
}
