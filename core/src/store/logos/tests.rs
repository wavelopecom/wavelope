use chrono::TimeDelta;
use rusqlite::Connection;

use super::*;
use crate::store::{ContactEdit, MIGRATIONS, PictureEdit, SCHEMA};

fn found(at: &str) -> Found {
    Found::Logo {
        at: at.into(),
        url: format!("https://{at}/logo.svg"),
        picture: at.as_bytes().to_vec(),
    }
}

fn add(store: &Store, addresses: &[&str]) -> ContactId {
    let edit = ContactEdit {
        name: "Brand".into(),
        addresses: addresses
            .iter()
            .map(|address| address.to_string())
            .collect(),
        ..Default::default()
    };
    store.save_contact(&edit).unwrap()
}

/// The domain whose logo is shown for a contact who has no picture of their own.
fn shown(store: &Store, id: ContactId) -> Option<String> {
    let logo = store.logos().unwrap().remove(&id)?;
    (!logo.off).then_some(logo.found_at)
}

fn changed_records(store: &Store) -> i64 {
    (store.connection)
        .query_row("SELECT sum(changed) FROM records", [], |row| row.get(0))
        .unwrap()
}

#[test]
fn a_version_36_database_takes_logos() {
    let connection = Connection::open_in_memory().unwrap();
    connection
        .execute_batch(&format!(
            "{SCHEMA} {} PRAGMA user_version = 36;
             INSERT INTO contacts (id, name, approved) VALUES (10, 'Brand', 1);
             INSERT INTO contact_addresses (id, address, contact_id, position)
             VALUES (10, 'news@brand.sk', 10, 0);",
            MIGRATIONS[..35].join(" ")
        ))
        .unwrap();
    let store = Store::with_connection(connection, None).unwrap();
    let now = Utc::now();
    assert_eq!(store.due_logos(now).unwrap(), ["brand.sk"]);
    store
        .logo_checked("brand.sk", &found("brand.sk"), now)
        .unwrap();
    assert_eq!(shown(&store, ContactId(10)).as_deref(), Some("brand.sk"));
}

#[test]
fn an_approved_contact_has_the_logo_of_their_first_address_that_has_one() {
    let store = Store::open_in_memory().unwrap();
    let now = Utc::now();
    let id = add(
        &store,
        &["a@plain.sk", "b@brand.sk", "c@other.sk", "d@gmail.com"],
    );
    assert_eq!(
        store.due_logos(now).unwrap(),
        ["brand.sk", "other.sk", "plain.sk"]
    );
    let check = |domain: &str, found: &Found| store.logo_checked(domain, found, now).unwrap();
    assert!(!check("plain.sk", &Found::None));
    assert!(check("other.sk", &found("other.sk")));
    assert_eq!(shown(&store, id).as_deref(), Some("other.sk"));
    assert!(check("brand.sk", &found("brand.sk")));
    assert_eq!(shown(&store, id).as_deref(), Some("brand.sk"));
    assert_eq!(store.logo("brand.sk").unwrap().unwrap(), b"brand.sk");
    assert_eq!(store.logo("plain.sk").unwrap(), None);
    // The same again changes nothing.
    assert!(!check("brand.sk", &found("brand.sk")));
    assert!(store.due_logos(now).unwrap().is_empty());
    assert!(store.next_logo_due().unwrap().unwrap() > now + TimeDelta::days(6));

    // Not approved, or blocked, none; and theirs again after.
    store.set_sender_flags(id, false, false, false).unwrap();
    assert_eq!(shown(&store, id), None);
    store.set_sender_flags(id, true, false, true).unwrap();
    assert_eq!(shown(&store, id), None);
    store.set_sender_flags(id, true, false, false).unwrap();
    assert_eq!(shown(&store, id).as_deref(), Some("brand.sk"));
}

#[test]
fn a_failure_keeps_the_logo_and_an_answer_of_none_takes_it() {
    let store = Store::open_in_memory().unwrap();
    let id = add(&store, &["b@brand.sk"]);
    let now = Utc::now();
    let failed = || Found::Failed(anyhow::anyhow!("no answer"));
    let check = |found: &Found| store.logo_checked("brand.sk", found, now).unwrap();
    // Failed before it was ever found: due within the hour or so.
    assert!(!check(&failed()));
    assert!(store.next_logo_due().unwrap().unwrap() < now + TimeDelta::hours(2));
    assert!(check(&found("brand.sk")));
    assert!(!check(&failed()));
    assert_eq!(shown(&store, id).as_deref(), Some("brand.sk"));
    assert!(check(&Found::None));
    assert_eq!(shown(&store, id), None);
}

