//! The sync's side of Wavelope's records (`store/records.rs`, doc/remote-sync.md): the
//! server's mailbox "Wavelope" (made by its name the first time a record is written, unsubscribed),
//! all of its records read once before any mail, then each as `Email/changes` brings it, and the
//! ones changed here written as the queue is sent: each the next revision, its JSON gzipped and
//! a contact's picture uploaded, the message before it destroyed once the server has it. A
//! record moved out of their mailbox (archived by another app) is moved back. The header alone
//! makes no record: anyone can write it on mail they send, so a message is one only if it's
//! known here already, or it's in the records' mailbox and was never delivered (`record_in`).

use std::collections::{BTreeSet, HashMap};
use std::sync::atomic::AtomicU64;

use anyhow::{Context as _, Result};
use chrono::Utc;
use serde_json::{Map, Value, json};

use super::{Engine, Event, call, or_left_out, or_passed_over};
use crate::headers;
use crate::jmap::{self, Client};
use crate::store::database_failed;
use crate::store::records::{
    EARLIER_HEADER, EARLIER_MAILBOX, FILE_NAME, FILE_TYPE, FORMAT, HEADER, LaterFormat,
    PICTURE_NAME, PICTURE_TYPE, RecordFile, RecordHeader, RecordKind, SUBJECT, TEXT, ToWrite,
    Verdict, digest,
};

pub(super) use crate::store::records::MAILBOX;

/// What the records that couldn't be read are in `Engine::refused`, and one to destroy.
const UNREAD: &str = "unread records";
const DESTROYED: &str = "destroyed";

/// Set in `sync_state` once all of the account's records have been read (`read_records`): the
/// format they were read in (`FORMAT`), as those in a later one are passed over.
pub(super) const RECORDS_READ: &str = "records_read";
/// How many records one `Email/get` asks for, and one `Email/set` writes, at most.
const PAGE: usize = 200;
const WRITES: usize = 20;

/// What `Email/get` asks of a record.
const PROPERTIES: [&str; 5] = ["id", "threadId", "mailboxIds", "headers", "attachments"];
const BODY_PROPERTIES: [&str; 4] = ["partId", "blobId", "name", "type"];

/// Whether message `email` was delivered (`headers::delivered`).
fn delivered(email: &jmap::Email) -> bool {
    headers::delivered(email.headers.iter().map(|header| header.name.as_str()))
}

/// What message `email`'s header says it is, if it's a record: one that's `known` here by its id
/// already, or one in `mailbox`, the records', that was never delivered. Mail with the header is
/// mail: taken for a record, a stranger's could approve them or change who I am.
fn record_in(email: &jmap::Email, mailbox: Option<&str>, known: bool) -> Option<RecordHeader> {
    let in_place = mailbox.is_some_and(|id| email.mailbox_ids.get(id) == Some(&true));
    if !known && (!in_place || delivered(email)) {
        return None;
    }
    (email.headers.iter())
        .find(|header| {
            [HEADER, EARLIER_HEADER]
                .iter()
                .any(|name| header.name.eq_ignore_ascii_case(name))
        })
        .and_then(|header| RecordHeader::parse(&header.value))
}

/// A record message's attachment called `name`: its blob.
fn attachment<'a>(email: &'a jmap::Email, name: &str) -> Option<&'a str> {
    (email.attachments.iter())
        .find(|part| part.name.as_deref() == Some(name))
        .and_then(|part| part.blob_id.as_deref())
}

/// Whether what kept a record from being read, `error`, is its own fault, whichever Mac reads it:
/// not the server's, which didn't give it, the database's here, or a format's to come.
fn is_damaged(error: &anyhow::Error) -> bool {
    !(error.is::<LaterFormat>() || error.is::<jmap::HttpStatus>() || database_failed(error))
}

