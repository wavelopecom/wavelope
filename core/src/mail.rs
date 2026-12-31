//! What you do to mail (archive, put it in Get back to or back in the inbox, mark read, spam,
//! delete, approve a sender, send a sender to the news, block a sender), and to contacts (moved
//! from one of Contacts' drawers to another: `Actions::move_contacts`), and undoing it. A front
//! end has one `Actions` for all of its windows, and tells them what changed: a message archived
//! in its own window disappears from the main window's list.

use std::borrow::Cow;
use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use anyhow::{Context as _, Result};
use chrono::{DateTime, Utc};

use crate::LogErr as _;
use crate::address::Address;
use crate::agents;
use crate::store::{
    Contact, ContactEdit, ContactId, ContactStatus, DeletedDraft, Email, EmailId, HeldOut, Mailbox,
    MergePick, Moved, Purge, PutBack, Refiled, Role, Sender, Store, TRASH_DAYS, ThreadId,
    ThreadState, file_new_mail,
};

/// What's done to a message: a move is its whole thread's (`Store::set_thread_state`), from any
/// of its messages, mine too, wherever the thread is.
///
/// A move goes one way: to where a thread is already (archiving what's archived, `t` in the
/// Trash), or one it can't make (a draft to the archive), does nothing (`apply` returns `None`),
/// and the window shakes the message. Out of a place is into another: `s` takes a
/// thread out of the archive, Spam, Blocked or the Trash.
///
/// Spam and Blocked are about who sent a message: a sender's going there out of someone else's
/// thread (where another sender's mail came in) is held out of it (`Store::hold_out`), and the
/// thread stays where it is; `s` puts it back (`Store::put_back`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MailAction {
    /// Archives a message's thread, and marks all of it read. Not a draft. A newsletter in News's
    /// drawers goes to News's archive (`files_as_news`).
    Archive,
    /// `d`: puts a message's thread in Get back to, read or not as it was; a newsletter in News's
    /// drawers, in Read later.
    GetBackTo,
    /// `s`: puts a message's thread in the inbox, to sort through, read or not as it was; a
    /// newsletter in News's drawers, in the latest news. From the Trash, a thread with no mail
    /// that came in (mine, a draft) back where it was (in no drawer: Sent, Drafts). Held out of a
    /// thread, back in it, which comes to the inbox (but from Get back to).
    SortThrough,
    /// Marks a message read, or unread again.
    ToggleRead,
    /// `m` on a list's row (`Root` makes it so: no key of its own): with any of the thread
    /// unread, marks all of it read; read, its newest message that came in unread again.
    ToggleThreadRead,
    /// `x`: moves a message's thread to Spam (from the Trash too); someone else's, holds the
    /// sender's messages out of it into Spam. Not mine.
    Spam,
    /// `q`: approves the sender. Blocked, they aren't any more instead, a new sender again
    /// (`stop_blocking`), each of their threads back where it was and what's held out in Blocked
    /// back in its thread. In Spam, it's not spam instead (`not_spam`): the message comes out of
    /// it, back where it was, its sender as they were (a new sender still new).
    ApproveSender,
    /// `⇧N`: files the sender's threads in News from now on (approving them), those in the inbox
    /// (or Blocked) now too.
    News,
    /// `⇧N` on a news sender's newsletter in News's drawers (no key of its own: the question asked
    /// first makes it so, `asks_first`): takes them out of the news, theirs in the latest news
    /// back to Sort through.
    OutOfNews,
    /// `e`: blocks the sender: their threads go to Blocked from now on, and those in the inbox and
    /// News already; their messages in someone else's there are held out into Blocked. (`q` lets
    /// them in again.)
    Block,
    /// `t`: moves a message's thread to the Trash, mine too; a draft is a thread of its own. Not
    /// from Spam: what's there is deleted for good, once that's been asked (`Ask::Forever`,
    /// `Actions::delete_spam`).
    Delete,
}

impl MailAction {
    /// As the log has it when it does nothing: `refused CODE of email N`.
    pub fn code(self) -> &'static str {
        match self {
            MailAction::Archive => "archive",
            MailAction::GetBackTo => "get back to",
            MailAction::SortThrough => "sort through",
            MailAction::ToggleRead => "read",
            MailAction::ToggleThreadRead => "read thread",
            MailAction::Spam => "spam",
            MailAction::ApproveSender => "approve",
            MailAction::News => "news",
            MailAction::OutOfNews => "out of news",
            MailAction::Block => "block",
            MailAction::Delete => "delete",
        }
    }

    /// Contacts' group its key moves a contact to (`Actions::move_contacts`): `q` Approved, `s`
    /// New senders, `e` Blocked. `None` for the others, which move none.
    pub fn contacts_group(self) -> Option<ContactStatus> {
        match self {
            MailAction::ApproveSender => Some(ContactStatus::Known),
            MailAction::SortThrough => Some(ContactStatus::New),
            MailAction::Block => Some(ContactStatus::Blocked),
            _ => None,
        }
    }
}

/// What a message's thread says of its sender before anything else (`SenderNotice::of`), and so
/// what can be done about them there: approved or blocked, not blocked any more, or not spam.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SenderNotice {
    NewSender,
    Blocked,
    Spam,
}

impl SenderNotice {
    /// Of `email`, that `sender` wrote: none for mine, nor for an approved sender's. In Spam
    /// it's spam, whoever wrote it.
    pub fn of(email: &Email, sender: Option<&Sender>) -> Option<Self> {
        if email.is_outgoing() {
            return None;
        }
        if email.thread_mailbox == Some(Mailbox::Junk) {
            return Some(SenderNotice::Spam);
        }
        match sender? {
            sender if sender.blocked => Some(SenderNotice::Blocked),
            sender if !sender.approved => Some(SenderNotice::NewSender),
            _ => None,
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            SenderNotice::NewSender => "New sender",
            SenderNotice::Blocked => "Blocked",
            SenderNotice::Spam => "Spam",
        }
    }

    /// What `q` does (`MailAction::ApproveSender`), as its button says.
    pub fn way_out(self) -> &'static str {
        match self {
            SenderNotice::NewSender => "Approve",
            SenderNotice::Blocked => "Stop blocking",
            SenderNotice::Spam => "Not spam",
        }
    }
}

/// What changed, as it was before: an undo puts it back. Putting it back gives the same of how it
/// was till then (`revert_all`), for a redo, and so on.
#[derive(Clone, Debug)]
enum Revert {
    Thread {
        id: ThreadId,
        state: ThreadState,
    },
    Seen {
        id: EmailId,
        seen: bool,
    },
    /// A contact's flags, `was` before the action and `became` after it: only those it changed go
    /// back (`Flags::put_back`).
    Sender {
        contact: ContactId,
        was: Flags,
        became: Flags,
    },
    /// A draft deleted for good, back in Drafts.
    Draft(Arc<DeletedDraft>),
    /// A draft that's back in Drafts, deleted again.
    DeleteDraft(EmailId),
    /// Messages held out, back in the thread they were held out of, which was at `was` then.
    Rejoin {
        emails: Vec<EmailId>,
        into: ThreadId,
        was: ThreadState,
    },
    /// Messages put back, held out of their thread again, on the thread they were on.
    HoldOut {
        held: ThreadId,
        emails: Vec<EmailId>,
        state: ThreadState,
    },
}

/// A contact's flags (`Contact`), as an action finds or leaves them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Flags {
    approved: bool,
    news: bool,
    blocked: bool,
    spam: bool,
}

impl Flags {
    /// These, but those an action changed, from `was` to `became`, as they were before it. Another
    /// Mac may have changed the rest since: that stays, but blocked, by either, they're nothing
    /// else with it.
    fn put_back(self, was: Self, became: Self) -> Self {
        let back = |now, was, became| if was == became { now } else { was };
        let blocked = back(self.blocked, was.blocked, became.blocked);
        if blocked && was.blocked {
            return was;
        }
        Flags {
            approved: !blocked && back(self.approved, was.approved, became.approved),
            news: !blocked && back(self.news, was.news, became.news),
            blocked,
            spam: !blocked && back(self.spam, was.spam, became.spam),
        }
    }
}

impl From<&Contact> for Flags {
    fn from(contact: &Contact) -> Self {
        Flags {
            approved: contact.approved,
            news: contact.news,
            blocked: contact.blocked,
            spam: contact.spam,
        }
    }
}

impl From<&Sender> for Flags {
    fn from(sender: &Sender) -> Self {
        Flags {
            approved: sender.approved,
            news: sender.news,
            blocked: sender.blocked,
            spam: sender.spam,
        }
    }
}

/// A done action, for its undo (or, undone, its redo).
#[derive(Clone, Debug)]
pub struct Done {
    /// The message it was done to: where its envelope flies from, and back to after an undo.
    pub email_id: EmailId,
    /// Its thread, what moved.
    pub thread_id: ThreadId,
    /// "Archived", "Marked as read", …
    pub label: Cow<'static, str>,
    /// Where it went, when it isn't where it was any more (archived, spam, moved to News): a
    /// list drops it, and the animation flies it there.
    pub to: Option<Mailbox>,
    /// It went (`to`) without its thread, held out of it (`Store::hold_out`): the thread stays
    /// where it is, on the page too.
    pub held_out: bool,
    /// The page stays with it, where it went (`to`), rather than going on to the next: taken out
    /// of Spam (`not_spam`), it's mail to read.
    pub followed: bool,
    /// Undone, or redone: its thread stays where it is, as mail came in to it since (`left`).
    pub left: bool,
    revert: Vec<Revert>,
    /// The last message there was as it was done (`Store::last_email_id`): one after it came in
    /// since.
    through: EmailId,
}

impl Done {
    /// Done to `email`, whose thread is in `to` now, if that's not where it was; `revert` puts
    /// it back.
    fn new(
        email: &Email,
        label: impl Into<Cow<'static, str>>,
        to: Option<Mailbox>,
        revert: Vec<Revert>,
    ) -> Self {
        Done {
            email_id: email.id,
            thread_id: email.thread_id,
            label: label.into(),
            to,
            held_out: false,
            followed: false,
            left: false,
            revert,
            // `change` notes it.
            through: email.id,
        }
    }

    /// The message isn't where it was.
    pub fn moved(&self) -> bool {
        self.to.is_some()
    }
}

/// A contact moved from one of Contacts' drawers (`ContactStatus::DRAWERS`) to another, for its
/// undo: their picture flies back out of `to`.
#[derive(Clone, Debug)]
pub struct ContactMove {
    pub contact: ContactId,
    pub to: ContactStatus,
    revert: Vec<Revert>,
    /// As `Done::through` is.
    through: EmailId,
}

/// What one key did, for ⌘Z to undo all of it: to messages (one, or every row marked), or to
/// contacts (one, or every card marked).
#[derive(Clone, Debug)]
pub enum Undo {
    Mail(Vec<Done>),
    Contacts(Vec<ContactMove>),
}

impl Undo {
    /// It the other way: undone (`back`), or done again. What puts it back again, the same way.
    fn turn(&self, store: &Store, back: bool) -> Result<Self> {
        fn each<T>(all: &[T], back: bool, turn: impl Fn(&T) -> Result<T>) -> Result<Vec<T>> {
            // Undone, the last thing done first; done again, in the order they were.
            let mut turned = match back {
                true => all.iter().rev().map(turn).collect::<Result<Vec<_>>>()?,
                false => all.iter().map(turn).collect::<Result<Vec<_>>>()?,
            };
            if back {
                turned.reverse();
            }
            Ok(turned)
        }
        store.in_transaction(|store| {
            Ok(match self {
                Undo::Mail(group) => Undo::Mail(each(group, back, |done| revert(store, done))?),
                Undo::Contacts(moves) => {
                    Undo::Contacts(each(moves, back, |moved| move_back(store, moved))?)
                }
            })
        })
    }

    /// Whether there's anything to put back again: not if all of it stayed as it was.
    fn changed(&self) -> bool {
        match self {
            Undo::Mail(group) => group.iter().any(|done| !done.revert.is_empty()),
            Undo::Contacts(moves) => moves.iter().any(|moved| !moved.revert.is_empty()),
        }
    }

    /// Says what was undone, or redone (`word`): each message, or contact.
    fn log(&self, word: &str) {
        match self {
            Undo::Mail(group) => {
                for done in group {
                    if done.left {
                        log::info!(
                            "left email {} in thread {} where it is: mail came in since",
                            done.email_id,
                            done.thread_id
                        );
                        continue;
                    }
                    log::info!(
                        "{word} {} of email {} in thread {}",
                        done.label,
                        done.email_id,
                        done.thread_id
                    );
                }
            }
            Undo::Contacts(moves) => {
                for moved in moves {
                    log::info!(
                        "{word} moving contact {} to drawer {}",
                        moved.contact,
                        moved.to.code()
                    );
                }
            }
        }
    }
}

/// What's been done since launch, for ⌘Z, and undone, for ⇧⌘Z: the one way a front end does
/// anything to mail that can be undone.
#[derive(Default)]
pub struct Actions {
    /// The last one last, each what one key did: to a message, or to every row marked
    /// (`perform_all`), or to contacts (`move_contacts`). ⌘Z undoes them one at a time.
    undo_stack: Vec<Undo>,
    /// What ⌘Z undid, the last one last, for ⇧⌘Z to do again: until something else is done.
    redo_stack: Vec<Undo>,
}

impl Actions {
    /// Forgets what ⌘Z would undo, and ⇧⌘Z redo: the mail it was done to is gone (another
    /// account's in its place: `account::Connecting::take_over`).
    pub fn forget_undo(&mut self) {
        self.undo_stack.clear();
        self.redo_stack.clear();
    }

    /// Something was done that isn't an action to undo (a draft written, a contact edited): what
    /// was undone before it isn't done again over it.
    pub fn forget_redo(&mut self) {
        self.redo_stack.clear();
    }

    pub fn can_undo(&self) -> bool {
        !self.undo_stack.is_empty()
    }

    pub fn can_redo(&self) -> bool {
        !self.redo_stack.is_empty()
    }

    /// What ⇧⌘Z does again: where it is now, before it goes, is the front end's to look up.
    pub fn next_redo(&self) -> Option<&Undo> {
        self.redo_stack.last()
    }

    /// Something was done: ⌘Z undoes it, and what was undone before it is forgotten.
    fn did(&mut self, done: Undo) {
        self.undo_stack.push(done);
        self.redo_stack.clear();
    }

    /// Does `action` to a message. Returns what was done, or `None` if there was nothing to
    /// do (archiving what's archived, approving an approved sender, archiving a draft): that's
    /// logged (`refused CODE of email N`).
    pub fn perform(
        &mut self,
        store: &Store,
        action: MailAction,
        email_id: EmailId,
    ) -> Result<Option<Done>> {
        let done = apply(store, action, email_id)?;
        match &done {
            Some(done) => self.did(Undo::Mail(vec![done.clone()])),
            None => log::info!("refused {} of email {email_id}", action.code()),
        }
        Ok(done)
    }

    /// Does `action` to each of the messages `ids` (the rows marked, or a count's), in one
    /// transaction, and makes it one thing for ⌘Z to undo. Returns what was done, and the
    /// messages it refused, each logged as `perform` logs it. One that another's took with it
    /// (`Outcome::Along`) is in neither.
    pub fn perform_all(
        &mut self,
        store: &Store,
        action: MailAction,
        ids: &[EmailId],
    ) -> Result<(Vec<Done>, Vec<EmailId>)> {
        let mut done = Vec::new();
        let mut refused = Vec::new();
        for (id, outcome) in apply_all(store, action, ids)? {
            match outcome {
                Outcome::Done(one) => done.push(*one),
                Outcome::Along => {}
                Outcome::Refused => refused.push(id),
            }
        }
        for id in &refused {
            log::info!("refused {} of email {id}", action.code());
        }
        if !done.is_empty() {
            self.did(Undo::Mail(done.clone()));
        }
        Ok((done, refused))
    }

    /// Moves contacts `ids` to `to`'s drawer (`move_contact`), in one transaction, one thing for
    /// ⌘Z to undo. Returns those moved, and those refused (in that drawer already, or gone), each
    /// logged: `moved contact N to drawer CODE`, `refused moving contact N to drawer CODE`.
    pub fn move_contacts(
        &mut self,
        store: &Store,
        ids: &[ContactId],
        to: ContactStatus,
    ) -> Result<(Vec<ContactMove>, Vec<ContactId>)> {
        let results = store.in_transaction(|store| {
            (ids.iter())
                .map(|&id| Ok((id, move_contact(store, id, to)?)))
                .collect::<Result<Vec<_>>>()
        })?;
        let mut moved = Vec::new();
        let mut refused = Vec::new();
        for (id, done) in results {
            match done {
                Some(done) => {
                    log::info!("moved contact {id} to drawer {}", to.code());
                    moved.push(done);
                }
                None => {
                    log::info!("refused moving contact {id} to drawer {}", to.code());
                    refused.push(id);
                }
            }
        }
        if !moved.is_empty() {
            self.did(Undo::Contacts(moved.clone()));
        }
        Ok((moved, refused))
    }

    /// ⌘Z: puts back what the last action changed (to every message, or contact, it was done
    /// to). Returns it.
    pub fn undo(&mut self, store: &Store) -> Result<Option<Undo>> {
        let Some(last) = self.undo_stack.last() else {
            return Ok(None);
        };
        let undone = last.turn(store, true)?;
        self.undo_stack.pop();
        undone.log("undid");
        if undone.changed() {
            self.redo_stack.push(undone.clone());
        }
        Ok(Some(undone))
    }

    /// ⇧⌘Z: what ⌘Z undid last is as it was before that, without asking again (a message deleted
    /// is in the Trash since it was first put there). ⌘Z undoes it again. Returns it.
    pub fn redo(&mut self, store: &Store) -> Result<Option<Undo>> {
        let Some(last) = self.redo_stack.last() else {
            return Ok(None);
        };
        let redone = last.turn(store, false)?;
        self.redo_stack.pop();
        redone.log("redid");
        if redone.changed() {
            self.undo_stack.push(redone.clone());
        }
        Ok(Some(redone))
    }

    /// Empties the Trash: the messages in it `asked` about (`Store::trashed`) deleted for good.
    /// What went there since stays (`Store::destroy_trash_of`). Returns how many messages went.
    pub fn empty_trash(&mut self, store: &Store, asked: &[EmailId]) -> Result<usize> {
        let destroyed = self.forget(store, &store.destroy_trash_of(asked)?);
        log::info!("emptied the trash: {destroyed} emails");
        Ok(destroyed)
    }

    /// "Permanently delete this thread", under a thread in the Trash, once that's been asked: the
    /// thread of message `id` deleted for good, mine not sent yet too. Returns how many messages
    /// went (none for a thread that isn't in the Trash).
    pub fn delete_thread(&mut self, store: &Store, id: EmailId) -> Result<usize> {
        let Some(thread) = store.thread_of(id)? else {
            return Ok(0);
        };
        let destroyed = self.destroy_trash(store, Purge::Thread(thread))?;
        log::info!("deleted the thread of email {id} for good: {destroyed} emails");
        Ok(destroyed)
    }

    /// Deletes for good what's been in the Trash or Spam its days (`store::TRASH_DAYS`), for a
    /// front end to call every so often. Returns how many messages went.
    pub fn purge(&mut self, store: &Store) -> usize {
        let before = Utc::now() - chrono::Duration::days(TRASH_DAYS);
        let from_trash = (self.destroy_trash(store, Purge::Before(before)))
            .log_err("clear the trash")
            .unwrap_or_default();
        if from_trash > 0 {
            log::info!("deleted {from_trash} emails after {TRASH_DAYS} days in the trash");
        }
        let destroyed = store.destroy_spam(before).log_err("clear spam");
        let from_spam = self.forget(store, &destroyed.unwrap_or_default());
        if from_spam > 0 {
            log::info!("deleted {from_spam} emails after {TRASH_DAYS} days in spam");
        }
        from_trash + from_spam
    }

    /// Empties Spam ("Permanently delete all spam", under its mail), once that's been asked: what
    /// came in there before `before` deleted for good, what came since staying
    /// (`Store::destroy_spam`). Returns how many messages went.
    pub fn empty_spam(&mut self, store: &Store, before: DateTime<Utc>) -> Result<usize> {
        let destroyed = self.forget(store, &store.destroy_spam(before)?);
        log::info!("emptied spam: {destroyed} emails");
        Ok(destroyed)
    }

    /// `t` in Spam, once that's been asked (`Ask::Forever`): what came in in those threads deleted
    /// for good, as `spam` had them when it was asked about, mine staying in Sent. A thread
    /// something came in to since, or taken out of Spam, stays as it is. Returns the messages of
    /// `spam.rows` whose threads stay so.
    pub fn delete_spam(&mut self, store: &Store, spam: &SpamDeletion) -> Result<Vec<EmailId>> {
        let gone = store.destroy_spam_of(&spam.doomed)?;
        self.forget(store, &gone);
        log::info!("deleted {} emails from spam for good", gone.len());
        let mut kept = Vec::new();
        for row in &spam.rows {
            let thread = store.thread(*row)?;
            if thread.iter().any(|email| !email.is_outgoing()) {
                log::info!("kept email {row}: its thread changed since it was asked about");
                kept.push(*row);
            }
        }
        Ok(kept)
    }

    /// Merges contacts `ids` into the first, keeping what's in `picks` from the contact picked
    /// (`Store::merge_contacts_keeping`), once that's been asked. Not an action to undo: an
    /// address taken off again in the editor is a contact of its own. What approved, blocked or
    /// moved any of them before isn't to undo any more either: it would go for the mail of only
    /// one of them, and all of them as contacts. Its id.
    pub fn merge_contacts(
        &mut self,
        store: &Store,
        ids: &[ContactId],
        picks: &[MergePick],
    ) -> Result<ContactId> {
        let into = store.merge_contacts_keeping(ids, picks)?;
        let merged: Vec<String> = (ids.iter())
            .filter(|&&id| id != into)
            .map(ToString::to_string)
            .collect();
        log::info!("merged contacts {} into {into}", merged.join(", "));
        for (field, from) in picks {
            log::info!("kept the {} of contact {from}", field.code());
        }
        let theirs = |revert: &Revert| match revert {
            Revert::Sender { contact, .. } => ids.contains(contact),
            _ => false,
        };
        self.undo_stack.retain_mut(|undo| match undo {
            Undo::Mail(group) => {
                group.retain(|done| !done.revert.iter().any(theirs));
                !group.is_empty()
            }
            Undo::Contacts(moves) => {
                moves.retain(|moved| !moved.revert.iter().any(theirs));
                !moves.is_empty()
            }
        });
        self.forget_redo();
        Ok(into)
    }

    /// Deletes threads in the Trash for good (`Store::destroy_trash`), and what was done to them
    /// for ⌘Z with them: there's nothing to put back.
    fn destroy_trash(&mut self, store: &Store, purge: Purge) -> Result<usize> {
        Ok(self.forget(store, &store.destroy_trash(purge)?))
    }

    /// What was done to messages deleted for good, gone from ⌘Z (and ⇧⌘Z) with them: there's
    /// nothing to put back. A new sender gone with their mail, the same. Returns how many messages
    /// there were.
    fn forget(&mut self, store: &Store, destroyed: &[EmailId]) -> usize {
        // A missing thread can still be restored by undo (deleted drafts, held-out mail).
        // Only discard actions on the very messages this purge removed.
        let purged: std::collections::HashSet<_> = destroyed.iter().copied().collect();
        for stack in [&mut self.undo_stack, &mut self.redo_stack] {
            stack.retain_mut(|undo| match undo {
                Undo::Mail(group) => {
                    group.retain(|done| !purged.contains(&done.email_id));
                    !group.is_empty()
                }
                Undo::Contacts(moves) => {
                    // Not read: kept, and an undo passes over whoever's gone.
                    moves.retain(|moved| !matches!(store.contact(moved.contact), Ok(None)));
                    !moves.is_empty()
                }
            });
        }
        destroyed.len()
    }
}

