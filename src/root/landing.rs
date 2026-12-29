//! Where the page goes for what was just done to show on it. What ⌘Z puts back (and ⇧⌘Z does
//! again) shows where it is, if the page shows it already; if not, the page goes to the list it's
//! in now, or a contact's group, it selected there. A message discarded as it was written is
//! written on again. And a reply gone on with from Drafts, once sent, is under Sent.

use gpui::{Context, Window};

use super::{Page, Root};
use crate::LogErr;
use crate::mail::ContactMove;
use crate::mail_list::ListMode;
use crate::navigation::Tab;
use crate::store::{ContactId, EmailId, Mailbox, StoreContext as _};

impl Root {
    /// The page shows one of messages `ids`: the thread open has it, or the list its row.
    pub(super) fn shows_any(&self, ids: &[EmailId], cx: &gpui::App) -> bool {
        match &self.page {
            Page::Email(view) => ids.iter().any(|&id| view.read(cx).shows(id)),
            Page::List => self.list.read(cx).first_of(ids, cx).is_some(),
            _ => false,
        }
    }

    /// To the list messages `ids` are in now (the first one's, if they're in several), the highest
    /// of their rows selected: it, and the others' rows. `None` if they're gone, or what was being
    /// written couldn't be kept. Logged `went to email N in MAILBOX`.
    pub(super) fn go_to_mail(
        &mut self,
        ids: &[EmailId],
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<(EmailId, Vec<EmailId>)> {
        let first = ids.iter().find_map(|&id| {
            let email = cx.store().email(id);
            email.log_err("read a message").flatten()
        })?;
        // What's done to mine moves its thread: it's in its drawer, if that's in one. Under
        // Writings, it's in Sent all the same (but in the Trash).
        let mailbox = match first.thread_mailbox {
            Some(drawer) if self.section != Tab::Writings || drawer == Mailbox::Trash => drawer,
            Some(drawer) if !first.is_outgoing() => drawer,
            _ => first.mailbox,
        };
        self.set_tab(mailbox, window, cx);
        if !matches!(self.page, Page::List)
            || *self.list.read(cx).mode() != ListMode::Mailbox(mailbox)
        {
            return None;
        }
        let rows = self.list.update(cx, |list, cx| {
            let rows = list.rows_loading(ids, cx);
            if let Some(&row) = rows.first() {
                list.select(row, cx);
            }
            rows
        });
        let (&row, others) = rows.split_first()?;
        log::debug!("went to email {row} in {}", mailbox.code());
        Some((row, others.to_vec()))
    }

    /// The page shows one of contacts `moves` moved: their card on the index, or their page.
    pub(super) fn shows_contacts(&self, moves: &[ContactMove], cx: &gpui::App) -> bool {
        let moved = |id: ContactId| moves.iter().any(|moved| moved.contact == id);
        match &self.page {
            Page::Contacts => self.contacts.read(cx).ids().into_iter().any(moved),
            Page::List => (self.list.read(cx).contact()).is_some_and(|contact| moved(contact.id)),
            _ => false,
        }
    }

    /// To the index of the group contacts `moves` are in now (the first one's), the first
    /// selected: whether it did.
    pub(super) fn go_to_contacts(
        &mut self,
        moves: &[ContactMove],
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let Some(id) = moves.first().map(|moved| moved.contact) else {
            return false;
        };
        let contact = cx.store().contact(id).log_err("read a contact").flatten();
        let Some(contact) = contact else {
            return false;
        };
        self.show_contact_group(contact.status(), window, cx);
        if !matches!(self.page, Page::Contacts) {
            return false;
        }
        self.contacts
            .update(cx, |contacts, cx| contacts.select(id, cx));
        true
    }

    /// Reply `id`, a draft opened from Drafts, was sent, and it's in its thread, on the page: the
    /// page is under Sent now, and back from it is Sent's list, it selected.
    pub(super) fn follow_to_sent(&mut self, id: EmailId, cx: &mut Context<Self>) {
        let in_drafts = !self.in_contacts && self.list.read(cx).shows_drafts();
        if !in_drafts || !matches!(&self.page, Page::Email(view) if view.read(cx).shows(id)) {
            return;
        }
        self.tab = Mailbox::Sent;
        self.list.update(cx, |list, cx| {
            list.set_mode(ListMode::Mailbox(Mailbox::Sent), cx);
            list.select(id, cx);
        });
        // The same page, from another list: in its own place in the history.
        self.history.replace_next();
        log::debug!("email {id}, sent from drafts, is under sent");
        cx.notify();
    }
}