/// Uploads what record `write` is made of: the blobs of its JSON and of its picture, if it has
/// one, the one the server has already if it's the same.
fn upload_record(client: &Client, write: &ToWrite) -> Result<(String, Option<String>)> {
    let file = client.upload(&write.file.pack()?, FILE_TYPE)?;
    let picture = match (&write.picture, &write.row.picture) {
        (None, _) => None,
        (Some(bytes), Some((had, blob))) if *had == digest(bytes) => Some(blob.clone()),
        (Some(bytes), _) => Some(client.upload(bytes, PICTURE_TYPE)?),
    };
    Ok((file, picture))
}

/// What record `write` is in `Engine::refused`: what it says.
fn what_goes(write: &ToWrite) -> String {
    write.file.fields.to_string()
}

/// The message record `write` is on the server, in `mailbox`, from and to `me`: its JSON is the
/// blob `file`, and its picture, if it has one, `picture`.
fn record_message(
    write: &ToWrite,
    mailbox: &str,
    me: &Value,
    file: &str,
    picture: Option<&str>,
) -> Result<Value> {
    let header = (write.file.header()).context("a record of no type to write")?;
    let mut attachments = vec![json!({"blobId": file, "type": FILE_TYPE, "name": FILE_NAME,
                                      "disposition": "attachment"})];
    if let Some(blob) = picture {
        attachments.push(
            json!({"blobId": blob, "type": PICTURE_TYPE, "name": PICTURE_NAME,
                                "disposition": "attachment"}),
        );
    }
    Ok(json!({
        "mailboxIds": {mailbox: true},
        "keywords": {"$seen": true},
        "from": me,
        "to": me,
        "subject": SUBJECT,
        "messageId": [header.message_id()],
        "sentAt": write.file.updated.to_rfc3339_opts(chrono::SecondsFormat::Secs, true),
        format!("header:{HEADER}:asText"): header.format(),
        "bodyValues": {"t": {"value": TEXT}},
        "textBody": [{"partId": "t", "type": "text/plain"}],
        "attachments": attachments,
    }))
}

impl Engine {
    /// What record message `email` is, if it's one (`record_in`).
    pub(super) fn record_of(&self, email: &jmap::Email) -> Result<Option<RecordHeader>> {
        let known = self.store().is_record_message(&email.id)?;
        Ok(record_in(email, self.records_mailbox.as_deref(), known))
    }

    /// All of the server's mail, as `Email/query` filters it: what's in a mailbox other than
    /// the records'. (A record another app moved out is listed, and moved back as it's read.)
    pub(super) fn mail_filter(&self) -> Option<Value> {
        (self.records_mailbox.as_ref()).map(|id| json!({"inMailboxOtherThan": [id]}))
    }

    /// The records' mailbox among `mailboxes`, the server's, if it's there. One with the name it
    /// had while the app was Waterway is renamed, if this database has records on the server:
    /// otherwise it's someone's own folder. Should the server refuse, it's used as it is.
    pub(super) fn find_records_mailbox(
        &self,
        client: &Client,
        mailboxes: &[jmap::Mailbox],
    ) -> Result<Option<String>> {
        let named = |name: &str| {
            (mailboxes.iter())
                .find(|mailbox| mailbox.parent_id.is_none() && mailbox.name == name)
                .map(|mailbox| mailbox.id.clone())
        };
        if let Some(id) = named(MAILBOX) {
            return Ok(Some(id));
        }
        let Some(id) = named(EARLIER_MAILBOX) else {
            return Ok(None);
        };
        if !self.store().has_records_on_server()? {
            return Ok(None);
        }
        if !client.read_only() {
            let responses = client.request(vec![call(
                "Mailbox/set",
                json!({"accountId": client.account, "update": {&id: {"name": MAILBOX}}}),
                "0",
            )])?;
            let set: jmap::Set = responses.get("0")?;
            match set.not_updated.get(&id) {
                Some(error) => log::warn!("sync: couldn't rename {EARLIER_MAILBOX}: {error}"),
                None => log::info!("sync: renamed {EARLIER_MAILBOX} to {MAILBOX} on the server"),
            }
        }
        Ok(Some(id))
    }