/// The switch on a contact's page: their mail to News from now on, and what of theirs is in
/// the inbox now (approving them, as `⇧N` does), or back to the Inbox (Sort through), theirs
/// in the latest news back in the inbox (as `⇧N` in News does). Not an action to undo: the
/// switch goes back. Not for someone blocked (their mail goes to Blocked), as they are now: the
/// page may show them from before the sync blocked them. Whether anything changed.
pub fn set_contact_news(store: &Store, id: ContactId, news: bool) -> Result<bool> {
    let changed = store.in_transaction(|store| {
        let contact = store.contact(id)?;
        if !contact.is_some_and(|it| it.news != news && !it.blocked && it.sortable()) {
            return Ok(false);
        }
        if news {
            // Approved with it, a spammer is one no more.
            store.file_out_of_spam_if_spammer(id)?;
        }
        store.set_sender_news(id, news)?;
        if news {
            store.set_sender_approved(id, true)?;
        }
        Ok(true)
    })?;
    if changed {
        let to = if news { "news" } else { "inbox" };
        log::info!("moved contact {id} to {to}");
    }
    Ok(changed)
}

/// Saves a contact as edited, or a new one (`Store::save_contact`). Not an action to undo:
/// it's edited again. Its id, or what's wrong (an address that isn't one, say).
pub fn save_contact(store: &Store, edit: &ContactEdit) -> Result<ContactId> {
    let id = store.save_contact(edit)?;
    match edit.id {
        Some(_) => log::info!("saved contact {id}"),
        None => log::info!("added contact {id}"),
    }
    Ok(id)
}

/// What an action asks before it's done: whether a sender's mail goes to News from now on (or
/// to the inbox again, out of the news), an approved sender's message to spam, an approved sender
/// blocked, a message's thread to the Trash, or deleted for good from Spam, a draft discarded.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Ask {
    News,
    OutOfNews,
    Spam,
    Block,
    Trash,
    /// What's in Spam, deleted for good: it doesn't go to the Trash (`spam_deletion`).
    Forever,
    /// A draft, deleted: it doesn't go to the Trash.
    Discard,
}

impl Ask {
    /// The action it asks about.
    pub fn action(self) -> MailAction {
        match self {
            Ask::News => MailAction::News,
            Ask::OutOfNews => MailAction::OutOfNews,
            Ask::Spam => MailAction::Spam,
            Ask::Block => MailAction::Block,
            Ask::Trash | Ask::Forever | Ask::Discard => MailAction::Delete,
        }
    }

    /// Whether saying yes loses something (mail to Spam, Blocked or the Trash, or for good): its
    /// answer's red.
    /// Into the news or out of it, nothing is: the accent's blue.
    pub fn loses(self) -> bool {
        !matches!(self, Ask::News | Ask::OutOfNews)
    }

    /// What's logged as it's asked about `count` messages at once, marked (`perform_all`).
    pub fn what_of_many(self, count: usize) -> String {
        match self {
            Ask::News => format!("moving the senders of {count} emails to news"),
            Ask::OutOfNews => format!("moving the senders of {count} emails to inbox"),
            Ask::Spam => format!("moving {count} emails to spam"),
            Ask::Block => format!("blocking the senders of {count} emails"),
            Ask::Trash => format!("moving {count} emails to trash"),
            Ask::Forever => format!("deleting {count} emails, those in spam for good"),
            Ask::Discard => format!("discarding {count} drafts"),
        }
    }

    /// What's logged as it's asked (`asked about …`) or cancelled (`cancelled …`).
    pub fn what(self, id: EmailId, sender: &Address) -> String {
        match self {
            Ask::News => format!("moving sender {} to news", sender.email),
            Ask::OutOfNews => format!("moving sender {} to inbox", sender.email),
            Ask::Spam => format!("moving email {id} to spam"),
            Ask::Block => format!("blocking sender {}", sender.email),
            Ask::Trash => format!("moving email {id} to trash"),
            Ask::Forever => format!("deleting email {id} from spam for good"),
            Ask::Discard => format!("discarding draft {id}"),
        }
    }
}

/// What `action` on message `id` asks first, and about whom: moving the sender's mail to News
/// (from now on), or out of it (`⇧N` on a news sender's newsletter in News's drawers), moving an
/// approved sender's message to spam or blocking them (they were let in), and moving a thread to
/// the Trash, mine too, deleting one in Spam for good, or discarding a draft. `None` if it just
/// does it (or does nothing): a new sender's spam, what's in Spam, News, Blocked or the Trash
/// already, your own mail but to the Trash. An error is no leave to do it unasked: whoever asks
/// does nothing.
pub fn asks_first(
    store: &Store,
    action: MailAction,
    id: EmailId,
) -> Result<Option<(Ask, Address)>> {
    let Some(email) = store.email(id)? else {
        return Ok(None);
    };
    if action == MailAction::Delete {
        let ask = match email.role {
            Role::Draft => Some(Ask::Discard),
            _ if is_spam(store, id)? => Some(Ask::Forever),
            _ => (email.thread_mailbox != Some(Mailbox::Trash)).then_some(Ask::Trash),
        };
        return Ok(ask.map(|ask| (ask, email.from)));
    }
    if email.is_outgoing() {
        return Ok(None);
    }
    // From an address of mine, nobody to block or move to News: refused, not asked about.
    let sender = match action {
        MailAction::Spam => store.sender_of(id)?,
        _ => sender_of(store, &email)?,
    };
    let Some(sender) = sender else {
        return Ok(None);
    };
    let in_news = email.thread_mailbox.is_some_and(Mailbox::is_news);
    let ask = match action {
        MailAction::News if sender.news => in_news.then_some(Ask::OutOfNews),
        MailAction::News => Some(Ask::News),
        MailAction::Spam => {
            (email.thread_mailbox != Some(Mailbox::Junk) && sender.approved).then_some(Ask::Spam)
        }
        MailAction::Block => (!sender.blocked && sender.approved).then_some(Ask::Block),
        _ => None,
    };
    Ok(ask.map(|ask| (ask, email.from)))
}

/// What `action` on messages `ids` asks first: what the first of them that asks does, but
/// deleting for good before anything else (`spam_deletion` tells them apart), and drafts last
/// (among mail for the Trash, they go along).
pub fn any_asks_first(
    store: &Store,
    action: MailAction,
    ids: &[EmailId],
) -> Result<Option<(Ask, Address)>> {
    let mut first = None;
    let mut discard = None;
    for &id in ids {
        match asks_first(store, action, id)? {
            Some(asks @ (Ask::Forever, _)) => return Ok(Some(asks)),
            Some(asks @ (Ask::Discard, _)) => {
                discard.get_or_insert(asks);
            }
            // Only deleting asks about some of them otherwise than about the rest.
            Some(asks) if action != MailAction::Delete => return Ok(Some(asks)),
            Some(asks) => {
                first.get_or_insert(asks);
            }
            None => {}
        }
    }
    Ok(first.or(discard))
}

/// What `t` does to messages some of which are in Spam (`Ask::Forever`), as it's asked about:
/// what's there is deleted for good (`Actions::delete_spam`), the rest as `t` always does.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SpamDeletion {
    /// Those of the messages asked about whose threads are in Spam.
    pub rows: Vec<EmailId>,
    /// What came in in those threads: it goes for good, and nothing that comes in after.
    pub doomed: Vec<EmailId>,
    /// How many threads those are.
    pub threads: usize,
    /// How many messages of mine are in them: they stay, in Sent.
    pub mine: usize,
    /// The other messages asked about, not in Spam.
    pub others: Vec<EmailId>,
    /// How many of those go to the Trash (not there already).
    pub to_trash: usize,
}

/// What `t` on messages `ids` would delete for good from Spam, and what it does to the rest.
pub fn spam_deletion(store: &Store, ids: &[EmailId]) -> Result<SpamDeletion> {
    let mut deletion = SpamDeletion::default();
    let mut threads = std::collections::HashSet::new();
    for &id in ids {
        if !is_spam(store, id)? {
            let asks = asks_first(store, MailAction::Delete, id)?;
            deletion.to_trash += usize::from(matches!(asks, Some((Ask::Trash, _))));
            deletion.others.push(id);
            continue;
        }
        deletion.rows.push(id);
        let thread = store.thread_of(id)?.context("the message is gone")?;
        if threads.insert(thread) {
            deletion.doomed.extend(store.spam_in_thread(thread)?);
            let all = store.thread(id)?;
            deletion.mine += all.iter().filter(|email| email.is_outgoing()).count();
        }
    }
    deletion.threads = threads.len();
    Ok(deletion)
}

/// Whether message `id`'s thread is in Spam, with something that came in: `t` deletes that for
/// good.
fn is_spam(store: &Store, id: EmailId) -> Result<bool> {
    Ok(match store.thread_of(id)? {
        Some(thread) => !store.spam_in_thread(thread)?.is_empty(),
        None => false,
    })
}

/// Does `action` to a message, all of it or nothing. Returns what was done, or `None` if there
/// was nothing to do (archiving what's archived, approving an approved sender, archiving a
/// draft).
pub fn apply(store: &Store, action: MailAction, email_id: EmailId) -> Result<Option<Done>> {
    store.in_transaction(|store| change(store, action, email_id))
}

/// What an action did to one of several messages (`apply_all`).
#[derive(Clone, Debug)]
pub enum Outcome {
    Done(Box<Done>),
    /// Nothing left to do to it: doing it to one before it did (another of the same sender's).
    Along,
    /// There was nothing to do.
    Refused,
}

/// `apply`, to each of messages `ids`, in one transaction: what it did to each. `m` leaves them
/// all alike: all read if any of their threads had something unread (those all read left out),
/// all unread if none had. One that's gone (deleted for good on another device, as it was asked
/// about) is left out too: the rest go.
pub fn apply_all(
    store: &Store,
    action: MailAction,
    ids: &[EmailId],
) -> Result<Vec<(EmailId, Outcome)>> {
    store.in_transaction(|store| {
        let unread = |id| Ok::<_, anyhow::Error>(store.thread(id)?.iter().any(|email| !email.seen));
        let mut here = Vec::with_capacity(ids.len());
        for &id in ids {
            match store.thread_of(id)? {
                Some(_) => here.push(id),
                None => log::info!("passed over email {id}: it's gone"),
            }
        }
        let mut ids = here;
        if matches!(action, MailAction::ToggleThreadRead) {
            let unread_ones: Vec<EmailId> = (ids.iter().copied())
                .filter_map(|id| unread(id).map(|unread| unread.then_some(id)).transpose())
                .collect::<Result<_>>()?;
            if !unread_ones.is_empty() {
                ids = unread_ones;
            }
        }
        // Where each was, and its sender's flags, before any of it.
        let before = (ids.iter())
            .map(|&id| standing(store, id))
            .collect::<Result<Vec<_>>>()?;
        (ids.into_iter().zip(before))
            .map(|(id, before)| {
                let outcome = match change(store, action, id)? {
                    Some(done) => Outcome::Done(Box::new(done)),
                    None if standing(store, id)? != before => Outcome::Along,
                    None => Outcome::Refused,
                };
                Ok((id, outcome))
            })
            .collect()
    })
}

/// What an action on another message can change of message `id`: its thread, where that is, and
/// its sender (`their_sender`).
type Standing = (ThreadId, Option<ThreadState>, Option<Sender>);

fn standing(store: &Store, id: EmailId) -> Result<Standing> {
    let email = store.email(id)?.context("the message is gone")?;
    let state = store.thread_state(email.thread_id)?;
    Ok((email.thread_id, state, their_sender(store, &email)?))
}

fn change(store: &Store, action: MailAction, email_id: EmailId) -> Result<Option<Done>> {
    let email = store.email(email_id)?.context("the message is gone")?;
    // A blocked sender's mail is all in Blocked: only letting them in takes it out (`s`, `q`,
    // `⇧N`), and only the Trash takes it from there.
    if matches!(
        action,
        MailAction::Archive | MailAction::GetBackTo | MailAction::Spam
    ) && store.blocked_sender_in(email.thread_id)?.is_some()
    {
        return Ok(None);
    }
    let as_news = files_as_news(&email);
    let done = match action {
        MailAction::Archive if as_news => {
            file_thread(store, &email, Mailbox::NewsArchive, "Archived")
        }
        MailAction::Archive => file_thread(store, &email, Mailbox::Archive, "Archived"),
        MailAction::GetBackTo if as_news => {
            file_thread(store, &email, Mailbox::ReadLater, "Moved to Read later")
        }
        MailAction::GetBackTo => file_thread(store, &email, Mailbox::Later, "Moved to Get back to"),
        MailAction::SortThrough => sort_through(store, &email),
        MailAction::ToggleRead => toggle_read(store, &email).map(Some),
        MailAction::ToggleThreadRead => toggle_thread_read(store, &email).map(Some),
        MailAction::Spam => spam(store, &email),
        MailAction::ApproveSender => approve_sender(store, &email),
        MailAction::News => news(store, &email),
        MailAction::OutOfNews => out_of_news(store, &email),
        MailAction::Block => block(store, &email),
        MailAction::Delete => delete(store, &email),
    }?;
    match done {
        Some(done) => {
            let mut done = mark_spammer(store, &email, done)?;
            note_flags(store, &mut done.revert)?;
            done.through = store.last_email_id()?;
            Ok(Some(done))
        }
        None => Ok(None),
    }
}

/// Its sender a spammer, or not (`Contact::spam`), as `done` moved it: into Spam, a new sender's
/// (neither approved nor blocked) makes them one, and the rest of their threads in Sort through
/// go to Spam with it (`Store::file_spammer`); out of it, into any drawer but the Trash and
/// Blocked (`q`, Not spam, or `s`, `a`, `d`), makes them a new sender again, and the rest of
/// theirs that went there with it goes back too (`Store::file_out_of_spam`). Blocking or
/// approving them has made them no spammer already (`Store::set_sender_flags`).
fn mark_spammer(store: &Store, email: &Email, mut done: Done) -> Result<Done> {
    let into_spam = done.to == Some(Mailbox::Junk) && email.thread_mailbox != Some(Mailbox::Junk);
    let out_of_spam = email.thread_mailbox == Some(Mailbox::Junk)
        && done
            .to
            .is_some_and(|to| !matches!(to, Mailbox::Junk | Mailbox::Trash | Mailbox::Blocked));
    if !into_spam && !out_of_spam {
        return Ok(done);
    }
    let Some(sender) = their_sender(store, email)? else {
        return Ok(done);
    };
    let spam = into_spam && !sender.approved && !sender.blocked;
    let address = &sender.address;
    if sender.spam != spam {
        done.revert.push(sender_revert(&sender));
        store.set_sender_spam(sender.contact_id, spam)?;
        let word = if spam { "spammer" } else { "not spammer" };
        log::info!("marked sender {address} {word}");
    }
    if sender.spam && !spam {
        let refiled = store.file_out_of_spam(sender.contact_id)?;
        note_out_of_spam(refiled, address, &mut done.revert);
    }
    // The rest of a spammer's in Sort through goes with it (undone first, before the sender).
    if spam {
        for (thread, before) in store.file_spammer(sender.contact_id)? {
            log::info!("moved thread {thread} of spammer {address} to spam");
            done.revert.push(Revert::from((thread, before)));
        }
    }
    Ok(done)
}

/// The sender of `email`'s; on mine, of the newest message that came in its thread (`q` on mine
/// is about whoever I answered).
fn their_sender(store: &Store, email: &Email) -> Result<Option<Sender>> {
    if !email.is_outgoing() {
        return sender_of(store, email);
    }
    let theirs = store
        .thread(email.id)?
        .into_iter()
        .rev()
        // Not an agent's answer among them.
        .find(|other| !other.is_outgoing() && !agents::is_agents(&other.from.email));
    match theirs {
        Some(theirs) => store.sender_of(theirs.id),
        None => Ok(None),
    }
}

/// Whether `a`, `s` and `d` file the thread in News's drawers (the news archive, the latest
/// news, Read later) rather than the Inbox's: it's in one of them, or in the Trash from one.
fn files_as_news(email: &Email) -> bool {
    let place = match email.thread_mailbox {
        Some(Mailbox::Trash) => email.trashed_from,
        place => place,
    };
    place.is_some_and(Mailbox::is_news)
}

impl From<(ThreadId, ThreadState)> for Revert {
    fn from((id, state): (ThreadId, ThreadState)) -> Self {
        Revert::Thread { id, state }
    }
}

/// Who `email` came from (`Store::sender_of`), to approve, block or move to News: none for mine
/// (sent, or a draft, in the Trash too), for mail from an address of mine (I'm never blocked, a
/// spammer or in the news), nor for mail without an address.
fn sender_of(store: &Store, email: &Email) -> Result<Option<Sender>> {
    Ok(store.sender_of(email.id)?.filter(Sender::sortable))
}

/// The thread to the inbox (`file_thread`); a newsletter in News's drawers (or in the Trash from
/// one) to the latest news. From the Trash, a thread with no mail that came in (mine, a draft)
/// goes back where it was instead: in no drawer, Sent or Drafts. Held out of a thread, back in it
/// (`Store::put_back`), unless that's in the Trash. A blocked sender's, they're let in (`let_in`);
/// someone else's in the Trash with it, theirs stays there.
fn sort_through(store: &Store, email: &Email) -> Result<Option<Done>> {
    let mut left = Vec::new();
    if let Some(blocked) = store.blocked_sender_in(email.thread_id)? {
        if let Some(sender) = whom_to_let_in(store, email, blocked)? {
            return let_in(store, email, &sender);
        }
        leave_blocked_in_trash(store, email, &mut left)?;
    }
    let only_mine = || -> Result<bool> {
        let thread = store.thread(email.id)?;
        Ok(thread.iter().all(|other| other.is_outgoing()))
    };
    let done = if let Some(mut back) = put_back_in_thread(store, email, "Put back in its thread")? {
        // Not left where `x` held it out of it (`ThreadState::spam_from`), as `q` leaves it.
        if let Some(to) = file_new_mail(back.to, Mailbox::Inbox, true) {
            log_moves(&store.set_thread_state(back.thread_id, ThreadState::at(to))?);
            back.to = Some(to);
        }
        Some(back)
    } else if email.thread_mailbox == Some(Mailbox::Trash) && only_mine()? {
        let back = ThreadState {
            // Theirs left there, mine alone is in no drawer.
            mailbox: email.trashed_from.filter(|_| left.is_empty()),
            ..ThreadState::default()
        };
        // Where its envelope flies: the drawer it was in, or its list (Sent, Drafts).
        let to = back.mailbox.unwrap_or(email.role.mailbox_in(None));
        let label = format!("Put back in {}", to.name());
        move_thread(store, email, back, Some(to), label)?
    } else if files_as_news(email) {
        file_thread(store, email, Mailbox::News, "Moved to Latest news")?
    } else {
        file_thread(store, email, Mailbox::Inbox, "Moved to Sort through")?
    };
    Ok(done.map(|mut done| {
        done.revert.splice(0..0, left);
        done
    }))
}

/// Whom `s` on `email` lets in, `blocked` being a blocked sender with mail in its thread: its own
/// sender, if they're blocked, or on anything else, `blocked` if the thread's theirs, or in
/// Blocked. `None`: `email` is someone else's, or mine among others'.
fn whom_to_let_in(store: &Store, email: &Email, blocked: Sender) -> Result<Option<Sender>> {
    if let Some(own) = sender_of(store, email)?.filter(|own| own.blocked) {
        return Ok(Some(own));
    }
    let theirs = email.thread_mailbox == Some(Mailbox::Blocked)
        || store.is_senders_thread(email.thread_id, blocked.contact_id)?;
    Ok(theirs.then_some(blocked))
}

/// As the thread of `email` is taken out of the Trash, what's in it of anyone blocked is held out
/// of it and stays there, its days as they were (`Store::separate_blocked`), noting in `revert`
/// what puts it back.
fn leave_blocked_in_trash(store: &Store, email: &Email, revert: &mut Vec<Revert>) -> Result<()> {
    let state = store.thread_state(email.thread_id)?;
    let Some(state) = state.filter(|state| state.mailbox == Some(Mailbox::Trash)) else {
        return Ok(());
    };
    for refiled in store.separate_blocked(email.thread_id, state)? {
        if let Refiled::HeldOut(out) = &refiled {
            log_held_out(out, Mailbox::Trash);
        }
        undo_refiled(refiled, revert);
    }
    Ok(())
}

/// `email`, held out of a thread, back in it with what's held out with it (`Store::put_back`).
/// `None` if it isn't held out of one, or can't be put back.
fn put_back_in_thread(
    store: &Store,
    email: &Email,
    label: impl Into<Cow<'static, str>>,
) -> Result<Option<Done>> {
    if email.held_out_of.is_none() {
        return Ok(None);
    }
    let Some((back, moved)) = store.put_back(email.thread_id)? else {
        return Ok(None);
    };
    log_moves(&moved);
    log_put_back(&back);
    let (thread_id, to) = (back.into, back.to);
    let mut revert = Vec::new();
    undo_refiled(Refiled::PutBack(back), &mut revert);
    Ok(Some(Done {
        thread_id,
        ..Done::new(email, label, to, revert)
    }))
}

/// `s` on a blocked sender's mail: they're let in again, a new sender (not approved, as before
/// they were blocked), all of their mail going back where it goes (`Store::set_sender_blocked`),
/// and the thread to the inbox: the one it was held out of, back in it, or its own, if it can't
/// be put back. Anyone else blocked stays so.
fn let_in(store: &Store, email: &Email, sender: &Sender) -> Result<Option<Done>> {
    let address = &sender.address;
    let mut revert = vec![sender_revert(sender)];
    unblock(store, sender, &mut revert)?;
    log::info!("unblocked sender {address}");
    let now = || store.email(email.id)?.context("the message is gone");
    let mut email = now()?;
    // Held out still: it's in the Trash, or that thread is (or someone else blocked is in it).
    if let Some(back) = put_back_in_thread(store, &email, "")? {
        revert.extend(back.revert);
        email = now()?;
    }
    leave_blocked_in_trash(store, &email, &mut revert)?;
    if let Some(filed) = file_thread(store, &email, Mailbox::Inbox, "")? {
        revert.extend(filed.revert);
    }
    let to = store
        .thread_state(email.thread_id)?
        .and_then(|state| state.mailbox);
    Ok(Some(Done::new(
        &email,
        format!("{address} isn't blocked now"),
        to,
        revert,
    )))
}

fn toggle_read(store: &Store, email: &Email) -> Result<Done> {
    let seen = !email.seen;
    store.set_seen(email.id, seen)?;
    let word = if seen { "read" } else { "unread" };
    log::info!("marked email {} {word}", email.id);
    Ok(Done::new(
        email,
        format!("Marked as {word}"),
        None,
        vec![Revert::Seen {
            id: email.id,
            seen: email.seen,
        }],
    ))
}

/// The thread read, all of it, if any of it is unread; read already, its newest message that came
/// in (or its newest) unread again.
fn toggle_thread_read(store: &Store, email: &Email) -> Result<Done> {
    let thread = store.thread(email.id)?;
    let unread: Vec<EmailId> = thread
        .iter()
        .filter(|other| !other.seen)
        .map(|other| other.id)
        .collect();
    let (changed, seen) = if unread.is_empty() {
        let newest = thread
            .iter()
            .rev()
            .find(|other| other.role == Role::Received)
            .or(thread.last())
            .map(|newest| newest.id)
            .context("the thread is empty")?;
        (vec![newest], false)
    } else {
        (unread, true)
    };
    let word = if seen { "read" } else { "unread" };
    let mut revert = Vec::new();
    for id in changed {
        if store.set_seen(id, seen)? {
            log::info!("marked email {id} {word}");
            revert.push(Revert::Seen { id, seen: !seen });
        }
    }
    Ok(Done::new(email, format!("Marked as {word}"), None, revert))
}

