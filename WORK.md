# Work

What's left to do, and what was decided and checked lately. See [TASK.md](TASK.md) for the brief and Git history for older entries. The VM runs named here are kept by `script/prune-e2e-runs`.

## Pending

### Waiting for the operator

- [ ] The installed app is signed with a certificate now: install a build, choose Always Allow when macOS asks about the token, then install a build from a later commit. It shouldn't ask again.
- [ ] Rune or gpui: [doc/rune-vs-gpui.md](doc/rune-vs-gpui.md) advises keeping the Mac app on gpui. Its next step, the editor on an iPhone, is paused with the rest of the iPhone work. The core is a crate of its own now (Phase 8), which either way needs. The decision is the operator's.
- [ ] Senders HEY had screened out may be among those the import approved, and so be cards in Fastmail's address book: nothing in the export tells them apart.
- [ ] HEY's vCard export has 156 people with no mail in the mbox. They could be made contacts, but approved they'd be Fastmail cards.
- [ ] IMAP, SMTP and several accounts are planned in [doc/imap.md](doc/imap.md). Four decisions at its end are the operator's, and its first phase needs a Gmail account to ask.

### Sync and Fastmail

- [ ] Don't raise a record's `FORMAT` before every Mac has 1.4.0: an older version writes its own content over a record it can't read.
- [ ] A message sent right after a save whose answer was lost can leave that saved copy in the server's Drafts: sending gives the message a new Message-ID, so the two aren't matched.
- [ ] A refused token is tried again every 5 minutes, and nothing but Settings says so.
- [ ] A draft whose attached file is gone from the disk is saved on the server without it.
- [ ] A record of a kind this version doesn't know comes in as mail, on a Mac not updated yet.
- [ ] The token is read from the Keychain on the main thread as the app starts, so a password question holds the window up.
- [ ] The News rule hasn't been seen to file a delivery. It takes mail from someone in the News group, with the rule pasted in Fastmail, and shows whether `INBOX.News` is the right folder name.
- [ ] Fastmail's upload and attachment limits, as its session states them, weren't checked: only Stalwart's.
- [ ] Mine in a mailbox other than Sent reads as mail that came in from me (`place_on_server` goes by the mailbox alone), and approves no one I wrote to. `--import` puts mine in Sent; another service's import may not.
- [ ] A message the server refused can't be edited: it's tried again until it's sent or put in the Trash.
- [ ] The Wavelope mailbox shows in Fastmail's web sidebar and iPhone app though it's unsubscribed. Whether Fastmail can hide a folder, and whether its own search finds the records, wasn't looked at.
- [ ] Whether `$junk` and `$notjunk` teach Fastmail's spam filter is unknown. Left as it is, the operator's decision.
- [ ] An upload reads the whole file into memory (`Client::upload_counting`).
- [ ] The installed app had sockets to other hosts, likely remote images, in `CLOSE_WAIT`: closed by the server, never by the app. Not looked into.

### App

- [ ] Two databases in one folder share its `Attachments/`, and the sweep at launch could clear the other's files. Seen in the code, not tried.
- [ ] Search stops at 200 threads and says "200 messages" as if that were all.
- [ ] The time a message has been read counts down in a window behind another, and under a question.
- [ ] Bound `MailList::reload` around the selection, and page Sort through and Get back to, or show when the drawer's count is over `INBOX_LIMIT` (2,000).
- [ ] An empty Sort through with no account says "All sorted.": say where the account goes (Settings) instead.
- [ ] `threads.arrived_at` goes by this Mac's clock: set back, what came since stays longer in Spam's 30 seconds; set forward, it goes sooner.
- [ ] `x` done from my own message's row stays on `⌘Z`'s stack after its thread's spam is deleted for good. Undone, it moves the thread, only mine now, back where it was.

### Reading and writing

