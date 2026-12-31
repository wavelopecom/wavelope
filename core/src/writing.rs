//! Writing a message, but for the screen it's written on: what it starts with, whom a reply goes
//! to, the files it carries, and why it can't be sent.

use std::collections::{HashMap, HashSet};

use anyhow::{Context as _, Result, ensure};

use crate::address::{self, Address};
use crate::format;
use crate::rich::{self, Rich};
use crate::spelling::Language;
use crate::store::{Attachment, Draft, Email, EmailId, Role, Sender, Store};
use crate::sync;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum ComposeKind {
    New,
    /// A reply, to everyone (`reply_recipients`): narrowed by taking them out of To and Cc.
    Reply(EmailId),
    Forward(EmailId),
    /// A draft, to go on writing.
    Draft(EmailId),
}

/// What writing starts with.
pub struct Start {
    pub draft_id: Option<EmailId>,
    pub draft: Draft,
    /// The language was picked already (a draft's): it doesn't follow the recipient.
    pub language_fixed: bool,
    /// Its files: a draft's rows, or a forward's to carry (`carrying`) as it's first saved.
    pub files: Vec<Attachment>,
    pub carrying: bool,
}

/// Who a reply to `email` goes to, `mine` (my addresses) aside: everyone, as there's no other
/// reply. In To, whoever it's answered to (its Reply-To, unless that's only me on someone else's
/// message; or its sender); in Cc, everyone else it was to or copied to, once each. Mine (a
/// follow-up) goes to whom it went, its To and its Cc; its Bcc stays out of it. Taking someone
/// out of To or Cc narrows it. Anyone `blocked` is left out: nothing's sent to them
/// (`Store::blocked_recipients`). A message to myself (every address on it mine, one address to
/// another) goes back to whom it's answered to after all: its sender, or for mine, whom it went
/// to.
fn reply_recipients(
    email: &Email,
    mine: &[String],
    blocked: impl Fn(&str) -> bool,
) -> (Vec<Address>, Vec<Address>) {
    let (to, others) = if email.is_outgoing() {
        (
            address::parse_list(&email.to),
            address::parse_list(&email.cc),
        )
    } else {
        let is_mine = |address: &str| mine.iter().any(|mine| mine.eq_ignore_ascii_case(address));
        let mut reply_to = address::parse_list(&email.reply_to);
        if !is_mine(&email.from.email) && reply_to.iter().all(|to| is_mine(&to.email)) {
            reply_to.clear();
        }
        let to = if reply_to.is_empty() {
            // A malformed From must never expand into several recipients on save.
            address::is_valid(&email.from.email)
                .then(|| email.from.clone())
                .into_iter()
                .collect()
        } else {
            reply_to
        };
        (
            to,
            address::parse_list(&email.to)
                .into_iter()
                .chain(address::parse_list(&email.cc))
                .collect(),
        )
    };
    let answered = to.clone();
    let mut taken: Vec<String> = mine.iter().map(|mine| mine.to_lowercase()).collect();
    let mut to = once(to, &mut taken, &blocked);
    let cc = once(others, &mut taken, &blocked);
    if to.is_empty() && cc.is_empty() {
        to = once(answered, &mut Vec::new(), &blocked);
    }
    (to, cc)
}

/// Those of `addresses` not `taken` yet (in lowercase), each taken then, but for anyone `blocked`.
fn once(
    mut addresses: Vec<Address>,
    taken: &mut Vec<String>,
    blocked: &impl Fn(&str) -> bool,
) -> Vec<Address> {
    addresses.retain(|address| {
        let email = address.email.to_lowercase();
        let new = !taken.contains(&email);
        taken.push(email);
        new && !blocked(&address.email)
    });
    addresses
}

/// Why a message to `blocked` isn't sent: "You blocked Sarah Miller: take them out, or unblock
/// them, to send it." (each by name, or address without one).
pub fn blocked_words(blocked: &[Sender]) -> String {
    let names: Vec<&str> = (blocked.iter())
        .map(|sender| match sender.name.trim() {
            "" => sender.address.as_str(),
            name => name,
        })
        .collect();
    let names = match names.split_last() {
        Some((last, [])) => last.to_string(),
        Some((last, rest)) => format!("{} and {last}", rest.join(", ")),
        None => String::new(),
    };
    format!("You blocked {names}: take them out, or unblock them, to send it.")
}