/// The thread to Spam (from the Trash too), remembering the drawer it was in, for `q` to take it
/// back there (`ThreadState::spam_from`); someone else's (another sender's mail came in it), the
/// sender's messages held out of it into Spam (`Store::hold_out`), the thread staying where it
/// is, as it does once `q` puts them back. Not one there already, nor from my own mail.
fn spam(store: &Store, email: &Email) -> Result<Option<Done>> {
    if email.thread_mailbox == Some(Mailbox::Junk) || email.is_outgoing() {
        return Ok(None);
    }
    let to = ThreadState {
        spam_from: (email.thread_mailbox).filter(|from| Mailbox::SPAM_FROM.contains(from)),
        ..ThreadState::at(Mailbox::Junk)
    };
    let sender = match sender_of(store, email)? {
        Some(sender) if !store.is_senders_thread(email.thread_id, sender.contact_id)? => sender,
        _ => return move_thread(store, email, to, Some(Mailbox::Junk), "Moved to Spam"),
    };
    let emails = store.senders_emails_in(email.thread_id, sender.contact_id)?;
    let (out, _) = store.hold_out(&emails, to, None)?;
    log_held_out(&out, Mailbox::Junk);
    let held = out.held;
    let mut revert = Vec::new();
    undo_refiled(Refiled::HeldOut(out), &mut revert);
    Ok(Some(Done {
        thread_id: held,
        held_out: true,
        ..Done::new(email, "Moved to Spam", Some(Mailbox::Junk), revert)
    }))
}

/// Approves the sender. On mine (a read thread's row is its newest message: my reply, say), the
/// blocked sender in its thread, or else the sender of the newest message that came in it. A
/// blocked one isn't approved, only not blocked any more (`stop_blocking`), and on a message in
/// Spam, it isn't spam (`not_spam`), and its sender isn't approved: approving them is `q` again.
fn approve_sender(store: &Store, email: &Email) -> Result<Option<Done>> {
    if email.thread_mailbox == Some(Mailbox::Junk) {
        return not_spam(store, email);
    }
    let sender = match sender_of(store, email)? {
        Some(sender) => Some(sender),
        None if email.is_outgoing() => match store.blocked_sender_in(email.thread_id)? {
            Some(blocked) => Some(blocked),
            None => their_sender(store, email)?,
        },
        None => None,
    };
    let Some(sender) = sender.filter(|sender| !sender.approved) else {
        return Ok(None);
    };
    if sender.blocked {
        return stop_blocking(store, email, &sender).map(Some);
    }
    let address = &sender.address;
    let mut revert = vec![sender_revert(&sender)];
    let refiled = store.file_out_of_spam_if_spammer(sender.contact_id)?;
    store.set_sender_approved(sender.contact_id, true)?;
    log::info!("approved sender {address}");
    note_out_of_spam(refiled, address, &mut revert);
    Ok(Some(Done::new(
        email,
        format!("Approved {address}"),
        None,
        revert,
    )))
}

/// `q` on a blocked sender's mail: they're a new sender again, not approved, whatever they were
/// before they were blocked. Each of their threads goes back where it was, and what was held out
/// of a thread back in it. (`s` lets them in too, and takes the thread to the inbox: `let_in`.)
fn stop_blocking(store: &Store, email: &Email, sender: &Sender) -> Result<Done> {
    let address = &sender.address;
    let mut revert = vec![sender_revert(sender)];
    let refiled = unblock(store, sender, &mut revert)?;
    log::info!("unblocked sender {address}");
    let put_back = refiled.iter().find_map(|refiled| match refiled {
        Refiled::PutBack(back) if back.emails.contains(&email.id) => Some((back.into, back.to)),
        _ => None,
    });
    let moved = refiled
        .iter()
        .any(|refiled| matches!(refiled, Refiled::Moved(id, _) if *id == email.thread_id));
    // Where it went: back where it was before they were blocked.
    let (thread_id, to) = match put_back {
        Some(back) => back,
        None if moved => (
            email.thread_id,
            store
                .thread_state(email.thread_id)?
                .and_then(|state| state.mailbox),
        ),
        None => (email.thread_id, None),
    };
    Ok(Done {
        thread_id,
        ..Done::new(email, format!("{address} isn't blocked now"), to, revert)
    })
}

/// `q` on a message in Spam: it isn't spam. Held out of someone else's thread, it's back in it
/// (`Store::put_back`, as `s` does). Otherwise its thread goes back to the drawer it was moved to
/// Spam from (`ThreadState::spam_from`); come in as spam, where its sender's mail goes: the
/// latest news, a newsletter's sender's, Sort through anyone else's. Its sender is no spammer
/// (`mark_spammer`) but otherwise as they were: a new sender is still new, and approving them is
/// `q` again, out of Spam.
fn not_spam(store: &Store, email: &Email) -> Result<Option<Done>> {
    let label = "Not spam";
    let done = match put_back_in_thread(store, email, label)? {
        Some(back) => back,
        None => {
            let state = store
                .thread_state(email.thread_id)?
                .context("the thread is gone")?;
            let to = match state.spam_from {
                Some(from) => from,
                None => {
                    let news = their_sender(store, email)?.is_some_and(|sender| sender.news);
                    if news { Mailbox::News } else { Mailbox::Inbox }
                }
            };
            move_thread(store, email, ThreadState::at(to), Some(to), label)?
                .context("the thread didn't move")?
        }
    };
    let done = Done {
        followed: true,
        ..done
    };
    log::info!("marked email {} not spam", email.id);
    Ok(Some(done))
}

/// The sender's threads to News, from now on (approving them): those in the inbox (or Blocked)
/// now too. In the news already, with none of theirs in the inbox, nothing.
fn news(store: &Store, email: &Email) -> Result<Option<Done>> {
    let Some(sender) = sender_of(store, email)? else {
        return Ok(None);
    };
    let address = &sender.address;
    let mut revert = vec![sender_revert(&sender)];
    // Blocked, their threads go to the inbox first, and on to News with the rest.
    unblock(store, &sender, &mut revert)?;
    let spam = store.file_out_of_spam_if_spammer(sender.contact_id)?;
    note_out_of_spam(spam, address, &mut revert);
    let refiled = store.set_sender_news(sender.contact_id, true)?;
    if sender.news && refiled.is_empty() {
        return Ok(None);
    }
    store.set_sender_approved(sender.contact_id, true)?;
    // Held out in Blocked, it's back in its thread now.
    let thread_id = store.thread_of(email.id)?.unwrap_or(email.thread_id);
    let moved = refiled.iter().any(|(id, _)| *id == thread_id);
    revert.extend(refiled.into_iter().map(Revert::from));
    log::info!("moved sender {address} to news");
    Ok(Some(Done {
        thread_id,
        ..Done::new(
            email,
            format!("{address} goes to News now"),
            moved.then_some(Mailbox::News),
            revert,
        )
    }))
}

/// `⇧N` on a news sender's newsletter in News's drawers: they're out of the news, from now on,
/// their threads in the latest news back in Sort through (`Store::set_sender_news`), and this
/// thread too if it's there (with someone else's mail in it). News's archive and Read later keep
/// theirs. Not in the news, and this not in the latest news, nothing. Asked first, as moving
/// them to News is (`Ask::OutOfNews`); the switch on their card doesn't ask.
fn out_of_news(store: &Store, email: &Email) -> Result<Option<Done>> {
    let Some(sender) = sender_of(store, email)? else {
        return Ok(None);
    };
    if !sender.news && email.thread_mailbox != Some(Mailbox::News) {
        return Ok(None);
    }
    let address = &sender.address;
    let mut revert = vec![sender_revert(&sender)];
    let refiled = store.set_sender_news(sender.contact_id, false)?;
    let mut moved = refiled.iter().any(|(id, _)| *id == email.thread_id);
    revert.extend(refiled.into_iter().map(Revert::from));
    log::info!("moved sender {address} to inbox");
    if !moved
        && email.thread_mailbox == Some(Mailbox::News)
        && let Some(filed) = file_thread(store, email, Mailbox::Inbox, "")?
    {
        revert.extend(filed.revert);
        moved = true;
    }
    Ok(Some(Done::new(
        email,
        format!("{address} goes to the Inbox now"),
        moved.then_some(Mailbox::Inbox),
        revert,
    )))
}

/// Blocks the sender, all their mail to Blocked (but the Trash's), now and from now on. Blocked
/// already, with none of theirs anywhere else, nothing.
fn block(store: &Store, email: &Email) -> Result<Option<Done>> {
    let Some(sender) = sender_of(store, email)? else {
        return Ok(None);
    };
    let address = &sender.address;
    let refiled = store.set_sender_blocked(sender.contact_id, true)?;
    if sender.blocked && refiled.is_empty() {
        return Ok(None);
    }
    // Its thread, theirs, went; or it went without it, held out of someone else's.
    let went = refiled.iter().find_map(|refiled| match refiled {
        Refiled::Moved(id, _) if *id == email.thread_id => Some((*id, false)),
        Refiled::HeldOut(out) if out.emails.contains(&email.id) => Some((out.held, true)),
        _ => None,
    });
    let mut revert = vec![sender_revert(&sender)];
    note_refiled(refiled, &mut revert);
    log::info!("blocked sender {address}");
    Ok(Some(Done {
        thread_id: went.map_or(email.thread_id, |(id, _)| id),
        held_out: went.is_some_and(|(_, held_out)| held_out),
        ..Done::new(
            email,
            format!("Blocked {address}"),
            went.map(|_| Mailbox::Blocked),
            revert,
        )
    }))
}

/// The thread to the Trash, mine too; a draft is deleted for good instead
/// (`Store::delete_draft`), nowhere to go, ⌘Z bringing it back. Not one there already, nor one in
/// Spam, which is only deleted for good (`Actions::delete_spam`).
fn delete(store: &Store, email: &Email) -> Result<Option<Done>> {
    if email.thread_mailbox == Some(Mailbox::Trash) {
        return Ok(None);
    }
    if email.role == Role::Draft {
        let Some(gone) = store.delete_draft(email.id)? else {
            return Ok(None);
        };
        log::info!("deleted draft {} for good", email.id);
        return Ok(Some(Done::new(
            email,
            "Deleted the draft",
            None,
            vec![Revert::Draft(Arc::new(gone))],
        )));
    }
    if is_spam(store, email.id)? {
        return Ok(None);
    }
    let to = ThreadState::at(Mailbox::Trash);
    move_thread(store, email, to, Some(Mailbox::Trash), "Moved to Trash")
}

/// Moves the thread of `email` to `to`, from any of its messages: a drawer, the Inbox's (Sort
/// through, Get back to, the archive) or News's (the latest news, Read later, the news archive).
/// Archiving reads all of it; anything else leaves it as it was. `None` for a draft, or a thread
/// that's there already.
fn file_thread(
    store: &Store,
    email: &Email,
    to: Mailbox,
    label: &'static str,
) -> Result<Option<Done>> {
    if email.role == Role::Draft || email.thread_mailbox == Some(to) {
        return Ok(None);
    }
    let state = ThreadState::at(to);
    let Some(mut done) = move_thread(store, email, state, Some(to), label)? else {
        return Ok(None);
    };
    if matches!(to, Mailbox::Archive | Mailbox::NewsArchive) {
        for other in store.thread(email.id)? {
            if store.set_seen(other.id, true)? {
                done.revert.push(Revert::Seen {
                    id: other.id,
                    seen: false,
                });
            }
        }
    }
    Ok(Some(done))
}

/// Moves the thread of `email` (`set_thread_state`), saying where it went (`to`, for the flight
/// and the lists), and logs each message whose mailbox changed.
fn move_thread(
    store: &Store,
    email: &Email,
    state: ThreadState,
    to: Option<Mailbox>,
    label: impl Into<Cow<'static, str>>,
) -> Result<Option<Done>> {
    let before = store
        .thread_state(email.thread_id)?
        .context("the thread is gone")?;
    let moved = store.set_thread_state(email.thread_id, state)?;
    log_moves(&moved);
    Ok(Some(Done::new(
        email,
        label,
        to,
        vec![Revert::from((email.thread_id, before))],
    )))
}

/// Says where each message went: `archived email N`, `restored email N to MAILBOX` (out of the
/// Trash), `moved email N to MAILBOX`. Spam is `spam` there, as it's called.
fn log_moves(moved: &[Moved]) {
    for moved in moved {
        let id = moved.id;
        let to = log_name(moved.to);
        match (moved.to, moved.from) {
            (Mailbox::Archive, _) => log::info!("archived email {id}"),
            (_, Mailbox::Trash) => log::info!("restored email {id} to {to}"),
            _ => log::info!("moved email {id} to {to}"),
        }
    }
}

/// Contact `id` to `to`'s drawer, their mail with them: approved (let in first if they're
/// blocked); a new sender again (no longer approved, their mail where
/// it is; blocked, let in: `Store::set_sender_blocked`); or blocked, all their mail to Blocked
/// (as `e` on their mail does). A spammer's mail that's in Spam only for that goes back where it
/// was (`Store::file_out_of_spam`). `None` if they're in that drawer already, or gone.
pub fn move_contact(
    store: &Store,
    id: ContactId,
    to: ContactStatus,
) -> Result<Option<ContactMove>> {
    let Some(contact) = store.contact(id)? else {
        return Ok(None);
    };
    // Me, nowhere but Approved; an agent, but Agents.
    if contact.status() == to || !contact.sortable() {
        return Ok(None);
    }
    let mut revert = vec![flags_revert(id, (&contact).into())];
    if matches!(to, ContactStatus::Known | ContactStatus::New) {
        let refiled = store.file_out_of_spam_if_spammer(id)?;
        note_out_of_spam(refiled, contact.shown_name(), &mut revert);
    }
    match to {
        // No key moves a contact there: their mail marked spam does.
        ContactStatus::Spammer | ContactStatus::Agent => return Ok(None),
        ContactStatus::Known | ContactStatus::New if contact.blocked => {
            unblock_contact(store, id, &mut revert)?;
            if to == ContactStatus::Known {
                store.set_sender_approved(id, true)?;
            }
        }
        ContactStatus::Known => store.set_sender_approved(id, true)?,
        // A spammer made a new sender again is one.
        ContactStatus::New => {
            store.set_sender_approved(id, false)?;
            store.set_sender_spam(id, false)?;
        }
        ContactStatus::Blocked => {
            note_refiled(store.set_sender_blocked(id, true)?, &mut revert);
        }
    }
    note_flags(store, &mut revert)?;
    Ok(Some(ContactMove {
        contact: id,
        to,
        revert,
        through: store.last_email_id()?,
    }))
}

/// Puts back what an action changed, all of it or nothing. Returns the action to put back in turn.
pub fn revert(store: &Store, done: &Done) -> Result<Done> {
    let (revert, left) = revert_all(store, &done.revert, done.through)?;
    Ok(Done {
        revert,
        left: left.contains(&done.thread_id),
        through: store.last_email_id()?,
        ..done.clone()
    })
}

/// `revert`, of a contact moved.
fn move_back(store: &Store, moved: &ContactMove) -> Result<ContactMove> {
    let (revert, _) = revert_all(store, &moved.revert, moved.through)?;
    Ok(ContactMove {
        revert,
        through: store.last_email_id()?,
        ..moved.clone()
    })
}

/// Puts back what changed (`reverts`, as it was before), all of it or nothing, and files what came
/// in since as its sender is now (`file_since`). A thread mail came in to since, after message
/// `through`, stays where that took it, as it is: put back, it would take the mail along, unread,
/// to the archive or the Trash. Returns what puts that back in turn, how each was till now, in
/// the order they went; and the threads that stayed.
fn revert_all(
    store: &Store,
    reverts: &[Revert],
    through: EmailId,
) -> Result<(Vec<Revert>, BTreeSet<ThreadId>)> {
    store.in_transaction(|store| {
        let mut left = come_in_since(store, reverts, through)?;
        let mut back = Vec::new();
        // In reverse, so the messages a sender change moved go back before the sender.
        for revert in reverts.iter().rev() {
            let stays = match revert {
                Revert::Thread { id, .. } => left.contains_key(id),
                Revert::Seen { id, .. } => {
                    (store.thread_of(*id)?).is_some_and(|thread| left.contains_key(&thread))
                }
                _ => false,
            };
            if !stays {
                put_one_back(store, revert, &mut back)?;
            }
        }
        file_left(store, left.keys().copied(), &mut back)?;
        file_since(store, &mut back)?;
        // What its sender's being let in, say, took where it was isn't where the mail left it.
        let mut stayed = BTreeSet::new();
        for (thread, to) in std::mem::take(&mut left) {
            let now = store.thread_state(thread)?.and_then(|state| state.mailbox);
            if now != to {
                stayed.insert(thread);
            }
        }
        Ok((back, stayed))
    })
}

/// The threads `reverts` would move that mail came in to after message `through`, each with where
/// it would go.
fn come_in_since(
    store: &Store,
    reverts: &[Revert],
    through: EmailId,
) -> Result<BTreeMap<ThreadId, Option<Mailbox>>> {
    let mut left = BTreeMap::new();
    for revert in reverts {
        let Revert::Thread { id, state } = revert else {
            continue;
        };
        let Some(now) = store.thread_state(*id)? else {
            continue;
        };
        let to = match state.mailbox {
            Some(to) => Some(to),
            None => store.new_mails_place(*id)?,
        };
        let since = store
            .newest_received(*id)?
            .is_some_and(|newest| newest > through);
        if since && now.mailbox != to {
            // Moved twice by the action (out of Blocked, then to News), it would go where the
            // first took it from.
            left.entry(*id).or_insert(to);
        }
    }
    Ok(left)
}

/// The threads `left` where mail coming in took them, once what was done to their sender is
/// undone: in the latest news, or in Sort through, as its sender is in the news now or not. (Spam
/// and Blocked are `file_since`'s.)
fn file_left(
    store: &Store,
    left: impl Iterator<Item = ThreadId>,
    back: &mut Vec<Revert>,
) -> Result<()> {
    let sender_changed = |back: &[Revert]| {
        back.iter()
            .any(|revert| matches!(revert, Revert::Sender { was, became, .. } if was != became))
    };
    if !sender_changed(back) {
        return Ok(());
    }
    let arrives = |place| matches!(place, Some(Mailbox::Inbox | Mailbox::News));
    for thread in left {
        let Some(now) = store.thread_state(thread)? else {
            continue;
        };
        let to = store.new_mails_place(thread)?;
        if arrives(now.mailbox)
            && arrives(to)
            && now.mailbox != to
            && let Some(to) = to
        {
            store.set_thread_state(thread, ThreadState::at(to))?;
            back.push(Revert::from((thread, now)));
        }
    }
    Ok(())
}

/// Once what's in `back` was put back, mail that came in, or whoever was blocked, since it was
/// done is on the right side of Blocked: that of anyone blocked again, or no longer, with it, and
/// that of anyone blocked in a thread put back out of it. And on the right side of Spam, that of
/// anyone a spammer again, or no longer. What moves is noted in `back` too.
fn file_since(store: &Store, back: &mut Vec<Revert>) -> Result<()> {
    let mut were_spammers = BTreeMap::new();
    let mut were_blocked = BTreeMap::new();
    let mut threads = BTreeSet::new();
    for revert in back.iter() {
        match revert {
            Revert::Sender { contact, was, .. } => {
                were_blocked.entry(*contact).or_insert(was.blocked);
                were_spammers.entry(*contact).or_insert(was.spam);
            }
            Revert::Thread { id, .. } => {
                threads.insert(*id);
            }
            Revert::Rejoin { emails, .. } | Revert::HoldOut { emails, .. } => {
                if let Some(&first) = emails.first() {
                    threads.extend(store.thread_of(first)?);
                }
            }
            Revert::Seen { .. } | Revert::Draft(_) | Revert::DeleteDraft(_) => {}
        }
    }
    for (contact, was) in were_blocked {
        if let Some(now) = store.contact(contact)?
            && now.blocked != was
        {
            note_refiled(store.file_as(contact, now.blocked)?, back);
        }
    }
    for (contact, was) in were_spammers {
        let Some(now) = store.contact(contact)?.filter(|now| !now.blocked) else {
            continue;
        };
        let spammer = now.status() == ContactStatus::Spammer;
        if spammer && !was {
            back.extend(store.file_spammer(contact)?.into_iter().map(Revert::from));
        } else if was && !spammer {
            note_refiled(store.file_out_of_spam(contact)?, back);
        }
    }
    let place = |thread| -> Result<Option<Mailbox>> {
        Ok(store.thread_state(thread)?.and_then(|state| state.mailbox))
    };
    for thread in threads {
        while place(thread)?.is_some_and(|place| Mailbox::BLOCKED_FROM.contains(&place))
            && let Some(sender) = store.blocked_sender_in(thread)?
        {
            let refiled = store.file_as(sender.contact_id, true)?;
            if refiled.is_empty() {
                break;
            }
            note_refiled(refiled, back);
        }
    }
    Ok(())
}

/// Puts back one thing that changed, noting in `back` what puts it back in turn. Nothing's noted
/// if there was nothing to put back: deleted for good since (from the Trash), or as it was already.
fn put_one_back(store: &Store, revert: &Revert, back: &mut Vec<Revert>) -> Result<()> {
    match revert {
        Revert::Thread { id, state } => {
            if let Some(before) = store.thread_state(*id)? {
                store.set_thread_state(*id, *state)?;
                back.push(Revert::from((*id, before)));
            }
        }
        Revert::Seen { id, seen } => {
            if store.thread_of(*id)?.is_some() && store.set_seen(*id, *seen)? {
                back.push(Revert::Seen {
                    id: *id,
                    seen: !seen,
                });
            }
        }
        Revert::Sender {
            contact,
            was,
            became,
        } => {
            if let Some(before) = store.contact(*contact)? {
                let before = Flags::from(&before);
                let after = before.put_back(*was, *became);
                store.set_sender_flags(*contact, after.approved, after.news, after.blocked)?;
                store.set_sender_spam(*contact, after.spam)?;
                back.push(Revert::Sender {
                    contact: *contact,
                    was: before,
                    became: after,
                });
            }
        }
        Revert::Draft(gone) => {
            store.restore_draft(gone)?;
            back.push(Revert::DeleteDraft(gone.id()));
        }
        // As it is now, with what's been written in it since. Sent since, it's no draft.
        Revert::DeleteDraft(id) => {
            if let Some(gone) = store.delete_draft(*id)? {
                log::info!("deleted draft {id} for good");
                back.push(Revert::Draft(Arc::new(gone)));
            }
        }
        Revert::Rejoin { emails, into, was } => rejoin(store, emails, *into, *was, back)?,
        Revert::HoldOut {
            held,
            emails,
            state,
        } => {
            let emails = still_there(store, emails)?;
            if !emails.is_empty() {
                let (out, _) = store.hold_out(&emails, *state, Some(*held))?;
                undo_refiled(Refiled::HeldOut(out), back);
            }
        }
    }
    Ok(())
}