- [ ] A thread opened at a message further down is put at it once. A long picture in a message above, loaded after that, pushes it off the page, and the page doesn't follow. Seen off screen (`long-picture`) while fixing the countdown.
- [ ] What's read as mail comes in reaches only new mail: the review's fixes to hidden text, quotes, previews and names don't change mail already here.
- [ ] A file attached is copied on the main thread: one on a slow disk holds the window up.
- [ ] A forward's date in another language (`po 29. 9. 2025 o 10:30`) shows as written: read the Slovak and Czech forms.
- [ ] A forward's own attachments aren't told apart from the message's: all are listed at the end of the last forward.
- [ ] A reply's quote and a forward keep small square icons: only decoration is left out of them (`format.rs`).
- [ ] A small square image whose HTML doesn't say its size is fetched before it's left out. Only approved senders' and mine load at all.
- [ ] Sign-offs not made fainter: on the closing's line ("Thanks, Tom"), with punctuation ("Tom."), a nickname, initials, or above another last line ("Sent from my iPhone"). The list's preview shows the sign-off.
- [ ] Something written under a reply's quote, or between its parts, is sent with the signature after it, while the sheet shows the signature above the quote. Seen in the code, not tried.
- [ ] A `-- ` line in a quote makes everything after it faint, the reply's own lines under it too.
- [ ] A picture in a link has only the image's menu: nothing copies its link's URL.
- [ ] While writing, a link has no Copy URL and shows no URL under the mouse. `⌘K` with nothing selected outside a link does nothing.
- [ ] The link popup's field types in the message's keyboard, where a URL may want U.S.
- [ ] Save to Downloads and Use as Contact's Picture fetch an image from the web again: its bytes aren't kept once it's decoded.
- [ ] What goes wrong with an image in a forward is said under the message's own text.
- [ ] A forwarded message's From is blank for a sender whose contact has no name: it should be their address.

### Small things on screen

- [ ] A question about a row still flying back asks in the middle of the window, then moves beside it once it lands (`x` straight after `⌘Z`).
- [ ] In a message's own window a question's tail is a little low beside the smaller picture.
- [ ] The Settings field for small squares saves as it's typed: 128 saves 1, 12, then 128.
- [ ] A contact picture's background is one color, so a gradient can show a seam zoomed out.

### Import

- [ ] A message deleted for good after an import comes back with a newer export, and mail a newer export no longer has stays: Wavelope keeps no list of what it imported.
- [ ] The newsletter and notice rules (`is_news`, `is_notice`) were tuned on one export, in English, Slovak and Czech.

### Tests and other projects