/// Said of a draft that's no longer here while it's written (`Store::in_drafts`): what's written
/// is kept, as another. The first Send only points at it, as it may have been sent already.
pub const DRAFT_GONE: &str =
    "This draft was sent, changed or deleted in another app. Sending makes a new message.";

/// Whether there's nothing in `draft` to keep. Its files aside.
pub fn is_blank(draft: &Draft) -> bool {
    draft.to.is_empty()
        && draft.cc.is_empty()
        && draft.bcc.is_empty()
        && draft.subject.trim().is_empty()
        && draft.body.trim().is_empty()
}

/// What writing `kind` starts with: a new message, a forward and a reply in `default` (the
/// language picked last), a reply in its recipient's if a rule says, a draft in its own.
pub fn start(store: &Store, default: Language, kind: ComposeKind) -> Result<Start> {
    let original = |id: EmailId| -> Result<Email> {
        (store.email(id)?).with_context(|| format!("message {id} is gone"))
    };
    Ok(match kind {
        ComposeKind::New => Start {
            draft_id: None,
            draft: Draft {
                to: String::new(),
                cc: String::new(),
                bcc: String::new(),
                subject: String::new(),
                body: String::new(),
                rich: None,
                language: default,
                in_reply_to: None,
            },
            language_fixed: false,
            files: Vec::new(),
            carrying: false,
        },
        ComposeKind::Reply(id) => {
            let email = original(id)?;
            ensure!(email.role != Role::Draft, "can't reply to a draft");
            let blocked = |address: &str| {
                (store.sender(address).ok().flatten()).is_some_and(|sender| sender.blocked)
            };
            let (to, cc) = reply_recipients(&email, &store.my_addresses()?, blocked);
            let language = match to.first() {
                Some(to) => store.language_rule_for(&to.email)?.unwrap_or(default),
                None => default,
            };
            Start {
                draft_id: None,
                draft: Draft {
                    to: address::header_list(&to),
                    cc: address::header_list(&cc),
                    bcc: String::new(),
                    subject: format::reply_subject(&email.subject),
                    body: String::new(),
                    rich: Some(format::reply_body(&email).to_json()),
                    language,
                    in_reply_to: Some(id),
                },
                language_fixed: false,
                files: Vec::new(),
                carrying: false,
            }
        }
        ComposeKind::Forward(id) => {
            let email = original(id)?;
            let forwarded = format::forward_body(&email);
            Start {
                draft_id: None,
                draft: Draft {
                    to: String::new(),
                    cc: String::new(),
                    bcc: String::new(),
                    subject: format::forward_subject(&email.subject),
                    body: String::new(),
                    rich: Some(forwarded.to_json()),
                    language: default,
                    in_reply_to: None,
                },
                language_fixed: false,
                files: carried(&email, &forwarded),
                carrying: true,
            }
        }
        ComposeKind::Draft(id) => {
            let email = original(id)?;
            Start {
                draft_id: Some(id),
                draft: Draft {
                    to: email.to,
                    cc: email.cc,
                    bcc: email.bcc,
                    subject: email.subject,
                    body: email.body,
                    rich: email.rich,
                    language: email.language.unwrap_or(default),
                    in_reply_to: email.in_reply_to,
                },
                language_fixed: true,
                files: email.attachments,
                carrying: false,
            }
        }
    })
}

/// What the server takes, once the sync has read it (`sync::connect`): none known, nothing's
/// refused.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Limits {
    /// The most one upload may be (`maxSizeUpload`).
    pub upload: Option<u64>,
    /// The most a message's attachments may be together (`maxSizeAttachmentsPerEmail`).
    pub message: Option<u64>,
}

impl Limits {
    pub fn read(store: &Store) -> Limits {
        let read = |key: &str| {
            (store.sync_value(key).ok().flatten()).and_then(|value| value.parse::<u64>().ok())
        };
        Limits {
            upload: read(sync::MAX_UPLOAD),
            message: read(sync::MAX_ATTACHMENTS),
        }
    }

