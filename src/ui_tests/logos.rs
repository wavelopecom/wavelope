//! Company logos (`logos.rs`): nothing's looked up off screen, so what a domain publishes is put
//! in the database as the thread would put it. Maria's, once it's there: on her page, which says
//! who publishes it, on the index and beside her message, but not beside one that may not be
//! hers. A new sender at a domain with one has none. Remove takes it off her and Use Logo puts it
//! back; a photo chosen goes before it, and taken off, the logo's there again. Blocked, she has
//! none, till ⌘Z; and Settings turns them all off, which deletes them.

use std::time::Duration;

use chrono::Utc;
use wavelope_core::logos::Found;

use super::attachments::{PHOTOS, photo_files};
use super::{Checked, Ui};
use crate::store::StoreContext as _;

const DOMAIN: &str = "acme-design.com";
const LOGO: &str = "picture's source on the card, Company logo: Published by acme-design.com.";
const FACE: &str =
    "picture's source on the card, Drawn face: Made by Wavelope in place of a photo.";
const PHOTO: &str =
    "picture's source on the card, Photo: Chosen by you, here or in your address book.";

/// `domain`'s logo is found: a square of one color, with a bar across it.
fn found(ui: &mut Ui, domain: &str) {
    let mut picture = std::io::Cursor::new(Vec::new());
    image::RgbImage::from_fn(256, 256, |x, y| {
        image::Rgb(match (64..192).contains(&x) && (112..144).contains(&y) {
            true => [255, 255, 255],
            false => [20, 90, 200],
        })
    })
    .write_to(&mut picture, image::ImageFormat::Png)
    .expect("draw a logo");
    let logo = Found::Logo {
        at: domain.into(),
        url: format!("https://{domain}/logo.svg"),
        picture: picture.into_inner(),
    };
    ui.cx.update(|cx| {
        (cx.store().logo_checked(domain, &logo, Utc::now())).expect("keep a logo");
        crate::logos::changed(cx);
    });
    ui.settle();
}

/// Whether contact `id` has a company logo now.
fn has_logo(ui: &mut Ui, id: &str) -> bool {
    let id = crate::store::ContactId(id.parse().expect("a contact"));
    ui.cx.update(|cx| crate::avatars::logo(id, cx)).is_some()
}

/// What contact `id`'s page calls their picture now (where it says it is logged only as it moves).
fn says(ui: &mut Ui, id: &str) -> &'static str {
    let id = crate::store::ContactId(id.parse().expect("a contact"));
    ui.cx.update(|cx| {
        let contact = cx.store().contact(id).ok().flatten();
        let source = contact.and_then(|contact| crate::avatars::source(&contact, cx));
        source.map_or("", |source| source.says().0)
    })
}

/// Turns Settings' switch.
fn switch_logos(ui: &mut Ui, on: bool) -> Checked {
    let on = if on { "on" } else { "off" };
    ui.key_logs("cmd-,", "⌘, shows the settings", "showed settings")?;
    ui.wait(Duration::from_millis(300));
    ui.scroll((640, 480), -400, 4, 50);
    let Some(switch) = ui.at("company logos switch") else {
        return ui.check("the switch is drawn", false);
    };
    ui.log_mark();
    ui.click(switch);
    let turned = ui.log_since(&format!("company logos: {on}"));
    ui.check(&format!("a click on its switch turns them {on}"), turned)?;
    ui.wait(Duration::from_millis(300));
    ui.shot(&format!("settings-{on}"));
    Ok(())
}

