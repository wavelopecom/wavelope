//! Where each mailbox is in the app: a drawer along the bottom of a tab's pages. The toolbar's
//! tabs are the Inbox, whose drawers are the archive, Sort through (the inbox itself), Get back
//! to, Blocked, Spam and the Trash; Writings, whose drawers are Sent, Drafts and the Trash; News,
//! whose drawers are its archive, the latest news (News itself), Read later, Blocked, Spam and the
//! Trash; and Contacts, no mailbox's, whose drawers are its groups: the approved, the new senders,
//! the blocked, the AI agents and the spammers (`ContactStatus::DRAWERS`). Blocked, Spam and the
//! Trash are the same ones wherever they are, all their mail in them, and show under the tab
//! they're opened from (`Tab::showing`).

use crate::store::{ContactStatus, Mailbox};

/// A drawer along the bottom of a tab's pages: a mailbox's, or one of Contacts' groups.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Drawer {
    Mail(Mailbox),
    Contacts(ContactStatus),
}

impl Drawer {
    /// As the log has it: `drawer CODE at X,Y`.
    pub fn code(self) -> &'static str {
        match self {
            Drawer::Mail(mailbox) => mailbox.code(),
            Drawer::Contacts(group) => group.code(),
        }
    }

    /// It says how many it holds (`Mailbox::counted`; every one of Contacts' groups but
    /// Spammers, which is as Spam's is: `named`).
    pub fn counted(self) -> bool {
        match self {
            Drawer::Mail(mailbox) => mailbox.counted(),
            Drawer::Contacts(group) => group.named_drawer(),
        }
    }

    /// Its key: with ⇧, it opens it from a page of its section (`keys.rs`), and it's on it, in a
    /// keycap. Along the keyboard's left as the drawers are along the page: `a`, `s`, `d` the
    /// first three of the Inbox's, News's and Contacts', Writings' `s` and `d`; Contacts' Agents
    /// `f`; Blocked `e`, Spam `x` (Contacts' Spammers too) and the Trash `t`. Plain, the Inbox's
    /// move a message into them, and News's a newsletter.
    pub fn key(self) -> char {
        match self {
            Drawer::Mail(Mailbox::Archive | Mailbox::NewsArchive)
            | Drawer::Contacts(ContactStatus::Known) => 'a',
            Drawer::Mail(Mailbox::Inbox | Mailbox::Sent | Mailbox::News)
            | Drawer::Contacts(ContactStatus::New) => 's',
            Drawer::Mail(Mailbox::Later | Mailbox::Drafts | Mailbox::ReadLater)
            | Drawer::Contacts(ContactStatus::Blocked) => 'd',
            Drawer::Mail(Mailbox::Blocked) => 'e',
            Drawer::Mail(Mailbox::Junk) | Drawer::Contacts(ContactStatus::Spammer) => 'x',
            Drawer::Mail(Mailbox::Trash) => 't',
            Drawer::Contacts(ContactStatus::Agent) => 'f',
        }
    }

    /// The mailboxes with a dot on their drawer, in its line's color, while there's something new in
    /// them (`Store::has_dot`): Spam, wherever it's a drawer. The others' are on the tabs
    /// (`Tab::dots`).
    pub const DOTS: [Mailbox; 1] = [Mailbox::Junk];

    /// The mailbox whose dot is on it, if it has one.
    pub fn dot(self) -> Option<Mailbox> {
        match self {
            Drawer::Mail(mailbox) => Some(mailbox).filter(|it| Self::DOTS.contains(it)),
            Drawer::Contacts(_) => None,
        }
    }

    /// Its name is on it (`Mailbox::named_drawer`), or only an icon: Spam's, Blocked's, the
    /// Trash's, and Contacts' Spammers, as Spam's.
    pub fn named(self) -> bool {
        match self {
            Drawer::Mail(mailbox) => mailbox.named_drawer(),
            Drawer::Contacts(group) => group.named_drawer(),
        }
    }

    /// What it says it holds, holding `count`: nothing if it isn't counted; empty, a check
    /// (`Drawer::checked_when_empty`); otherwise how many, 0 too (an empty Drafts, an empty
    /// Approved or Blocked).
    pub fn tally(self, count: usize) -> Option<Tally> {
        match count {
            _ if !self.counted() => None,
            0 if self.checked_when_empty() => Some(Tally::Check),
            count => Some(Tally::Count(count)),
        }
    }

    /// Empty, it has a green check in place of its count: Sort through and Get back to, done with
    /// (and News's the same, `Mailbox::checked_when_empty`), and New senders, every one of them
    /// approved or blocked.
    pub fn checked_when_empty(self) -> bool {
        match self {
            Drawer::Mail(mailbox) => mailbox.checked_when_empty(),
            Drawer::Contacts(group) => group == ContactStatus::New,
        }
    }

    /// The tab it's along the bottom of; Blocked, Spam and the Trash, the Inbox (`Tab::of`).
    pub fn tab(self) -> Tab {
        match self {
            Drawer::Mail(mailbox) => Tab::of(mailbox),
            Drawer::Contacts(_) => Tab::Contacts,
        }
    }

    /// Every tab's drawers, in the tabs' order, and each's: those of several tabs' once for each.
    pub fn all() -> impl Iterator<Item = Drawer> {
        Tab::ALL.into_iter().flat_map(Tab::drawer_row)
    }
}