    /// Why a file of `size` named `name` is too large, with `before` attached already: over
    /// what one upload may be (`uploading`: it's still to upload), or with them over what a
    /// message may carry.
    pub fn refusal(&self, name: &str, size: u64, before: u64, uploading: bool) -> Option<String> {
        let words = |limit: u64, how: &str| {
            let size = format::size(size);
            format!(
                "{name} is {size}, and your server takes {} {how}.",
                format::size(limit)
            )
        };
        if let Some(limit) = self.upload.filter(|limit| uploading && size > *limit) {
            return Some(words(limit, "a file"));
        }
        let limit = self.message.filter(|limit| before + size > *limit)?;
        Some(words(limit, "with a message"))
    }
}

/// What of `files` (all that's sent) is over the server's `limits`: each such file, and what to
/// say of the first. A file still to upload over what one upload may be; the files together
/// over what a message may carry, from the first that takes them over.
pub fn over_limits(files: &[&Attachment], limits: Limits) -> (HashSet<i64>, Option<String>) {
    let mut over = HashSet::new();
    let mut first = None;
    let mut total = 0;
    for file in files {
        let uploading = file.blob_id.is_none();
        match limits.refusal(&file.name, file.size, total, uploading) {
            Some(why) => {
                over.insert(file.id);
                first.get_or_insert(why);
            }
            None => total += file.size,
        }
    }
    (over, first)
}

/// What a forward of `email` carries, as its text `forwarded` shows it: the message's files,
/// and the inline images the text shows (`Rich::inline_images`); not the decoration the text
/// left out. An inline image the message's text doesn't show at all goes as a file.
fn carried(email: &Email, forwarded: &Rich) -> Vec<Attachment> {
    let message = rich::shown(email).inline_images();
    let shows = forwarded.inline_images();
    (email.attachments.iter())
        .filter_map(|file| match &file.content_id {
            None => Some(file.clone()),
            Some(id) if shows.contains_key(id) => Some(file.clone()),
            Some(id) if message.contains_key(id) => None,
            Some(_) => Some(Attachment {
                content_id: None,
                ..file.clone()
            }),
        })
        .collect()
}

/// Of a draft's `files`, those that are sent: each file, and the inline images the text shows.
pub fn sent_files<'a>(
    files: &'a [Attachment],
    inline: &HashMap<String, String>,
) -> Vec<&'a Attachment> {
    (files.iter())
        .filter(|file| (file.content_id.as_ref()).is_none_or(|id| inline.contains_key(id)))
        .collect()
}

/// Why a message can't be sent for `files`, all that's sent (`sent_files`): one over the
/// server's `limits`, or one whose copy here is gone before it was uploaded.
pub fn files_refusal(files: &[&Attachment], limits: Limits) -> Option<String> {
    let (over, _) = over_limits(files, limits);
    if let Some(file) = files.iter().find(|file| over.contains(&file.id)) {
        return Some(format!(
            "{} is too large for your server: remove it to send the message.",
            file.name
        ));
    }
    let missing = (files.iter()).find(|file| {
        file.blob_id.is_none() && !file.path.as_ref().is_some_and(|path| path.exists())
    })?;
    Some(format!(
        "{} is missing: attach it again, or remove it.",
        missing.name
    ))
}

#[cfg(test)]
mod tests {
    use chrono::Utc;

    use super::*;
    use crate::rich::TextFormat;
    use crate::store::{ContactEdit, Incoming, Mailbox};

    /// A message from Jana to me and Peter, Eva copied.
    fn store_with_message(reply_to: &str) -> (Store, EmailId) {
        let store = Store::open_in_memory().unwrap();
        let id = store
            .insert_incoming(&Incoming {
                mailbox: Mailbox::Inbox,
                thread: None,
                seen: false,
                from: Address::new("Jana", "jana@example.com"),
                reply_to,
                to: "Me <me@example.com>, Peter <peter@example.com>",
                cc: "Jana <jana@example.com>, Eva <eva@example.com>",
                subject: "Lunch",
                text: "Tomorrow at noon?",
                html: "",
                format: TextFormat::default(),
                remote_images: 0,
                received_at: Utc::now(),
                jmap_id: None,
                bcc: "",
                message_id: None,
                references: "",
            })
            .unwrap();
        (store, id)
    }