    /// The server's mailbox for the records, made there if it has none: unsubscribed, so IMAP
    /// clients that go by subscriptions leave it out.
    fn records_mailbox_id(&mut self, client: &Client) -> Result<String> {
        if let Some(id) = &self.records_mailbox {
            return Ok(id.clone());
        }
        let made = json!({"name": MAILBOX, "parentId": null, "isSubscribed": false});
        self.make_mailbox(client, made)?;
        self.records_mailbox
            .clone()
            .with_context(|| format!("the server has no {MAILBOX} after making it"))
    }

    /// Whether the account's records are still to be read, all of them, by this Wavelope.
    pub(super) fn records_to_read(&self) -> Result<bool> {
        let read = self.store().sync_value(RECORDS_READ)?;
        Ok(read != Some(FORMAT.to_string()))
    }

    /// Every record the account has, in their mailbox (tombstones first, so a merge's goes
    /// before the contact it went into), before any of its mail is brought in: a blocked
    /// sender's mail is then filed as theirs as it comes, not refiled after. Mail delivered to
    /// their mailbox comes in as mail does, after them. Those known here that aren't there are
    /// asked for too: moved, gone with no one to say so, or not read before.
    pub(super) fn read_records(&mut self, client: &Client) -> Result<()> {
        let mut ids = Vec::new();
        if let Some(mailbox) = &self.records_mailbox {
            let query = json!({"accountId": client.account, "filter": {"inMailbox": mailbox},
                               "sort": [{"property": "receivedAt", "isAscending": true}]});
            ids = self.list_all(client, "Email/query", &query)?;
        }
        let listed: BTreeSet<String> = ids.iter().cloned().collect();
        let known = (self.store().record_rows()?.into_iter()).filter_map(|row| row.jmap_id);
        let known: BTreeSet<String> = known.chain(self.unread_records()?).collect();
        ids.extend(known.difference(&listed).cloned());
        let mut records: Vec<(jmap::Email, RecordHeader)> = Vec::new();
        let mut mail: Vec<String> = Vec::new();
        for email in self.record_messages(client, &ids)? {
            match self.record_of(&email)? {
                Some(header) => records.push((email, header)),
                None if delivered(&email) => mail.push(email.id),
                None => {}
            }
        }
        log::info!("sync: the account has {} records", records.len());
        self.take_records(client, records)?;
        for ids in mail.chunks(self.batch.min(client.max_get())) {
            self.bring_in(client, ids, &[])?;
        }
        self.store()
            .set_sync_value(RECORDS_READ, &FORMAT.to_string())
    }

    /// The records' messages `ids`, those the server has: any other is written again
    /// (`Store::record_message_gone`), and one that can't be read is said in the log.
    fn record_messages(&self, client: &Client, ids: &[String]) -> Result<Vec<jmap::Email>> {
        let mut found = Vec::new();
        for ids in ids.chunks(client.max_get().min(PAGE)) {
            self.go_on()?;
            let responses = client.request(vec![call(
                "Email/get",
                json!({"accountId": client.account, "ids": ids,
                       "properties": PROPERTIES, "bodyProperties": BODY_PROPERTIES}),
                "g",
            )])?;
            let got = responses.each::<jmap::Email>("g")?;
            for (id, email) in got.list {
                found.extend(or_left_out(&id, email)?);
            }
            for id in &got.not_found {
                self.store().record_message_gone(id)?;
            }
        }
        Ok(found)
    }

    /// The messages of the records that couldn't be read (`Store::unread_records`).
    fn unread_records(&self) -> Result<Vec<String>> {
        let unread = self.store().unread_records()?;
        Ok(unread.into_values().map(|record| record.jmap_id).collect())
    }