#[test]
fn a_logo_taken_off_stays_off_and_a_picture_of_their_own_is_theirs_still() {
    let store = Store::open_in_memory().unwrap();
    let id = add(&store, &["b@brand.sk"]);
    store
        .logo_checked("brand.sk", &found("brand.sk"), Utc::now())
        .unwrap();
    let edit = |picture: PictureEdit, logo: Option<bool>| {
        let edit = ContactEdit {
            id: Some(id),
            name: "Brand".into(),
            addresses: vec!["b@brand.sk".into()],
            picture,
            logo,
            ..Default::default()
        };
        store.save_contact(&edit).unwrap();
    };
    edit(PictureEdit::Keep, Some(false));
    assert_eq!(shown(&store, id), None);
    edit(PictureEdit::Keep, None);
    assert_eq!(shown(&store, id), None, "saved again, still off");
    edit(PictureEdit::Keep, Some(true));
    assert_eq!(shown(&store, id).as_deref(), Some("brand.sk"));
    // Theirs is kept as theirs alone, the logo ready for when it's taken off.
    edit(PictureEdit::Set(vec![1, 2, 3]), None);
    assert_eq!(store.contact_picture(id).unwrap().unwrap(), [1, 2, 3]);
    assert_eq!(shown(&store, id).as_deref(), Some("brand.sk"));
    edit(PictureEdit::Remove, None);
    assert_eq!(store.contact_picture(id).unwrap(), None);
    assert!(!store.contact(id).unwrap().unwrap().has_picture);
}

#[test]
fn logos_follow_the_addresses_through_a_merge_and_a_split() {
    let store = Store::open_in_memory().unwrap();
    let now = Utc::now();
    let (jana, brand) = (
        add(&store, &["jana@plain.sk"]),
        add(&store, &["b@brand.sk"]),
    );
    store
        .logo_checked("brand.sk", &found("brand.sk"), now)
        .unwrap();
    // A logo isn't a picture to pick from.
    let merging = store.merging(&[jana, brand]).unwrap();
    assert!(merging.choices.is_empty(), "{:?}", merging.choices);
    store.merge_contacts(&[jana, brand]).unwrap();
    assert_eq!(shown(&store, jana).as_deref(), Some("brand.sk"));
    let edit = ContactEdit {
        id: Some(jana),
        name: "Jana".into(),
        addresses: vec!["jana@plain.sk".into()],
        ..Default::default()
    };
    store.save_contact(&edit).unwrap();
    assert_eq!(shown(&store, jana), None);
}

#[test]
fn logos_are_this_macs_alone() {
    let store = Store::open_in_memory().unwrap();
    let id = add(&store, &["b@brand.sk"]);
    let before = changed_records(&store);
    store
        .logo_checked("brand.sk", &found("brand.sk"), Utc::now())
        .unwrap();
    store
        .connection
        .execute("UPDATE contacts SET logo_off = 1 WHERE id = ?1", [id])
        .unwrap();
    assert_eq!(changed_records(&store), before);
    assert_eq!(store.contact_picture(id).unwrap(), None);
}

#[test]
fn turned_off_logos_go_and_none_are_looked_up() {
    let store = Store::open_in_memory().unwrap();
    let id = add(&store, &["b@brand.sk"]);
    let now = Utc::now();
    store
        .logo_checked("brand.sk", &found("brand.sk"), now)
        .unwrap();
    logos::set_shows_logos(false, &store);
    assert_eq!(shown(&store, id), None);
    assert!(store.due_logos(now).unwrap().is_empty());
    // One being looked up as it was turned off isn't kept.
    assert!(
        !store
            .logo_checked("brand.sk", &found("brand.sk"), now)
            .unwrap()
    );
    assert_eq!(store.logo("brand.sk").unwrap(), None);
    logos::set_shows_logos(true, &store);
    assert_eq!(store.due_logos(now).unwrap(), ["brand.sk"]);
}

#[test]
fn a_domain_thats_no_contacts_any_more_is_forgotten_once_its_due() {
    let store = Store::open_in_memory().unwrap();
    let id = add(&store, &["b@brand.sk"]);
    let now = Utc::now();
    store
        .logo_checked("brand.sk", &found("brand.sk"), now)
        .unwrap();
    store.set_sender_flags(id, false, false, false).unwrap();
    assert!(store.due_logos(now).unwrap().is_empty());
    assert!(store.logo("brand.sk").unwrap().is_some());
    assert!(
        store
            .due_logos(now + TimeDelta::days(9))
            .unwrap()
            .is_empty()
    );
    assert!(store.logo("brand.sk").unwrap().is_none());
}