/// Puts messages `emails`, held out of the thread `into` as it was at `was`, back in it
/// (`Revert::Rejoin`), noting in `back` what puts that back in turn. Not in one that went to the
/// Trash or to Blocked since (another Mac's doing), which would take them along: they're filed
/// where it was, on the thread they're on.
fn rejoin(
    store: &Store,
    emails: &[EmailId],
    into: ThreadId,
    was: ThreadState,
    back: &mut Vec<Revert>,
) -> Result<()> {
    let Some(now) = store.thread_state(into)? else {
        return Ok(());
    };
    let emails = still_there(store, emails)?;
    let Some(&first) = emails.first() else {
        return Ok(());
    };
    let held = store.thread_of(first)?.context("the message is gone")?;
    if held == into {
        return Ok(());
    }
    let state = store.thread_state(held)?.context("the thread is gone")?;
    if matches!(now.mailbox, Some(Mailbox::Trash | Mailbox::Blocked)) && now.mailbox != was.mailbox
    {
        store.set_thread_state(held, was)?;
        back.push(Revert::from((held, state)));
        return Ok(());
    }
    // Left with only mine since, it's in no drawer: theirs take it back where it was.
    if now.mailbox.is_none() {
        store.set_thread_state(into, was)?;
        back.push(Revert::from((into, now)));
    }
    store.move_emails(&emails, into)?;
    back.push(Revert::HoldOut {
        held,
        emails,
        state,
    });
    Ok(())
}

/// Those of `emails` not deleted for good since.
fn still_there(store: &Store, emails: &[EmailId]) -> Result<Vec<EmailId>> {
    let mut there = Vec::new();
    for &id in emails {
        if store.thread_of(id)?.is_some() {
            there.push(id);
        }
    }
    Ok(there)
}

/// What puts back the flags of `sender`, an action about to change them (`note_flags` once it has).
fn sender_revert(sender: &Sender) -> Revert {
    flags_revert(sender.contact_id, sender.into())
}

fn flags_revert(contact: ContactId, was: Flags) -> Revert {
    Revert::Sender {
        contact,
        was,
        became: was,
    }
}

/// The flags an action has left contacts with, noted in what puts them back.
fn note_flags(store: &Store, reverts: &mut [Revert]) -> Result<()> {
    for revert in reverts {
        if let Revert::Sender {
            contact, became, ..
        } = revert
            && let Some(now) = store.contact(*contact)?
        {
            *became = Flags::from(&now);
        }
    }
    Ok(())
}

/// Unblocks a blocked sender, their threads back where they go (`Store::set_sender_blocked`) and
/// what was held out of a thread back in it, noting what moved in `revert`. Returns what moved.
fn unblock(store: &Store, sender: &Sender, revert: &mut Vec<Revert>) -> Result<Vec<Refiled>> {
    if !sender.blocked {
        return Ok(Vec::new());
    }
    unblock_contact(store, sender.contact_id, revert)
}

/// Unblocks contact `id` (`unblock`), noting what moved in `revert`. Returns what moved.
fn unblock_contact(store: &Store, id: ContactId, revert: &mut Vec<Revert>) -> Result<Vec<Refiled>> {
    let refiled = store.set_sender_blocked(id, false)?;
    note_refiled(refiled.clone(), revert);
    Ok(refiled)
}

/// Notes in `revert` what puts back what blocking a sender, or letting them in, moved, and logs
/// what it held out of a thread, or put back in one.
fn note_refiled(refiled: Vec<Refiled>, revert: &mut Vec<Revert>) {
    for refiled in refiled {
        match &refiled {
            Refiled::Moved(..) => {}
            Refiled::HeldOut(out) => log_held_out(out, Mailbox::Blocked),
            Refiled::PutBack(back) => log_put_back(back),
        }
        undo_refiled(refiled, revert);
    }
}

/// Notes in `revert` what puts back what left Spam as its sender, `who`, is no spammer any more
/// (`Store::file_out_of_spam`), and logs it.
fn note_out_of_spam(refiled: Vec<Refiled>, who: &str, revert: &mut Vec<Revert>) {
    for refiled in &refiled {
        if let Refiled::Moved(thread, _) = refiled {
            log::info!("moved thread {thread} of {who}, no spammer now, out of spam");
        }
    }
    note_refiled(refiled, revert);
}

/// What puts back what a sender change (or a message held out, or put back) moved.
fn undo_refiled(refiled: Refiled, revert: &mut Vec<Revert>) {
    match refiled {
        Refiled::Moved(id, state) => revert.push(Revert::from((id, state))),
        Refiled::HeldOut(out) => revert.push(Revert::Rejoin {
            emails: out.emails,
            into: out.of,
            was: out.was,
        }),
        // Reverted in reverse: held out again first, then the thread back where it was.
        Refiled::PutBack(back) => {
            revert.push(Revert::from((back.into, back.before)));
            revert.push(Revert::HoldOut {
                held: back.held,
                emails: back.emails,
                state: back.state,
            });
        }
    }
}

/// `held email N out of its thread into MAILBOX`, each.
fn log_held_out(out: &HeldOut, to: Mailbox) {
    for id in &out.emails {
        log::info!("held email {id} out of its thread into {}", log_name(to));
    }
}

/// `put email N back in its thread, in MAILBOX`, each.
fn log_put_back(back: &PutBack) {
    let place = back.to.map_or("no drawer", log_name);
    for id in &back.emails {
        log::info!("put email {id} back in its thread, in {place}");
    }
}