    #[test]
    fn a_new_message_and_a_forward_start_in_the_language_picked_last() {
        let (store, id) = store_with_message("");
        let new = start(&store, Language::Slovak, ComposeKind::New).unwrap();
        assert_eq!(new.draft.language, Language::Slovak);
        assert_eq!(new.draft_id, None);
        assert!(!new.language_fixed);

        let forward = start(&store, Language::Slovak, ComposeKind::Forward(id)).unwrap();
        assert_eq!(forward.draft.subject, "Fwd: Lunch");
        assert_eq!(forward.draft.to, "");
        assert_eq!(forward.draft.language, Language::Slovak);
        assert_eq!(forward.draft.in_reply_to, None);
    }

    #[test]
    fn a_malformed_sender_cannot_expand_into_reply_recipients() {
        let (store, id) = store_with_message("");
        let mut email = store.email(id).unwrap().unwrap();
        email.from.email = "a@example.com,b@example.com".into();
        email.to = r#""unfinished"#.into();
        let (to, cc) = reply_recipients(&email, &[], |_| false);
        assert!(to.is_empty());
        assert!(cc.contains(&Address::new("Eva", "eva@example.com")));
    }

    #[test]
    fn a_reply_goes_to_the_sender_and_to_all_but_me() {
        let (store, id) = store_with_message("");
        let answer = start(&store, Language::EnglishUs, ComposeKind::Reply(id)).unwrap();
        assert_eq!(answer.draft.to, "Jana <jana@example.com>");
        // Everyone else it was to or copied to, but me and Jana (who it's to already).
        assert_eq!(
            answer.draft.cc,
            "Peter <peter@example.com>, Eva <eva@example.com>"
        );
        assert_eq!(answer.draft.bcc, "");
        assert_eq!(answer.draft.subject, "Re: Lunch");
        assert_eq!(answer.draft.in_reply_to, Some(id));
    }

    #[test]
    fn a_reply_leaves_out_every_address_of_mine() {
        let (store, _) = store_with_message("");
        let me = store.me().unwrap().unwrap();
        store
            .save_contact(&ContactEdit {
                id: Some(me.id),
                name: me.name,
                addresses: vec!["me@example.com".into(), "me@work.example".into()],
                ..ContactEdit::default()
            })
            .unwrap();
        let id = store
            .insert_incoming(&Incoming {
                mailbox: Mailbox::Inbox,
                thread: None,
                seen: false,
                from: Address::new("Jana", "jana@example.com"),
                reply_to: "",
                to: "Me <ME@work.example>, Peter <peter@example.com>",
                cc: "Me <me@example.com>",
                subject: "Budget",
                text: "",
                html: "",
                format: TextFormat::default(),
                remote_images: 0,
                received_at: Utc::now(),
                jmap_id: None,
                bcc: "",
                message_id: None,
                references: "",
            })
            .unwrap();
        let answer = start(&store, Language::EnglishUs, ComposeKind::Reply(id)).unwrap();
        assert_eq!(answer.draft.to, "Jana <jana@example.com>");
        assert_eq!(answer.draft.cc, "Peter <peter@example.com>");
    }

    #[test]
    fn a_reply_to_a_message_to_myself_goes_back_to_where_it_came_from() {
        let (store, _) = store_with_message("");
        let me = store.me().unwrap().unwrap();
        store
            .save_contact(&ContactEdit {
                id: Some(me.id),
                name: me.name,
                addresses: vec!["me@example.com".into(), "me@work.example".into()],
                ..ContactEdit::default()
            })
            .unwrap();
        // Sent from one address of mine to another: it came in from the first.
        let id = store
            .insert_incoming(&Incoming {
                mailbox: Mailbox::Inbox,
                thread: None,
                seen: false,
                from: Address::new("Me", "me@work.example"),
                reply_to: "",
                to: "Me <me@example.com>",
                cc: "",
                subject: "Note",
                text: "",
                html: "",
                format: TextFormat::default(),
                remote_images: 0,
                received_at: Utc::now(),
                jmap_id: None,
                bcc: "",
                message_id: None,
                references: "",
            })
            .unwrap();
        let answer = start(&store, Language::EnglishUs, ComposeKind::Reply(id)).unwrap();
        assert_eq!(answer.draft.to, "Me <me@work.example>");
        assert_eq!(answer.draft.cc, "");
        // Its copy in Sent: to whom it went, the other.
        let draft = Draft {
            to: "Me <me@example.com>".into(),
            cc: String::new(),
            bcc: String::new(),
            subject: "Note".into(),
            body: "Milk".into(),
            rich: None,
            language: Language::EnglishUs,
            in_reply_to: None,
        };
        let mine = store.save_draft(None, &draft, Utc::now()).unwrap();
        store.send_draft(mine, "", Utc::now()).unwrap();
        let follow_up = start(&store, Language::EnglishUs, ComposeKind::Reply(mine)).unwrap();
        assert_eq!(follow_up.draft.to, "Me <me@example.com>");
    }

