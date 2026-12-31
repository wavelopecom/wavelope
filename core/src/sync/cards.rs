//! The sync's side of the address book (`store/cards.rs`, doc/remote-sync.md): whenever the
//! token reaches it, the cards are read (all of them the first time, then
//! `ContactCard/changes`), asked for before the mail and the records of the pass and done here
//! after them (`Engine::pass`); and what's to write is written with the queue, after the
//! records: approved contacts' and mine, in the default address book, each made with its record's
//! uid, or one made elsewhere kept in step around what's on it (`in_step`); Wavelope's cards of
//! those who left Approved deleted; and the News group, its members those in the news.

use std::collections::{BTreeSet, HashMap};
use std::sync::atomic::AtomicU64;

use anyhow::Result;
use chrono::Utc;
use serde_json::{Map, Value, json};

use super::{Engine, Event, call, or_passed_over};
use crate::address;
use crate::jmap::{self, Client};
use crate::store::cards::{
    CARD_STATE, CardFields, CardWrite, GroupWrite, NEWS_GROUP, NEWS_GROUP_NAME, ServerCard,
};
use crate::store::records::digest;

/// The default address book's id, in `sync_state`.
const ADDRESS_BOOK: &str = "address_book";
/// How many cards one `ContactCard/get` asks for, and one `ContactCard/set` writes, at most.
const PAGE: usize = 500;
const WRITES: usize = 50;
/// What's read of a card.
const PROPERTIES: [&str; 7] = [
    "id",
    "uid",
    "kind",
    "name",
    "organizations",
    "emails",
    "media",
];
const PHOTO_TYPE: &str = "image/png";

/// Card `value`, as the server gives it (JSContact, RFC 9553), as far as Wavelope reads it.
pub(super) fn server_card(value: &Value) -> Option<ServerCard> {
    let text = |value: &Value| value.as_str().unwrap_or_default().trim().to_string();
    let name = &value["name"];
    let mut full = text(&name["full"]);
    if full.is_empty() {
        let mut parts: Vec<&Value> = (name["components"].as_array().into_iter().flatten())
            .filter(|part| part["kind"] != "separator")
            .collect();
        // In the order they're shown, unless the card says they're in it already (RFC 9553
        // `isOrdered`): Fastmail keeps the surname first.
        if name["isOrdered"] != true {
            const SHOWN: [&str; 7] = [
                "title",
                "given",
                "given2",
                "surname",
                "surname2",
                "generation",
                "credential",
            ];
            parts.sort_by_key(|part| {
                (SHOWN.iter())
                    .position(|kind| part["kind"] == *kind)
                    .unwrap_or(SHOWN.len())
            });
        }
        let parts: Vec<String> = (parts.into_iter())
            .map(|part| text(&part["value"]))
            .filter(|part| !part.is_empty())
            .collect();
        full = parts.join(" ");
    }
    let sorted = sorted_values;
    let photo = sorted(&value["media"])
        .into_iter()
        .filter(|media| media["kind"] == "photo")
        .find_map(|media| media["blobId"].as_str().map(str::to_string));
    Some(ServerCard {
        id: value["id"].as_str()?.to_string(),
        uid: value["uid"].as_str()?.to_string(),
        group: value["kind"] == "group",
        name: full,
        company: (sorted(&value["organizations"]).first())
            .map(|organization| text(&organization["name"]))
            .unwrap_or_default(),
        emails: (sorted(&value["emails"]).iter())
            .map(|email| text(&email["address"]))
            .filter(|address| !address.is_empty())
            .collect(),
        photo,
    })
}