pub fn run(ui: &mut Ui) -> Checked {
    let ms = Duration::from_millis;
    let contact_of = |ui: &Ui, address: &str| -> String {
        ui.sql(&format!(
            "select contact_id from contact_addresses where address = '{address}'"
        ))
    };
    let maria = contact_of(ui, "maria@acme-design.com");
    let emma = contact_of(ui, "emma@talenthub.io");
    let is_logo = format!("picture of contact {maria} is a company logo");
    let isnt = format!("picture of contact {maria} isn't a company logo any more");
    // On the index, down to her in Approved.
    let her_page = |ui: &mut Ui| -> Checked {
        ui.key_logs("$", "⇧4 shows the contacts", "showed tab contacts")?;
        ui.key("g");
        for _ in 0..40 {
            if ui.selected_contact().as_ref() == Some(&maria) {
                break;
            }
            ui.key("j");
        }
        ui.key_logs(
            "enter",
            "Return opens Maria's page",
            &format!("showed contact {maria}"),
        )?;
        ui.wait(ms(300));
        Ok(())
    };

    ui.step("Maria's page says her picture is a face drawn for her");
    her_page(ui)?;
    let face = ui.at(FACE).is_some();
    ui.check("a drawn face", face)?;
    ui.shot("face");

    ui.step("Her company's logo is found: it's her picture at once, and her page says whose it is");
    ui.log_mark();
    found(ui, DOMAIN);
    found(ui, "talenthub.io");
    let drawn = ui.log_since(&is_logo);
    ui.check("the logo's drawn for her", drawn)?;
    let said = ui.log_since(LOGO);
    ui.check("published by her company's domain", said)?;
    ui.wait(ms(300));
    ui.shot("logo");
    ui.key_logs("escape", "Escape: the index", "showed contacts")?;
    ui.wait(ms(300));
    ui.shot("index");

    ui.step("Beside her message too; not beside one Fastmail couldn't confirm is hers");
    ui.key_logs("!", "⇧1 shows Sort through", "showed tab inbox")?;
    let photo = "image cid:photo@hey.com";
    for (subject, result) in [("Site photos", "pass"), ("Pay this today", "fail")] {
        let (id, _) = ui.deliver_html("maria@acme-design.com", subject, PHOTOS, &photo_files());
        super::forged::delivered(
            ui,
            id,
            &format!("dmarc={result} header.from=acme-design.com"),
        );
        ui.key("g");
        for _ in 0..12 {
            if ui.selected() == Some(id) {
                break;
            }
            ui.key("j");
        }
        ui.key_logs("enter", "Return opens it", &format!("opened email {id}"))?;
        ui.wait(ms(400));
        let at = ui.at(&format!("picture of email {id}"));
        let Some(at) = at else {
            return ui.check("her picture beside it", false);
        };
        let face = ui.is_face(at, crate::margin::PICTURE);
        ui.check(
            match face {
                true => "her face beside it",
                false => "the logo beside it",
            },
            face == (result == "fail"),
        )?;
        ui.shot(&format!("message-{result}"));
        ui.key_logs("escape", "Escape: the list", "showed list")?;
    }
    let drawn = ui.log_has(&format!("{photo} at "));
    ui.check("(the photos of the one that's hers were drawn)", drawn)?;
    let new = ui.log_has(&format!("picture of contact {emma} is a company logo"));
    ui.check("Emma, a new sender, has no logo", !new)?;

    ui.step("Remove takes the logo off her, and it stays off; Use Logo puts it back");
    her_page(ui)?;
    let edit = |ui: &mut Ui| ui.key_logs("i", "i edits her", &format!("editing contact {maria}"));
    let press = |ui: &mut Ui, button: &str, line: &str| -> Checked {
        let Some(at) = ui.at(button) else {
            return ui.check(&format!("{button} is there"), false);
        };
        ui.log_mark();
        ui.click(at);
        let done = ui.log_since(line);
        ui.check(&format!("{button}: {line}"), done)
    };
    let save =
        |ui: &mut Ui| ui.key_logs("cmd-s", "⌘S saves her", &format!("saved contact {maria}"));
    edit(ui)?;
    ui.wait(ms(300));
    ui.shot("editor-logo");
    press(ui, "remove picture", "took off the company logo")?;
    ui.wait(ms(300));
    let other = ui.at("use logo").is_some();
    ui.check("Use Logo in Remove's place", other)?;
    ui.shot("editor-removed");
    save(ui)?;
    let gone = ui.log_since(&isnt) && says(ui, &maria) == "Drawn face";
    ui.check("her face on her page again", gone)?;
    edit(ui)?;
    press(ui, "use logo", "put back the company logo")?;
    save(ui)?;
    let back = ui.log_since(&is_logo) && says(ui, &maria) == "Company logo";
    ui.check("the logo again", back)?;

    ui.step("A photo chosen goes before the logo; taken off, the logo's there again");
    let file = ui.file("photo.png");
    image::RgbaImage::from_pixel(300, 300, image::Rgba([220, 80, 60, 255]))
        .save(&file)
        .expect("write the picture");
    edit(ui)?;
    let at = ui.at("contact picture").expect("her picture");
    ui.drop_file(at, &file);
    ui.wait(ms(300));
    press(ui, "crop done button", "took a picture")?;
    save(ui)?;
    let photo = ui.log_since(PHOTO);
    ui.check("her page says it's a photo of mine", photo)?;
    ui.wait(ms(300));
    ui.shot("photo");
    edit(ui)?;
    press(ui, "remove picture", "took the picture off")?;
    ui.wait(ms(300));
    ui.shot("editor-photo-removed");
    save(ui)?;
    let back = says(ui, &maria) == "Company logo";
    ui.check("the logo on her page", back)?;

    ui.step("Dark, on her page");
    ui.key_logs("0 j j", "the ⋮ menu's Dark row", "more menu: dark")?;
    ui.key_logs("enter", "Return switches to dark", "appearance: dark")?;
    ui.wait(ms(300));
    ui.shot("logo-dark");

    ui.step("Blocked, she has none; ⌘Z, and it's back");
    ui.key_logs("escape", "Escape: the index", "showed contacts")?;
    ui.key_logs(
        "e",
        "e asks first",
        &format!("asked about blocking contact {maria}"),
    )?;
    ui.key("enter");
    ui.wait(ms(1500));
    let blocked = ui.sql(&format!("select blocked from contacts where id = {maria}"));
    ui.equals("e blocks her", blocked.as_str(), "1")?;
    let logo = has_logo(ui, &maria);
    ui.check("no logo for her", !logo)?;
    ui.log_mark();
    ui.key("cmd-z");
    ui.wait(ms(1500));
    let blocked = ui.sql(&format!("select blocked from contacts where id = {maria}"));
    ui.equals("⌘Z: not blocked", blocked.as_str(), "0")?;
    let logo = has_logo(ui, &maria);
    ui.check("the logo hers again", logo)?;
    ui.key_logs(
        "enter",
        "Return opens her page",
        &format!("showed contact {maria}"),
    )?;
    ui.wait(ms(300));
    ui.shot("logo-after-undo");

    ui.step("Settings turns them off: hers goes, and none is kept");
    switch_logos(ui, false)?;
    let kept = ui.sql("select count(*) from logos");
    ui.equals("none in the database", kept.as_str(), "0")?;
    her_page(ui)?;
    let face = says(ui, &maria) == "Drawn face";
    ui.check("her face again", face)?;
    ui.shot("turned-off");
    switch_logos(ui, true)?;
    Ok(())
}