/// What a drawer says it holds (`Drawer::tally`): a check, done with, or how many.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tally {
    Check,
    Count(usize),
}

/// A tab on the toolbar. `⇧1`…`⇧4` show them (`Root::number_row`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Tab {
    Inbox,
    /// Sent, Drafts and the Trash, drawers along the bottom of its pages, and a message being
    /// written on a page of its own.
    Writings,
    News,
    Contacts,
}

impl Tab {
    /// The toolbar's tabs, in their order.
    pub const ALL: [Tab; 4] = [Tab::Inbox, Tab::Writings, Tab::News, Tab::Contacts];

    /// The tab a mailbox shows under, opened from nowhere in particular: Sent and Drafts under
    /// Writings, News's own under News, the rest under the Inbox (Blocked, Spam and the Trash too,
    /// which others have as well: `Tab::showing`).
    pub fn of(mailbox: Mailbox) -> Tab {
        match mailbox {
            Mailbox::Sent | Mailbox::Drafts => Tab::Writings,
            mailbox if mailbox.is_news() => Tab::News,
            _ => Tab::Inbox,
        }
    }

    /// The tab `mailbox` shows under, opened from this one: this one still if it's a drawer of
    /// its, or else its own (`Tab::of`).
    pub fn showing(self, mailbox: Mailbox) -> Tab {
        match self.drawers().contains(&mailbox) {
            true => self,
            false => Tab::of(mailbox),
        }
    }

    /// Tab (`forward`) or ⇧Tab from `mailbox`, open under this tab: the tab's next drawer, or the
    /// one before, around.
    pub fn step_drawer(self, mailbox: Mailbox, forward: bool) -> Mailbox {
        let drawers = self.drawers();
        let Some(index) = drawers.iter().position(|drawer| *drawer == mailbox) else {
            return mailbox;
        };
        let step = if forward { 1 } else { drawers.len() - 1 };
        drawers[(index + step) % drawers.len()]
    }

    /// The mailbox it opens on: Sort through, Sent, the latest news. Contacts is no mailbox's.
    pub fn mailbox(self) -> Option<Mailbox> {
        match self {
            Tab::Inbox => Some(Mailbox::Inbox),
            Tab::Writings => Some(Mailbox::Sent),
            Tab::News => Some(Mailbox::News),
            Tab::Contacts => None,
        }
    }