    #[test]
    fn a_reply_leaves_out_anyone_blocked() {
        let (store, id) = store_with_message("");
        // Eva has written too: a contact, blocked.
        store
            .insert_incoming(&Incoming {
                mailbox: Mailbox::Inbox,
                thread: None,
                seen: false,
                from: Address::new("Eva", "eva@example.com"),
                reply_to: "",
                to: "Me <me@example.com>",
                cc: "",
                subject: "Deal",
                text: "",
                html: "",
                format: TextFormat::default(),
                remote_images: 0,
                received_at: Utc::now(),
                jmap_id: None,
                bcc: "",
                message_id: None,
                references: "",
            })
            .unwrap();
        let eva = store.contact_of("eva@example.com").unwrap().unwrap();
        store.set_sender_blocked(eva, true).unwrap();
        let answer = start(&store, Language::EnglishUs, ComposeKind::Reply(id)).unwrap();
        assert_eq!(answer.draft.to, "Jana <jana@example.com>");
        assert_eq!(answer.draft.cc, "Peter <peter@example.com>");
        // Jana blocked too: To is empty, to fill.
        let jana = store.contact_of("jana@example.com").unwrap().unwrap();
        store.set_sender_blocked(jana, true).unwrap();
        let answer = start(&store, Language::EnglishUs, ComposeKind::Reply(id)).unwrap();
        assert_eq!(answer.draft.to, "");
        assert_eq!(answer.draft.cc, "Peter <peter@example.com>");
    }

    #[test]
    fn a_follow_up_to_mine_goes_to_whom_it_went_but_its_bcc() {
        let (store, _) = store_with_message("");
        let draft = Draft {
            to: "Peter <peter@example.com>, Me <me@example.com>".into(),
            cc: "Eva <eva@example.com>, PETER@example.com".into(),
            bcc: "Zuzana <zuzana@example.sk>".into(),
            subject: "Offsite".into(),
            body: "Friday?".into(),
            rich: None,
            language: Language::EnglishUs,
            in_reply_to: None,
        };
        let mine = store.save_draft(None, &draft, Utc::now()).unwrap();
        store.send_draft(mine, "", Utc::now()).unwrap();
        let follow_up = start(&store, Language::EnglishUs, ComposeKind::Reply(mine)).unwrap();
        // Not to me, nor to Peter twice; the Bcc stays mine.
        assert_eq!(follow_up.draft.to, "Peter <peter@example.com>");
        assert_eq!(follow_up.draft.cc, "Eva <eva@example.com>");
        assert_eq!(follow_up.draft.bcc, "");
        assert_eq!(follow_up.draft.subject, "Re: Offsite");
    }

    #[test]
    fn a_reply_goes_to_its_reply_to_in_its_recipients_language() {
        let (store, id) = store_with_message("List <list@example.com>");
        store
            .set_language_rule("list@example.com", Language::Slovak)
            .unwrap();
        let answer = start(&store, Language::EnglishUs, ComposeKind::Reply(id)).unwrap();
        assert_eq!(answer.draft.to, "List <list@example.com>");
        assert_eq!(
            answer.draft.cc,
            "Peter <peter@example.com>, Jana <jana@example.com>, Eva <eva@example.com>"
        );
        assert_eq!(answer.draft.language, Language::Slovak);
        assert!(!answer.language_fixed);
    }