    /// Reads the records that couldn't be again: as the sync starts, then less and less often
    /// while they can't.
    pub(super) fn read_unread_records(&mut self, client: &Client) -> Result<()> {
        let unread = self.unread_records()?;
        if unread.is_empty() || (self.refused).waits(UNREAD, &unread.join(" "), Utc::now()) {
            return Ok(());
        }
        let mut records = Vec::new();
        for email in self.record_messages(client, &unread)? {
            if let Some(header) = self.record_of(&email)? {
                records.push((email, header));
            }
        }
        self.take_records(client, records)?;
        let unread = self.unread_records()?;
        if unread.is_empty() {
            self.refused.remove(UNREAD);
        } else {
            (self.refused).add(UNREAD, &unread.join(" "), Utc::now());
        }
        Ok(())
    }

    /// What each of `records` the server has does here (`take_record`): tombstones first, as a
    /// merge's goes before the contact it went into.
    pub(super) fn take_records(
        &mut self,
        client: &Client,
        mut records: Vec<(jmap::Email, RecordHeader)>,
    ) -> Result<()> {
        records.sort_by_key(|(_, header)| header.kind != RecordKind::Tombstone);
        let mut changed = false;
        for (email, header) in &records {
            changed |= self.take_record(client, email, header)?;
        }
        if changed {
            self.tell(Event::Changed);
        }
        Ok(())
    }

    /// A record the server has, message `email`: applied if it's one this database doesn't
    /// have yet, destroyed if it lost, left as it is if it's the one it has. Moved out of the
    /// records' mailbox, it's moved back. One that can't be read is said in the log and tried
    /// again later (`Store::record_unread`): the mail mustn't wait for it. Whether anything here
    /// changed.
    fn take_record(
        &mut self,
        client: &Client,
        email: &jmap::Email,
        header: &RecordHeader,
    ) -> Result<bool> {
        let RecordHeader { uid, revision, .. } = header;
        let kept = self.keep_record_in_place(client, &email.id, &email.mailbox_ids, uid);
        or_passed_over(kept, format_args!("record {uid} left where it is"))?;
        let verdict = self.store().judge_record(header, &email.id)?;
        match verdict {
            Verdict::Current => {
                self.store().no_longer_unread(&email.id)?;
                return Ok(false);
            }
            Verdict::Stale => {
                log::debug!("sync: record {uid} rev {revision} is stale");
                self.store().record_is_stale(&email.id)?;
                return Ok(false);
            }
            Verdict::Superseded | Verdict::Apply | Verdict::Tie => {}
        }
        let read = self.read_record(client, email, header, verdict);
        let damaged = read.as_ref().is_err_and(is_damaged);
        let read = or_passed_over(read, format_args!("record {uid} rev {revision} not read"))?;
        if read.is_none() {
            (self.store()).record_unread(header, &email.id, damaged)?;
        }
        Ok(read.unwrap_or(false))
    }