/// A mailbox as the log says it: Spam is `spam`, as it's called.
fn log_name(mailbox: Mailbox) -> &'static str {
    match mailbox {
        Mailbox::Junk => "spam",
        mailbox => mailbox.code(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sample;
    use crate::store::{EmailSummary, Incoming, TrashEntry};

    fn store() -> Store {
        let store = Store::open_in_memory().unwrap();
        sample::seed(&store).unwrap();
        store
    }

    fn first(store: &Store, mailbox: Mailbox, pick: impl Fn(&EmailSummary) -> bool) -> EmailId {
        store
            .emails(mailbox, 100)
            .unwrap()
            .into_iter()
            .find(|email| pick(email))
            .unwrap()
            .id
    }

    /// Where a message is (`Role::mailbox_in`: mine in Sent or Drafts, or the Trash).
    fn place(store: &Store, id: EmailId) -> Mailbox {
        store.email(id).unwrap().unwrap().mailbox
    }

    fn seen(store: &Store, id: EmailId) -> bool {
        store.email(id).unwrap().unwrap().seen
    }

    /// Where a message's thread is.
    fn thread_state(store: &Store, id: EmailId) -> ThreadState {
        store
            .thread_state(store.thread_of(id).unwrap().unwrap())
            .unwrap()
            .unwrap()
    }

    /// Each of a thread's messages: where it is, and whether it's read.
    fn states(store: &Store, thread: &[EmailSummary]) -> Vec<(Mailbox, bool)> {
        thread
            .iter()
            .map(|email| (place(store, email.id), seen(store, email.id)))
            .collect()
    }

    /// A message from `from`, `minutes` from now.
    fn incoming<'a>(from: (&str, &str), subject: &'a str, minutes: i64) -> Incoming<'a> {
        Incoming {
            mailbox: Mailbox::Inbox,
            thread: None,
            seen: false,
            from: Address::new(from.0, from.1),
            reply_to: "",
            to: "me@example.com",
            cc: "",
            subject,
            text: "Hello.",
            html: "",
            format: Default::default(),
            remote_images: 0,
            received_at: Utc::now() + chrono::Duration::minutes(minutes),
            jmap_id: None,
            bcc: "",
            message_id: None,
            references: "",
        }
    }

    /// `incoming` come in: where its sender's mail goes.
    fn come_in(store: &Store, from: (&str, &str), subject: &str, minutes: i64) -> EmailId {
        store
            .insert_incoming(&incoming(from, subject, minutes))
            .unwrap()
    }

    /// `incoming` come in to `thread`.
    fn answer(store: &Store, thread: ThreadId, from: (&str, &str), minutes: i64) -> EmailId {
        store
            .insert_incoming(&Incoming {
                thread: Some(thread),
                ..incoming(from, "Re: Hello", minutes)
            })
            .unwrap()
    }

    fn contract(store: &Store) -> EmailId {
        first(store, Mailbox::Inbox, |email| {
            email.subject == "Contract for the redesign"
        })
    }

    #[test]
    fn spam_and_blocking_ask_first_about_an_approved_sender_news_and_the_trash_about_anyone() {
        let store = store();
        let approved = contract(&store);
        let new = first(&store, Mailbox::Inbox, |email| {
            email.subject == "Partnership opportunity"
        });
        let asks = |action, id| asks_first(&store, action, id).unwrap().map(|(ask, _)| ask);
        assert_eq!(asks(MailAction::Spam, approved), Some(Ask::Spam));
        assert_eq!(asks(MailAction::Block, approved), Some(Ask::Block));
        assert_eq!(asks(MailAction::News, approved), Some(Ask::News));
        // A new sender's: straight to spam or Blocked; News asks all the same.
        assert_eq!(asks(MailAction::Spam, new), None);
        assert_eq!(asks(MailAction::Block, new), None);
        assert_eq!(asks(MailAction::News, new), Some(Ask::News));
        // The Trash, anyone's, mine too; not what's there. A draft is discarded.
        assert_eq!(asks(MailAction::Delete, approved), Some(Ask::Trash));
        assert_eq!(asks(MailAction::Delete, new), Some(Ask::Trash));
        let sent = first(&store, Mailbox::Sent, |_| true);
        assert_eq!(asks(MailAction::Delete, sent), Some(Ask::Trash));
        let draft = first(&store, Mailbox::Drafts, |_| true);
        assert_eq!(asks(MailAction::Delete, draft), Some(Ask::Discard));
        // With mail for the Trash, drafts go along: it's the Trash that's asked about.
        let both = any_asks_first(&store, MailAction::Delete, &[draft, sent]).unwrap();
        assert_eq!(both.map(|(ask, _)| ask), Some(Ask::Trash));
        let drafts = any_asks_first(&store, MailAction::Delete, &[draft]).unwrap();
        assert_eq!(drafts.map(|(ask, _)| ask), Some(Ask::Discard));
        let (ask, sender) = asks_first(&store, MailAction::Delete, new)
            .unwrap()
            .unwrap();
        assert_eq!(
            ask.what(new, &sender),
            format!("moving email {new} to trash")
        );
        apply(&store, MailAction::Delete, new).unwrap().unwrap();
        assert_eq!(asks(MailAction::Delete, new), None);
        // The rest never ask.
        for action in [
            MailAction::Archive,
            MailAction::GetBackTo,
            MailAction::SortThrough,
            MailAction::ApproveSender,
        ] {
            assert_eq!(asks(action, approved), None, "{action:?}");
        }
        // In Spam already: no question (it does nothing there).
        apply(&store, MailAction::Spam, approved).unwrap();
        assert_eq!(asks(MailAction::Spam, approved), None);
        // Mine: nothing to ask, nobody to block.
        let mine = first(&store, Mailbox::Sent, |_| true);
        assert_eq!(asks(MailAction::Block, mine), None);
        let (ask, sender) = asks_first(&store, MailAction::Block, approved)
            .unwrap()
            .unwrap();
        assert_eq!(
            ask.what(approved, &sender),
            format!("blocking sender {}", sender.email)
        );
    }

    #[test]
    fn archive_and_undo() {
        let store = store();
        let id = first(&store, Mailbox::Inbox, |email| {
            !email.seen && store.thread(email.id).unwrap().len() == 1
        });
        let done = apply(&store, MailAction::Archive, id).unwrap().unwrap();
        assert!(done.moved());
        assert_eq!(
            (place(&store, id), seen(&store, id)),
            (Mailbox::Archive, true)
        );
        assert_eq!(
            store.pending_changes(id).unwrap(),
            ["mailbox=archive", "seen=1"]
        );
        revert(&store, &done).unwrap();
        assert_eq!(
            (place(&store, id), seen(&store, id)),
            (Mailbox::Inbox, false)
        );
        // In the archive, archiving does nothing (it doesn't go back to the inbox): s takes it
        // out.
        apply(&store, MailAction::Archive, id).unwrap().unwrap();
        assert!(apply(&store, MailAction::Archive, id).unwrap().is_none());
        assert_eq!(place(&store, id), Mailbox::Archive);
        apply(&store, MailAction::SortThrough, id).unwrap().unwrap();
        assert_eq!(place(&store, id), Mailbox::Inbox);
    }

    #[test]
    fn a_thread_is_in_one_place_and_archived_whole_from_any_of_its_messages() {
        let store = store();
        let contract = contract(&store);
        let thread = store.thread(contract).unwrap();
        // The proposal, my reply, the contract: in Sort through, all of it but mine (in Sent).
        let places: Vec<Mailbox> = thread.iter().map(|email| email.mailbox).collect();
        assert_eq!(places, [Mailbox::Inbox, Mailbox::Sent, Mailbox::Inbox]);
        let before = states(&store, &thread);
        let mine = thread[1].id;
        let done = apply(&store, MailAction::Archive, mine).unwrap().unwrap();
        assert_eq!((done.email_id, done.to), (mine, Some(Mailbox::Archive)));
        assert_eq!(
            states(&store, &thread),
            [
                (Mailbox::Archive, true),
                (Mailbox::Sent, true),
                (Mailbox::Archive, true)
            ]
        );
        assert_eq!(
            thread_state(&store, mine),
            ThreadState::at(Mailbox::Archive)
        );
        // Mine stays in Sent: nothing for the server to move.
        assert!(
            !store
                .pending_changes(mine)
                .unwrap()
                .iter()
                .any(|change| change.starts_with("mailbox="))
        );
        // All of it archived: again, from any of its messages, it does nothing.
        for email in &thread {
            assert!(
                apply(&store, MailAction::Archive, email.id)
                    .unwrap()
                    .is_none()
            );
        }
        revert(&store, &done).unwrap();
        assert_eq!(states(&store, &thread), before);
        assert_eq!(thread_state(&store, mine), ThreadState::at(Mailbox::Inbox));
    }

    #[test]
    fn d_and_s_move_a_thread_whole_to_get_back_to_and_back_to_sort_through() {
        let store = store();
        let contract = contract(&store);
        let thread = store.thread(contract).unwrap();
        let (proposal, mine) = (thread[0].id, thread[1].id);
        let before = states(&store, &thread);
        let later = apply(&store, MailAction::GetBackTo, contract)
            .unwrap()
            .unwrap();
        assert_eq!(later.to, Some(Mailbox::Later));
        assert_eq!(later.label, "Moved to Get back to");
        assert_eq!(later.email_id, contract);
        // The contract unread as it was, the proposal with it; mine stays in Sent.
        assert_eq!(
            (place(&store, contract), seen(&store, contract)),
            (Mailbox::Later, false)
        );
        assert_eq!(place(&store, proposal), Mailbox::Later);
        assert_eq!(place(&store, mine), Mailbox::Sent);
        assert_eq!(
            store.pending_changes(contract).unwrap().last().unwrap(),
            "mailbox=later"
        );
        // All of it there: nothing more to move.
        assert!(
            apply(&store, MailAction::GetBackTo, contract)
                .unwrap()
                .is_none()
        );
        // Archiving takes it from there.
        let archived = apply(&store, MailAction::Archive, proposal)
            .unwrap()
            .unwrap();
        assert_eq!(place(&store, contract), Mailbox::Archive);
        assert_eq!(place(&store, proposal), Mailbox::Archive);
        revert(&store, &archived).unwrap();
        // s puts it back in the inbox, to sort through, from any of its messages.
        let sorted = apply(&store, MailAction::SortThrough, mine)
            .unwrap()
            .unwrap();
        assert_eq!(sorted.to, Some(Mailbox::Inbox));
        assert_eq!(sorted.label, "Moved to Sort through");
        assert_eq!(place(&store, contract), Mailbox::Inbox);
        assert!(!seen(&store, contract));
        assert_eq!(place(&store, proposal), Mailbox::Inbox);
        assert_eq!(place(&store, mine), Mailbox::Sent);
        revert(&store, &sorted).unwrap();
        revert(&store, &later).unwrap();
        assert_eq!(states(&store, &thread), before);
        // A draft isn't moved.
        let draft = first(&store, Mailbox::Drafts, |_| true);
        assert!(
            apply(&store, MailAction::GetBackTo, draft)
                .unwrap()
                .is_none()
        );
        // What's in the Trash goes where it's sent, out of it.
        let trashed = first(&store, Mailbox::Trash, |email| !email.is_outgoing());
        for (action, to) in [
            (MailAction::SortThrough, Mailbox::Inbox),
            (MailAction::GetBackTo, Mailbox::Later),
            (MailAction::Archive, Mailbox::Archive),
        ] {
            let done = apply(&store, action, trashed).unwrap().unwrap();
            assert_eq!((done.email_id, done.to), (trashed, Some(to)), "{action:?}");
            assert_eq!(place(&store, trashed), to, "{action:?}");
            assert_eq!(
                store.pending_changes(trashed).unwrap().last().unwrap(),
                &format!("mailbox={}", to.code()),
                "{action:?}"
            );
            revert(&store, &done).unwrap();
            assert_eq!(place(&store, trashed), Mailbox::Trash, "{action:?}");
        }
    }

    #[test]
    fn delete_takes_the_whole_thread_to_the_trash_mine_too_and_s_takes_it_out() {
        let store = store();
        let contract = contract(&store);
        let thread = store.thread(contract).unwrap();
        let mine = thread[1].id;
        let before = states(&store, &thread);
        let sent_before = store.count(Mailbox::Sent).unwrap();
        let deleted = apply(&store, MailAction::Delete, contract)
            .unwrap()
            .unwrap();
        assert_eq!(deleted.to, Some(Mailbox::Trash));
        assert!(
            states(&store, &thread)
                .iter()
                .all(|(mailbox, _)| *mailbox == Mailbox::Trash)
        );
        // Out of Sent until it's put back; the server hears of mine too.
        assert_eq!(store.count(Mailbox::Sent).unwrap(), sent_before - 1);
        assert_eq!(
            store.pending_changes(mine).unwrap().last().unwrap(),
            "mailbox=trash"
        );
        // s, from mine: the thread to Sort through, mine in Sent again.
        let out = apply(&store, MailAction::SortThrough, mine)
            .unwrap()
            .unwrap();
        assert_eq!(
            (out.to, out.label.as_ref()),
            (Some(Mailbox::Inbox), "Moved to Sort through")
        );
        assert_eq!(states(&store, &thread), before);
        assert_eq!(
            store.pending_changes(mine).unwrap().last().unwrap(),
            "mailbox=sent"
        );
        // The Trash emptied, it'd all go: undone, it's back.
        revert(&store, &out).unwrap();
        revert(&store, &deleted).unwrap();
        assert_eq!(states(&store, &thread), before);
    }

    #[test]
    fn a_thread_of_only_mine_is_in_no_drawer_and_can_be_put_in_one() {
        let store = store();
        let mine = first(&store, Mailbox::Sent, |email| {
            store.thread(email.id).unwrap().len() == 1
        });
        assert_eq!(thread_state(&store, mine).mailbox, None);
        // d: waiting on an answer, in Get back to, and still in Sent.
        let later = apply(&store, MailAction::GetBackTo, mine).unwrap().unwrap();
        assert_eq!(later.to, Some(Mailbox::Later));
        assert_eq!(thread_state(&store, mine), ThreadState::at(Mailbox::Later));
        assert_eq!(place(&store, mine), Mailbox::Sent);
        let listed = |mailbox| {
            store
                .emails(mailbox, 100)
                .unwrap()
                .iter()
                .any(|email| email.id == mine)
        };
        assert!(
            !listed(Mailbox::Later),
            "a list of messages has mine in Sent"
        );
        assert!(listed(Mailbox::Sent));
        // Deleted and put back: where it was, in Get back to.
        apply(&store, MailAction::Delete, mine).unwrap().unwrap();
        assert!(!listed(Mailbox::Sent));
        let back = apply(&store, MailAction::SortThrough, mine)
            .unwrap()
            .unwrap();
        assert_eq!(back.label, "Put back in Get back to");
        assert_eq!(back.to, Some(Mailbox::Later));
        assert_eq!(thread_state(&store, mine), ThreadState::at(Mailbox::Later));
        assert!(listed(Mailbox::Sent));
        // a: archived.
        apply(&store, MailAction::Archive, mine).unwrap().unwrap();
        assert_eq!(
            thread_state(&store, mine),
            ThreadState::at(Mailbox::Archive)
        );
        // Nobody to block nor mark as spam.
        assert!(apply(&store, MailAction::Spam, mine).unwrap().is_none());
        assert!(apply(&store, MailAction::Block, mine).unwrap().is_none());
    }

    #[test]
    fn a_s_and_d_sort_news_into_news_s_drawers_and_mail_into_the_inbox_s() {
        let store = store();
        let id = first(&store, Mailbox::News, |_| true);
        let before = (thread_state(&store, id), seen(&store, id));
        assert!(!before.1, "unread");
        // In the latest news, s does nothing; d puts it in Read later, as it was.
        assert!(
            apply(&store, MailAction::SortThrough, id)
                .unwrap()
                .is_none()
        );
        let later = apply(&store, MailAction::GetBackTo, id).unwrap().unwrap();
        assert_eq!(
            (later.to, later.label.as_ref()),
            (Some(Mailbox::ReadLater), "Moved to Read later")
        );
        assert!(later.moved());
        assert_eq!(place(&store, id), Mailbox::ReadLater);
        assert!(!seen(&store, id));
        assert!(apply(&store, MailAction::GetBackTo, id).unwrap().is_none());
        // a: News's archive, read; s: back in the latest news.
        let archived = apply(&store, MailAction::Archive, id).unwrap().unwrap();
        assert_eq!(archived.to, Some(Mailbox::NewsArchive));
        assert_eq!(place(&store, id), Mailbox::NewsArchive);
        assert!(seen(&store, id));
        assert!(apply(&store, MailAction::Archive, id).unwrap().is_none());
        let latest = apply(&store, MailAction::SortThrough, id).unwrap().unwrap();
        assert_eq!(
            (latest.to, latest.label.as_ref()),
            (Some(Mailbox::News), "Moved to Latest news")
        );
        assert_eq!(
            store.pending_changes(id).unwrap(),
            ["seen=1", "mailbox=news"]
        );
        for done in [&latest, &archived, &later] {
            revert(&store, done).unwrap();
        }
        assert_eq!((thread_state(&store, id), seen(&store, id)), before);
        // Deleted from News, they sort it back into News's drawers from the Trash.
        let deleted = apply(&store, MailAction::Delete, id).unwrap().unwrap();
        let back = apply(&store, MailAction::SortThrough, id).unwrap().unwrap();
        assert_eq!(back.to, Some(Mailbox::News));
        revert(&store, &back).unwrap();
        let later = apply(&store, MailAction::GetBackTo, id).unwrap().unwrap();
        assert_eq!(later.to, Some(Mailbox::ReadLater));
        revert(&store, &later).unwrap();
        revert(&store, &deleted).unwrap();
        // From the Inbox's, the Inbox's: Get back to, the archive, and from the Trash, Sort
        // through.
        let inbox = first(&store, Mailbox::Inbox, |_| true);
        let moved = apply(&store, MailAction::GetBackTo, inbox)
            .unwrap()
            .unwrap();
        assert_eq!(moved.to, Some(Mailbox::Later));
        let archived = apply(&store, MailAction::Archive, inbox).unwrap().unwrap();
        assert_eq!(archived.to, Some(Mailbox::Archive));
        apply(&store, MailAction::Delete, inbox).unwrap().unwrap();
        let back = apply(&store, MailAction::SortThrough, inbox)
            .unwrap()
            .unwrap();
        assert_eq!(back.to, Some(Mailbox::Inbox));
    }

    #[test]
    fn shift_n_on_news_takes_its_sender_out_of_the_news_and_blocking_keeps_read_later() {
        let store = store();
        let id = first(&store, Mailbox::News, |_| true);
        let address = store.email(id).unwrap().unwrap().from.email;
        let in_news = |store: &Store| store.sender(&address).unwrap().unwrap().news;
        assert!(in_news(&store));
        // Asked, as moving them in is: out of the news, its thread in the latest news to Sort
        // through.
        let (ask, sender) = asks_first(&store, MailAction::News, id).unwrap().unwrap();
        assert_eq!(ask, Ask::OutOfNews);
        assert_eq!(
            ask.what(id, &sender),
            format!("moving sender {address} to inbox")
        );
        let out = apply(&store, MailAction::OutOfNews, id).unwrap().unwrap();
        assert_eq!(out.label, format!("{address} goes to the Inbox now"));
        assert_eq!(out.to, Some(Mailbox::Inbox));
        assert_eq!(place(&store, id), Mailbox::Inbox);
        assert!(!in_news(&store));
        revert(&store, &out).unwrap();
        assert_eq!(place(&store, id), Mailbox::News);
        assert!(in_news(&store));
        // In Read later, it stays there, its sender out of the news all the same.
        let later = apply(&store, MailAction::GetBackTo, id).unwrap().unwrap();
        let out = apply(&store, MailAction::OutOfNews, id).unwrap().unwrap();
        assert_eq!(out.to, None);
        assert_eq!(place(&store, id), Mailbox::ReadLater);
        assert!(!in_news(&store));
        revert(&store, &out).unwrap();
        assert!(in_news(&store));
        // Blocked, it's in Blocked, out of the news, and back in Read later as they're let in.
        let blocked = apply(&store, MailAction::Block, id).unwrap().unwrap();
        assert_eq!(place(&store, id), Mailbox::Blocked);
        assert_eq!(
            thread_state(&store, id).blocked_from,
            Some(Mailbox::ReadLater)
        );
        assert!(!in_news(&store));
        let approved = apply(&store, MailAction::ApproveSender, id)
            .unwrap()
            .unwrap();
        assert_eq!(approved.to, Some(Mailbox::ReadLater));
        revert(&store, &approved).unwrap();
        revert(&store, &blocked).unwrap();
        revert(&store, &later).unwrap();
        assert_eq!(place(&store, id), Mailbox::News);
        assert!(in_news(&store));
    }

    #[test]
    fn spam_and_out_of_it() {
        let store = store();
        let id = first(&store, Mailbox::Junk, |_| true);
        // In Spam, x does nothing; s takes it out, to the inbox.
        assert!(apply(&store, MailAction::Spam, id).unwrap().is_none());
        assert_eq!(place(&store, id), Mailbox::Junk);
        let out = apply(&store, MailAction::SortThrough, id).unwrap().unwrap();
        assert_eq!(out.to, Some(Mailbox::Inbox));
        assert_eq!(place(&store, id), Mailbox::Inbox);
        apply(&store, MailAction::Spam, id).unwrap().unwrap();
        assert_eq!(place(&store, id), Mailbox::Junk);
        assert_eq!(
            store.pending_changes(id).unwrap().last().unwrap(),
            "mailbox=junk"
        );
        // From the Trash too, but not mine.
        let trashed = first(&store, Mailbox::Trash, |email| !email.is_outgoing());
        apply(&store, MailAction::Spam, trashed).unwrap().unwrap();
        assert_eq!(place(&store, trashed), Mailbox::Junk);
        let draft = first(&store, Mailbox::Drafts, |_| true);
        let discarded = first(&store, Mailbox::Trash, |email| email.is_outgoing());
        for mine in [draft, discarded] {
            assert!(apply(&store, MailAction::Spam, mine).unwrap().is_none());
        }
    }

    #[test]
    fn news_moves_a_senders_threads_and_undo_moves_them_back() {
        let store = store();
        let maria = |store: &Store, mailbox| {
            store
                .emails(mailbox, 100)
                .unwrap()
                .iter()
                .filter(|email| email.from.email == "maria@acme-design.com")
                .count()
        };
        let in_inbox = maria(&store, Mailbox::Inbox);
        assert!(
            in_inbox >= 2,
            "the proposal and the contract, in one thread"
        );
        let id = contract(&store);
        let done = apply(&store, MailAction::News, id).unwrap().unwrap();
        assert_eq!(done.to, Some(Mailbox::News));
        assert_eq!(maria(&store, Mailbox::Inbox), 0);
        assert_eq!(place(&store, id), Mailbox::News);

        revert(&store, &done).unwrap();
        assert_eq!(place(&store, id), Mailbox::Inbox);
        assert_eq!(maria(&store, Mailbox::Inbox), in_inbox);
        let sender = store.sender("maria@acme-design.com").unwrap().unwrap();
        assert!(!sender.news);
    }

    #[test]
    fn a_thread_that_isnt_all_theirs_stays_where_it_is_when_a_sender_moves() {
        let store = store();
        // The roadmap: Sarah's, and mine in it: hers. Make it someone else's too.
        let roadmap = first(&store, Mailbox::Archive, |email| {
            email.subject == "Roadmap for 2027"
        });
        let thread = store.thread(roadmap).unwrap();
        assert!(thread.iter().any(|email| email.is_outgoing()));
        let sarah = "sarah@millerlabs.io";
        let theirs = |store: &Store| {
            store
                .emails(Mailbox::Archive, 300)
                .unwrap()
                .iter()
                .any(|email| email.id == roadmap)
        };
        // Blocked from her Q4 numbers in the inbox: the roadmap, in the archive, goes to Blocked
        // with her, and back to the archive as she's let in (⌘Z, here).
        let q4 = first(&store, Mailbox::Inbox, |email| {
            email.subject == "Q4 numbers"
        });
        let blocked = apply(&store, MailAction::Block, q4).unwrap().unwrap();
        assert!(!theirs(&store));
        assert_eq!(place(&store, roadmap), Mailbox::Blocked);
        // q on mine in it (its row's message) lets her in: back to the archive.
        let mine = thread.iter().find(|email| email.is_outgoing()).unwrap().id;
        let approved = apply(&store, MailAction::ApproveSender, mine)
            .unwrap()
            .unwrap();
        assert_eq!(approved.to, Some(Mailbox::Archive));
        assert!(theirs(&store));
        revert(&store, &approved).unwrap();
        assert!(!theirs(&store));
        revert(&store, &blocked).unwrap();
        assert!(theirs(&store));
        // In the inbox, all of it hers: it goes to Blocked with her.
        apply(&store, MailAction::SortThrough, roadmap)
            .unwrap()
            .unwrap();
        let blocked = apply(&store, MailAction::Block, q4).unwrap().unwrap();
        assert_eq!(place(&store, roadmap), Mailbox::Blocked);
        revert(&store, &blocked).unwrap();
        assert_eq!(place(&store, roadmap), Mailbox::Inbox);
        // Someone else's mail in it too: nobody's to move. Hers are held out of it into Blocked,
        // the thread staying where it is, mine in it; ⌘Z puts them back.
        let other = store
            .insert_incoming(&crate::store::Incoming {
                mailbox: Mailbox::Inbox,
                thread: Some(thread[0].thread_id),
                seen: false,
                from: crate::address::Address::new("Tom", "tom@millerlabs.io"),
                reply_to: "",
                to: "Me <me@example.com>",
                cc: "",
                subject: "Re: Roadmap for 2027",
                text: "Me too.",
                html: "",
                format: Default::default(),
                remote_images: 0,
                received_at: chrono::Utc::now(),
                jmap_id: None,
                bcc: "",
                message_id: None,
                references: "",
            })
            .unwrap();
        let roadmap_thread = thread[0].thread_id;
        assert_eq!(store.thread_of(other).unwrap(), Some(roadmap_thread));
        let blocked = apply(&store, MailAction::Block, q4).unwrap().unwrap();
        assert!(store.sender(sarah).unwrap().unwrap().blocked);
        assert_eq!(place(&store, other), Mailbox::Inbox);
        let hers: Vec<EmailId> = thread
            .iter()
            .filter(|email| !email.is_outgoing())
            .map(|email| email.id)
            .collect();
        assert_eq!(hers.len(), 2);
        let held = store.email(roadmap).unwrap().unwrap();
        assert_eq!(held.held_out_of, Some(roadmap_thread));
        assert_eq!(held.mailbox, Mailbox::Blocked);
        assert_eq!(
            store.thread(roadmap).unwrap().len(),
            2,
            "hers, together, out of it"
        );
        let mine = thread.iter().find(|email| email.is_outgoing()).unwrap();
        assert_eq!(store.thread_of(mine.id).unwrap(), Some(roadmap_thread));
        assert_eq!(
            store.pending_changes(roadmap).unwrap().last().unwrap(),
            "mailbox=blocked"
        );
        revert(&store, &blocked).unwrap();
        for &id in &hers {
            assert_eq!(store.thread_of(id).unwrap(), Some(roadmap_thread));
            assert_eq!(place(&store, id), Mailbox::Inbox);
        }
        assert_eq!(store.thread(other).unwrap().len(), 4);
        // Blocked again, q on hers in Blocked lets her in: back in the thread; ⌘Z, out again.
        apply(&store, MailAction::Block, q4).unwrap().unwrap();
        let stopped = apply(&store, MailAction::ApproveSender, roadmap)
            .unwrap()
            .unwrap();
        assert_eq!(
            (stopped.thread_id, stopped.to),
            (roadmap_thread, Some(Mailbox::Inbox))
        );
        for &id in &hers {
            assert_eq!(store.thread_of(id).unwrap(), Some(roadmap_thread));
        }
        revert(&store, &stopped).unwrap();
        assert_eq!(place(&store, roadmap), Mailbox::Blocked);
        assert_eq!(store.thread(roadmap).unwrap().len(), 2);
        assert!(store.sender(sarah).unwrap().unwrap().blocked);
    }

    #[test]
    fn s_puts_a_message_held_out_back_in_its_thread_and_x_holds_it_out_again() {
        let store = store();
        let contract = contract(&store);
        let thread = store.thread_of(contract).unwrap().unwrap();
        // The lookalike's invoice, written in Maria's thread, is held out of it in Spam.
        let invoice = first(&store, Mailbox::Junk, |email| {
            email.subject == "Invoice overdue - action required"
        });
        let held = store.email(invoice).unwrap().unwrap();
        assert_eq!(held.held_out_of, Some(thread));
        // The thread archived meanwhile: s puts it back in it, which comes to Sort through.
        apply(&store, MailAction::Archive, contract)
            .unwrap()
            .unwrap();
        let back = apply(&store, MailAction::SortThrough, invoice)
            .unwrap()
            .unwrap();
        assert_eq!(
            (back.thread_id, back.to, back.held_out),
            (thread, Some(Mailbox::Inbox), false)
        );
        assert_eq!(store.thread_of(invoice).unwrap(), Some(thread));
        assert_eq!(store.thread_state(held.thread_id).unwrap(), None);
        assert_eq!(
            [place(&store, invoice), place(&store, contract)],
            [Mailbox::Inbox, Mailbox::Inbox]
        );
        assert_eq!(
            store.pending_changes(invoice).unwrap().last().unwrap(),
            "mailbox=inbox"
        );
        // ⌘Z: held out again, on the thread it was on, the thread archived again.
        revert(&store, &back).unwrap();
        assert_eq!(store.thread_of(invoice).unwrap(), Some(held.thread_id));
        let again = store.email(invoice).unwrap().unwrap();
        assert_eq!(
            (again.mailbox, again.held_out_of),
            (Mailbox::Junk, Some(thread))
        );
        assert_eq!(place(&store, contract), Mailbox::Archive);
        // Back in it, x holds it out into Spam again, the thread staying where it is.
        apply(&store, MailAction::SortThrough, invoice)
            .unwrap()
            .unwrap();
        let spam = apply(&store, MailAction::Spam, invoice).unwrap().unwrap();
        assert_eq!((spam.to, spam.held_out), (Some(Mailbox::Junk), true));
        assert_ne!(spam.thread_id, thread);
        assert_eq!(place(&store, invoice), Mailbox::Junk);
        assert_eq!(place(&store, contract), Mailbox::Inbox);
        assert_eq!(store.thread(contract).unwrap().len(), 3);
        // ⌘Z: back in it.
        revert(&store, &spam).unwrap();
        assert_eq!(store.thread_of(invoice).unwrap(), Some(thread));
        assert_eq!(store.thread(contract).unwrap().len(), 4);
        // Held out, and in the Trash on its own (another app put it there: t in Spam deletes for
        // good), s puts it back.
        let spam = apply(&store, MailAction::Spam, invoice).unwrap().unwrap();
        store
            .set_thread_state(spam.thread_id, ThreadState::at(Mailbox::Trash))
            .unwrap();
        assert_eq!(place(&store, invoice), Mailbox::Trash);
        assert_eq!(place(&store, contract), Mailbox::Inbox);
        apply(&store, MailAction::SortThrough, invoice)
            .unwrap()
            .unwrap();
        assert_eq!(store.thread_of(invoice).unwrap(), Some(thread));
        assert_ne!(spam.thread_id, thread);
    }

    #[test]
    fn q_in_spam_is_not_spam_its_sender_as_they_were() {
        let store = store();
        let prize = first(&store, Mailbox::Junk, |email| {
            email.subject == "You have won €1,000,000"
        });
        let sender = |store: &Store| store.sender_of(prize).unwrap().unwrap();
        assert!(!sender(&store).approved);
        // Come in as spam: out to Sort through, a new sender still.
        let out = apply(&store, MailAction::ApproveSender, prize)
            .unwrap()
            .unwrap();
        assert_eq!(
            (out.label.as_ref(), out.to),
            ("Not spam", Some(Mailbox::Inbox))
        );
        assert_eq!(place(&store, prize), Mailbox::Inbox);
        assert!(!sender(&store).approved);
        assert_eq!(
            store.pending_changes(prize).unwrap().last().unwrap(),
            "mailbox=inbox"
        );
        // The page stays with it, there and back.
        assert!(out.followed);
        // ⌘Z: back in Spam.
        assert!(revert(&store, &out).unwrap().followed);
        assert_eq!(thread_state(&store, prize), ThreadState::at(Mailbox::Junk));
        // Approved already (x on their mail since), q takes it out the same, and they stay
        // approved; out of Spam, q has nothing more to do.
        store
            .set_sender_approved(sender(&store).contact_id, true)
            .unwrap();
        let out = apply(&store, MailAction::ApproveSender, prize)
            .unwrap()
            .unwrap();
        assert_eq!(
            (out.to, place(&store, prize)),
            (Some(Mailbox::Inbox), Mailbox::Inbox)
        );
        assert!(sender(&store).approved);
        assert!(
            apply(&store, MailAction::ApproveSender, prize)
                .unwrap()
                .is_none()
        );
        // A newsletter's sender's, come in as spam: out to the latest news, where theirs goes.
        revert(&store, &out).unwrap();
        store
            .set_sender_flags(sender(&store).contact_id, false, true, false)
            .unwrap();
        let out = apply(&store, MailAction::ApproveSender, prize)
            .unwrap()
            .unwrap();
        assert_eq!(
            (out.to, place(&store, prize)),
            (Some(Mailbox::News), Mailbox::News)
        );
        assert!(!sender(&store).approved);
    }

    #[test]
    fn a_new_sender_s_mail_marked_spam_makes_them_a_spammer_till_it_s_not_spam() {
        let store = store();
        let status = |store: &Store, id: EmailId| {
            let sender = store.sender_of(id).unwrap().unwrap();
            store.contact(sender.contact_id).unwrap().unwrap().status()
        };
        // Come in as spam from a new sender: a spammer, in Spammers rather than New senders.
        let prize = first(&store, Mailbox::Junk, |email| {
            email.subject == "You have won €1,000,000"
        });
        assert_eq!(status(&store, prize), ContactStatus::Spammer);
        // Not spam (`q`, or `s` out to Sort through): a new sender again. ⌘Z: a spammer.
        for action in [MailAction::ApproveSender, MailAction::SortThrough] {
            let out = apply(&store, action, prize).unwrap().unwrap();
            assert_eq!(place(&store, prize), Mailbox::Inbox);
            assert_eq!(status(&store, prize), ContactStatus::New, "{action:?}");
            revert(&store, &out).unwrap();
            assert_eq!(status(&store, prize), ContactStatus::Spammer, "{action:?}");
        }
        // Blocked, they're blocked, and no spammer once let in.
        let out = apply(&store, MailAction::Block, prize).unwrap().unwrap();
        assert_eq!(status(&store, prize), ContactStatus::Blocked);
        revert(&store, &out).unwrap();
        assert_eq!(status(&store, prize), ContactStatus::Spammer);
        // A new sender's mail in Sort through marked spam (`x`): a spammer; ⌘Z, new again.
        let new_sender = |email: &EmailSummary| {
            (store.sender_of(email.id).unwrap())
                .is_some_and(|sender| !sender.approved && !sender.blocked && !sender.spam)
        };
        let hello = first(&store, Mailbox::Inbox, new_sender);
        let out = apply(&store, MailAction::Spam, hello).unwrap().unwrap();
        assert_eq!(status(&store, hello), ContactStatus::Spammer);
        revert(&store, &out).unwrap();
        assert_eq!(status(&store, hello), ContactStatus::New);
        // An approved sender's stays approved.
        let approved = |email: &EmailSummary| {
            (store.sender_of(email.id).unwrap()).is_some_and(|sender| sender.approved)
        };
        let known = first(&store, Mailbox::Inbox, approved);
        apply(&store, MailAction::Spam, known).unwrap().unwrap();
        assert_eq!(status(&store, known), ContactStatus::Known);
        // Approved, or made a new sender again in Contacts: no spammer; ⌘Z, one again.
        let spammer = store.sender_of(prize).unwrap().unwrap().contact_id;
        for to in [ContactStatus::Known, ContactStatus::New] {
            let moved = move_contact(&store, spammer, to).unwrap().unwrap();
            assert_eq!(status(&store, prize), to);
            move_back(&store, &moved).unwrap();
            assert_eq!(status(&store, prize), ContactStatus::Spammer);
        }
        // Nothing moves a contact to Spammers but their mail.
        assert!(
            move_contact(&store, spammer, ContactStatus::Spammer)
                .unwrap()
                .is_none()
        );
        let new_contact = store.sender_of(hello).unwrap().unwrap().contact_id;
        assert!(
            move_contact(&store, new_contact, ContactStatus::Spammer)
                .unwrap()
                .is_none()
        );
    }

    #[test]
    fn x_on_a_new_sender_s_mail_takes_the_rest_of_theirs_in_sort_through_to_spam() {
        let store = store();
        let from_prince = |subject: &str, minutes: i64| {
            come_in(
                &store,
                ("Prince", "prince@crypto.example"),
                subject,
                minutes,
            )
        };
        let offer = from_prince("Royal offer", 0);
        let reminder = from_prince("Royal reminder", 1);
        let status = |store: &Store| {
            let sender = store.sender_of(offer).unwrap().unwrap();
            store.contact(sender.contact_id).unwrap().unwrap().status()
        };
        // `x` on one: a spammer, and the other goes to Spam with it. ⌘Z: both back, new again.
        let done = apply(&store, MailAction::Spam, offer).unwrap().unwrap();
        assert_eq!(status(&store), ContactStatus::Spammer);
        assert_eq!(place(&store, offer), Mailbox::Junk);
        assert_eq!(place(&store, reminder), Mailbox::Junk);
        revert(&store, &done).unwrap();
        assert_eq!(status(&store), ContactStatus::New);
        assert_eq!(place(&store, offer), Mailbox::Inbox);
        assert_eq!(place(&store, reminder), Mailbox::Inbox);
        assert_eq!(
            store.pending_changes(reminder).unwrap().last().unwrap(),
            "mailbox=inbox"
        );
        // Both marked, `x`: the first takes the other along, which has nothing left to do.
        let both = apply_all(&store, MailAction::Spam, &[offer, reminder]).unwrap();
        assert!(matches!(
            both[..],
            [(_, Outcome::Done(_)), (_, Outcome::Along)]
        ));
        assert_eq!(place(&store, reminder), Mailbox::Junk);
        // Their next comes in to Spam. Not spam (`q`) on it: Sort through, and no spammer, so
        // the one after stays there.
        let again = from_prince("Royal again", 2);
        assert_eq!(place(&store, again), Mailbox::Junk);
        apply(&store, MailAction::ApproveSender, again)
            .unwrap()
            .unwrap();
        assert_eq!(place(&store, again), Mailbox::Inbox);
        assert_eq!(status(&store), ContactStatus::New);
        assert_eq!(place(&store, from_prince("Royal later", 3)), Mailbox::Inbox);
    }

    #[test]
    fn q_on_my_reply_in_a_new_sender_s_thread_approves_them() {
        let store = store();
        // A new sender's message in Sort through, and my reply to it: the newest, the row's once
        // the thread's read.
        let theirs = first(&store, Mailbox::Inbox, |email| !email.sender_approved);
        let thread = store.thread_of(theirs).unwrap().unwrap();
        let mine = store
            .insert_incoming(&crate::store::Incoming {
                mailbox: Mailbox::Sent,
                thread: Some(thread),
                seen: true,
                from: crate::address::Address::new("Me", "me@example.com"),
                reply_to: "",
                to: "",
                cc: "",
                subject: "Re: hello",
                text: "Thanks.",
                html: "",
                format: Default::default(),
                remote_images: 0,
                received_at: chrono::Utc::now(),
                jmap_id: None,
                bcc: "",
                message_id: None,
                references: "",
            })
            .unwrap();
        let sender = |store: &Store| store.sender_of(theirs).unwrap().unwrap();
        assert!(!sender(&store).approved);
        let done = apply(&store, MailAction::ApproveSender, mine)
            .unwrap()
            .unwrap();
        assert!(sender(&store).approved);
        assert_eq!(done.label, format!("Approved {}", sender(&store).address));
        revert(&store, &done).unwrap();
        assert!(!sender(&store).approved);
        // Only mine in a thread: no one to approve.
        let sent = first(&store, Mailbox::Sent, |email| email.thread_size == 1);
        assert!(
            apply(&store, MailAction::ApproveSender, sent)
                .unwrap()
                .is_none()
        );
    }

    #[test]
    fn q_in_spam_takes_a_thread_back_to_the_drawer_it_was_moved_there_from() {
        let store = store();
        // Archived, Get back to, Read later, Sort through: back there; from the Trash, where new
        // mail from its sender goes.
        let archived = first(&store, Mailbox::Archive, |email| !email.is_outgoing());
        let later = first(&store, Mailbox::Later, |email| !email.is_outgoing());
        let read_later = first(&store, Mailbox::ReadLater, |email| !email.is_outgoing());
        let inbox = contract(&store);
        let trashed = first(&store, Mailbox::Trash, |email| !email.is_outgoing());
        for (id, back) in [
            (archived, Mailbox::Archive),
            (later, Mailbox::Later),
            (read_later, Mailbox::ReadLater),
            (inbox, Mailbox::Inbox),
            (trashed, Mailbox::Inbox),
        ] {
            let seen_before = seen(&store, id);
            let spam = apply(&store, MailAction::Spam, id).unwrap().unwrap();
            let state = thread_state(&store, id);
            assert_eq!(state.mailbox, Some(Mailbox::Junk), "{back:?}");
            assert_eq!(
                state.spam_from,
                (back != Mailbox::Inbox || id == inbox).then_some(back)
            );
            let out = apply(&store, MailAction::ApproveSender, id)
                .unwrap()
                .unwrap();
            assert_eq!((out.to, place(&store, id)), (Some(back), back));
            assert_eq!(thread_state(&store, id), ThreadState::at(back));
            assert_eq!(seen(&store, id), seen_before, "read or not as it was");
            // ⌘Z: in Spam again, remembering where it was; and again out to there.
            revert(&store, &out).unwrap();
            assert_eq!(thread_state(&store, id), state);
            let again = apply(&store, MailAction::ApproveSender, id)
                .unwrap()
                .unwrap();
            assert_eq!(again.to, Some(back));
            revert(&store, &again).unwrap();
            revert(&store, &spam).unwrap();
            assert_ne!(place(&store, id), Mailbox::Junk);
        }
        // s takes it to Sort through, wherever it was.
        apply(&store, MailAction::Spam, archived).unwrap().unwrap();
        let out = apply(&store, MailAction::SortThrough, archived)
            .unwrap()
            .unwrap();
        assert_eq!(out.to, Some(Mailbox::Inbox));
        assert_eq!(
            thread_state(&store, archived),
            ThreadState::at(Mailbox::Inbox)
        );
    }

    #[test]
    fn q_puts_a_message_x_held_out_back_in_its_thread_which_stays_where_it_is() {
        for (thread_at, after_s) in [
            (MailAction::Archive, Mailbox::Inbox),
            (MailAction::GetBackTo, Mailbox::Later),
            (MailAction::SortThrough, Mailbox::Inbox),
        ] {
            let store = Store::open_in_memory().unwrap();
            let mut actions = Actions::default();
            let his = conversation(&store, &[JANA, IVAN])[1];
            let thread = store.thread_of(his).unwrap().unwrap();
            apply(&store, thread_at, his).unwrap();
            let at = thread_state(&store, his);
            let spam = |actions: &mut Actions| {
                let done = actions.perform(&store, MailAction::Spam, his).unwrap();
                assert!(done.unwrap().held_out);
                assert_eq!(thread_state(&store, his).spam_from, at.mailbox);
                // Moved there, not come there.
                assert!(!store.has_dot(Mailbox::Junk).unwrap());
            };
            let start = store.filed();
            spam(&mut actions);
            back_and_forth(&mut actions, &store, "x", &start);
            spam(&mut actions);
            for (action, to) in [
                (MailAction::ApproveSender, at.mailbox.unwrap()),
                (MailAction::SortThrough, after_s),
            ] {
                let start = store.filed();
                let done = actions.perform(&store, action, his).unwrap().unwrap();
                assert_eq!((done.thread_id, done.to), (thread, Some(to)), "{action:?}");
                assert_eq!(thread_state(&store, his), ThreadState::at(to), "{action:?}");
                back_and_forth(&mut actions, &store, &format!("{action:?}"), &start);
            }
            // More of his come in there since: that's new, and takes the thread along.
            let more = store
                .insert_incoming(&Incoming {
                    mailbox: Mailbox::Junk,
                    thread: Some(thread),
                    ..incoming(IVAN, "Re: Hello", 9)
                })
                .unwrap();
            assert_eq!(
                store.thread_of(more).unwrap(),
                store.thread_of(his).unwrap()
            );
            assert!(store.has_dot(Mailbox::Junk).unwrap());
            let done = actions
                .perform(&store, MailAction::ApproveSender, his)
                .unwrap();
            assert_eq!(done.unwrap().to, Some(after_s));
        }
    }

    #[test]
    fn q_on_mine_in_a_spam_thread_takes_all_of_it_out() {
        let store = store();
        let theirs = first(&store, Mailbox::Archive, |email| {
            !email.is_outgoing() && email.thread_size > 1
        });
        let mine = store
            .thread(theirs)
            .unwrap()
            .into_iter()
            .find(|email| email.is_outgoing())
            .unwrap()
            .id;
        apply(&store, MailAction::Spam, theirs).unwrap().unwrap();
        assert_eq!(place(&store, theirs), Mailbox::Junk);
        let out = apply(&store, MailAction::ApproveSender, mine)
            .unwrap()
            .unwrap();
        assert_eq!(out.to, Some(Mailbox::Archive));
        assert_eq!(place(&store, theirs), Mailbox::Archive);
        assert_eq!(place(&store, mine), Mailbox::Sent);
    }

    #[test]
    fn q_on_the_lookalike_in_spam_puts_their_invoice_back_in_its_thread() {
        let store = store();
        let contract = contract(&store);
        let thread = store.thread_of(contract).unwrap().unwrap();
        let invoice = first(&store, Mailbox::Junk, |email| {
            email.subject == "Invoice overdue - action required"
        });
        let held = store.email(invoice).unwrap().unwrap();
        let out = apply(&store, MailAction::ApproveSender, invoice)
            .unwrap()
            .unwrap();
        assert_eq!((out.thread_id, out.to), (thread, Some(Mailbox::Inbox)));
        assert_eq!(store.thread_of(invoice).unwrap(), Some(thread));
        assert!(!store.sender_of(invoice).unwrap().unwrap().approved);
        // ⌘Z: held out again, in Spam, on the thread it was on.
        revert(&store, &out).unwrap();
        let again = store.email(invoice).unwrap().unwrap();
        assert_eq!(
            (again.thread_id, again.mailbox, again.held_out_of),
            (held.thread_id, Mailbox::Junk, Some(thread))
        );
    }

    #[test]
    fn approving_a_new_sender_once_and_undoing_it() {
        let store = store();
        let id = first(&store, Mailbox::Inbox, |email| !email.sender_approved);
        let done = apply(&store, MailAction::ApproveSender, id)
            .unwrap()
            .unwrap();
        assert!(store.summary(id).unwrap().unwrap().sender_approved);
        assert!(
            apply(&store, MailAction::ApproveSender, id)
                .unwrap()
                .is_none()
        );
        revert(&store, &done).unwrap();
        assert!(!store.summary(id).unwrap().unwrap().sender_approved);
    }

    #[test]
    fn moving_a_sender_to_news_asks_first_and_shift_n_there_takes_them_out() {
        let store = Store::open_in_memory().unwrap();
        sample::seed(&store).unwrap();
        let id = |subject: &str| {
            store
                .search(subject, 10)
                .unwrap()
                .into_iter()
                .find(|email| email.subject == subject)
                .unwrap()
                .id
        };
        let q4 = id("Q4 numbers");
        let news = |id| asks_first(&store, MailAction::News, id).unwrap();
        let (ask, sarah) = news(q4).unwrap();
        assert_eq!(
            (ask, sarah.email.as_str()),
            (Ask::News, "sarah@millerlabs.io")
        );
        apply(&store, MailAction::News, q4).unwrap().unwrap();
        // In the latest news now: s does nothing; ⇧N asks, and takes her out.
        assert_eq!(news(q4).map(|(ask, _)| ask), Some(Ask::OutOfNews));
        assert!(
            apply(&store, MailAction::SortThrough, q4)
                .unwrap()
                .is_none()
        );
        let out = apply(&store, MailAction::OutOfNews, q4).unwrap().unwrap();
        assert_eq!(out.to, Some(Mailbox::Inbox));
        assert_eq!(place(&store, q4), Mailbox::Inbox);
        assert!(!store.sender("sarah@millerlabs.io").unwrap().unwrap().news);
        // Back in News, and the thread in Spam, then put in the inbox again (s from Spam moves
        // the thread alone, she's still in the news): ⇧N moves it to News, without asking.
        revert(&store, &out).unwrap();
        apply(&store, MailAction::Spam, q4).unwrap().unwrap();
        apply(&store, MailAction::SortThrough, q4).unwrap().unwrap();
        assert_eq!(place(&store, q4), Mailbox::Inbox);
        assert!(store.sender("sarah@millerlabs.io").unwrap().unwrap().news);
        assert!(news(q4).is_none());
        let again = apply(&store, MailAction::News, q4).unwrap().unwrap();
        assert_eq!(again.to, Some(Mailbox::News));
        // Your own mail has no sender to move; nor has a message that's gone.
        let sent = store.emails(Mailbox::Sent, 1).unwrap()[0].id;
        assert!(news(sent).is_none());
        assert!(news(EmailId(i64::MAX)).is_none());
    }

    #[test]
    fn rows_marked_go_though_one_of_them_is_gone_by_then() {
        let store = store();
        let mut actions = Actions::default();
        let [one, gone, two] = [JANA, IVAN, EVA].map(|from| come_in(&store, from, "Hello", 0));
        apply(&store, MailAction::Delete, gone).unwrap().unwrap();
        store.destroy_trash_of(&[gone]).unwrap();
        for action in [
            MailAction::ToggleThreadRead,
            MailAction::Archive,
            MailAction::Delete,
        ] {
            let (done, refused) = actions
                .perform_all(&store, action, &[one, gone, two])
                .unwrap();
            let done: Vec<EmailId> = done.iter().map(|done| done.email_id).collect();
            assert_eq!((done, refused), (vec![one, two], vec![]), "{action:?}");
        }
        // Nothing left of them: nothing done, nothing to undo.
        let mut actions = Actions::default();
        let nothing = actions.perform_all(&store, MailAction::Archive, &[gone]);
        assert!(nothing.unwrap().0.is_empty() && !actions.can_undo());
    }

    #[test]
    fn rows_marked_go_the_way_that_was_asked_whoever_wrote_them() {
        let store = store();
        let weekly = ("Weekly", "weekly@paper.example");
        let one = come_in(&store, weekly, "Issue 1", 0);
        let two = come_in(&store, weekly, "Issue 2", 1);
        let new = come_in(&store, ("Prince", "prince@crypto.example"), "Offer", 2);
        let in_news = |address: &str| store.sender(address).unwrap().unwrap().news;
        let outcomes = |action, ids: &[EmailId]| -> Vec<&str> {
            (apply_all(&store, action, ids).unwrap().iter())
                .map(|(_, outcome)| match outcome {
                    Outcome::Done(_) => "done",
                    Outcome::Along => "along",
                    Outcome::Refused => "refused",
                })
                .collect()
        };
        // Two of one sender's: in the news, not in and out again; the second went along.
        assert_eq!(outcomes(MailAction::News, &[one, two]), ["done", "along"]);
        assert!(in_news(weekly.1));
        assert_eq!(place(&store, one), Mailbox::News);
        assert_eq!(place(&store, two), Mailbox::News);
        assert_eq!(outcomes(MailAction::News, &[one, two]), ["refused"; 2]);
        // One in News and a new sender's in the inbox: asked about the first of them, both do
        // that or nothing, never the opposite.
        let asked = any_asks_first(&store, MailAction::News, &[one, new]).unwrap();
        assert_eq!(asked.map(|(ask, _)| ask), Some(Ask::OutOfNews));
        let asked = any_asks_first(&store, MailAction::News, &[new, one]).unwrap();
        assert_eq!(asked.map(|(ask, _)| ask), Some(Ask::News));
        assert_eq!(
            outcomes(MailAction::OutOfNews, &[one, two, new]),
            ["done", "along", "refused"]
        );
        assert!(!in_news(weekly.1) && !in_news("prince@crypto.example"));
        assert_eq!(place(&store, two), Mailbox::Inbox);
        // Undone in order from the last, as ⌘Z does.
        let done = apply_all(&store, MailAction::News, &[new, one, two]).unwrap();
        assert!(in_news(weekly.1) && in_news("prince@crypto.example"));
        for (_, outcome) in done.iter().rev() {
            if let Outcome::Done(done) = outcome {
                revert(&store, done).unwrap();
            }
        }
        assert!(!in_news(weekly.1) && !in_news("prince@crypto.example"));
        assert_eq!(place(&store, two), Mailbox::Inbox);
        // Approving and blocking them take the other row along too.
        for action in [MailAction::ApproveSender, MailAction::Block] {
            store
                .set_sender_approved(
                    store.sender(weekly.1).unwrap().unwrap().contact_id,
                    action == MailAction::Block,
                )
                .unwrap();
            assert_eq!(
                outcomes(action, &[one, two]),
                ["done", "along"],
                "{action:?}"
            );
        }
    }

    #[test]
    fn nothing_is_asked_about_mail_from_an_address_of_mine_and_an_error_is_no_leave() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("wavelope.db");
        let store = Store::open(&path).unwrap();
        sample::seed(&store).unwrap();
        // Come in from me (sent from another app, say): nobody to block or move to News.
        let mine = come_in(&store, ("Me", "me@example.com"), "Note to self", 0);
        assert!(store.sender_of(mine).unwrap().unwrap().me);
        for action in [MailAction::News, MailAction::Block] {
            assert!(asks_first(&store, action, mine).unwrap().is_none());
            assert!(apply(&store, action, mine).unwrap().is_none());
        }
        // What can't be read isn't "nothing to ask".
        let id = contract(&store);
        rusqlite::Connection::open(&path)
            .unwrap()
            .execute_batch("ALTER TABLE contacts RENAME COLUMN approved TO was_approved")
            .unwrap();
        assert!(asks_first(&store, MailAction::Block, id).is_err());
        assert!(any_asks_first(&store, MailAction::Block, &[id]).is_err());
    }

    #[test]
    fn someone_blocked_since_their_page_was_drawn_isnt_moved_to_the_news() {
        let store = store();
        let id = come_in(&store, JANA, "Hello", 0);
        let contact = store.sender_of(id).unwrap().unwrap().contact_id;
        assert!(set_contact_news(&store, contact, true).unwrap());
        assert!(!set_contact_news(&store, contact, true).unwrap());
        assert!(set_contact_news(&store, contact, false).unwrap());
        // Another Mac's doing.
        store.set_sender_blocked(contact, true).unwrap();
        let blocked = store.contact(contact).unwrap();
        assert!(!set_contact_news(&store, contact, true).unwrap());
        assert_eq!(store.contact(contact).unwrap(), blocked);
        assert_eq!(place(&store, id), Mailbox::Blocked);
    }

    #[test]
    fn a_contact_moves_from_drawer_to_drawer_their_mail_with_them_and_back_on_undo() {
        let store = store();
        let id = first(&store, Mailbox::Inbox, |email| !email.sender_approved);
        let address = store.email(id).unwrap().unwrap().from.email;
        let contact = store.sender(&address).unwrap().unwrap().contact_id;
        let status = |store: &Store| store.contact(contact).unwrap().unwrap().status();
        let to = |status| move_contact(&store, contact, status).unwrap();
        assert_eq!(status(&store), ContactStatus::New);
        // Where they are already: nothing.
        assert!(to(ContactStatus::New).is_none());
        // Approved, their mail where it is; undone, a new sender again.
        let approved = to(ContactStatus::Known).unwrap();
        assert_eq!(approved.to, ContactStatus::Known);
        assert_eq!(status(&store), ContactStatus::Known);
        assert_eq!(place(&store, id), Mailbox::Inbox);
        move_back(&store, &approved).unwrap();
        assert_eq!(status(&store), ContactStatus::New);
        // Blocked: their mail to Blocked.
        let blocked = to(ContactStatus::Blocked).unwrap();
        assert_eq!(status(&store), ContactStatus::Blocked);
        assert_eq!(place(&store, id), Mailbox::Blocked);
        // From there approved: let in, their mail back where it was; undone, blocked again.
        let let_in = to(ContactStatus::Known).unwrap();
        assert_eq!(status(&store), ContactStatus::Known);
        assert_eq!(place(&store, id), Mailbox::Inbox);
        move_back(&store, &let_in).unwrap();
        assert_eq!(status(&store), ContactStatus::Blocked);
        assert_eq!(place(&store, id), Mailbox::Blocked);
        // Or a new sender: let in, not approved.
        let new = to(ContactStatus::New).unwrap();
        assert_eq!(status(&store), ContactStatus::New);
        assert_eq!(place(&store, id), Mailbox::Inbox);
        move_back(&store, &new).unwrap();
        move_back(&store, &blocked).unwrap();
        assert_eq!(status(&store), ContactStatus::New);
        assert_eq!(place(&store, id), Mailbox::Inbox);
        // By their keys.
        for (action, group) in [
            (MailAction::ApproveSender, Some(ContactStatus::Known)),
            (MailAction::Block, Some(ContactStatus::Blocked)),
            (MailAction::SortThrough, Some(ContactStatus::New)),
            (MailAction::Spam, None),
        ] {
            assert_eq!(action.contacts_group(), group, "{action:?}");
        }

        // An approved one a new sender again: not approved, their mail still in News.
        let news = |store: &Store| store.sender("newsletter@dennikrano.sk").unwrap().unwrap();
        let dennik = news(&store).contact_id;
        let unapproved = move_contact(&store, dennik, ContactStatus::New)
            .unwrap()
            .unwrap();
        let after = news(&store);
        assert!(!after.approved && after.news && !after.blocked);
        move_back(&store, &unapproved).unwrap();
        assert!(news(&store).approved);
        // One that's gone: nothing.
        let gone = ContactId(i64::MAX);
        assert!(
            move_contact(&store, gone, ContactStatus::Known)
                .unwrap()
                .is_none()
        );
    }

    #[test]
    fn blocking_moves_a_senders_threads_to_blocked_and_undoing_or_stopping_moves_them_back() {
        let store = store();
        let id = first(&store, Mailbox::Inbox, |email| !email.sender_approved);
        let address = store.email(id).unwrap().unwrap().from.email;
        let sender = |store: &Store| store.sender(&address).unwrap().unwrap();
        let done = apply(&store, MailAction::Block, id).unwrap().unwrap();
        assert_eq!(done.to, Some(Mailbox::Blocked));
        assert_eq!(done.label, format!("Blocked {address}"));
        assert_eq!(place(&store, id), Mailbox::Blocked);
        assert!(sender(&store).blocked);
        revert(&store, &done).unwrap();
        assert_eq!(place(&store, id), Mailbox::Inbox);
        assert!(!sender(&store).blocked);

        // In Blocked, e does nothing: it doesn't unblock them. Their mail stays there: a, d and x
        // do nothing. s lets them in (a new sender again, not approved): the thread to the
        // inbox; e again sends it back.
        apply(&store, MailAction::Block, id).unwrap().unwrap();
        assert!(apply(&store, MailAction::Block, id).unwrap().is_none());
        assert_eq!(place(&store, id), Mailbox::Blocked);
        for action in [MailAction::Archive, MailAction::GetBackTo, MailAction::Spam] {
            assert!(apply(&store, action, id).unwrap().is_none(), "{action:?}");
            assert_eq!(place(&store, id), Mailbox::Blocked);
        }
        let sorted = apply(&store, MailAction::SortThrough, id).unwrap().unwrap();
        assert_eq!(sorted.label, format!("{address} isn't blocked now"));
        assert_eq!(sorted.to, Some(Mailbox::Inbox));
        assert_eq!(place(&store, id), Mailbox::Inbox);
        assert!(!sender(&store).blocked && !sender(&store).approved);
        let again = apply(&store, MailAction::Block, id).unwrap().unwrap();
        assert_eq!(again.to, Some(Mailbox::Blocked));
        assert_eq!(place(&store, id), Mailbox::Blocked);
        revert(&store, &again).unwrap();
        revert(&store, &sorted).unwrap();
        assert_eq!(place(&store, id), Mailbox::Blocked);
        assert!(sender(&store).blocked);
        // Only the Trash takes it from there; s there lets them in too.
        let deleted = apply(&store, MailAction::Delete, id).unwrap().unwrap();
        assert_eq!(place(&store, id), Mailbox::Trash);
        let sorted = apply(&store, MailAction::SortThrough, id).unwrap().unwrap();
        assert_eq!(place(&store, id), Mailbox::Inbox);
        assert!(!sender(&store).blocked);
        revert(&store, &sorted).unwrap();
        assert_eq!(place(&store, id), Mailbox::Trash);
        assert!(sender(&store).blocked);
        revert(&store, &deleted).unwrap();
        assert_eq!(place(&store, id), Mailbox::Blocked);

        // q stops blocking them: a new sender again, not approved until q again; undone, they're
        // blocked again.
        let stopped = apply(&store, MailAction::ApproveSender, id)
            .unwrap()
            .unwrap();
        assert_eq!(stopped.to, Some(Mailbox::Inbox));
        assert_eq!(stopped.label, format!("{address} isn't blocked now"));
        assert_eq!(place(&store, id), Mailbox::Inbox);
        assert!(!sender(&store).approved && !sender(&store).blocked);
        let approved = apply(&store, MailAction::ApproveSender, id)
            .unwrap()
            .unwrap();
        assert!(sender(&store).approved);
        revert(&store, &approved).unwrap();
        revert(&store, &stopped).unwrap();
        assert_eq!(place(&store, id), Mailbox::Blocked);
        assert!(sender(&store).blocked && !sender(&store).approved);
        // So does filing them in the news: through the inbox to News.
        let news = apply(&store, MailAction::News, id).unwrap().unwrap();
        assert_eq!(news.to, Some(Mailbox::News));
        assert_eq!(place(&store, id), Mailbox::News);
        assert!(sender(&store).news && !sender(&store).blocked);
        revert(&store, &news).unwrap();
        assert_eq!(place(&store, id), Mailbox::Blocked);
        assert!(sender(&store).blocked && !sender(&store).news);

        // An approved sender, blocked, isn't approved any more.
        let q4 = first(&store, Mailbox::Inbox, |email| {
            email.subject == "Q4 numbers"
        });
        apply(&store, MailAction::Block, q4).unwrap().unwrap();
        let sarah = || store.sender("sarah@millerlabs.io").unwrap().unwrap();
        assert!(sarah().blocked && !sarah().approved);
        assert_eq!(place(&store, q4), Mailbox::Blocked);
        // Nor when they aren't blocked any more: a new sender, nothing remote loading.
        apply(&store, MailAction::ApproveSender, q4)
            .unwrap()
            .unwrap();
        assert!(!sarah().blocked && !sarah().approved);
        assert_eq!(place(&store, q4), Mailbox::Inbox);
        let q4 = store.email(q4).unwrap().unwrap();
        assert_eq!(
            store.remote_content(&q4),
            crate::store::RemoteContent::Blocked
        );
    }

    /// A thread with a message from each of `from`, a minute apart, archived: theirs, in order.
    fn conversation(store: &Store, from: &[(&str, &str)]) -> Vec<EmailId> {
        let first = come_in(store, from[0], "Hello", 0);
        let thread = store.thread_of(first).unwrap().unwrap();
        let rest = (1..).zip(&from[1..]);
        let rest = rest.map(|(minutes, &from)| answer(store, thread, from, minutes));
        let all: Vec<EmailId> = [first].into_iter().chain(rest).collect();
        apply(store, MailAction::Archive, first).unwrap().unwrap();
        all
    }

    /// Blocks `id`'s sender from Contacts, their mail with them.
    fn block_sender_of(store: &Store, id: EmailId) {
        let contact = store.sender_of(id).unwrap().unwrap().contact_id;
        move_contact(store, contact, ContactStatus::Blocked)
            .unwrap()
            .unwrap();
    }

    const JANA: (&str, &str) = ("Jana", "jana@example.com");
    const IVAN: (&str, &str) = ("Ivan", "ivan@example.com");
    const EVA: (&str, &str) = ("Eva", "eva@example.com");

    #[test]
    fn s_on_a_blocked_sender_s_mail_takes_it_to_sort_through_wherever_its_thread_is() {
        // Held out of its thread in Blocked, then in the Trash; its thread in the archive, or in
        // Get back to, in the Trash, or with someone else blocked.
        for deleted in [false, true] {
            for case in ["archive", "get back to", "trash", "blocked"] {
                let what = format!("{case}, deleted: {deleted}");
                let store = store();
                let mut actions = Actions::default();
                let all = conversation(&store, &[JANA, IVAN]);
                let (theirs, his) = (all[0], all[1]);
                let thread = store.thread_of(theirs).unwrap().unwrap();
                block_sender_of(&store, his);
                assert_ne!(store.thread_of(his).unwrap(), Some(thread));
                if deleted {
                    apply(&store, MailAction::Delete, his).unwrap().unwrap();
                }
                match case {
                    "get back to" => {
                        apply(&store, MailAction::GetBackTo, theirs).unwrap();
                    }
                    "trash" => {
                        apply(&store, MailAction::Delete, theirs).unwrap();
                    }
                    "blocked" => block_sender_of(&store, theirs),
                    _ => {}
                }
                let start = store.filed();
                let done = actions.perform(&store, MailAction::SortThrough, his);
                let done = done.unwrap().unwrap();
                let back = matches!(case, "archive" | "get back to");
                assert_eq!(done.to, Some(Mailbox::Inbox), "{what}");
                assert_eq!(store.thread_of(his).unwrap(), Some(done.thread_id));
                assert_eq!(done.thread_id == thread, back, "{what}");
                assert_eq!(thread_state(&store, his), ThreadState::at(Mailbox::Inbox));
                assert!(!store.sender_of(his).unwrap().unwrap().blocked);
                back_and_forth(&mut actions, &store, &what, &start);
            }
        }
    }

    #[test]
    fn s_in_the_trash_lets_in_only_whoever_the_message_is_from() {
        let store = store();
        let mut actions = Actions::default();
        let all = conversation(&store, &[JANA, IVAN, EVA]);
        let (hers, his, evas) = (all[0], all[1], all[2]);
        let thread = store.thread_of(hers).unwrap().unwrap();
        let mine = store
            .insert_incoming(&Incoming {
                mailbox: Mailbox::Sent,
                thread: Some(thread),
                ..incoming(("Me", "me@example.com"), "Re: Hello", 3)
            })
            .unwrap();
        let elsewhere = come_in(&store, IVAN, "Something else", 0);
        apply(&store, MailAction::Delete, hers).unwrap().unwrap();
        let trashed = thread_state(&store, hers);
        block_sender_of(&store, his);
        assert_eq!(place(&store, elsewhere), Mailbox::Blocked);
        let blocked = |id| store.sender_of(id).unwrap().unwrap().blocked;
        let start = store.filed();
        // On hers, or on mine: his stays in the Trash, its days as they were, and he's blocked.
        for id in [hers, mine] {
            let done = actions.perform(&store, MailAction::SortThrough, id);
            assert_eq!(done.unwrap().unwrap().to, Some(Mailbox::Inbox));
            for id in [hers, evas, mine] {
                assert_eq!(store.thread_of(id).unwrap(), Some(thread));
            }
            assert_eq!(thread_state(&store, hers), ThreadState::at(Mailbox::Inbox));
            assert_ne!(store.thread_of(his).unwrap(), Some(thread));
            assert_eq!(thread_state(&store, his), trashed);
            assert!(blocked(his));
            assert_eq!(place(&store, elsewhere), Mailbox::Blocked);
            back_and_forth(&mut actions, &store, "s in the Trash", &start);
        }
        // Two of them blocked, on his: he's let in, and hers stays.
        block_sender_of(&store, hers);
        let start = store.filed();
        actions
            .perform(&store, MailAction::SortThrough, his)
            .unwrap()
            .unwrap();
        assert!(!blocked(his) && blocked(hers));
        assert_eq!(place(&store, elsewhere), Mailbox::Inbox);
        assert_eq!(store.thread_of(his).unwrap(), Some(thread));
        assert_eq!(thread_state(&store, his), ThreadState::at(Mailbox::Inbox));
        assert_eq!(thread_state(&store, hers), trashed);
        back_and_forth(&mut actions, &store, "s on one of two", &start);
        // All of them blocked, on mine: mine alone comes out, in no drawer.
        block_sender_of(&store, evas);
        let start = store.filed();
        let done = actions.perform(&store, MailAction::SortThrough, mine);
        assert_eq!(done.unwrap().unwrap().to, Some(Mailbox::Sent));
        assert_eq!(thread_state(&store, mine), ThreadState::default());
        for id in [hers, his, evas] {
            assert!(blocked(id));
            assert_eq!(thread_state(&store, id), trashed);
        }
        back_and_forth(&mut actions, &store, "s on mine", &start);
    }

    #[test]
    fn a_thread_says_its_senders_new_blocked_or_that_its_spam() {
        let store = store();
        let notice = |id: EmailId| {
            let email = store.email(id).unwrap().unwrap();
            SenderNotice::of(&email, store.sender_of(id).unwrap().as_ref())
        };
        let new = first(&store, Mailbox::Inbox, |email| !email.sender_approved);
        assert_eq!(notice(new), Some(SenderNotice::NewSender));
        apply(&store, MailAction::Block, new).unwrap().unwrap();
        assert_eq!(notice(new), Some(SenderNotice::Blocked));
        // An approved sender's, nothing; in Spam it's spam, theirs too, but never mine.
        let archived = first(&store, Mailbox::Archive, |email| {
            !email.is_outgoing() && email.sender_approved && email.thread_size > 1
        });
        assert_eq!(notice(archived), None);
        apply(&store, MailAction::Spam, archived).unwrap().unwrap();
        for email in store.thread(archived).unwrap() {
            let spam = (!email.is_outgoing()).then_some(SenderNotice::Spam);
            assert_eq!(notice(email.id), spam);
        }
        assert_eq!(notice(first(&store, Mailbox::Sent, |_| true)), None);
    }

    #[test]
    fn your_own_mail_has_no_sender_to_approve_file_in_the_news_or_block() {
        let store = store();
        let sent = first(&store, Mailbox::Sent, |_| true);
        let draft = first(&store, Mailbox::Drafts, |_| true);
        for id in [sent, draft] {
            assert!(
                apply(&store, MailAction::ApproveSender, id)
                    .unwrap()
                    .is_none()
            );
            assert!(apply(&store, MailAction::News, id).unwrap().is_none());
            assert!(apply(&store, MailAction::Block, id).unwrap().is_none());
        }
        // Nor in the trash.
        apply(&store, MailAction::Delete, sent).unwrap().unwrap();
        assert!(apply(&store, MailAction::News, sent).unwrap().is_none());
    }

    /// Undoes the last thing done and does it again, over and over: `before` it, then as it was
    /// `after` it, each time.
    fn back_and_forth(actions: &mut Actions, store: &Store, what: &str, before: &[String]) {
        let after = store.filed();
        for round in 0..2 {
            assert!(actions.undo(store).unwrap().is_some());
            assert_eq!(store.filed(), before, "{what}, undone, {round}");
            assert!(actions.redo(store).unwrap().is_some());
            assert_eq!(store.filed(), after, "{what}, redone, {round}");
        }
        actions.undo(store).unwrap();
    }

    const EVERY_ACTION: [MailAction; 11] = [
        MailAction::Archive,
        MailAction::GetBackTo,
        MailAction::SortThrough,
        MailAction::ToggleRead,
        MailAction::ToggleThreadRead,
        MailAction::Spam,
        MailAction::ApproveSender,
        MailAction::News,
        MailAction::OutOfNews,
        MailAction::Block,
        MailAction::Delete,
    ];

    /// Every message, of every mailbox.
    fn every_message(store: &Store) -> Vec<EmailId> {
        (Mailbox::ALL.iter())
            .flat_map(|&mailbox| store.emails(mailbox, 1000).unwrap())
            .map(|email| email.id)
            .collect()
    }

    /// Each of `actions` done to each message, undone and redone. How many did something.
    fn each_back_and_forth(which: &[MailAction]) -> usize {
        let store = store();
        let mut actions = Actions::default();
        let start = store.filed();
        let mut done = 0;
        for id in every_message(&store) {
            for &action in which {
                if actions.perform(&store, action, id).unwrap().is_some() {
                    done += 1;
                    let what = format!("{action:?} of email {id}");
                    back_and_forth(&mut actions, &store, &what, &start);
                }
            }
        }
        done
    }

    // In parts, which run at the same time.
    #[test]
    fn filing_and_reading_are_undone_and_redone_over_and_over() {
        let done = each_back_and_forth(&EVERY_ACTION[..5]);
        assert!(done > 50, "{done}");
    }

    #[test]
    fn spam_and_approving_and_news_are_undone_and_redone_over_and_over() {
        let done = each_back_and_forth(&EVERY_ACTION[5..8]);
        assert!(done > 20, "{done}");
    }

    #[test]
    fn blocking_and_deleting_are_undone_and_redone_over_and_over() {
        let done = each_back_and_forth(&EVERY_ACTION[8..]);
        assert!(done > 20, "{done}");
    }

    #[test]
    fn every_action_on_all_the_mail_at_once_is_undone_and_redone() {
        let store = store();
        let mut actions = Actions::default();
        let ids = every_message(&store);
        let start = store.filed();
        for action in EVERY_ACTION {
            if !(actions.perform_all(&store, action, &ids).unwrap().0).is_empty() {
                back_and_forth(&mut actions, &store, &format!("{action:?} of all"), &start);
            }
        }
    }

    #[test]
    fn contacts_moved_are_moved_back_and_again_over_and_over() {
        let store = store();
        let mut actions = Actions::default();
        let start = store.filed();
        for contact in store.contacts().unwrap() {
            for to in ContactStatus::DRAWERS {
                let moved = actions.move_contacts(&store, &[contact.id], to).unwrap().0;
                if !moved.is_empty() {
                    let what = format!("contact {} to {to:?}", contact.id);
                    back_and_forth(&mut actions, &store, &what, &start);
                }
            }
        }
    }

    /// Undoes the last thing done, with what's come in since, and does it again, over and over: as
    /// `check` says it's undone, and as it was before that, each time. It's left undone.
    fn undone_as(actions: &mut Actions, store: &Store, what: &str, check: impl Fn(&Store)) {
        let after = store.filed();
        actions.undo(store).unwrap().expect(what);
        check(store);
        let undone = store.filed();
        for round in 0..2 {
            actions.redo(store).unwrap().expect(what);
            assert_eq!(store.filed(), after, "{what}, redone, {round}");
            actions.undo(store).unwrap().expect(what);
            assert_eq!(store.filed(), undone, "{what}, undone again, {round}");
        }
    }

    /// Whether each message an undo, or a redo, was about stayed where it is (`Done::left`).
    fn left(turned: Option<Undo>) -> Vec<bool> {
        match turned.expect("something undone") {
            Undo::Mail(group) => group.iter().map(|done| done.left).collect(),
            Undo::Contacts(_) => panic!("contacts"),
        }
    }

    #[test]
    fn a_thread_mail_came_in_to_since_stays_where_that_took_it_as_whats_done_to_it_is_undone() {
        for (from, action) in [
            (Mailbox::Later, MailAction::Archive),
            (Mailbox::Archive, MailAction::GetBackTo),
            (Mailbox::Archive, MailAction::SortThrough),
            (Mailbox::Trash, MailAction::SortThrough),
            (Mailbox::Archive, MailAction::Delete),
        ] {
            let what = format!("{action:?} from {from:?}");
            let store = store();
            let mut actions = Actions::default();
            let id = come_in(&store, JANA, "Hello", 0);
            let other = come_in(&store, IVAN, "Lunch", 1);
            let thread = store.thread_of(id).unwrap().unwrap();
            for id in [id, other] {
                let thread = store.thread_of(id).unwrap().unwrap();
                store
                    .set_thread_state(thread, ThreadState::at(from))
                    .unwrap();
            }
            let before = thread_state(&store, other);
            actions.perform_all(&store, action, &[id, other]).unwrap();
            let done = thread_state(&store, other);
            let answer = answer(&store, thread, JANA, 5);
            let there = thread_state(&store, answer);
            let (read, unread) = (seen(&store, id), !seen(&store, answer));
            assert!(unread);
            // Hers stays as it is, read state too; his, nothing came in to, goes back.
            assert_eq!(left(actions.undo(&store).unwrap()), [true, false], "{what}");
            assert_eq!(thread_state(&store, answer), there, "{what}");
            assert_eq!((seen(&store, id), !seen(&store, answer)), (read, unread));
            assert_eq!(thread_state(&store, other).mailbox, before.mailbox);
            // Done again, only his goes.
            assert_eq!(left(actions.redo(&store).unwrap()), [false, false]);
            assert_eq!(thread_state(&store, answer), there, "{what}");
            assert_eq!(thread_state(&store, other).mailbox, done.mailbox);
        }
        // Older mail brought in from the server says nothing of where the thread goes.
        let store = store();
        let mut actions = Actions::default();
        let id = come_in(&store, JANA, "Hello", 0);
        let thread = store.thread_of(id).unwrap().unwrap();
        actions
            .perform(&store, MailAction::Archive, id)
            .unwrap()
            .unwrap();
        answer(&store, thread, JANA, -5);
        assert_eq!(left(actions.undo(&store).unwrap()), [false]);
        assert_eq!(place(&store, id), Mailbox::Inbox);
        // Nor does a redo go over what came in since the undo.
        answer(&store, thread, JANA, 5);
        assert_eq!(left(actions.redo(&store).unwrap()), [true]);
        assert_eq!(place(&store, id), Mailbox::Inbox);
        assert!(!actions.can_undo());
    }

    #[test]
    fn a_newsletter_come_in_since_goes_where_its_senders_mail_does_as_the_news_is_undone() {
        let store = store();
        let mut actions = Actions::default();
        let id = come_in(&store, JANA, "Hello", 0);
        let thread = store.thread_of(id).unwrap().unwrap();
        actions
            .perform(&store, MailAction::News, id)
            .unwrap()
            .unwrap();
        let next = answer(&store, thread, JANA, 5);
        assert_eq!(place(&store, next), Mailbox::News);
        assert_eq!(left(actions.undo(&store).unwrap()), [false]);
        assert_eq!(place(&store, next), Mailbox::Inbox);
        assert_eq!(left(actions.redo(&store).unwrap()), [false]);
        assert_eq!(place(&store, next), Mailbox::News);
    }

    /// A stranger with a thread of their own in Sort through, one in Get back to that `x` took to
    /// Spam, one that came in as spam, a message in Jana's thread, and mail come since they were
    /// marked a spammer: each, with where it goes back to as they're one no more.
    fn a_spammers_mail(store: &Store, actions: &mut Actions) -> Vec<(EmailId, Mailbox)> {
        const MILAN: (&str, &str) = ("Milan", "milan@roofs.example");
        let hello = come_in(store, MILAN, "Roof", 0);
        let later = come_in(store, MILAN, "Offer", 1);
        let [hers, shared] = conversation(store, &[JANA, MILAN])[..] else {
            panic!("two messages");
        };
        let filtered = come_in(store, MILAN, "Filtered", 2);
        apply(store, MailAction::GetBackTo, later).unwrap().unwrap();
        for id in [later, shared] {
            actions
                .perform(store, MailAction::Spam, id)
                .unwrap()
                .unwrap();
        }
        // As the server has it once its filter took it there.
        let thread = store.thread_of(filtered).unwrap().unwrap();
        store
            .set_thread_state(thread, ThreadState::at(Mailbox::Junk))
            .unwrap();
        let since = come_in(store, MILAN, "Again", 9);
        let mail = vec![
            (hello, Mailbox::Inbox),
            (later, Mailbox::Later),
            (shared, place(store, hers)),
            (since, Mailbox::Inbox),
            (filtered, Mailbox::Junk),
        ];
        for &(id, _) in &mail {
            assert_eq!(place(store, id), Mailbox::Junk);
        }
        mail
    }

    #[test]
    fn a_spammers_mail_goes_back_where_it_was_as_theyre_one_no_more() {
        let contact = |store: &Store, id| store.sender_of(id).unwrap().unwrap().contact_id;
        let places = |store: &Store, mail: &[(EmailId, Mailbox)]| -> Vec<Mailbox> {
            mail.iter().map(|&(id, _)| place(store, id)).collect()
        };
        for how in ["q", "s", "to Approved", "to New", "⇧N in Contacts"] {
            let store = store();
            let mut actions = Actions::default();
            let mail = a_spammers_mail(&store, &mut actions);
            let (hello, who) = (mail[0].0, contact(&store, mail[0].0));
            match how {
                "q" | "s" => {
                    let action = match how {
                        "q" => MailAction::ApproveSender,
                        _ => MailAction::SortThrough,
                    };
                    actions.perform(&store, action, hello).unwrap().unwrap();
                }
                "⇧N in Contacts" => assert!(set_contact_news(&store, who, true).unwrap()),
                _ => {
                    let to = match how {
                        "to Approved" => ContactStatus::Known,
                        _ => ContactStatus::New,
                    };
                    actions.move_contacts(&store, &[who], to).unwrap();
                }
            }
            let back: Vec<Mailbox> = (mail.iter())
                .map(|&(id, to)| match to {
                    // In the news, what's their own in Sort through is there.
                    Mailbox::Inbox if how.starts_with('⇧') && id != mail[2].0 => Mailbox::News,
                    to => to,
                })
                .collect();
            assert_eq!(places(&store, &mail), back, "{how}");
            assert_eq!(store.thread(mail[2].0).unwrap().len(), 2, "back in hers");
            assert!(!store.contact(who).unwrap().unwrap().spam);
            if how.starts_with('⇧') {
                continue;
            }
            // ⌘Z takes all of it to Spam again.
            undone_as(&mut actions, &store, how, |store| {
                assert_eq!(
                    places(store, &mail),
                    vec![Mailbox::Junk; mail.len()],
                    "{how}"
                );
                assert!(store.contact(who).unwrap().unwrap().spam);
            });
        }
    }

    #[test]
    fn a_spammers_mail_goes_back_where_it_was_though_theyre_blocked_in_between_or_merged() {
        let store = store();
        let mut actions = Actions::default();
        let mail = a_spammers_mail(&store, &mut actions);
        let who = store.sender_of(mail[0].0).unwrap().unwrap().contact_id;
        actions
            .move_contacts(&store, &[who], ContactStatus::Blocked)
            .unwrap();
        for &(id, _) in &mail {
            assert_eq!(place(&store, id), Mailbox::Blocked);
        }
        actions
            .move_contacts(&store, &[who], ContactStatus::New)
            .unwrap();
        for &(id, to) in &mail {
            assert_eq!(place(&store, id), to);
        }
        // Merged into someone approved, theirs isn't spam either.
        let store = self::store();
        let mail = a_spammers_mail(&store, &mut Actions::default());
        let who = store.sender_of(mail[0].0).unwrap().unwrap().contact_id;
        let ivan = come_in(&store, IVAN, "Lunch", 0);
        let ivan = store.sender_of(ivan).unwrap().unwrap().contact_id;
        store.set_sender_approved(ivan, true).unwrap();
        store.merge_contacts(&[ivan, who]).unwrap();
        for &(id, to) in &mail {
            assert_eq!(place(&store, id), to);
        }
    }

    #[test]
    fn mail_come_in_since_leaves_spam_too_as_marking_its_sender_a_spammer_is_undone() {
        let store = store();
        let mut actions = Actions::default();
        let roofs = ("Milan", "milan@roofs.example");
        let first = come_in(&store, roofs, "Roof", 0);
        let thread = store.thread_of(first).unwrap().unwrap();
        actions
            .perform(&store, MailAction::Spam, first)
            .unwrap()
            .unwrap();
        let next = answer(&store, thread, roofs, 5);
        let apart = come_in(&store, roofs, "Again", 6);
        undone_as(&mut actions, &store, "x", |store| {
            for id in [first, next, apart] {
                assert_eq!(place(store, id), Mailbox::Inbox);
            }
        });
    }

    #[test]
    fn an_answer_come_in_since_is_in_a_drawer_once_what_was_done_to_mine_is_undone() {
        let newsletter = ("Dennik Rano", "newsletter@dennikrano.sk");
        for action in [
            MailAction::Archive,
            MailAction::GetBackTo,
            MailAction::Delete,
        ] {
            for (from, place) in [
                (JANA, Mailbox::Inbox),
                (newsletter, Mailbox::News),
                (("Kevin", "kevin@growthloop-mail.com"), Mailbox::Blocked),
            ] {
                let store = store();
                let mut actions = Actions::default();
                let mine = first(&store, Mailbox::Sent, |email| email.thread_size == 1);
                let thread = store.thread_of(mine).unwrap().unwrap();
                assert_eq!(thread_state(&store, mine), ThreadState::default());
                let unread = store.unread_to_sort(true).unwrap();
                actions.perform(&store, action, mine).unwrap().unwrap();
                let answer = answer(&store, thread, from, 1);
                let what = format!("{action:?}, answered by {}", from.0);
                // Waiting in Get back to, the answer keeps it there.
                if action == MailAction::GetBackTo && place != Mailbox::Blocked {
                    assert_eq!(left(actions.undo(&store).unwrap()), [true], "{what}");
                    assert_eq!(
                        thread_state(&store, answer),
                        ThreadState::at(Mailbox::Later),
                        "{what}"
                    );
                    assert!(!actions.can_redo(), "nothing changed");
                    continue;
                }
                undone_as(&mut actions, &store, &what, |store| {
                    assert_eq!(store.thread_of(answer).unwrap(), Some(thread), "{what}");
                    assert_eq!(
                        thread_state(store, answer),
                        ThreadState::at(place),
                        "{what}"
                    );
                    let counted = usize::from(place == Mailbox::Inbox);
                    assert_eq!(store.unread_to_sort(true).unwrap(), unread + counted);
                });
            }
        }
    }

    #[test]
    fn mail_held_out_goes_back_where_its_thread_was_though_only_mine_is_left_in_it() {
        for action in [MailAction::Spam, MailAction::Block] {
            let store = store();
            let mut actions = Actions::default();
            let on_server: crate::store::JmapEmailId = "M1".parse().unwrap();
            let theirs = store
                .insert_incoming(&Incoming {
                    jmap_id: Some(on_server.clone()),
                    ..incoming(JANA, "Hello", 0)
                })
                .unwrap();
            let thread = store.thread_of(theirs).unwrap().unwrap();
            store
                .insert_incoming(&Incoming {
                    mailbox: Mailbox::Sent,
                    thread: Some(thread),
                    ..incoming(("Me", "me@example.com"), "Re: Hello", 1)
                })
                .unwrap();
            let his = answer(&store, thread, IVAN, 2);
            apply(&store, MailAction::Archive, his).unwrap().unwrap();
            actions.perform(&store, action, his).unwrap().unwrap();
            assert_ne!(store.thread_of(his).unwrap(), Some(thread));
            // The other one's is deleted for good elsewhere: only mine is left, in no drawer.
            assert!(store.server_destroyed(&on_server).unwrap());
            let state = |store: &Store| store.thread_state(thread).unwrap().unwrap();
            assert_eq!(state(&store), ThreadState::default());
            let back = |store: &Store| {
                assert_eq!(store.thread_of(his).unwrap(), Some(thread), "{action:?}");
                assert_eq!(state(store), ThreadState::at(Mailbox::Archive));
            };
            if action == MailAction::Block {
                // Let in again, the same.
                let let_in = actions.perform(&store, MailAction::ApproveSender, his);
                assert_eq!(let_in.unwrap().unwrap().to, Some(Mailbox::Archive));
                back(&store);
                undone_as(&mut actions, &store, "let in", |store| {
                    assert_eq!(state(store), ThreadState::default());
                    assert_eq!(place(store, his), Mailbox::Blocked);
                });
            }
            undone_as(&mut actions, &store, &format!("{action:?}"), back);
        }
    }

    #[test]
    fn mail_held_out_isnt_put_back_in_a_thread_thats_in_the_trash_or_blocked_since() {
        for action in [MailAction::Spam, MailAction::Block] {
            for since in [Mailbox::Trash, Mailbox::Blocked] {
                let store = store();
                let mut actions = Actions::default();
                let all = conversation(&store, &[JANA, IVAN]);
                let (theirs, his) = (all[0], all[1]);
                let thread = store.thread_of(theirs).unwrap().unwrap();
                actions.perform(&store, action, his).unwrap().unwrap();
                // Another Mac's doing: nothing to undo here.
                let other = match since {
                    Mailbox::Trash => MailAction::Delete,
                    _ => MailAction::Block,
                };
                apply(&store, other, theirs).unwrap().unwrap();
                let what = format!("{action:?}, the thread in {since:?}");
                undone_as(&mut actions, &store, &what, |store| {
                    assert_ne!(store.thread_of(his).unwrap(), Some(thread), "{what}");
                    let state = thread_state(store, his);
                    assert_eq!(state, ThreadState::at(Mailbox::Archive), "{what}");
                    assert_eq!(place(store, theirs), since);
                });
            }
        }
        // In the Trash already as it was held out of it, it goes back there.
        let store = store();
        let mut actions = Actions::default();
        let his = conversation(&store, &[JANA, IVAN])[1];
        apply(&store, MailAction::Delete, his).unwrap().unwrap();
        let start = store.filed();
        actions
            .perform(&store, MailAction::Spam, his)
            .unwrap()
            .unwrap();
        back_and_forth(&mut actions, &store, "spam in the Trash", &start);
    }

    #[test]
    fn mail_come_in_since_goes_with_its_sender_as_blocking_them_is_undone_or_letting_them_in() {
        let press = |actions: &mut Actions, store: &Store, action, id| {
            actions.perform(store, action, id).unwrap().unwrap();
        };
        let move_to = |actions: &mut Actions, store: &Store, id, to| {
            let contact = store.sender_of(id).unwrap().unwrap().contact_id;
            let (moved, _) = actions.move_contacts(store, &[contact], to).unwrap();
            assert_eq!(moved.len(), 1);
        };
        // What's done, whether they were blocked before it, and where theirs comes in after it.
        for (what, blocked, came_to) in [
            ("e", false, Mailbox::Blocked),
            ("to Blocked", false, Mailbox::Blocked),
            ("q", true, Mailbox::Inbox),
            ("s", true, Mailbox::Inbox),
            ("⇧N", true, Mailbox::News),
            ("to Approved", true, Mailbox::Inbox),
        ] {
            let store = store();
            let mut actions = Actions::default();
            let id = come_in(&store, JANA, "Hello", 0);
            let shared = conversation(&store, &[IVAN, JANA])[0];
            let thread = store.thread_of(shared).unwrap().unwrap();
            if blocked {
                block_sender_of(&store, id);
            }
            match what {
                "e" => press(&mut actions, &store, MailAction::Block, id),
                "to Blocked" => move_to(&mut actions, &store, id, ContactStatus::Blocked),
                "q" => press(&mut actions, &store, MailAction::ApproveSender, id),
                "s" => press(&mut actions, &store, MailAction::SortThrough, id),
                "⇧N" => press(&mut actions, &store, MailAction::News, id),
                _ => move_to(&mut actions, &store, id, ContactStatus::Known),
            }
            let since = come_in(&store, JANA, "Again", 5);
            let answer = answer(&store, thread, JANA, 6);
            assert_eq!(place(&store, since), came_to, "{what}");
            undone_as(&mut actions, &store, what, |store| {
                let sender = store.sender_of(id).unwrap().unwrap();
                assert_eq!(sender.blocked, blocked, "{what}");
                let back = if blocked {
                    Mailbox::Blocked
                } else {
                    Mailbox::Inbox
                };
                assert_eq!(place(store, since), back, "{what}");
                let apart = store.thread_of(answer).unwrap() != Some(thread);
                assert_eq!(apart, blocked, "{what}");
                assert_eq!(place(store, answer) == Mailbox::Blocked, blocked, "{what}");
            });
        }
    }

    #[test]
    fn blocked_again_by_an_undo_theyre_not_what_another_mac_made_them_since() {
        let store = store();
        let mut actions = Actions::default();
        let id = come_in(&store, JANA, "Hello", 0);
        block_sender_of(&store, id);
        let contact = store.sender_of(id).unwrap().unwrap().contact_id;
        let blocked = store.contact(contact).unwrap();
        actions
            .perform(&store, MailAction::ApproveSender, id)
            .unwrap()
            .unwrap();
        // Another Mac's doing.
        store.set_sender_flags(contact, true, true, false).unwrap();
        actions.undo(&store).unwrap().unwrap();
        assert_eq!(store.contact(contact).unwrap(), blocked);
        assert_eq!(place(&store, id), Mailbox::Blocked);
        actions.redo(&store).unwrap().unwrap();
        let again = store.contact(contact).unwrap().unwrap();
        assert!(again.approved && again.news && !again.blocked);
    }

    #[test]
    fn undoing_an_action_takes_nobodys_mail_out_of_blocked_who_was_blocked_since() {
        for action in [MailAction::Archive, MailAction::Spam] {
            let store = store();
            let mut actions = Actions::default();
            let alone = come_in(&store, IVAN, "Lunch", 0);
            let shared = conversation(&store, &[JANA, IVAN]);
            let (hers, his) = (shared[0], shared[1]);
            apply(&store, MailAction::GetBackTo, his).unwrap().unwrap();
            for id in [alone, his] {
                actions.perform(&store, action, id).unwrap().unwrap();
            }
            // Another Mac's doing.
            block_sender_of(&store, his);
            for id in [his, alone] {
                undone_as(&mut actions, &store, &format!("{action:?}"), |store| {
                    assert!(store.sender_of(id).unwrap().unwrap().blocked);
                    assert_eq!(place(store, id), Mailbox::Blocked, "{action:?}");
                    assert_eq!(place(store, alone), Mailbox::Blocked, "{action:?}");
                    assert_ne!(place(store, hers), Mailbox::Blocked, "{action:?}");
                });
            }
        }
    }

    #[test]
    fn redo_goes_through_what_was_undone_until_something_else_is_done() {
        let store = store();
        let mut actions = Actions::default();
        let id = contract(&store);
        assert!(!actions.can_redo() && actions.redo(&store).unwrap().is_none());
        let mut steps = vec![store.filed()];
        for action in [
            MailAction::Block,
            MailAction::ApproveSender,
            MailAction::Delete,
            MailAction::Spam,
            MailAction::SortThrough,
        ] {
            let done = actions.perform(&store, action, id).unwrap();
            assert!(done.is_some(), "{action:?}");
            assert!(!actions.can_redo());
            steps.push(store.filed());
        }
        for _ in 0..2 {
            for step in steps.iter().rev().skip(1) {
                actions.undo(&store).unwrap().unwrap();
                assert_eq!(&store.filed(), step);
            }
            assert!(!actions.can_undo());
            for step in &steps[1..] {
                actions.redo(&store).unwrap().unwrap();
                assert_eq!(&store.filed(), step);
            }
            assert!(!actions.can_redo());
        }
        // Something else done, there's nothing to redo; refused, there still is.
        actions.undo(&store).unwrap();
        actions
            .perform(&store, MailAction::Delete, id)
            .unwrap()
            .ok_or(())
            .unwrap_err();
        assert!(actions.can_redo());
        actions.perform(&store, MailAction::ToggleRead, id).unwrap();
        assert!(!actions.can_redo());
        // Nor once it's forgotten.
        actions.undo(&store).unwrap();
        actions.forget_redo();
        assert!(!actions.can_redo() && actions.can_undo());
    }

    #[test]
    fn a_draft_deleted_again_keeps_whats_written_since_and_one_sent_stays() {
        let store = store();
        let mut actions = Actions::default();
        let id = first(&store, Mailbox::Drafts, |_| true);
        actions.perform(&store, MailAction::Delete, id).unwrap();
        actions.undo(&store).unwrap();
        let draft = store.email(id).unwrap().unwrap();
        let written = crate::store::Draft {
            to: "nobody@example.com".into(),
            subject: "Written since".into(),
            language: draft.language.unwrap(),
            cc: String::new(),
            bcc: String::new(),
            body: "Hello.".into(),
            rich: None,
            in_reply_to: draft.in_reply_to,
        };
        store.save_draft(Some(id), &written, Utc::now()).unwrap();
        actions.redo(&store).unwrap();
        assert_eq!(store.email(id).unwrap(), None);
        actions.undo(&store).unwrap();
        let back = store.email(id).unwrap().unwrap();
        assert_eq!(back.subject, "Written since");
        store.send_draft(id, "", Utc::now()).unwrap();
        actions.redo(&store).unwrap();
        assert_eq!(place(&store, id), Mailbox::Sent);
    }

    #[test]
    fn whats_deleted_for_good_is_gone_from_redo_too() {
        let store = store();
        let mut actions = Actions::default();
        let id = first(&store, Mailbox::Trash, |_| true);
        actions
            .perform(&store, MailAction::SortThrough, id)
            .unwrap();
        actions.undo(&store).unwrap();
        assert!(actions.can_redo());
        let asked = store.trashed().unwrap();
        actions.empty_trash(&store, &asked).unwrap();
        assert!(!actions.can_redo());
    }

    #[test]
    fn emptying_the_trash_leaves_what_went_there_since_it_was_asked() {
        let store = store();
        let mut actions = Actions::default();
        let [gone, out, after] = [JANA, IVAN, EVA].map(|from| come_in(&store, from, "Hello", 0));
        for id in [gone, out] {
            actions
                .perform(&store, MailAction::Delete, id)
                .unwrap()
                .unwrap();
        }
        let asked = store.trashed().unwrap();
        assert!(asked.contains(&gone) && asked.contains(&out));
        // While the question's open: one goes there, long ago by its date, as another Mac's can,
        // and one's taken out.
        let trash = TrashEntry {
            at: Utc::now() - chrono::Duration::days(1),
            from: Some(Mailbox::Inbox),
        };
        let state = ThreadState {
            trash: Some(trash),
            ..ThreadState::at(Mailbox::Trash)
        };
        let thread = store.thread_of(after).unwrap().unwrap();
        store.set_thread_state(thread, state).unwrap();
        apply(&store, MailAction::SortThrough, out)
            .unwrap()
            .unwrap();
        let destroyed = actions.empty_trash(&store, &asked).unwrap();
        assert_eq!(destroyed, asked.len() - 1);
        assert!(store.email(gone).unwrap().is_none());
        assert_eq!(place(&store, out), Mailbox::Inbox);
        assert_eq!(store.trashed().unwrap(), [after]);
        // What's gone isn't to undo, and what's left is.
        let Some(Undo::Mail(undone)) = actions.undo(&store).unwrap() else {
            panic!("the one taken out was deleted");
        };
        assert_eq!(undone[0].email_id, out);
        assert!(!actions.can_undo());
    }

    #[test]
    fn what_approved_or_blocked_a_contact_isnt_undone_once_theyre_merged() {
        let store = store();
        let mut actions = Actions::default();
        let [jana, ivan, eva] = [JANA, IVAN, EVA].map(|from| come_in(&store, from, "Hello", 0));
        let contact = |id| store.sender_of(id).unwrap().unwrap().contact_id;
        // With another's in one go, moved as contacts, or undone.
        actions
            .perform(&store, MailAction::Archive, jana)
            .unwrap()
            .unwrap();
        actions
            .perform_all(&store, MailAction::ApproveSender, &[jana, eva])
            .unwrap();
        let both = [contact(jana), contact(eva)];
        actions
            .move_contacts(&store, &both, ContactStatus::New)
            .unwrap();
        actions
            .perform(&store, MailAction::Block, ivan)
            .unwrap()
            .unwrap();
        actions
            .perform(&store, MailAction::ApproveSender, ivan)
            .unwrap()
            .unwrap();
        actions.undo(&store).unwrap().unwrap();
        let into = actions
            .merge_contacts(&store, &[contact(jana), contact(ivan)], &[])
            .unwrap();
        assert!(!actions.can_redo());
        let merged = store.contact(into).unwrap().unwrap();
        // Only what was done to Eva, and the archived thread, are left to undo.
        for approved in [true, false] {
            actions.undo(&store).unwrap().unwrap();
            assert_eq!(store.contact(into).unwrap().unwrap(), merged);
            let eva = store.sender_of(eva).unwrap().unwrap();
            assert_eq!(eva.approved, approved);
        }
        let Some(Undo::Mail(archived)) = actions.undo(&store).unwrap() else {
            panic!("the archived thread is still to undo");
        };
        assert_eq!(archived[0].email_id, jana);
        assert_eq!(store.contact(into).unwrap().unwrap(), merged);
        assert!(!actions.can_undo());
    }

    #[test]
    fn moving_a_new_sender_gone_with_their_mail_is_nothing_to_undo() {
        let store = store();
        let mut actions = Actions::default();
        let id = first(&store, Mailbox::Inbox, |email| !email.sender_approved);
        let gone = store.sender_of(id).unwrap().unwrap().contact_id;
        let other = (store.contacts().unwrap().into_iter())
            .find(|contact| contact.status() == ContactStatus::Known && !contact.me)
            .unwrap();
        // Made a new sender alone, then again with someone else.
        store.set_sender_approved(gone, true).unwrap();
        let both = [gone, other.id];
        let moved = actions.move_contacts(&store, &[gone], ContactStatus::New);
        assert_eq!(moved.unwrap().0.len(), 1);
        store.set_sender_approved(gone, true).unwrap();
        let moved = actions.move_contacts(&store, &both, ContactStatus::New);
        assert_eq!(moved.unwrap().0.len(), 2);
        for email in store.contact_emails_after(gone, None, 99).unwrap() {
            let state = ThreadState::at(Mailbox::Trash);
            store.set_thread_state(email.thread_id, state).unwrap();
        }
        let asked = store.trashed().unwrap();
        actions.empty_trash(&store, &asked).unwrap();
        assert_eq!(store.contact(gone).unwrap(), None);
        // The other one's is still there to undo; the one of them alone isn't.
        let Some(Undo::Contacts(undone)) = actions.undo(&store).unwrap() else {
            panic!("the other one's move");
        };
        assert_eq!(undone.len(), 1);
        assert_eq!(undone[0].contact, other.id);
        assert!(store.contact(other.id).unwrap().unwrap().approved);
        assert!(!actions.can_undo());
    }

    #[test]
    fn t_in_spam_deletes_for_good_and_never_moves_to_the_trash() {
        let store = store();
        let mut actions = Actions::default();
        let spam = store.emails(Mailbox::Junk, 10).unwrap();
        let (one, other) = (spam[0].id, spam[1].id);
        let inbox = first(&store, Mailbox::Inbox, |_| true);
        let trashed = first(&store, Mailbox::Trash, |_| true);
        let ask = |ids: &[EmailId]| {
            let asks = any_asks_first(&store, MailAction::Delete, ids).unwrap();
            asks.map(|(ask, _)| ask)
        };
        assert_eq!(ask(&[one]), Some(Ask::Forever));
        assert!(Ask::Forever.loses());
        // Among mail for the Trash, it's what's asked about, wherever it is among them.
        assert_eq!(ask(&[inbox, one]), Some(Ask::Forever));
        assert_eq!(ask(&[inbox, trashed]), Some(Ask::Trash));
        // Not asked, nothing's done to it.
        let refused = actions.perform(&store, MailAction::Delete, one).unwrap();
        assert!(refused.is_none());
        assert_eq!(place(&store, one), Mailbox::Junk);

        actions
            .perform(&store, MailAction::ToggleRead, one)
            .unwrap();
        let deletion = spam_deletion(&store, &[inbox, one, trashed]).unwrap();
        assert_eq!(
            deletion,
            SpamDeletion {
                rows: vec![one],
                doomed: vec![one],
                threads: 1,
                mine: 0,
                others: vec![inbox, trashed],
                to_trash: 1,
            }
        );
        assert!(actions.delete_spam(&store, &deletion).unwrap().is_empty());
        assert_eq!(store.email(one).unwrap(), None);
        // Nothing for ⌘Z to put back; the rest is as it was.
        assert!(!actions.can_undo());
        assert_eq!(place(&store, other), Mailbox::Junk);
        assert_eq!(place(&store, inbox), Mailbox::Inbox);

        // Taken out of Spam while it was asked about, it stays.
        let deletion = spam_deletion(&store, &[other]).unwrap();
        actions
            .perform(&store, MailAction::SortThrough, other)
            .unwrap();
        assert_eq!(actions.delete_spam(&store, &deletion).unwrap(), [other]);
        assert_eq!(place(&store, other), Mailbox::Inbox);
    }

    #[test]
    fn undo_restores_the_original_trash_entry() {
        let store = store();
        let id = first(&store, Mailbox::Inbox, |_| true);
        let thread = store.thread_of(id).unwrap().unwrap();
        apply(&store, MailAction::Delete, id).unwrap().unwrap();
        let mut before = thread_state(&store, id);
        before.trash.as_mut().unwrap().at -= chrono::Duration::days(12);
        store.set_thread_state(thread, before).unwrap();
        let archived = apply(&store, MailAction::Archive, id).unwrap().unwrap();
        revert(&store, &archived).unwrap();
        assert_eq!(thread_state(&store, id), before);
    }

    #[test]
    fn delete_to_the_trash_and_out_of_it() {
        let store = store();
        let id = first(&store, Mailbox::Inbox, |email| !email.seen);
        let done = apply(&store, MailAction::Delete, id).unwrap().unwrap();
        assert_eq!(done.to, Some(Mailbox::Trash));
        assert_eq!(place(&store, id), Mailbox::Trash);
        assert!(!seen(&store, id));
        revert(&store, &done).unwrap();
        assert_eq!(place(&store, id), Mailbox::Inbox);
        // In the Trash, t does nothing (it doesn't put it back); s takes it to the inbox.
        apply(&store, MailAction::Delete, id).unwrap().unwrap();
        assert!(apply(&store, MailAction::Delete, id).unwrap().is_none());
        assert_eq!(place(&store, id), Mailbox::Trash);
        let out = apply(&store, MailAction::SortThrough, id).unwrap().unwrap();
        assert_eq!(
            (out.to, out.label.as_ref()),
            (Some(Mailbox::Inbox), "Moved to Sort through")
        );
        assert_eq!(place(&store, id), Mailbox::Inbox);
        assert!(!seen(&store, id));

        // A draft (a thread of its own) can't be archived or marked as spam; t deletes it for
        // good, nothing of the thread it answers moving, and ⌘Z puts it back as it was.
        let draft = first(&store, Mailbox::Drafts, |_| true);
        let before = store.email(draft).unwrap().unwrap();
        let answered = before.in_reply_to.unwrap();
        let answered_before = place(&store, answered);
        for action in [MailAction::Archive, MailAction::GetBackTo, MailAction::Spam] {
            assert!(
                apply(&store, action, draft).unwrap().is_none(),
                "{action:?}"
            );
        }
        let deleted = apply(&store, MailAction::Delete, draft).unwrap().unwrap();
        assert_eq!(
            (deleted.to, deleted.label.as_ref()),
            (None, "Deleted the draft")
        );
        assert_eq!(store.email(draft).unwrap(), None);
        assert_eq!(store.thread_state(before.thread_id).unwrap(), None);
        assert_eq!(place(&store, answered), answered_before);
        assert_eq!(
            store.to_destroy(Purge::All).unwrap(),
            2,
            "nothing of it in the Trash"
        );
        revert(&store, &deleted).unwrap();
        assert_eq!(store.email(draft).unwrap().unwrap(), before);
        assert_eq!(place(&store, draft), Mailbox::Drafts);
        // One in the Trash from before drafts were deleted for good: s puts it back in Drafts.
        store
            .set_thread_state(before.thread_id, ThreadState::at(Mailbox::Trash))
            .unwrap();
        let back = apply(&store, MailAction::SortThrough, draft)
            .unwrap()
            .unwrap();
        assert_eq!(back.label, "Put back in Drafts");
        assert_eq!(back.to, Some(Mailbox::Drafts));
        assert_eq!(place(&store, draft), Mailbox::Drafts);
        // As mine goes back to Sent.
        let sent = first(&store, Mailbox::Sent, |_| true);
        apply(&store, MailAction::Delete, sent).unwrap().unwrap();
        apply(&store, MailAction::SortThrough, sent)
            .unwrap()
            .unwrap();
        assert_eq!(place(&store, sent), Mailbox::Sent);
    }

    #[test]
    fn a_move_to_where_a_thread_is_already_does_nothing() {
        let store = store();
        let summary = |id| store.summary(id).unwrap().unwrap();
        let id_in = |mailbox, pick: &dyn Fn(&EmailSummary) -> bool| first(&store, mailbox, pick);
        let archived = id_in(Mailbox::Archive, &|_| true);
        let later = id_in(Mailbox::Later, &|_| true);
        let inbox = id_in(Mailbox::Inbox, &|_| true);
        let junk = id_in(Mailbox::Junk, &|_| true);
        let blocked = id_in(Mailbox::Blocked, &|_| true);
        let news = id_in(Mailbox::News, &|_| true);
        let news_archived = id_in(Mailbox::NewsArchive, &|_| true);
        let read_later = id_in(Mailbox::ReadLater, &|_| true);
        let trashed = id_in(Mailbox::Trash, &|_| true);
        let approved = id_in(Mailbox::Inbox, &|email| email.sender_approved);
        let cases = [
            (MailAction::Archive, archived),
            (MailAction::GetBackTo, later),
            (MailAction::SortThrough, inbox),
            (MailAction::Spam, junk),
            (MailAction::Block, blocked),
            (MailAction::SortThrough, news),
            (MailAction::Archive, news_archived),
            (MailAction::GetBackTo, read_later),
            (MailAction::Delete, trashed),
            (MailAction::ApproveSender, approved),
        ];
        for (action, id) in cases {
            let before = (summary(id), store.pending_changes(id).unwrap());
            assert!(apply(&store, action, id).unwrap().is_none(), "{action:?}");
            let after = (summary(id), store.pending_changes(id).unwrap());
            assert_eq!(
                (after.0.mailbox, after.0.seen, &after.1),
                (before.0.mailbox, before.0.seen, &before.1),
                "{action:?}"
            );
            let asks = asks_first(&store, action, id).unwrap();
            assert!(asks.is_none(), "{action:?}");
        }
        assert_eq!(MailAction::Archive.code(), "archive");
    }

    #[test]
    fn m_on_a_row_reads_the_whole_thread_or_its_newest_unread_again() {
        let store = store();
        let contract = contract(&store);
        let thread = store.thread(contract).unwrap();
        let proposal = thread[0].id;
        store.set_seen(proposal, false).unwrap();
        let read = apply(&store, MailAction::ToggleThreadRead, contract)
            .unwrap()
            .unwrap();
        assert_eq!(read.label, "Marked as read");
        assert!(thread.iter().all(|email| seen(&store, email.id)));
        let unread = apply(&store, MailAction::ToggleThreadRead, contract)
            .unwrap()
            .unwrap();
        assert_eq!(unread.label, "Marked as unread");
        // Its newest that came in, not mine.
        assert!(!seen(&store, contract));
        assert!(seen(&store, proposal) && seen(&store, thread[1].id));
        revert(&store, &unread).unwrap();
        revert(&store, &read).unwrap();
        assert!(!seen(&store, contract) && !seen(&store, proposal));
    }

    #[test]
    fn read_and_unread() {
        let store = store();
        let id = first(&store, Mailbox::Inbox, |email| !email.seen);
        let done = apply(&store, MailAction::ToggleRead, id).unwrap().unwrap();
        assert_eq!(done.label, "Marked as read");
        assert!(!done.moved());
        assert!(seen(&store, id));
        assert_eq!(store.pending_changes(id).unwrap(), ["seen=1"]);
        let done = apply(&store, MailAction::ToggleRead, id).unwrap().unwrap();
        assert_eq!(done.label, "Marked as unread");
        assert!(!seen(&store, id));
    }
}