    /// The mailboxes' drawers along the bottom of its pages, in their order. Contacts' are its
    /// groups (`drawer_row`).
    pub fn drawers(self) -> &'static [Mailbox] {
        match self {
            Tab::Inbox => &Mailbox::DRAWERS,
            Tab::Writings => &Mailbox::WRITINGS,
            Tab::News => &Mailbox::NEWS,
            Tab::Contacts => &[],
        }
    }

    /// Every drawer along the bottom of its pages, in their order: its mailboxes', or Contacts'
    /// groups.
    pub fn drawer_row(self) -> Vec<Drawer> {
        match self {
            Tab::Contacts => ContactStatus::DRAWERS.map(Drawer::Contacts).to_vec(),
            tab => tab.drawers().iter().copied().map(Drawer::Mail).collect(),
        }
    }

    /// The mailboxes with a dot after its name on the toolbar, in their order, each in its line's
    /// color, while there's something for me in them (`Store::has_dot`). Spam's is on its
    /// drawer (`Drawer::dot`).
    pub fn dots(self) -> &'static [Mailbox] {
        match self {
            Tab::Inbox => &[Mailbox::Inbox, Mailbox::Later],
            Tab::News => &[Mailbox::News, Mailbox::ReadLater],
            Tab::Writings | Tab::Contacts => &[],
        }
    }

    /// The tab digit `digit` (1 to 4) shows.
    pub fn numbered(digit: u32) -> Option<Tab> {
        let index = usize::try_from(digit).ok()?.checked_sub(1)?;
        Self::ALL.get(index).copied()
    }

    /// ⌥Tab (`forward`) or ⇧⌥Tab from this tab: the next, or the one before, around.
    pub fn step(self, forward: bool) -> Tab {
        let tabs = Self::ALL;
        let index = tabs.iter().position(|tab| *tab == self).unwrap_or(0);
        let step = if forward { 1 } else { tabs.len() - 1 };
        tabs[(index + step) % tabs.len()]
    }

    pub fn name(self) -> &'static str {
        match self {
            Tab::Inbox => "Inbox",
            Tab::Writings => "Writings",
            Tab::News => "News",
            Tab::Contacts => "Contacts",
        }
    }

    /// As the log has it: `tab CODE at X,Y`.
    pub fn code(self) -> &'static str {
        match self {
            Tab::Inbox => "inbox",
            Tab::Writings => "writings",
            Tab::News => "news",
            Tab::Contacts => "contacts",
        }
    }
}

impl Mailbox {
    /// The inbox's drawers, along the bottom of its pages, as their keys are along the keyboard
    /// (`a`, `s`, `d`): the archive, Sort through (the inbox itself) and Get back to, by name;
    /// then Blocked, Spam and the Trash, each an icon.
    pub const DRAWERS: [Mailbox; 6] = [
        Mailbox::Archive,
        Mailbox::Inbox,
        Mailbox::Later,
        Mailbox::Blocked,
        Mailbox::Junk,
        Mailbox::Trash,
    ];
    /// Writings' drawers: what I've sent, what I'm writing still, and the Trash, where `t` puts
    /// either.
    pub const WRITINGS: [Mailbox; 3] = [Mailbox::Sent, Mailbox::Drafts, Mailbox::Trash];
    /// News's drawers, as the inbox's are, and their keys: its archive, the latest news (News
    /// itself) and Read later (`a`, `s`, `d` on a newsletter), then the inbox's own Blocked, Spam
    /// and Trash.
    pub const NEWS: [Mailbox; 6] = [
        Mailbox::NewsArchive,
        Mailbox::News,
        Mailbox::ReadLater,
        Mailbox::Blocked,
        Mailbox::Junk,
        Mailbox::Trash,
    ];

    /// Its drawer has its name on it: all but Spam, Blocked and the Trash, which have only an
    /// icon.
    pub fn named_drawer(self) -> bool {
        !matches!(self, Mailbox::Junk | Mailbox::Blocked | Mailbox::Trash)
    }

    /// Its drawer says how many it holds: Sort through and Get back to, which are emptied, News's
    /// as theirs are (the latest news, Read later), and Drafts, what's still being written. Not
    /// the archives, which only fill up, nor Sent.
    pub fn counted(self) -> bool {
        self.checked_when_empty() || self == Mailbox::Drafts
    }

    /// Empty, its drawer has a green check in place of its count (`Theme::drawer_check`): Sort
    /// through and Get back to, done with, and News's the same (the latest news, Read later).
    /// Drafts empty says 0.
    pub fn checked_when_empty(self) -> bool {
        matches!(
            self,
            Mailbox::Inbox | Mailbox::Later | Mailbox::News | Mailbox::ReadLater
        )
    }

    /// The name on its drawer, and over its list: the inbox's is Sort through, News's the latest
    /// news.
    pub fn drawer_name(self) -> &'static str {
        match self {
            Mailbox::Inbox => "Sort through",
            Mailbox::News => "Latest news",
            mailbox => mailbox.name(),
        }
    }
}

impl ContactStatus {
    /// Contacts' drawers, its groups: who's approved, who's written but isn't yet (nothing remote
    /// of theirs loads), who's blocked, the AI agents on this Mac, and the new senders whose mail
    /// was marked spam.
    pub const DRAWERS: [ContactStatus; 5] = [
        ContactStatus::Known,
        ContactStatus::New,
        ContactStatus::Blocked,
        ContactStatus::Agent,
        ContactStatus::Spammer,
    ];

    /// Its name is on its drawer; Spammers' has only a shield, as Spam's has (`Drawer::named`).
    pub fn named_drawer(self) -> bool {
        self != ContactStatus::Spammer
    }

