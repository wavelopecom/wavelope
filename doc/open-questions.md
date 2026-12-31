# Questions for the operator

A review of all of Wavelope (2026-12-31) fixed what was plainly wrong. What's here works as it was built, but is inconsistent, or risks something, and changing it is a decision. Each has a recommendation. Take one out once it's decided, and say what was in [WORK.md](../WORK.md).

## Decide first

1. **Mail can be deleted that was never spam.** `x` moves the rest of a new sender's mail to Spam with the message it's pressed on. Approving them later, in Contacts or with `q` on one message, brings back none of the rest, and it's deleted for good after 30 days. Stop blocking does bring everything back. *Recommended:* as someone stops being a spammer, their threads that `x` took to Spam go back where they were, and `⌘Z` undoes that too. What the server's filter put in Spam stays.
2. **A draft open here and sent from another app is sent twice.** The editor never looks whether its draft is still there. Going on with one that was deleted is deliberate, but the app can't tell deleted from sent. *Recommended:* once the draft is gone, say so over the band ("This draft was sent, changed or deleted in another app. Sending makes a new message.") and have the first `⌘Return` only point at that.
3. **A draft edited on two Macs loses one's text without a word.** The Mac that syncs last replaces the other's revision. *Recommended:* when the server's isn't one this Mac made and there are edits here, keep both, the other's as a draft of its own.
4. **What two Macs change on one contact conflicts as a whole.** A name corrected offline a week ago undoes a block made elsewhere since. *Recommended:* merge by field, from what `records.fields` has as the common start, the later change winning where both changed one, and blocked winning over anything.
5. **`⌘Z` moves a thread that new mail has moved since.** Archive a thread, an answer brings it to Sort through, `⌘Z` of something older on it: it goes back to where it was then, the archive or even the Trash, the unread answer with it. *Recommended:* leave a thread where it is if mail came in to it after the action, and say so.
6. **A restore needs a database that can be read.** `--restore-to` is refused when `mail.sqlite` is missing or damaged, which is when it's needed most. Only `--into` works then, and that copy has no account and no queue. *Recommended:* move what's there aside and build the restored database in its place, with its account and queue.

## Security

7. **A double-click opens a program attached to a message.** [attachment-security.md](attachment-security.md) recommends against it, and macOS's quarantine check is all there is. *Recommended:* show what macOS would run (`.app`, `.command`, `.terminal`, `.pkg`, scripts) in Finder instead.
8. **A link can say one address and open another.** `Log in at www.bank.example <https://elsewhere.example/>` in plain text becomes a link that hides where it goes until the mouse rests on it, which the sender's own text didn't. HTML links do the same. *Recommended:* where a link's text looks like an address on another host, show the real host after it, faint.
9. **Lookalike domains aren't pointed out,** such as one with a Cyrillic `а`. *Recommended:* show the `xn--` form beside a domain that mixes scripts, on a new sender's line.
10. **An approved sender's images may come from the local network.** A message can make the Mac send a GET to a router or another device, redirects included. *Recommended:* refuse loopback, private and link-local addresses in the image fetcher. Images from a company's internal host would stop loading.
11. **The installed app runs without the hardened runtime.** Once the Keychain is told Always Allow, another program of the same user may be able to start Wavelope with a library of its own and read the token. Not tried. *Recommended:* try `--options runtime` in `script/install` in the VM, and keep it if everything works.
12. **"Deleted for good" isn't, on this Mac, for about a month.** `Recovery/` keeps every change for 30 days, and the text stays in the database's free pages until they're reused (`secure_delete` is never set). *Recommended:* keep the trade, as the guide and the question before deleting say it, and set `PRAGMA secure_delete = ON` so the free pages don't outlast it.
13. **Dependabot watches the GitHub Actions only,** not the crates that read what strangers send. *Recommended:* add `cargo`, monthly and grouped.

## Inconsistencies

14. **A contact's unsaved edits are dropped without a word** by another tab, Escape, `⌘W` or `⌘Q`, where a message being written is always kept. *Recommended:* ask before leaving, when something was changed.
15. **On a contact's page `q`, `s` and `e` ignore marked rows** and move the contact, where every other key does what it does to those rows. *Recommended:* with rows marked, act on the rows.
16. **Find in a message's own window (`⌘F`) searches in the main window,** which comes forward. *Recommended:* find in that thread. `EmailView` can already, only the field is the main window's.
17. **`o` twice opens the same thread in two windows,** one exactly over the other. *Recommended:* bring the first forward.
18. **An app that can't start says why only on stderr and in the log.** With a newer database, or another copy running, nothing appears from the Dock. *Recommended:* an alert with the same sentence.
19. **A message that couldn't be brought in is said only in the log,** while Settings says all is up to date. *Recommended:* count them, and have Settings say so.
20. **A deleted conversation comes to a new Mac in pieces.** Each message in the server's Trash becomes a thread of its own, so `s` brings back one. Found by reading, not tried. *Recommended:* join the messages of one server thread that are all in the Trash.
21. **The language buttons in Settings and the contact editor have a menu's chevron,** but a click goes on to the next language. *Recommended:* drop the chevron.
22. **After a restore, drafts' files are cleared** if the restored database doesn't name them, so undoing the restore brings back drafts without them. An AI agent is also asked again what was pending then, though it answered since. *Recommended:* don't clear files for a day after a restore, and clear the questions in every restore.

23. **A quote that ends a new message of mine is folded away once it's sent,** as the quote at the end of a reply is, though it's there to be read. *Recommended:* fold it only in a message that answers one, or under a line that says who wrote it.

## To know

- **Don't raise a record's `FORMAT` before every Mac has this review's fixes.** An older version writes its own content over a record it can't read.
- **A message sent right after a save whose answer was lost** can leave that saved copy in the server's Drafts: sending gives the message a new Message-ID, so the two aren't matched.
