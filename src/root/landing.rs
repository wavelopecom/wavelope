//! Where the page goes for what was just done to show on it. What ⌘Z puts back (and ⇧⌘Z does
//! again) shows where it is, if the page shows it already; if not, the page goes to the list it's
//! in now, or a contact's group, it selected there. A message discarded as it was written is
//! written on again. A reply gone on with from Drafts, once sent, is under Sent. And what's taken
//! out of Spam (`q`) is stayed with, in the drawer it went to. A thread mail came in to since is
//! left where it is by both, which a bubble beside it says.

use gpui::{Context, Window};

use super::{Page, Root};
use crate::LogErr;
use crate::confirm::{self, About, Words};
use crate::mail::{self, ContactMove, Done};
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

    /// Undone or redone, of the messages in `group`, some have threads that stay where they are, as
    /// mail came in to them since (`Done::left`): the page goes to them, if it doesn't show them,
    /// and says so beside the first. Nothing flies.
    pub(super) fn left_where_it_is(
        &mut self,
        group: &[Done],
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let (left, moved): (Vec<&Done>, Vec<&Done>) = group.iter().partition(|done| done.left);
        let ids: Vec<EmailId> = (left.iter().chain(&moved))
            .map(|done| done.email_id)
            .collect();
        if let [done] = group {
            self.moved_on
                .pop_if(|moved_on| moved_on.sorted == done.email_id);
        }
        self.list.update(cx, |list, cx| {
            list.reload(cx);
            if let Some(row) = ids.iter().find_map(|&id| list.row_for(id, cx)) {
                list.select(row, cx);
            }
        });
        if !self.shows_any(&ids[..left.len()], cx) {
            self.go_to_mail(&ids, window, cx);
        }
        let about = match &self.page {
            Page::Email(_) => vec![About::Subject],
            _ => (self.list.read(cx).selected().into_iter())
                .map(About::Row)
                .collect(),
        };
        confirm::tell(self, Words::left_where_it_is(left.len()), about, window, cx);
    }

    /// `left_where_it_is`, if any of what was `redone` was: whether it did.
    pub(super) fn redid_beside_new_mail(
        &mut self,
        redone: &mail::Undo,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        match redone {
            mail::Undo::Mail(group) if group.iter().any(|done| done.left) => {
                self.left_where_it_is(group, window, cx);
                true
            }
            _ => false,
        }
    }

    /// Messages `ids` were taken out of drawer `from`, and the page stays with them where they are
    /// now (`Done::followed`): the thread open stays open, or its list goes to the one they're
    /// in, them selected, their envelope flying there out of `from`. False on a list of anything
    /// but `from`'s mail (a search's, a contact's), where they still are.
    pub(super) fn stay_with(
        &mut self,
        ids: &[EmailId],
        from: Mailbox,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let listed = !self.in_contacts && *self.list.read(cx).mode() == ListMode::Mailbox(from);
        match &self.page {
            Page::Email(view) => {
                let open = view.read(cx).thread_id();
                let email = ids.first().and_then(|&id| {
                    let email = cx.store().email(id);
                    email.log_err("read a message").flatten()
                });
                let Some(email) = email else {
                    return false;
                };
                if let Some(to) = email.thread_mailbox.filter(|_| listed) {
                    self.section = self.drawer_keys(cx).showing(to);
                    self.tab = to;
                    self.list.update(cx, |list, cx| {
                        list.set_mode(ListMode::Mailbox(to), cx);
                        list.rows_loading(ids, cx);
                        list.select(email.id, cx);
                    });
                    log::debug!("stayed with email {} in {}", email.id, to.code());
                }
                // The same page, from another list: in its own place in the history.
                self.history.replace_next();
                // Back in the thread it was held out of, or out of it again: that's the page.
                if email.thread_id != open {
                    self.open_email(email.id, window, cx);
                }
                cx.notify();
                true
            }
            Page::List if listed => {
                if let Some((row, others)) = self.go_to_mail(ids, window, cx) {
                    self.fly_back(row, &others, from, cx);
                }
                true
            }
            _ => false,
        }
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