/// What Wavelope owns on a contact's card, as a patch (or the card's own properties): the
/// whole of each.
fn owned(fields: &CardFields, blob: Option<&str>) -> Map<String, Value> {
    let mut card = Map::new();
    card.insert("name".into(), json!({"@type": "Name", "full": fields.name}));
    card.insert(
        "organizations".into(),
        match fields.company.is_empty() {
            true => Value::Null,
            false => json!({"o1": {"@type": "Organization", "name": fields.company}}),
        },
    );
    let emails: Map<String, Value> = (fields.emails.iter().enumerate())
        .map(|(index, address)| {
            (
                format!("e{}", index + 1),
                json!({"@type": "EmailAddress", "address": address, "pref": index + 1}),
            )
        })
        .collect();
    card.insert("emails".into(), Value::Object(emails));
    card.insert(
        "preferredLanguages".into(),
        match &fields.language {
            Some(language) => json!({"l1": {"@type": "LanguagePref", "language": language}}),
            None => Value::Null,
        },
    );
    card.insert(
        "media".into(),
        match blob {
            Some(blob) => json!({"photo": {"@type": "Media", "kind": "photo", "blobId": blob,
                                           "mediaType": PHOTO_TYPE}}),
            None => Value::Null,
        },
    );
    card
}

/// What's to write on card `current`, made elsewhere and kept in step with `write`'s contact:
/// what differs from it, around what's there. An address keeps its entry (its labels), the name
/// its parts unless it changed, and a photo replaces the card's photos, no other media. Only what
/// Wavelope had there (`CardWrite::before`) is ever taken off.
fn in_step(write: &CardWrite, current: &Value, blob: Option<&str>) -> Map<String, Value> {
    let fields = &write.fields;
    let before = write.before.as_ref();
    let shown = server_card(current).unwrap_or_default();
    let mut patch = Map::new();
    if !fields.name.is_empty() && shown.name != fields.name {
        patch.insert("name".into(), json!({"@type": "Name", "full": fields.name}));
    }
    if shown.company != fields.company {
        if !fields.company.is_empty() {
            patch.insert(
                "organizations".into(),
                json!({"o1": {"@type": "Organization", "name": fields.company}}),
            );
        } else if before.is_some_and(|before| !before.company.is_empty()) {
            patch.insert("organizations".into(), Value::Null);
        }
    }
    // What's no address there (`jana@`) isn't read, nor taken off.
    let on_card: Vec<String> = (shown.emails.iter())
        .map(|email| email.to_lowercase())
        .filter(|email| address::is_valid(email))
        .collect();
    if on_card != fields.emails {
        let entries = current["emails"].as_object();
        let mut emails = Map::new();
        for (index, address) in fields.emails.iter().enumerate() {
            let kept = (entries.into_iter().flatten()).find(|(_, entry)| {
                entry.is_object()
                    && (entry["address"].as_str())
                        .is_some_and(|it| it.trim().eq_ignore_ascii_case(address))
            });
            let (key, mut entry) = match kept {
                Some((key, entry)) => (key.clone(), entry.clone()),
                None => {
                    let mut number = index + 1;
                    let taken = |key: &str| {
                        emails.contains_key(key)
                            || entries.is_some_and(|entries| entries.contains_key(key))
                    };
                    while taken(&format!("w{number}")) {
                        number += 1;
                    }
                    (
                        format!("w{number}"),
                        json!({"@type": "EmailAddress", "address": address}),
                    )
                }
            };
            entry["pref"] = json!(index + 1);
            emails.insert(key, entry);
        }
        for (key, entry) in entries.into_iter().flatten() {
            let no_address = (entry["address"].as_str())
                .is_some_and(|it| !it.trim().is_empty() && !address::is_valid(it.trim()));
            if no_address {
                emails.insert(key.clone(), entry.clone());
            }
        }
        patch.insert("emails".into(), Value::Object(emails));
    }
    let language = (sorted_values(&current["preferredLanguages"]).first())
        .and_then(|language| language["language"].as_str())
        .map(str::to_string);
    match &fields.language {
        Some(wanted) if language.as_ref() != Some(wanted) => {
            patch.insert(
                "preferredLanguages".into(),
                json!({"l1": {"@type": "LanguagePref", "language": wanted}}),
            );
        }
        None if language.is_some() && before.is_some_and(|before| before.language.is_some()) => {
            patch.insert("preferredLanguages".into(), Value::Null);
        }
        _ => {}
    }
    let photo_changed = before.map_or(fields.photo.is_some(), |before| {
        before.photo != fields.photo
    });
    if photo_changed {
        let media = current["media"].as_object();
        let photos: Vec<&String> = (media.into_iter().flatten())
            .filter(|(_, media)| media["kind"] == "photo")
            .map(|(key, _)| key)
            .collect();
        match blob {
            Some(blob) => {
                let photo = json!({"@type": "Media", "kind": "photo", "blobId": blob,
                                   "mediaType": PHOTO_TYPE});
                if media.is_some() {
                    for key in photos.iter().filter(|key| **key != "photo") {
                        patch.insert(format!("media/{key}"), Value::Null);
                    }
                    patch.insert("media/photo".into(), photo);
                } else {
                    patch.insert("media".into(), json!({"photo": photo}));
                }
            }
            None if before.is_some_and(|before| before.photo.is_some()) => {
                for key in photos {
                    patch.insert(format!("media/{key}"), Value::Null);
                }
            }
            None => {}
        }
    }
    patch
}