    /// The record `email`, not the one here (`verdict`), read, and applied unless it loses to
    /// what's here. Whether anything here changed.
    fn read_record(
        &mut self,
        client: &Client,
        email: &jmap::Email,
        header: &RecordHeader,
        verdict: Verdict,
    ) -> Result<bool> {
        let store = self.store();
        let progress = AtomicU64::new(0);
        let blob = attachment(email, FILE_NAME).context("a record without its JSON")?;
        let file = RecordFile::unpack(&client.download(blob, FILE_NAME, FILE_TYPE, &progress)?)?;
        anyhow::ensure!(
            file.header().as_ref() == Some(header),
            "record {} says it's {} rev {} inside",
            header.uid,
            file.uid,
            file.revision
        );
        match verdict {
            Verdict::Superseded
                if !store.record_agrees(&file)? && store.merged_record(&file)?.is_none() =>
            {
                log::info!(
                    "sync: record {} rev {} goes after a change here",
                    header.uid,
                    header.revision
                );
                store.supersede_record(&file, &email.id, attachment(email, PICTURE_NAME))?;
                return Ok(false);
            }
            Verdict::Tie if !store.record_wins_tie(&file)? => {
                store.record_is_stale(&email.id)?;
                return Ok(false);
            }
            _ => {}
        }
        // A contact's picture, if it isn't the one here already.
        let wanted = file.fields.get("picture").and_then(Value::as_str);
        let here = (store.record_row(&header.uid)?)
            .and_then(|row| row.picture)
            .map(|(digest, _)| digest);
        let picture_blob = attachment(email, PICTURE_NAME).filter(|_| wanted.is_some());
        let picture = match (wanted, picture_blob) {
            (Some(wanted), Some(blob)) if here.as_deref() != Some(wanted) => {
                let bytes = client.download(blob, PICTURE_NAME, PICTURE_TYPE, &progress)?;
                (digest(&bytes) == wanted).then_some(bytes)
            }
            _ => None,
        };
        store.apply_record(&file, &email.id, picture.as_deref(), picture_blob)?;
        log::info!(
            "sync: applied record {} rev {} ({})",
            header.uid,
            header.revision,
            header.kind.code()
        );
        if !header.kind.single() {
            self.tell(Event::Pictures);
        }
        Ok(true)
    }

    /// A record's message `id`, in `mailboxes` on the server: moved back to the records'
    /// mailbox if another app moved it out (archived it, or put it in the Trash).
    fn keep_record_in_place(
        &mut self,
        client: &Client,
        id: &str,
        mailboxes: &HashMap<String, bool>,
        uid: &str,
    ) -> Result<()> {
        if client.read_only() {
            return Ok(());
        }
        let mailbox = self.records_mailbox_id(client)?;
        let elsewhere = mailboxes.len() != 1 || !mailboxes.get(&mailbox).copied().unwrap_or(false);
        if !elsewhere {
            return Ok(());
        }
        let responses = client.request(vec![call(
            "Email/set",
            json!({"accountId": client.account,
                   "update": {id: {"mailboxIds": {&mailbox: true}}}}),
            "0",
        )])?;
        let set: jmap::Set = responses.get("0")?;
        match set.not_updated.get(id) {
            Some(error) => log::warn!("sync: couldn't move record {uid} back: {error}"),
            None => log::info!("sync: moved record {uid} back to {MAILBOX}"),
        }
        Ok(())
    }

    /// Writes the records changed here (`Store::records_to_write`), a batch at a time, each the
    /// next revision, and then destroys what's stale: the ones they replaced, once the server has
    /// the next, and the tombstones kept long enough. One the server refuses is tried again later
    /// (`Engine::refused`).
    pub(super) fn write_records(&mut self, client: &Client) -> Result<()> {
        if client.read_only() {
            return Ok(());
        }
        let now = Utc::now();
        let database = self.store().database_id()?;
        let (expired, writes): (Vec<ToWrite>, Vec<ToWrite>) = (self.store())
            .records_to_write(&database, now)?
            .into_iter()
            .filter(|write| !(self.refused).waits(&write.row.uid, &what_goes(write), now))
            .partition(|write| write.expired);
        for batch in writes.chunks(WRITES.min(client.max_set())) {
            self.go_on()?;
            self.write_batch(client, batch)?;
        }
        for write in &expired {
            let uid = &write.row.uid;
            log::info!("sync: tombstone {uid} kept long enough");
            self.store().record_expired(uid)?;
        }
        let mut stale = self.store().stale_records()?;
        stale.retain(|id| !self.refused.waits(id, DESTROYED, now));
        for ids in stale.chunks(client.max_set()) {
            self.go_on()?;
            let set = self.set_records(client, json!({"destroy": ids}))?;
            for id in ids {
                if set.gone(id) {
                    self.refused.remove(id);
                    self.store().stale_destroyed(id)?;
                } else {
                    self.refused.add(id, DESTROYED, now);
                }
            }
        }
        Ok(())
    }