    /// The name on its drawer (Spammers' isn't on it: only over its list).
    pub fn drawer_name(self) -> &'static str {
        match self {
            ContactStatus::Known => "Approved",
            ContactStatus::New => "New senders",
            ContactStatus::Blocked => "Blocked",
            ContactStatus::Spammer => "Spammers",
            ContactStatus::Agent => "Agents",
        }
    }

    /// The name over its list, the index: what's approved or blocked is contacts there.
    pub fn heading(self) -> &'static str {
        match self {
            ContactStatus::Known => "Approved Contacts",
            ContactStatus::New => "New senders",
            ContactStatus::Blocked => "Blocked Contacts",
            ContactStatus::Spammer => "Spammers",
            ContactStatus::Agent => "Agents",
        }
    }

    /// As the log has it (`drawer CODE at X,Y`, `title CODE at X,Y`): not the Inbox's Blocked's.
    pub fn code(self) -> &'static str {
        match self {
            ContactStatus::Known => "approved",
            ContactStatus::New => "new senders",
            ContactStatus::Blocked => "blocked senders",
            ContactStatus::Spammer => "spammers",
            ContactStatus::Agent => "agents",
        }
    }

    /// Tab (`forward`) or ⇧Tab from this group: the next of Contacts' drawers, or the one before,
    /// around.
    pub fn step_drawer(self, forward: bool) -> ContactStatus {
        let groups = Self::DRAWERS;
        let index = groups.iter().position(|group| *group == self).unwrap_or(0);
        let step = if forward { 1 } else { groups.len() - 1 };
        groups[(index + step) % groups.len()]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tab_and_shift_tab_go_from_drawer_to_drawer_of_the_tab_s_around() {
        for tab in [Tab::Inbox, Tab::Writings, Tab::News] {
            let drawers = tab.drawers();
            for (index, &drawer) in drawers.iter().enumerate() {
                let next = drawers[(index + 1) % drawers.len()];
                assert_eq!(tab.step_drawer(drawer, true), next, "{tab:?}");
                assert_eq!(tab.step_drawer(next, false), drawer, "{tab:?}");
            }
        }
        // The Trash is the last of each: around to that tab's first.
        use Mailbox::{Archive, NewsArchive, Sent, Trash};
        assert_eq!(Tab::Inbox.step_drawer(Trash, true), Archive);
        assert_eq!(Tab::Writings.step_drawer(Trash, true), Sent);
        assert_eq!(Tab::News.step_drawer(Trash, true), NewsArchive);
        // From a mailbox that's none of its drawers, nowhere.
        assert_eq!(Tab::Writings.step_drawer(Archive, true), Archive);
    }

    #[test]
    fn a_drawer_of_several_tabs_opens_under_the_one_it_s_opened_from() {
        use Mailbox::{Archive, Blocked, Drafts, Inbox, Junk, News, Sent, Trash};
        for mailbox in [Blocked, Junk, Trash] {
            assert_eq!(Tab::of(mailbox), Tab::Inbox);
            assert_eq!(Tab::Inbox.showing(mailbox), Tab::Inbox);
            assert_eq!(Tab::News.showing(mailbox), Tab::News);
            assert_eq!(Tab::Contacts.showing(mailbox), Tab::Inbox);
        }
        assert_eq!(Tab::Writings.showing(Trash), Tab::Writings);
        // Writings has neither Blocked nor Spam.
        assert_eq!(Tab::Writings.showing(Junk), Tab::Inbox);
        // One tab's alone opens under it, from anywhere.
        for from in Tab::ALL {
            for (mailbox, tab) in [
                (Archive, Tab::Inbox),
                (Inbox, Tab::Inbox),
                (Sent, Tab::Writings),
                (Drafts, Tab::Writings),
                (News, Tab::News),
            ] {
                assert_eq!(from.showing(mailbox), tab);
            }
        }
    }

    #[test]
    fn a_drawer_says_how_many_it_holds_0_too_but_sort_through_and_get_back_to_empty_a_check() {
        use Mailbox::{Archive, Drafts, Inbox, Later, Sent};
        for mailbox in [Inbox, Later] {
            assert_eq!(Drawer::Mail(mailbox).tally(0), Some(Tally::Check));
            assert_eq!(Drawer::Mail(mailbox).tally(3), Some(Tally::Count(3)));
        }
        // News's latest news and Read later too.
        for mailbox in [Mailbox::News, Mailbox::ReadLater] {
            assert_eq!(Drawer::Mail(mailbox).tally(0), Some(Tally::Check));
            assert_eq!(Drawer::Mail(mailbox).tally(12), Some(Tally::Count(12)));
        }
        assert_eq!(Drawer::Mail(Drafts).tally(0), Some(Tally::Count(0)));
        assert_eq!(Drawer::Mail(Drafts).tally(2), Some(Tally::Count(2)));
        // New senders, none left, has its check; Approved and Blocked say 0.
        let new_senders = Drawer::Contacts(ContactStatus::New);
        assert_eq!(new_senders.tally(0), Some(Tally::Check));
        assert_eq!(new_senders.tally(4), Some(Tally::Count(4)));
        for group in [ContactStatus::Known, ContactStatus::Blocked] {
            assert_eq!(Drawer::Contacts(group).tally(0), Some(Tally::Count(0)));
        }
        // Not counted: the archives only fill up, Sent too.
        for mailbox in [Archive, Mailbox::NewsArchive, Sent] {
            assert_eq!(Drawer::Mail(mailbox).tally(0), None);
            assert_eq!(Drawer::Mail(mailbox).tally(7), None);
        }
    }

    #[test]
    fn option_tab_goes_from_tab_to_tab_around_contacts_last() {
        use Mailbox::{Archive, Drafts, Junk, Later, Sent};
        assert_eq!(Tab::Inbox.step(true), Tab::Writings);
        assert_eq!(Tab::Writings.step(true), Tab::News);
        assert_eq!(Tab::News.step(true), Tab::Contacts);
        assert_eq!(Tab::Contacts.step(true), Tab::Inbox);
        assert_eq!(Tab::Inbox.step(false), Tab::Contacts);
        assert_eq!(Tab::Contacts.step(false), Tab::News);
        assert_eq!(Tab::Writings.step(false), Tab::Inbox);
        // From a drawer, from the tab it's under.
        for drawer in [Archive, Later, Junk] {
            assert_eq!(Tab::of(drawer), Tab::Inbox);
        }
        for drawer in Mailbox::ALL.into_iter().filter(|mailbox| mailbox.is_news()) {
            assert_eq!(Tab::of(drawer), Tab::News);
        }
        assert_eq!(Tab::of(Sent), Tab::Writings);
        assert_eq!(Tab::of(Drafts), Tab::Writings);
        // The digits: 1 to 4.
        let numbered: Vec<_> = (0..=5).map(Tab::numbered).collect();
        assert_eq!(
            numbered,
            [
                None,
                Some(Tab::Inbox),
                Some(Tab::Writings),
                Some(Tab::News),
                Some(Tab::Contacts),
                None
            ]
        );
        // Each opens on its first list: Sort through, Sent, the latest news.
        let opens: Vec<_> = Tab::ALL.into_iter().map(Tab::mailbox).collect();
        assert_eq!(
            opens,
            [Some(Mailbox::Inbox), Some(Sent), Some(Mailbox::News), None]
        );
    }

    #[test]
    fn sort_through_get_back_to_their_news_drawers_and_drafts_have_counts() {
        use Mailbox::{Drafts, Inbox, Later, News, ReadLater};
        let counted: Vec<_> = (Mailbox::ALL.into_iter())
            .filter(|mailbox| mailbox.counted())
            .collect();
        assert_eq!(counted, [Inbox, News, Drafts, Later, ReadLater]);
        // Only those emptied get a check.
        let checked: Vec<_> = (Mailbox::ALL.into_iter())
            .filter(|mailbox| mailbox.checked_when_empty())
            .collect();
        assert_eq!(checked, [Inbox, News, Later, ReadLater]);
    }

    #[test]
    fn a_tab_has_dots_for_its_own_drawers_that_are_emptied_and_spams_is_on_its_drawer() {
        for tab in Tab::ALL {
            let emptied: Vec<_> = (tab.drawers().iter().copied())
                .filter(|mailbox| mailbox.checked_when_empty())
                .collect();
            assert_eq!(tab.dots(), emptied, "{tab:?}");
        }
        // Under both tabs it's a drawer of; Contacts' Spammers has none.
        let on_drawers = |tab: Tab| -> Vec<_> {
            (tab.drawer_row().into_iter())
                .filter_map(Drawer::dot)
                .collect()
        };
        let on_each = Tab::ALL.map(on_drawers);
        let spam = vec![Mailbox::Junk];
        assert_eq!(on_each, [spam.clone(), vec![], spam, vec![]]);
    }

    #[test]
    fn every_mailbox_is_a_tab_s_drawer() {
        use Mailbox::*;
        // Spam, Blocked and the Trash have an icon for a name.
        let named: Vec<_> = Mailbox::DRAWERS
            .into_iter()
            .filter(|mailbox| mailbox.named_drawer())
            .collect();
        assert_eq!(named, [Archive, Inbox, Later]);
        assert!(Sent.named_drawer() && Drafts.named_drawer());
        let named = Mailbox::NEWS.into_iter().filter(|news| news.named_drawer());
        let names: Vec<_> = named.map(Mailbox::drawer_name).collect();
        assert_eq!(names, ["News archive", "Latest news", "Read later"]);
        for mailbox in Mailbox::ALL {
            let tab = Tab::of(mailbox);
            assert!(tab.drawers().contains(&mailbox), "{mailbox:?}");
            // Each tab opens on a mailbox under it.
            if let Some(opens) = tab.mailbox() {
                assert_eq!(Tab::of(opens), tab);
            }
        }
        assert_eq!(Tab::Writings.drawers(), [Sent, Drafts, Trash]);
        assert_eq!(
            Tab::News.drawers(),
            [NewsArchive, News, ReadLater, Blocked, Junk, Trash]
        );
    }

    #[test]
    fn contacts_drawers_are_its_groups_tab_going_through_them_around() {
        use ContactStatus::{Agent, Blocked, Known, New, Spammer};
        assert_eq!(
            Tab::Contacts.drawer_row(),
            [Known, New, Blocked, Agent, Spammer].map(Drawer::Contacts)
        );
        let names = ContactStatus::DRAWERS.map(ContactStatus::drawer_name);
        assert_eq!(
            names,
            ["Approved", "New senders", "Blocked", "Agents", "Spammers"]
        );
        // Over the index, the approved and the blocked are contacts.
        let headings = ContactStatus::DRAWERS.map(ContactStatus::heading);
        assert_eq!(
            headings,
            [
                "Approved Contacts",
                "New senders",
                "Blocked Contacts",
                "Agents",
                "Spammers"
            ]
        );
        // Spammers is as Spam's drawer: a shield, no name, no count.
        let named = Tab::Contacts.drawer_row().into_iter().map(Drawer::named);
        assert_eq!(named.collect::<Vec<_>>(), [true, true, true, true, false]);
        assert!(!Drawer::Contacts(Spammer).counted());
        assert_eq!(Drawer::Contacts(Spammer).tally(3), None);
        assert!(!Drawer::Mail(Mailbox::Junk).named() && !Drawer::Mail(Mailbox::Junk).counted());
        // Its codes are none of a mailbox's: the log tells their drawers apart.
        for group in ContactStatus::DRAWERS {
            let code = Drawer::Contacts(group).code();
            assert!(Mailbox::ALL.iter().all(|mailbox| mailbox.code() != code));
        }
        assert_eq!(Known.step_drawer(true), New);
        assert_eq!(New.step_drawer(true), Blocked);
        assert_eq!(Blocked.step_drawer(true), Agent);
        assert_eq!(Agent.step_drawer(true), Spammer);
        assert_eq!(Spammer.step_drawer(true), Known);
        assert_eq!(Known.step_drawer(false), Spammer);
        // The others' row: their mailboxes.
        assert_eq!(
            Tab::Writings.drawer_row(),
            Mailbox::WRITINGS.map(Drawer::Mail).to_vec()
        );
        assert_eq!(
            Tab::News.drawer_row(),
            Mailbox::NEWS.map(Drawer::Mail).to_vec()
        );
    }

    #[test]
    fn each_drawer_has_a_key_of_its_own_in_its_section_as_along_the_keyboard() {
        let keys = |tab: Tab| {
            tab.drawer_row()
                .into_iter()
                .map(Drawer::key)
                .collect::<String>()
        };
        assert_eq!(keys(Tab::Inbox), "asdext");
        assert_eq!(keys(Tab::Writings), "sdt");
        assert_eq!(keys(Tab::News), "asdext");
        assert_eq!(keys(Tab::Contacts), "asdfx");
        // The Inbox's and News's first three are the keys that move mail into them.
        assert_eq!(Drawer::Mail(Mailbox::Later).key(), 'd');
        assert_eq!(Drawer::Mail(Mailbox::ReadLater).key(), 'd');
    }
}