/// A map of a card's (`emails`, `media`, …) in its `pref` order.
fn sorted_values(map: &Value) -> Vec<Value> {
    let mut entries: Vec<(&String, &Value)> = map.as_object().into_iter().flatten().collect();
    entries.sort_by_key(|(key, entry)| (entry["pref"].as_u64().unwrap_or(u64::MAX), *key));
    entries
        .into_iter()
        .map(|(_, entry)| entry.clone())
        .collect()
}

/// The group's members, as a card has them.
fn members(uids: &BTreeSet<String>) -> Value {
    Value::Object(uids.iter().map(|uid| (uid.clone(), json!(true))).collect())
}

/// A card made with its properties, nothing in it null.
fn made(mut card: Map<String, Value>) -> Value {
    card.retain(|_, value| !value.is_null());
    Value::Object(card)
}

/// What changed in the address book since it was last read (`Engine::ask_cards`).
pub(super) struct Cards {
    /// The account it's in.
    account: String,
    /// Its state when it was last read, if it was.
    since: Option<String>,
    /// The cards made or changed, as they are now.
    cards: Vec<Value>,
    /// The ids of those gone.
    gone: Vec<String>,
    /// Its state then.
    state: String,
}

/// What goes in one `ContactCard/set`.
#[derive(Default)]
struct Batch<'a> {
    create: Map<String, Value>,
    update: Map<String, Value>,
    /// The contacts' cards in it, how each goes, and its photo's blob.
    cards: Vec<(&'a CardWrite, Goes, Option<String>)>,
    group: Option<(GroupWrite, Goes)>,
    destroy: Vec<String>,
}

impl Batch<'_> {
    /// The News group goes too, in address book `book` if it's made.
    fn add_group(&mut self, group: GroupWrite, book: &str) {
        let members = members(&group.members);
        let goes = match &group.card {
            Some(id) => {
                (self.update).insert(id.clone(), json!({"members": members}));
                Goes::Updated(id.clone())
            }
            None => {
                let made = json!({"@type": "Card", "version": "1.0", "kind": "group",
                                  "uid": NEWS_GROUP, "addressBookIds": {book: true},
                                  "name": {"@type": "Name", "full": NEWS_GROUP_NAME},
                                  "members": members});
                self.create.insert("g".into(), made);
                Goes::Made("g".into())
            }
        };
        self.group = Some((group, goes));
    }
}

/// How a card goes in a `ContactCard/set`.
enum Goes {
    /// Made, under this key.
    Made(String),
    /// Changed: the card with this id.
    Updated(String),
    /// It doesn't: nothing differs on the card with this id.
    Written(String),
}

impl Goes {
    /// The id on the server of the card that went so, `set` the server's answer, or why it was
    /// refused.
    fn went<'a>(
        &'a self,
        set: &'a jmap::Set,
    ) -> std::result::Result<&'a str, Option<&'a jmap::SetError>> {
        match self {
            Goes::Written(id) => Ok(id),
            Goes::Updated(id) if set.updated.contains_key(id) => Ok(id),
            Goes::Updated(id) => Err(set.not_updated.get(id)),
            Goes::Made(key) => set.created_id(key).ok_or(set.not_created.get(key)),
        }
    }
}

/// What a card to destroy is in `Engine::refused`.
const DESTROYED: &str = "destroyed";