    /// The server's answer to an `Email/set` of records with these `arguments`. Refused all at
    /// once, which is said in the log, it did none of it.
    fn set_records(&self, client: &Client, mut arguments: Value) -> Result<jmap::Set> {
        arguments["accountId"] = json!(client.account);
        let answer = client.request(vec![call("Email/set", arguments, "0")]);
        let answer = answer.and_then(|responses| responses.get("0"));
        Ok(or_passed_over(answer, format_args!("records not written"))?.unwrap_or_default())
    }

    /// Writes the records of `batch`, in one `Email/set`.
    fn write_batch(&mut self, client: &Client, batch: &[ToWrite]) -> Result<()> {
        let mailbox = self.records_mailbox_id(client)?;
        let me = self.store().identity()?;
        let me = json!([{"name": me.name.trim(), "email": me.email.trim()}]);
        let mut create = Map::new();
        // Each that's in it, with its picture's blob: all but those that couldn't be uploaded.
        let mut sent = Vec::new();
        for write in batch {
            let uploaded = upload_record(client, write);
            let what = format_args!("record {} not uploaded", write.row.uid);
            let Some((file, picture)) = or_passed_over(uploaded, what)? else {
                (self.refused).add(&write.row.uid, &what_goes(write), Utc::now());
                continue;
            };
            let message = record_message(write, &mailbox, &me, &file, picture.as_deref())?;
            let key = format!("r{}", sent.len());
            create.insert(key.clone(), message);
            sent.push((key, write, picture));
        }
        if sent.is_empty() {
            return Ok(());
        }
        let set = self.set_records(client, json!({"create": create}))?;
        for (key, write, picture) in &sent {
            let uid = &write.row.uid;
            let Some(id) = set.created_id(key) else {
                self.refused.add(uid, &what_goes(write), Utc::now());
                let error = jmap::why_not(set.not_created.get(key));
                log::warn!("sync: the server refused record {uid}: {error}");
                continue;
            };
            self.refused.remove(uid);
            (self.store()).record_written(write, id, picture.as_deref())?;
            let (revision, kind) = (write.file.revision, &write.file.kind);
            log::info!("sync: wrote record {uid} rev {revision} ({kind})");
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn email(mailbox: &str, headers: &[(&str, &str)]) -> jmap::Email {
        let headers: Vec<Value> = (headers.iter())
            .map(|(name, value)| json!({"name": name, "value": value}))
            .collect();
        serde_json::from_value(json!({
            "id": "M1", "threadId": "T1", "mailboxIds": {mailbox: true}, "headers": headers}))
        .unwrap()
    }

    #[test]
    fn mail_with_the_records_header_isnt_one() {
        const RECORD: (&str, &str) = (HEADER, " contact urn:uuid:1; rev=1");
        let ours = Some("wavelope");
        let header = record_in(&email("wavelope", &[RECORD]), ours, false).expect("a record");
        assert_eq!(header.uid, "urn:uuid:1");

        // Written while the app was Waterway.
        let earlier = email("wavelope", &[(EARLIER_HEADER, RECORD.1)]);
        assert_eq!(record_in(&earlier, ours, false), Some(header.clone()));

        // Anywhere else, it's mail, unless it's known: then it's one another app moved.
        assert_eq!(record_in(&email("inbox", &[RECORD]), ours, false), None);
        assert_eq!(record_in(&email("wavelope", &[RECORD]), None, false), None);
        assert_eq!(
            record_in(&email("inbox", &[RECORD]), ours, true),
            Some(header)
        );
        // Sent to an address the server files in that mailbox (`me+wavelope@`): it was delivered.
        for name in headers::DELIVERED {
            for name in [name.to_string(), name.to_lowercase()] {
                let sent = email("wavelope", &[(&name, " <eve@example.com>"), RECORD]);
                assert_eq!(record_in(&sent, ours, false), None, "{name}");
            }
        }
        assert_eq!(record_in(&email("wavelope", &[]), ours, false), None);
    }
}