    #[test]
    fn a_reply_to_that_names_only_me_isnt_where_theirs_is_answered() {
        // A form, say, that asks for replies at the address it wrote to.
        let (store, id) = store_with_message("Me <ME@example.com>");
        let answer = start(&store, Language::EnglishUs, ComposeKind::Reply(id)).unwrap();
        assert_eq!(answer.draft.to, "Jana <jana@example.com>");
        assert_eq!(
            answer.draft.cc,
            "Peter <peter@example.com>, Eva <eva@example.com>"
        );
        // To me alone: hers still, not one to myself.
        let mut email = store.email(id).unwrap().unwrap();
        (email.to, email.cc) = ("Me <me@example.com>".into(), String::new());
        let mine = store.my_addresses().unwrap();
        let (to, cc) = reply_recipients(&email, &mine, |_| false);
        assert_eq!(to, [Address::new("Jana", "jana@example.com")]);
        assert!(cc.is_empty());
        // One that names someone else too is where she asked for it.
        email.reply_to = "Me <me@example.com>, List <list@example.com>".into();
        let (to, _) = reply_recipients(&email, &mine, |_| false);
        assert_eq!(to, [Address::new("List", "list@example.com")]);
    }

    #[test]
    fn a_draft_goes_on_in_its_own_language_and_whats_gone_cant_be_answered() {
        let (store, id) = store_with_message("");
        let draft = Draft {
            to: "Jana <jana@example.com>".into(),
            cc: String::new(),
            bcc: String::new(),
            subject: "Re: Lunch".into(),
            body: "Áno".into(),
            rich: None,
            language: Language::Slovak,
            in_reply_to: Some(id),
        };
        let draft_id = store.save_draft(None, &draft, Utc::now()).unwrap();
        assert!(start(&store, Language::EnglishUs, ComposeKind::Reply(draft_id)).is_err());
        let mut invalid = draft.clone();
        invalid.in_reply_to = Some(draft_id);
        let other = store.save_draft(None, &invalid, Utc::now()).unwrap();
        assert!(store.send_draft(other, "", Utc::now()).is_err());
        assert!(store.in_drafts(other).unwrap());
        assert_ne!(
            store.thread_of(other).unwrap(),
            store.thread_of(draft_id).unwrap()
        );
        let going_on = start(&store, Language::EnglishUs, ComposeKind::Draft(draft_id)).unwrap();
        assert_eq!(going_on.draft_id, Some(draft_id));
        assert_eq!(going_on.draft, draft);
        assert!(going_on.language_fixed);

        let gone = start(
            &store,
            Language::EnglishUs,
            ComposeKind::Reply(EmailId(i64::MAX)),
        );
        assert!(gone.is_err());
    }
    #[test]
    fn files_over_the_servers_limits_are_refused_once_they_are_known() {
        let store = Store::open_in_memory().unwrap();
        let file = |id: i64, name: &str, size: u64, uploaded: bool| Attachment {
            id,
            email_id: EmailId(1),
            name: name.into(),
            mime_type: "application/pdf".into(),
            size,
            content_id: None,
            blob_id: uploaded.then(|| format!("blob{id}")),
            path: None,
        };
        let plan = file(1, "plan.pdf", 30_000, true);
        let slides = file(2, "slides.pdf", 20_000, false);
        let files = [&plan, &slides];
        // Not known yet: nothing's too large, though one has no copy here to upload.
        assert_eq!(Limits::read(&store), Limits::default());
        assert_eq!(
            over_limits(&files, Limits::default()),
            (HashSet::new(), None)
        );
        assert_eq!(
            files_refusal(&files, Limits::default()).as_deref(),
            Some("slides.pdf is missing: attach it again, or remove it.")
        );
        store.set_sync_value(sync::MAX_UPLOAD, "15000").unwrap();
        store
            .set_sync_value(sync::MAX_ATTACHMENTS, "40000")
            .unwrap();
        let limits = Limits::read(&store);
        // What's uploaded already isn't over what an upload may be.
        let (over, why) = over_limits(&files, limits);
        assert_eq!(over, HashSet::from([2]));
        assert_eq!(
            why.as_deref(),
            Some("slides.pdf is 20 KB, and your server takes 15 KB a file.")
        );
        // Together over what a message may carry: from the one that takes them over.
        let slides = file(2, "slides.pdf", 12_000, false);
        let (over, why) = over_limits(&[&plan, &slides], limits);
        assert_eq!(over, HashSet::from([2]));
        assert_eq!(
            why.as_deref(),
            Some("slides.pdf is 12 KB, and your server takes 40 KB with a message.")
        );
        assert_eq!(
            files_refusal(&[&plan, &slides], limits).as_deref(),
            Some("slides.pdf is too large for your server: remove it to send the message.")
        );
        assert_eq!(files_refusal(&[&plan], limits), None);
    }
}