/// What contact card `write` is in `Engine::refused`: what it says, on which card.
fn what_goes(write: &CardWrite) -> String {
    format!("{:?} {:?}", write.card, write.fields)
}

/// The same of the News group.
fn group_goes(group: &GroupWrite) -> String {
    format!("{:?} {:?}", group.card, group.members)
}

impl Engine {
    /// Asks for the cards that changed on the server since they were last read (all of them the
    /// first time, or when it can't say what changed), for `take_cards`. None without an address
    /// book.
    pub(super) fn ask_cards(&self, client: &Client) -> Result<Option<Cards>> {
        let Some(account) = client.session.contacts_account() else {
            return Ok(None);
        };
        let since = self.store().sync_value(CARD_STATE)?;
        let Some(mut state) = since.clone() else {
            return self.ask_all_cards(client, account).map(Some);
        };
        // Each once, though it's on several of the pages.
        let (mut changed, mut gone) = (BTreeSet::new(), BTreeSet::new());
        loop {
            self.go_on()?;
            let responses = client.request(vec![call(
                "ContactCard/changes",
                json!({"accountId": account, "sinceState": state}),
                "c",
            )])?;
            let changes: jmap::Changes = match responses.get("c") {
                Ok(changes) => changes,
                Err(error) if jmap::is_method_error(&error, "cannotCalculateChanges") => {
                    log::warn!("cards: the server can't say what changed: all again");
                    return self.ask_all_cards(client, account).map(Some);
                }
                Err(error) => return Err(error),
            };
            anyhow::ensure!(
                !changes.has_more_changes || changes.new_state != state,
                "ContactCard/changes returned more pages without advancing"
            );
            changed.extend(changes.created.into_iter().chain(changes.updated));
            gone.extend(changes.destroyed);
            state = changes.new_state;
            if !changes.has_more_changes {
                break;
            }
        }
        let ids: Vec<String> = changed.difference(&gone).cloned().collect();
        let (cards, _) = self.get_cards(client, &account, &ids)?;
        Ok(Some(Cards {
            account,
            since,
            cards,
            gone: gone.into_iter().collect(),
            state,
        }))
    }

    /// Asks for every card the server has: the state first, so what changes as they're read is
    /// read again after. Those here that it doesn't list are asked for too: only one it says it
    /// doesn't have is gone, as its contact is a new sender then, on every Mac.
    fn ask_all_cards(&self, client: &Client, account: String) -> Result<Cards> {
        let since = self.store().sync_value(CARD_STATE)?;
        let responses = client.request(vec![call(
            "ContactCard/get",
            json!({"accountId": account, "ids": []}),
            "s",
        )])?;
        let state: jmap::Got<Value> = responses.get("s")?;
        let query = json!({"accountId": account});
        let mut ids = self.list_all(client, "ContactCard/query", &query)?;
        log::info!("cards: the address book has {} cards", ids.len());
        let listed: BTreeSet<String> = ids.iter().cloned().collect();
        let here = self.store().card_rows()?.into_iter().map(|row| row.id);
        ids.extend(here.filter(|id| !listed.contains(id)));
        let (cards, gone) = self.get_cards(client, &account, &ids)?;
        Ok(Cards {
            account,
            since,
            cards,
            gone,
            state: state.state,
        })
    }

    /// The cards `ids`, and those of them the server says it doesn't have.
    fn get_cards(
        &self,
        client: &Client,
        account: &str,
        ids: &[String],
    ) -> Result<(Vec<Value>, Vec<String>)> {
        let (mut cards, mut missing) = (Vec::new(), Vec::new());
        for ids in ids.chunks(client.max_get().min(PAGE)) {
            self.go_on()?;
            let responses = client.request(vec![call(
                "ContactCard/get",
                json!({"accountId": account, "ids": ids, "properties": PROPERTIES}),
                "g",
            )])?;
            let got: jmap::Got<Value> = responses.get("g")?;
            cards.extend(got.list);
            missing.extend(got.not_found);
        }
        Ok((cards, missing))
    }