- [ ] Dependabot's monthly look at the crates fails with "No Cargo.toml!": a bug of its own with grouped updates where the root package is the workspace's root too ([dependabot-core#17352](https://github.com/dependabot/dependabot-core/issues/17352), a fix proposed in #17447). Look at its next run once that's in. The actions' updates work.
- [ ] Not covered: a drop from Finder in the VM (off screen, gpui's own events are used), the Downloads stack's bounce, and going straight from one link onto the next.
- [ ] The `window_state.rs` in another project, which Wavelope's came from, likely has the two faults fixed here: a move to another display saved under the old one, and macOS's own moves remembered as displays come and go.
- [ ] Another project's copy of the e2e kit may not have the `log_since` fix (94ae2f9): vendor it there with the skill's `bin/vendor`, then run its suite.

## Done

### 2027-01-02 — A long message is marked read sooner at its end

- [x] A message whose end was off the page, and that's been stayed on for 3 seconds for each page of it (at least 3) before that's reached, is marked read 1.25 seconds after, not 2.35. The rule is the core's (`sheet::mark_read_after`).
- Decided by the operator: how long it has to be stayed on goes by its length, not a fixed 5 or 10 seconds.
- The time counts from when the message opened or became the current one in its thread, and starts over when its page is gone back to. A short message whose end a picture above it pushed off the page counts as one page.
- [x] Checks: 830 Rust tests; 3,254 off screen; VM core, `attachment` and `new-sender` 308, 0 failed, the pictures looked at.

### 2027-01-01 — No empty line over the signature while writing

- [x] A reply and a forward had an empty line under what's written, over the signature, that isn't sent: the one that sets the text apart from the quote or the message forwarded, left in the text when those are taken out of it. `Rich::split_reply_quote` and `split_forward` leave it out now, and `with_quote` puts it back, so drafts and what's sent are as before. The signature is 18 points under the text, as in a new message, and 16 once it's sent.
- Empty lines typed at the end still show while writing, and aren't sent, as before. Blank lines in the text stay a whole line while writing and half of one when read.
- `↓` on the text's last line goes straight to the quote shown or the files, and a reply's draft opens with the cursor at the end of its text, as other drafts do.
- [x] Checks: 829 Rust tests; 3,238 off screen; VM core, `attach` and `sent-thread` 297, 0 failed, the pictures looked at.
- Released as 1.5.1 at the operator's word, without waiting for a feature.

### 2026-12-31 — Marked read after 2.35 seconds, and `⌫` deletes (`power-through`, merged)

- [x] A message is marked read 2.35 seconds after its end is on the page (`MARK_READ_AFTER`), not 3. The dots of Latest news and Spam still take 3 seconds, and a drawer that comes up for a move still stays 3.
- [x] `⌫` does as `t`, in a message's own window too. It was taken out on 2026-12-27, when `t` came in its place, and is back beside it at the operator's word. In a text field it deletes text, as before. `⌦` still does nothing.
- [x] `⌘⌫` on the Trash's or Spam's list is its "Permanently delete all" and asks the same. With the button out of sight it asks in the middle of the window, and the list doesn't move. On a thread open there it does nothing: "Permanently delete this thread" has no key.
- [x] TASK.md has only what isn't built: every phase, Power through, the tabs' dots and the styled forwards are taken out. What each asked for is in Git history.
- [x] Checks: 829 Rust tests; 3,238 off screen; VM core and `spam` 284, then `drawers`, `relaunch`, `attachment` and `new-sender` 99 with the real `⌫` and `⌘⌫`, 0 failed, the pictures looked at. The full VM run before the merge: 625, 0 failed.
- Merged, and released with Power through as 1.5.0.

### 2026-12-31 — Power through a list (`power-through`, merged)

- [x] `p` and `P` go through a list thread by thread. Without it, sorting an open thread goes back to the list now, with the row that took its place selected.
- Decided by the operator: of the seven ways in [references/power-through.html](references/power-through.html), the second, on the open drawer. It's gold, as recommended there, and has no "more" beside it: the drawer has its count.
- Decided while building, for the operator to say otherwise:
  - The same key ends it and stays on the thread, the other turns it round, and Escape ends it on the list. So does going to another list or page.
  - After the last thread that way it ends. It doesn't start over with those skipped, as sorting did before.
  - `q` in Spam goes on too while it's on. Without it, the page still stays with what's taken out.
  - "Permanently delete this thread" in the Trash goes on as sorting does. `p` does nothing in Drafts.
  - `⌘Z` opens the thread sorted last again, with it on if it was. Without it too, from the list.
  - The next page comes from below going down, from above going up. The list doesn't slide: it's under the thread as that fades.
- [x] Checks: 829 Rust tests; 3,226 off screen, 67 of them a scenario of its own (`power-through`); VM core 264 and `new-sender`, `spam` and `window` 77, 0 failed, the pictures looked at.
- Merged, after a full VM run, and released as 1.5.0.

### 2026-12-31 — The review's twenty-three questions, decided as recommended

- [x] The operator took every recommendation. Each is a commit, or part of one, from 3b1bebc on. The questions themselves, `doc/open-questions.md`, are left to Git. What was decided:
  - **Spam:** as someone stops being a spammer, what `x` took to Spam goes back where it was, with what came for the inbox since. What the server's filter put there stays. Mail of a spammer's from before this release can't be told from the filter's, so it stays too.
  - **`⌘Z`** leaves a thread that mail came in to since, and says so.
  - **Drafts:** one that's gone as it's written is said over the band, and the first `⌘Return` only points at that. One edited on two Macs is kept twice.
  - **Contacts on two Macs** are merged by field, from what the server had. The later change wins, by when it was made and not when it was written, and Blocked wins over anything. Two Macs writing the same revision at the same moment still conflict as a whole.
  - **Recovery:** `--restore-to` works with the database missing or damaged. What's there is moved aside, and its queue is looked for on the server first. A restore keeps drafts' files for a day and clears the agents' questions. `secure_delete` is on: pages freed before are only cleared as they're used again, or by `Wavelope --vacuum`.
  - **Security:** what macOS would run is shown in the Finder. A link that says another address has its host after it. A lookalike domain has its `xn--` form on a new sender's line. Images and logos never come from this Mac or the local network. The app is signed with the hardened runtime, ad hoc builds too: a test library that loaded into it before is refused. Dependabot looks after the crates, but for gpui.
  - **A contact's editor** asks before changes are lost, whichever way it's left. Quitting from the Dock or by logging out can't ask. With rows marked on their page, `q`, `s` and `e` act on the rows.
  - **A message's own window** has its own `⌘F`, and a thread has one such window.
  - **An app that can't start** says why in an alert, if macOS opened it.
  - **Messages that couldn't be brought in** are counted in Settings. Another version tries them again, once. Those left out before this release aren't counted.
  - **A conversation deleted whole** is one thread in a new Mac's Trash. One already there in pieces stays so.
  - **A quote that ends a message** is folded only in an answer, or where a line says who wrote it. That goes for what comes in too.
  - The language buttons have no chevron.
- [x] Checks: 872 Rust tests; 22 live; 3,148 off screen; VM full 619, 0 failed, its pictures looked at. The hardened runtime was tried on scratch copies, with a library put in by `DYLD_INSERT_LIBRARIES`: refused with it, loaded without.
- [x] Released as 1.4.0, with the review's fixes, which had waited for a feature.

### 2026-12-31 — A review of all the code, and what it found fixed

- [x] Asked for by the operator: all of `core/`, `src/`, the scripts and the docs reviewed for security, bugs, idiomatic Rust and code smells, in eight parts, and what was found fixed, each with a test where one can show it. Git history has them one by one, from 1420050.
- The ones that mattered most:
  - **Sync:** one message with an impossible date stopped it for good. A block made on one Mac was undone by another. A slow network downloaded the same batch for ever. No mail went out after the account's identity was made anew.
  - **Mail that came in:** a small message could take all the memory, or hours, to read, and an SVG could crash the app. An attachment's row could show another name than its file has.
  - **Store:** `⌘Z` could hide an answer come in since, or leave a blocked sender's new mail on the wrong side.
  - **Lists:** after a contact's page, `q`, `s` and `e` acted on that contact, not on the row selected.
  - **Writing:** one draft could be open in two editors, the older writing over the newer.
  - **Recovery:** the archiver dropped SQLite's locks on the open database. A restore could drop a message that was never sent.
- What decides rather than draws moved to the core: `sheet.rs`, `attachments.rs`, `original.rs`, `writing.rs`, and what typing makes a list, a quote or a link.
- The account's token has a type of its own, `Token`, which never prints.
- [x] Docs: this file is down from 11,300 words to about 3,500, the older entries left to Git. Rune's, IMAP's, the Trash's and the attachments' write-ups say what was decided and on what.
- [x] Tests: the VM's scenarios leave to the off-screen ones what those check too, 669 checks down to 612, and a full run takes a quarter less time. The off-screen ones wait less.
- Found by reading and left for the operator to decide: twenty-three questions, decided since (above).
- [x] Checks: 791 Rust tests; 22 live; 3,077 off screen; VM full 612, 0 failed, its pictures looked at. By hand, not tried: an image opened in a real browser, and a link pressed hard in the original.
- One more was found only by looking at the VM's pictures: the shortcuts panel drew a fifth key over what it does.
- SVGs that use filters aren't drawn any more, as nothing bounds what one takes: about 4% of 738 found on this Mac.
- Not released: fixes alone wait for the next feature.

### 2026-12-31 — A forward's message in its box while it's written (`styled-forwards`, merged)

- [x] The message forwarded is under the signature in the box it has once it's sent and read, with its memo, a box under it for each one forwarded in it, and can't be edited (a5d0cd3). The mockup: [references/forward-writing.html](references/forward-writing.html).
- Decided by the operator: it can't be taken off, and the files' place was left to me. They're in the last forward's box, mine with the original's, as when it's read.
- Its images are drawn where the original's load now, and are chips elsewhere. They follow its sender being approved or blocked, or it moving to Spam, as it's written. A photo removed from the files goes from the message forwarded too.
- Its text never takes the keyboard. Taking it and giving it back after a click left it there after a right-click on a link, and typing went nowhere.
- A draft whose forwarded header was edited in an older version, so it no longer reads as a forward, keeps it all as text to edit. What's sent and how a draft is kept are as before.
- [x] Checks: 704 Rust tests; 2,988 off screen; VM full 669, 0 failed.
- [x] Merged and released as [v1.3.0](https://github.com/wavelopecom/wavelope/releases/tag/v1.3.0), once CI passed on it.

### 2026-12-31 — The sync connects again as the Mac wakes, and every 30 seconds offline

- [x] Reported by the operator: after a night asleep, the installed app brought in no mail for minutes, until it was quit and opened again. Its log had the cause. The network was gone at each of the Mac's short wakes, so the wait before the next try had doubled to its 5 minutes, and that wait doesn't count the time asleep. Nothing told the sync the Mac was awake.
- [x] macOS's wake notification ends the wait, starts the backoff again from 2 seconds and drops the connections from before the sleep (00dbe79).
- [x] Decided by the operator: the wait doubles to 5 minutes only for a server that answers, busy or refusing the token. Not reached at all, it's tried after 2, 4, 8 and 16 seconds, then every 30 (2807383). That covers a network that comes back while the Mac is awake too. The same failure again isn't logged.
- [x] Checks: 703 Rust tests; 22 live; 2,947 off screen. The VM wasn't run: another VM had the memory, and nothing on screen changed. Not tried with a real sleep: a test posts the notification to the app's own observer, and another wakes an offline sync.
- [x] Released with the next feature, in [v1.3.0](https://github.com/wavelopecom/wavelope/releases/tag/v1.3.0).

### 2026-12-30 — Phase 8.3: company logos for approved contacts

- [x] An approved contact without a picture shows the logo their domain publishes for its mail (BIMI), and a contact's page says where their picture is from (9db23fe). How it works: [doc/contact-logos.md](doc/contact-logos.md).
- Decided by the operator: BIMI only, and a picture chosen here always goes first.
- Changed from the plan: logos are kept by domain, not by address, so whose shows follows from the contacts alone. Contacts with a picture of their own are looked up too, so taking it off shows the logo at once. A record's `lps=` isn't read. Without a network, macOS's resolver says of every name that it has no records, so a domain with none is checked against one that has some before it counts as having no logo.
- A row in a list shows the logo even for a message that may not be from them. Only the message's own page shows their face.
- [x] Checks: 699 Rust tests; 22 live; 2,947 off screen, 51 of them the new `logos`; VM full 669, 0 failed. By hand, against real DNS: three well-known brands' logos found and drawn, and none for a domain without one.
- [x] Merged and released as [v1.2.0](https://github.com/wavelopecom/wavelope/releases/tag/v1.2.0), once CI passed on it.
- 1.1.0's off-screen job on `main` hung again, in the step that installs Rust, before any of our tests: the runner froze, not the scenarios. The 45-minute limit didn't stop it, only cancelling it did.

### 2026-12-30 — 1.0.0 and 1.1.0 released, and the VM stops itself

- [x] [v1.0.0](https://github.com/wavelopecom/wavelope/releases/tag/v1.0.0), once CI passed on it, and [v1.1.0](https://github.com/wavelopecom/wavelope/releases/tag/v1.1.0), with About Wavelope. The operator had 1.1.0 published without waiting for CI. The release workflow drafts nothing for a version that's already published (607eed8).
- [x] CI's off-screen job hung for over 30 minutes in two runs that day, the first of 1.0.0's among them, and passed when run again. GitHub kept no log of the first, so that the runners froze is a guess. They run 3 scenarios at once now, not 6, and a job is stopped after 45 minutes (9200112).
- [x] Asked for by the operator: the shared VM stops itself after 30 minutes unused (1352c52, `script/e2e/kit/vm-idle`, from the skill's kit). A run, `script/vm/start` or a shell open in it is use. `E2E_VM_IDLE` gives other minutes, or `never`.
- A run that had to start the VM never let go of its lock, as the VM's own process had it too: the next run would have waited an hour for it. Fixed in the same commit.
- [x] Checks: the VM stopped after its minute with `E2E_VM_IDLE=1`, not while a shell was open, and a start asked for as it stopped waited and started it again. VM core, from a stopped VM, 270, 0 failed, and the lock was free after it. 2,896 off screen, also with 3 at once.

### 2026-12-30 — About Wavelope

- [x] Asked for by the operator: About Wavelope, first in the app's menu, opens macOS's own panel with the icon, the version and the license (5cad1ef). A build that isn't a release's own has its commit in brackets after the version.
- The panel isn't one of gpui's windows, so ⌘W would have gone to the window under it. The menu's Close Window is an action of its own now, which closes the panel while it has the keyboard, and is ⌘W otherwise (`about.rs`).
- With `v1.0.0` tagged, `git describe` names a build by its release (`v1.0.0-2-g0a1b2c3`), which the VM's check of the log's first line didn't take. It does now.
- [x] Checks: 679 Rust tests; 2,896 off screen; VM core, `window`, `installed` and `settings`, 0 failed once that check was put right and `relaunch` run again. The live sync tests weren't run again, as nothing in the core changed.

### 2026-12-30 — Releases, from 1.0.0, and why CI failed

- [x] Asked for by the operator: a version tag has CI run and a source-only release drafted (`.github/workflows/release.yml`), and every feature that reaches `main` is released. The steps are in [doc/development.md](doc/development.md#releases), the rule in AGENTS.md. Both crates' version is in one place, `[workspace.package]` in `Cargo.toml`.
- Decisions, defaults not asked about: a feature raises the minor version. Fixes alone wait for the next feature unless asked for, and changes to tests, docs or tools alone aren't released. The agent that finishes the feature writes the notes and publishes the release.
- [x] CI failed twice on `main` in `empty-spam`: its window is 959 points high, 1050 on this Mac, and with one more group of dates in Spam that day the button was under the drawers. A scenario had failed for the same reason the day before. The tests' window is 959 high everywhere now, which failed here just as it did there, and the scenario scrolls to its button (fb14881). CI passes with it.
- [x] Checks before 1.0.0: 678 Rust tests; 22 live; 2,891 off screen; VM full 659, 0 failed.

### 2026-12-30 — The Dock's badge counts new senders too

- [x] Asked for by the operator: unread mail from new senders in Sort through counts on the Dock's badge. Settings has a new section, Dock, with a switch that leaves it out, on to start with. The badge follows at once (c7f39f5).
- Decision, a default not asked about: the switch is each Mac's own, as the theme is, not one of the settings kept on the server. Sharing it needs a migration, as small square images did (29).
- [x] Checks: 678 Rust tests; 2,891 off screen; VM core and `settings` 277, 0 failed. The 22 live tests weren't run, as nothing in the sync changed. The switch itself is only tried off screen; the VM checks the badge with it on.

### 2026-12-30 — A new sender goes with the last of their mail

- [x] Asked for by the operator: a new sender's contact is deleted once all their mail is deleted for good, from the Trash or Spam, after 30 days or by the server (62105ca). Mail in the Trash still counts. Their page, if open, goes back to where it was opened from, and `⌘Z` no longer has their moves between drawers.
- [x] Migration 36 deletes the new senders left with no mail from before, as the operator asked. It passes over a database whose account's mail is still coming in, as theirs may be on its way, and isn't tried again there.
- Decision, a default not asked about: a new sender with a picture or an edited name goes too, with a tombstone for the other Macs. Approved, blocked and spammers stay, as before.
- [x] Checks: 677 Rust tests; 22 live; 2,882 off screen; VM core and `contacts` 339, 0 failed. The VM ran before the migration was added, which only the Rust tests cover.

### 2026-12-30 — A long address on a contact's card is shown whole

- [x] Found by the operator: an address with a hyphen and a long rest showed only up to the hyphen. It wrapped there, and the card cut off every row but the first. It now takes as many rows as it needs, over a page and on the contact's page (1878a8b).
- Decision, agreed with the operator: an address is never cut, as its end, the domain, says who wrote. A name or company too long stays on one line and ends in “…”; dragged across, it's copied whole.
- The card's row on a contact's page is measured as it's drawn (`MailList::fit_card`), so it follows the window's width.
- [x] Checks: 673 Rust tests; 2,858 off screen; VM core and `contacts` 339, 0 failed.