    /// What the cards `asked` for (`ask_cards`) do here, each by itself. That they were read is
    /// kept last: a pass that doesn't get here asks for them again. It isn't kept if the whole
    /// address book is to be read by now, a record its cards waited for having come since.
    pub(super) fn take_cards(&mut self, client: &Client, asked: &Cards) -> Result<()> {
        let mut changed = false;
        for card in &asked.cards {
            changed |= self.take_or_leave_card(client, &asked.account, card)?;
        }
        for id in &asked.gone {
            changed |= self.store().card_gone(id)?;
        }
        // Those it doesn't have, and it still doesn't say they went: they were made and deleted
        // between two answers (RFC 8620 §5.2). Their contact is given another.
        for id in std::mem::take(&mut self.missing_cards) {
            self.store().card_destroyed(&id)?;
        }
        if self.store().sync_value(CARD_STATE)? == asked.since {
            self.store().set_sync_value(CARD_STATE, &asked.state)?;
        }
        if changed {
            self.tell(Event::Changed);
        }
        Ok(())
    }

    /// `take_card`, or, the card itself at fault, that's said and it's left: the others are read.
    fn take_or_leave_card(
        &mut self,
        client: &Client,
        account: &str,
        value: &Value,
    ) -> Result<bool> {
        let taken = self.take_card(client, account, value);
        let what = format_args!("card {} not read", value["id"]);
        Ok(or_passed_over(taken, what)?.unwrap_or(false))
    }

    /// Card `value`, read: what it does here (`Store::card_seen`). On a contact's card, a photo
    /// put there elsewhere is their picture; on one made elsewhere and just linked to them, it is
    /// if they have none.
    fn take_card(&mut self, client: &Client, account: &str, value: &Value) -> Result<bool> {
        let Some(card) = server_card(value) else {
            log::warn!("cards: a card without an id or uid: {}", value["id"]);
            return Ok(false);
        };
        let contact = self.store().card_contact(&card)?;
        let photo = match (contact, &card.photo) {
            (Some(contact), Some(blob))
                if self.store().card_photo_seen(&card.id)?.as_ref() != Some(blob) =>
            {
                let had = self.store().contact_picture(contact)?;
                self.card_picture(client, account, &card.id, blob, had.as_deref())?
            }
            _ => None,
        };
        let mut changed = self.store().card_seen(&card, photo.as_deref())?;
        let mut pictured = changed && photo.is_some();
        if contact.is_none()
            && let Some(blob) = &card.photo
            && let Some(linked) = self.store().card_contact(&card)?
            && self.store().contact_picture(linked)?.is_none()
            && let Some(picture) = self.card_picture(client, account, &card.id, blob, None)?
        {
            pictured = self.store().card_photo_taken(linked, &picture)?;
            changed |= pictured;
        }
        if pictured {
            self.tell(Event::Pictures);
        }
        Ok(changed)
    }

    /// Card `id`'s photo, `blob`, as a contact's picture: none if it's `had` (Wavelope's own, as
    /// it was uploaded), isn't a picture, or the server doesn't give it.
    fn card_picture(
        &self,
        client: &Client,
        account: &str,
        id: &str,
        blob: &str,
        had: Option<&[u8]>,
    ) -> Result<Option<Vec<u8>>> {
        let photo = client.download_from(account, blob, "photo", PHOTO_TYPE, &AtomicU64::new(0));
        let what = format_args!("card {id}'s photo not downloaded");
        let Some(bytes) = or_passed_over(photo, what)? else {
            return Ok(None);
        };
        if had.map(digest) == Some(digest(&bytes)) {
            return Ok(None);
        }
        Ok(match crate::contact_picture::load(&bytes) {
            Ok(image) => {
                let crop = crate::contact_picture::Crop::middle(image.dimensions());
                crate::contact_picture::cropped(&image, crop)
                    .ok()
                    .map(|(png, _)| png)
            }
            Err(error) => {
                log::warn!("cards: card {id}'s photo isn't a picture: {error}");
                None
            }
        })
    }

    /// The default address book, where Wavelope's cards go.
    fn address_book(&mut self, client: &Client, account: &str) -> Result<String> {
        if let Some(book) = self.store().sync_value(ADDRESS_BOOK)? {
            return Ok(book);
        }
        let responses = client.request(vec![call(
            "AddressBook/get",
            json!({"accountId": account, "properties": ["id", "name", "isDefault"]}),
            "b",
        )])?;
        let got: jmap::Got<Value> = responses.get("b")?;
        let book = (got.list.iter())
            .find(|book| book["isDefault"] == true)
            .or(got.list.first())
            .and_then(|book| book["id"].as_str())
            .map(str::to_string)
            .ok_or_else(|| anyhow::anyhow!("the account has no address book"))?;
        self.store().set_sync_value(ADDRESS_BOOK, &book)?;
        Ok(book)
    }

    /// Writes what's to write to the address book (`Store::cards_to_write`), a batch at a time.
    /// What the server refuses is said in the log, and tried again later (`Engine::refused`).
    pub(super) fn write_cards(&mut self, client: &Client) -> Result<()> {
        if client.read_only() {
            return Ok(());
        }
        let Some(account) = client.session.contacts_account() else {
            return Ok(());
        };
        // Not before the address book was read once: what's there decides what's made.
        if self.store().sync_value(CARD_STATE)?.is_none() {
            return Ok(());
        }
        let mut plan = self.store().cards_to_write()?;
        self.store().hold_cards(&mut plan)?;
        let now = Utc::now();
        let refused = &self.refused;
        (plan.write).retain(|write| !refused.waits(&write.uid, &what_goes(write), now));
        plan.destroy.retain(|id| !refused.waits(id, DESTROYED, now));
        (plan.group).take_if(|group| refused.waits(NEWS_GROUP, &group_goes(group), now));
        if plan.is_empty() {
            return Ok(());
        }
        let book = self.address_book(client, &account)?;
        let most = client.max_set();
        let mut batches = (plan.write).chunks(WRITES.min(most).min(client.max_get()));
        loop {
            self.go_on()?;
            // The group and the cards to destroy go where there's room for them.
            let write = batches.next().unwrap_or_default();
            let room = most - write.len();
            let group = if room > 0 { plan.group.take() } else { None };
            let room = room - usize::from(group.is_some());
            let destroy = (plan.destroy).split_off(plan.destroy.len().saturating_sub(room));
            if write.is_empty() && group.is_none() && destroy.is_empty() {
                return Ok(());
            }
            let mut batch = self.batch_of(client, &account, &book, write)?;
            batch.destroy = destroy;
            if let Some(group) = group {
                batch.add_group(group, &book);
            }
            self.send_cards(client, &account, &batch)?;
        }
    }

    /// The cards `write` as they go in one `ContactCard/set`, their photos uploaded.
    fn batch_of<'a>(
        &mut self,
        client: &Client,
        account: &str,
        book: &str,
        write: &'a [CardWrite],
    ) -> Result<Batch<'a>> {
        // Those made elsewhere, as they are now: written around what's on them.
        let elsewhere: Vec<&String> = (write.iter())
            .filter(|write| !write.ours)
            .filter_map(|write| write.card.as_ref())
            .collect();
        let mut current: HashMap<String, Value> = HashMap::new();
        if !elsewhere.is_empty() {
            let responses = client.request(vec![call(
                "ContactCard/get",
                json!({"accountId": account, "ids": elsewhere,
                       "properties": ["id", "uid", "kind", "name", "organizations", "emails",
                                      "preferredLanguages", "media"]}),
                "g",
            )])?;
            let got: jmap::Got<Value> = responses.get("g")?;
            for card in got.list {
                if let Some(id) = card["id"].as_str() {
                    current.insert(id.to_string(), card.clone());
                }
            }
        }
        let mut batch = Batch::default();
        for (index, write) in write.iter().enumerate() {
            let blob = match &write.picture {
                Some(bytes) => {
                    let uploaded = client.upload_to(account, bytes, PHOTO_TYPE);
                    let what = format_args!("contact {}'s card not written", write.contact);
                    let Some(blob) = or_passed_over(uploaded, what)? else {
                        (self.refused).add(&write.uid, &what_goes(write), Utc::now());
                        continue;
                    };
                    Some(blob)
                }
                None => write.blob.clone().filter(|_| write.fields.photo.is_some()),
            };
            let goes = match &write.card {
                Some(id) if !write.ours => {
                    let Some(card) = current.get(id) else {
                        let contact = write.contact;
                        log::info!("cards: contact {contact}'s card is gone; read next");
                        continue;
                    };
                    let patch = in_step(write, card, blob.as_deref());
                    if patch.is_empty() {
                        Goes::Written(id.clone())
                    } else {
                        (batch.update).insert(id.clone(), Value::Object(patch));
                        Goes::Updated(id.clone())
                    }
                }
                Some(id) => {
                    let owned = owned(&write.fields, blob.as_deref());
                    (batch.update).insert(id.clone(), Value::Object(owned));
                    Goes::Updated(id.clone())
                }
                None => {
                    let mut card = owned(&write.fields, blob.as_deref());
                    card.insert("@type".into(), json!("Card"));
                    card.insert("version".into(), json!("1.0"));
                    card.insert("kind".into(), json!("individual"));
                    card.insert("uid".into(), json!(write.uid));
                    card.insert("addressBookIds".into(), json!({book: true}));
                    let key = format!("c{index}");
                    batch.create.insert(key.clone(), made(card));
                    Goes::Made(key)
                }
            };
            batch.cards.push((write, goes, blob));
        }
        Ok(batch)
    }

    /// Sends `batch`, and keeps what came of each card in it.
    fn send_cards(&mut self, client: &Client, account: &str, batch: &Batch) -> Result<()> {
        let Batch {
            create,
            update,
            destroy,
            ..
        } = batch;
        let mut set = jmap::Set::default();
        if !(create.is_empty() && update.is_empty() && destroy.is_empty()) {
            let answer = client.request(vec![call(
                "ContactCard/set",
                json!({"accountId": account, "create": create, "update": update,
                       "destroy": destroy}),
                "0",
            )]);
            let answer = answer.and_then(|responses| responses.get("0"));
            // Refused all at once, each of them is.
            set = or_passed_over(answer, format_args!("cards not written"))?.unwrap_or_default();
        }
        for (write, goes, blob) in &batch.cards {
            match goes.went(&set) {
                Ok(id) => {
                    self.refused.remove(&write.uid);
                    self.store().card_written(write, id, blob.as_deref())?;
                    log::info!("cards: wrote contact {}'s card {id}", write.contact);
                }
                Err(error) => self.card_refused(&write.uid, &what_goes(write), goes, error)?,
            }
        }
        if let Some((group, goes)) = &batch.group {
            match goes.went(&set) {
                Ok(id) => {
                    self.refused.remove(NEWS_GROUP);
                    self.store().group_written(id, &group.members)?;
                    log::info!("cards: the News group has {} members", group.members.len());
                }
                Err(error) => self.card_refused(NEWS_GROUP, &group_goes(group), goes, error)?,
            }
        }
        for id in destroy {
            if set.gone(id) {
                self.refused.remove(id);
                self.store().card_destroyed(id)?;
                log::info!("cards: deleted card {id}, its contact no longer approved");
            } else {
                self.refused.add(id, DESTROYED, Utc::now());
                log::warn!("cards: the server didn't delete card {id}");
            }
        }
        Ok(())
    }

    /// The server refused card `uid`, which went as `goes`, saying `what`: it's tried again
    /// later.
    fn card_refused(
        &mut self,
        uid: &str,
        what: &str,
        goes: &Goes,
        error: Option<&jmap::SetError>,
    ) -> Result<()> {
        log::warn!(
            "cards: the server refused card {uid}: {}",
            jmap::why_not(error)
        );
        self.refused.add(uid, what, Utc::now());
        match goes {
            // The address book it was to be made in may be gone: it's asked for again.
            Goes::Made(_) => self.store().delete_sync_value(ADDRESS_BOOK)?,
            Goes::Updated(id) if error.is_some_and(|error| error.kind == "notFound") => {
                self.missing_cards.insert(id.clone());
            }
            _ => {}
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests;
