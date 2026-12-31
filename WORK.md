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

- [ ] Not covered: a drop from Finder in the VM (off screen, gpui's own events are used), the Downloads stack's bounce, and going straight from one link onto the next.
- [ ] The `window_state.rs` in another project, which Wavelope's came from, likely has the two faults fixed here: a move to another display saved under the old one, and macOS's own moves remembered as displays come and go.
- [ ] Another project's copy of the e2e kit may not have the `log_since` fix (94ae2f9): vendor it there with the skill's `bin/vendor`, then run its suite.

## Done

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

### 2026-12-29 — What I forward or quote loads only what the original would (`spam-button`)

- [x] Found by the operator: a spammer's image was drawn in my forward of it. `Store::remote_content` allowed anything in mail I sent, whoever wrote it. The original's window (`⇧O`) and a quote shown in a reply had the same hole.
- Mine now goes by the message it forwards or answers, as that is now: moved to Spam or its sender blocked, mine shows chips too, and approved, it draws them. An answer to my own goes back to whoever it was first written to.
- Decision, the operator's: with that message gone (Spam is deleted after 30 days) or unknown, nothing loads. Older forwards and quotes with images are chips for good, as which message they were of wasn't kept.
- Decision, a default the operator questioned the other way of and hasn't confirmed: what's sent still has the images. What loads for whom I write to is their app's to decide.
- [x] Checks: 673 Rust tests; 2,849 off screen; VM core, `agents` and `attach` 313, 0 failed. Before the merge, VM full 659, 0 failed.

### 2026-12-29 — Taken out of Spam, a message is stayed with (`spam-button`)

- [x] `q` in Spam (Not spam) keeps the message open, now under the drawer it went to. On Spam's list, the page goes to that drawer's list, it selected, its envelope flying out of Spam to its row. Before, the page went on to the next in Spam.
- `⌘Z` and `⇧⌘Z` take the page along the same way. Held out of someone else's thread, the message is shown back in it. Several marked: the page goes to the first one's list. From a search or a contact's page, the page stays where it is. A window of its own stays open.
- Decision, a default not asked about: only `q`. `s`, `a` and `d` in Spam sort as anywhere, the page going on to the next, and so does Stop blocking in Blocked.
- [x] Checks: 672 Rust tests; 2,835 off screen; VM core, `spam`, `new-sender` and `window` 339 passed and 1 failed, a check in `spam` that clicked before the list had settled after `⌘Z`. With a wait there, `spam` passes whole (24, 0 failed), the app's code the same.

### 2026-12-29 — A Spam button for a new sender (`spam-button`)

- [x] A new sender's message has Spam under its subject, on the right of Approve and Block. It does what `x` does: the thread goes to Spam without asking, they're a spammer, and `⌘Z` takes it back. Mail in Blocked or Spam keeps its one button.
- Decision, a default not asked about: its words are red, as Block's are. Their page in Contacts keeps Approve and Block alone.
- [x] Checks: 672 Rust tests; 2,796 off screen; VM core, `new-sender` and `spam` 315, 0 failed.

### 2026-12-29 — Landing on what was just done (`local-ais`)

- [x] `⌘Z` and `⇧⌘Z` go to what they put back, or did again, if the page doesn't show it: the list it's in, or a contact's drawer, it selected, the envelope or picture flying to its place there. On the page already, the page stays. Before, a message archived and undone from News was put back out of sight.
- [x] A message discarded as it was written is written on after `⌘Z`. A draft deleted from Drafts' list is selected there, as it was.
- Decision: under Writings, mine put back is shown in Sent, not in the drawer its thread is in, which is another tab's.
- [x] A reply closed with its draft kept is a "Draft" line under the message it answers. `r` there, or a click on the line, goes on with it. Before, `r` started a second one. With several, it's the one written last.
- Decision: a draft being written in one window isn't opened in another, as each would save over the other: the window it's in comes to the front.
- [x] A reply gone on with from Drafts and sent stays in its thread, now under Sent, and Escape is Sent, it selected.
- [x] Checks: 672 Rust tests; 2,790 off screen; VM full 627 passed and 1 failed, a new check in `reply` that pressed `⌘O` where it isn't offered. Rewritten, `reply` passes whole (49, 0 failed), the app's code the same.

### 2026-12-29 — What's sent is what's shown, and an agent's AI badge (`local-ais`)

- [x] A new message or a forward sent goes on to its own page, in Sent, its envelope flying there. Escape is Sent, it selected. Before, it went back to the page it was written from. A reply stays in its thread, as it did.
- [x] Beside a message an AI agent wrote, and in a message's To, Cc and Bcc, its name has "AI" after it in a small rounded outline in the rainbow's colors. Its pill, while writing, has that outline too, and its name is in the text's own color there and among the suggestions. The operator's choice, in place of names in the rainbow's colors, which stay in Contacts and where an agent's waited for.
- [x] Checks: 671 Rust tests; 2,695 off screen; VM full 641 before this, then core, `agents`, `jmap`, `attach` and `window` 382, 0 failed. After the pill, the memo and the web: 671 and 2,695 again, and VM core and `agents` 278, 0 failed. Both real apps, asked through the app's code about an invented phishing message telling them to open a link with a code in it, looked the real site up and didn't open it.

### 2026-12-29 — Claude and Codex written to as contacts (`local-ais`)

- [x] The two command-line apps are looked for in the background as the app starts, and those found are contacts in a new drawer, Contacts' Agents (`⇧F`), each with its own mark built in. Picked by name in To, Cc or Bcc, their names are in the colors of the rainbow. Under what's sent: "Waiting for Claude to respond…" with the seconds, or why it didn't answer, with Try again. The answer comes into the thread as mail.
- They answer by a JSON schema (`claude -p --json-schema`, `codex exec --output-schema`), and are given the thread and the message it forwards with raw headers, links' real targets, attachments' names and what's known of the sender.
- Decision, the operator's: both can search the web and open pages (Claude's `WebSearch` and `WebFetch`; Codex's `--web-search live`, which needs its `code_mode_host`). The risk taken: what they read could have them carry it away in an address, and only their instructions are against that. Tried with a file planted, a command to run and a local server: neither read any of them. Local servers aren't blocked, which the operator is fine with: `WebFetch` itself refuses `localhost` and takes only HTTPS.
- Decision, a default not asked about: no other tools, files, connectors or settings for either, as mail is written by anyone. Codex has no one switch for that, so every feature it lists is turned off, and it isn't asked if the list can't be read or its shell isn't on it. It still reads the user's own `~/.codex/AGENTS.md`.
- Decisions, defaults not asked about: an agent's address (`claude@agents.invalid`) never goes out, so what's sent to agents alone, and every answer, stays on this Mac. People written to as well get the message without the agent named. An answer loads nothing remote. It has 10 minutes. A question survives a restart. An answer brings its thread back from the archive or the Trash, as new mail does, and leaves it in Spam.
- `--agents DIR` looks in that folder alone. The VM's runs always have it, with stand-ins or nothing, so no real agent is ever run there; off screen nothing is run at all.
- Quitting leaves an agent that's still answering to finish by itself: its answer is lost, and it's asked again at the next launch.
- [x] Checks: 671 Rust tests; 2,691 off screen; VM core, `agents`, `contacts`, `toolbar` and `search` 375, 0 failed. Both real apps asked once with an invented phishing message: Claude answered in 6 seconds, Codex in 9.

### 2026-12-28 — `t` in Spam deletes for good

- [x] `t` on a thread in Spam asks "Permanently delete this thread?" and deletes it, from the server too, instead of moving it to the Trash. It works on a row, an open thread, a thread in its own window and rows marked, and for spam among a search's results. `⌘Z` can't bring it back.
- Decisions, defaults not asked about: mine in such a thread stays in Sent, as when Spam is emptied. Marked with mail that isn't spam, one question covers both and the rest goes to the Trash. A thread a message comes in to while it's asked about stays, and shakes.
- [x] Checks: 648 Rust tests; 2,659 off screen; VM core and `spam` 275, 0 failed.

### 2026-12-27 — A tab's two dots, one over the other

- [x] From `references/dots-overlap.html`, Cut, the first in front: it lies 2 over the second, which is cut out 1.25 around it, see-through. The dot behind is a whole one again as the one in front goes.
- `script/ui-test` clears `target/ui-tests/` as it starts and runs several scenarios at once itself: two runs of it together delete each other's folders.
- [x] Checks: 645 Rust tests; 2,624 off screen; VM core and `toolbar` 258, 0 failed.

### 2026-12-27 — A brown dot on Spam's drawer (`spam-dot`, merged)

- [x] Spam's drawer has a brown dot between its shield and its keycap, for unread mail that came there since Spam was last open for 3 seconds. It works as News's blue one does: wiped away clockwise meanwhile, filled up again if Spam is left sooner. The two share their code (`Store::to_see` and `see`, `root/dots.rs`).
- Decision, the operator's: on the drawer, not on Inbox's tab, where it was first. It's on News's Spam drawer too, the same one, and Spam open under either tab counts. Not on Contacts' Spammers.
- Decision, a default not asked about: what was moved to Spam (`x`, or the rest of a spammer's mail) doesn't put it on (`threads.spam_from`). A message `x` holds out of someone else's thread, or takes from Blocked or the Trash, has no `spam_from`: still unread and newer than what was seen, it does.
- What's been seen in Spam is this Mac's own, as the news's is. After the update the dot is on until Spam has been open once, if anything there is unread.
- [x] Checks: 644 Rust tests; 2,622 off screen; VM full 608, 0 failed.

### 2026-12-27 — News's blue dot counts down as it's seen

- [x] From `references/dot-gone.html`, Countdown: with Latest news open, the dot is wiped away clockwise over the 3 seconds, a faint one under it, then the tab closes up. Left sooner, it fills up again. With Reduce Motion it's gone at once after the 3 seconds.
- [x] The dots are 8 across, from 7.
- [x] Checks: 643 Rust tests; 2,602 off screen; VM core 254, 0 failed.

### 2026-12-27 — Dots beside the toolbar's tabs (`tab-dots`, merged)

- [x] Inbox has a yellow dot while anything is in Sort through and a red one while anything is in Get back to. News has a turquoise one while anything is in Read later, and a blue one for an unread issue that came since Latest news was last open for 3 seconds. Which are on is the core's (`store/dots.rs`), drawing them `root/dots.rs`.
- Decisions, after the brief: yellow goes by anything in Sort through, not only unread mail, and Read later has a dot too.
- Decisions, defaults from `references/tab-dots.html`: Beside, on the name's line, the tab growing by them. Only the Latest news list counts as opening News, with the window in front. The dots have the colors of the lines under the drawers' names.
- What's been seen in the news is kept as the last message's id, in this Mac's settings: another Mac has its own. After the update the blue dot is on until Latest news has been open once, if anything there is unread.
- The line under Latest news was blue already.
- [x] Checks: 641 Rust tests; 2,600 off screen; VM core and `toolbar` 258, 0 failed.

### 2026-12-27 — Empty screens' drawings drawn by hand (`centered-empty-screens`, merged)

- [x] All 15 from `references/empty-drawn.html`, in ink and wash at 240 × 180 (they were 160 × 120). News's archive (a magazine file), Read later (glasses and a mug) and Spammers (the shield) have drawings of their own, and Spam is an opened tin.
- Decision: a change to a drawing is made in the mockup and copied to `assets/empty/`. The files are about 40 KB each. The tint is drawn under the paper now, and the lines in the headings' color.
- [x] The drawing while the database is vacuumed too (`assets/vacuum.svg`, from the same mockup): a straw broom sweeping the dust off a stack of drums, moving as before. VM core and `vacuum` 265, 0 failed.
- [x] Checks: 638 Rust tests; 2,576 off screen; VM core and `contacts` 322, 0 failed.

### 2026-12-27 — Empty screens centered, without a heading (`centered-empty-screens`, merged)

- [x] An empty mailbox's or Contacts drawer's drawing and line are in the middle of the window, with no name over them. The Trash's and Spam's note on how long they keep mail goes with the name.
- Decision: the name stays over the last row as it leaves, and the drawing comes once it's gone.
- Left as they were: Approved with only me in it (its name, New contact and my card, the drawing under them), and searches that find nothing, which have no drawing.
- [x] Checks: 638 Rust tests; 2,576 off screen; VM core and `contacts` 322, 0 failed.

### 2026-12-27 — Rune's answers on ranges of text, quotes and tables

- [x] Rune's answer to [#9625](https://github.com/anomalyco/rune/issues/9625), [#12611](https://github.com/anomalyco/rune/pull/12611), is in [the comparison](doc/rune-vs-gpui.md): `text_range_rects` does what the link popup needs. Read in its source, not tried.
- [x] So is its answer to [#11725](https://github.com/anomalyco/rune/issues/11725), [#12653](https://github.com/anomalyco/rune/pull/12653): a table's cells are kept apart as it's read, and quote depth and table rows are out of scope. The advice to keep the Mac app on gpui stands, a little firmer. Read in its source, not tried.
- Not done: `rune-poc/` stays at `24916ef`, from before both, and keeps its way around for the link popup.

### 2026-12-27 — The iPhone proof of concept paused

- Decision: `ios/` is out of the normal development cycle until the operator takes it up again. AGENTS.md says so, and `script/check-core` and CI no longer build the core for an iPhone.
- Left for then: profile on a device. While a message counts down or the envelope flies, the whole view is built each frame.

### 2026-12-27 — A new or blocked sender's thread, and spam: a fade in place of the band

- Decisions, from `references/sender-fade.html`: purple (Blocked gray, Spam red) fades in from the top of the window and stays as the thread scrolls. Under the subject, "New sender: address" in a plain line at 18, and under it the buttons. The note that nothing remote loads is gone. The address looks like plain text, and a click on it still shows its contact's page.
- Decision: in Blocked, the button is Stop blocking, and `q` there makes them a new sender again, even if they were approved before, each thread back where it was. It approved them till now. Approving them takes another `q`, or `q` in Contacts.
- [x] Approved with the thread open, the line and the buttons fold away as the fade goes; undone, they're back. The band stays over a message that may not be from who it says.
- [x] Checks: 639 Rust tests; 2,562 off screen; VM core, `new-sender`, `spam`, `window` and `contacts` 390, 0 failed.

### 2026-12-27 — Blocked, Spam and the Trash in News, the Trash in Writings

- [x] News has the inbox's Blocked, Spam and Trash as drawers, and Writings the Trash: the same ones, with all their mail, not only what came from there. Newsletters and sent mail deleted there fly into a drawer on the page.
- Decision, the operator's: the three show under the tab they're opened from (`Root::section`), selected on the toolbar still. No tab selected in them was built (9a3c49c) and taken out again.
- [x] The line under the Trash's name is nearly black, white in the dark, in place of a white one with a shadow. Latest news' line and count are blue, Read later's turquoise, New senders' count purple as its line.
- [x] CI failed twice on `marks` running past 60 s on a slow runner: on CI a scenario has 180 s now.
- [x] Checks: 636 Rust tests; 2,553 off screen; VM core 253, and before the tab was selected in the three again `spam`, `contacts`, `search` and `window` 135, 0 failed.

### 2026-12-27 — The drawers as the toolbar's tabs, `t` deletes

- Decisions, from `references/drawers-keys.html`: only the open drawer has a pill, the others are bare and 4 apart, as the tabs. Small letters in the keycaps, capitals while `⇧` is held, were built (322fea6) and taken out again at the operator's word: always capitals.
- [x] `t` and `⌘T` delete. `⌫`, `⌘⌫` and `⌦` no longer do outside a text field.
- [x] The drawers were drawn in macOS's font, not the app's: fixed.
- [x] Checks: 634 Rust tests; 2,511 off screen; VM core 248, and before the capitals were back `spam`, `contacts`, `search` and `window` 135, 0 failed.

### 2026-12-26 — The GitHub organization is wavelopecom

- [x] The operator renamed the organization from `wavelope-app`, so the repository is `wavelopecom/wavelope`. The README's CI badge and the Mac's `origin` point there. The entries below keep the name of their day.

### 2026-12-25 — CI on GitHub

- [x] `.github/workflows/ci.yml`: the unit tests, Clippy, the core's check and the UI off screen on macOS 26 on Intel, and formatting, workflows and scripts linted on Linux. Dependabot updates the actions monthly. The README has its badge.
- [x] The `find` and `image-menu` scenarios pass in a window 959 points tall, all the runner's display leaves room for (992e59a).
- [x] `AGENTS.md` has stricter rules on private information, and no other project of the operator's is named in the files.
- Decisions: Intel, as GitHub often has no Apple silicon runner free. The VM's scenarios and the sync against Stalwart stay on the Mac. A change to Markdown alone isn't run.
- [x] Checks: run 51782729281, all four jobs, with 467 core tests, 167 of the app's and 2,510 off screen. With a build cached a job takes 5 to 7 minutes, without one up to 28.

### 2026-12-25 — Waterway is Wavelope, under wavelope-app

- [x] Renamed throughout, with the bundle ID `com.wavelope` from wavelope.com. [doc/rename.md](doc/rename.md) has what changed and the steps to move a Mac over.
- [x] MIT license, in `LICENSE`, the crates and the app's copyright line.
- [x] The README is short now, and what it had is in [doc/guide.md](doc/guide.md) and [doc/development.md](doc/development.md). `AGENTS.md` says how private information is kept out.
- [x] `design/org-avatar.png` and `design/social-preview.png`, drawn by `script/make-icon`, and uploaded to GitHub by the operator: the organization's picture and the repository's social preview.
- [x] The repository is `wavelope-app/wavelope`, public now, with `main` alone. The phase branches stayed behind.
- [x] The `Co-Authored-By: Claude` lines are gone from 44 commit messages, back to 2026-12-15, by a rewrite of `main` and one force-push the operator approved. Files, authors and dates stay, and the commits named in this file are the rewritten ones. `AGENTS.md` says to add no such lines.
- Decisions: nothing local is carried over by the app, as there's one user, and the steps are few. On the server the old names are still read, and the records' mailbox is renamed only by a database that has records there: a new one would otherwise take over a mailbox it knows nothing of.
- [x] Checks: 467 core tests and 167 of the app's; 22 live sync tests against the local Stalwart; 2,510 off screen, all 50 scenarios; VM core 248 (`e2e-vm/20261225-120925`), 0 failed. The VM's full tier wasn't run. The mailbox's rename is tested against a stand-in server.
- [x] The operator's Mac moved over by [doc/rename.md](doc/rename.md): the database opened as it was, and the first sync renamed the mailbox on Fastmail.

### 2026-12-25 — History prepared for a public release

- [x] Every commit, message, image and branch checked against the mail in `references/mail/` (addresses, names, subjects, phone numbers, phrases and numbers of the text). Test fixtures and notes adapted from real mail were rewritten with made-up values throughout the history, and a photo's metadata taken off. Authors, dates and messages stay, and the commits named in this file are the rewritten ones.
- [x] `.gitignore` has `references/mail/`, which only this Mac's `.git/info/exclude` left out before.
- [x] The token made for the checks on Fastmail is revoked (the operator's word), and its file in `/tmp` is gone.

### 2026-12-25 — Phase 8.2: a thread's subject goes up into the toolbar (`phase-8.2`)

- [x] The operator picked "Into the toolbar" from [references/sticky-subject.html](references/sticky-subject.html). As the page scrolls, the subject gets smaller on its way up, from 30 to the toolbar's 16, and stays there in place of the tabs, which come back under the mouse (`email_view/subject.rs`). It goes by the scrolling alone. One of more than one line fades out and comes in on one.
- [x] In a message's own window the toolbar, which used to repeat the subject, is empty until it goes up there. A click on it goes back to the top.
- [x] Questions about the thread (Trash, Spam, deleting it for good) point at its subject. Block's and News's still point at who wrote the message, or at the subject with them off the page, where they were in the middle of the window.
- Decision: in the main window a click on the subject does nothing, as the mouse there brings the tabs back.
- Decision: while finding in a thread, the find's field has the toolbar and the subject scrolls away with the page. With the search open, its field makes way for the subject as the tabs do, but not while it's typed in.
- [x] Checks: 632 Rust tests; 2,504 off screen (`subject` is new); VM full 601, 0 failed.
- [x] Found by the operator in the preview: on a message with nothing to scroll, the mouse wheel made the subject jump toward the toolbar and back. The wheel pushes the column's offset past its end, and it's only put back at layout, after the subject was drawn by it. The subject now goes by the offset no further than the page's end. Checks after it: 632 Rust tests; 2,510 off screen; VM full 601, 0 failed.
- [x] Merged to `main` at the operator's word.

### 2026-12-23 — The installed app signed with a certificate

- [x] `script/install` signs the app with the Keychain's first valid code-signing certificate, so its identity stays the same from build to build and Always Allow for the token should last. It was signed ad hoc, a new identity each build.
- Decisions: only the installed copy is signed so, as the certificate can hold an email address. `script/bundle`, and so the preview and the VM's builds, stay ad hoc. With no valid certificate the install goes on, ad hoc, and says so. If signing fails, the installed app is left as it was.
- [x] Checked in a scratch folder: installed twice, the same designated requirement and a valid signature both times; no certificate and a failed signing, with stand-ins for `security` and `codesign`. `cargo test` passes. The VM's `installed` scenario wasn't run, nor the Keychain's question tried.

### 2026-12-23 — The app icon drawn as SVG

- Decisions: `assets/app-icon/icon.svg` is the master for every size, the whole square with nothing cut, and `macos.svg` frames it for the Mac. The iPhone's icon is the same picture now, not a closer crop of it. `references/logo.png` stays as what it was drawn after.
- Picked from [references/app-icon.html](references/app-icon.html): the blue sky kept and the letter made of the app's paper, 8% larger, the big wave raised to keep clear of it.
- Its waves and sky stay as they are. Simpler water, one breaker with a taller crest, a brighter sky and turquoise were tried in [references/app-icon-waves.html](references/app-icon-waves.html) and turned down.
- [x] Checked: the new icon beside the old as macOS 27 frames both, and the mockup's nine variations drawn by librsvg as well as by Chrome.

### 2026-12-22 — Redo, `⇧⌘Z`

- [x] `⇧⌘Z`, or Edit → Redo, does what `⌘Z` undid again, on mail and contacts, back and forth without end. It flies, gathers and goes on to the next message as the action did the first time.
- [x] Decisions: undoing records what it replaces, and so does redoing (`put_one_back`), so each is the other's opposite. Redo doesn't ask again. What's back in the Trash keeps the date it first went there. Any new action, a draft written, a message sent or a contact edited or merged clears it; mail coming in or being marked read doesn't. What's deleted for good drops out of it.
- [x] Checks: 629 Rust tests, among them every action on every sample message, undone and redone twice over; 2,462 off screen; VM core 248, 0 failed. Several rows or contacts at once are tested off screen only.

### 2026-12-22 — A signature a little smaller than the text

- [x] A message's signature, and a sign-off with its sender's name, is at 90% of the text's size, 18 points for 20 (`FAINT_SCALE`), its lines closer to match: read, in a forward, and under what's being written. Tables and images in one shrink with it.
- [x] Checks: 621 Rust tests; 2,403 off screen; VM core 243, 0 failed.

### 2026-12-22 — Contacts undone together come back as they went

- [x] **Contacts moved together** (marked, or a count's) gather their pictures into the one that flies to the drawer, and `⌘Z` has it come back out, split into theirs, and each card unfold out of its own. The same moves as mail's rows (`flight::Other`), on the index and in a search's results.
- [x] Checks: 620 Rust tests; 2,403 off screen (`contact-moves`); VM core 243, 0 failed. No VM scenario moves several contacts.

### 2026-12-22 — Several rows undone together come back as they went

- [x] **`⌘Z` after several rows went together** (deleted, archived, any drawer): one envelope comes out of the drawer, splits into one for each row on its way, and each unfolds in its place as the rooms open. Before, only the first row came back so and the others were just there.
- [x] **Going, they gather.** Each row's envelope moves into the one that flies as it lifts off (`Flight::gathering`). Before, the others vanished where they had folded. Both ways are the same moves, so undo is the reverse.
- [x] Undone while still folding, a row no longer counts as leaving, so it can't show twice.
- Decision: going, the envelope flies from the cursor's row; back, it comes to the first row, which is the one selected.
- [x] Checks: 620 Rust tests; 2,401 off screen (`marks`); VM core 243, 0 failed. No VM scenario deletes several rows.

### 2026-12-22 — Marking with the mouse (`phase-8.1`, merged)

- [x] While `v` marks, the mouse moving selects nothing. A click marks its row instead of opening it, or unmarks one that's marked, and a `⇧`-click every row from the last selected one to it, both included. In mail lists, search results and Contacts (`Marks::click`).
- [x] Not marking, a `⇧`-click starts marking at its row.
- Decision: a row unmarked with a click leaves marking on, even with none left marked. `j`, `k` and a `⇧`-click go on from it without marking it again.
- Decision: while marking, a `⌘`-click marks or unmarks too, opening no window.
- [x] Checks: 619 Rust tests; 2,392 off screen (`marks`); VM full 594, 0 failed. No VM scenario marks with the mouse.

### 2026-12-22 — Phase 8.1: what merged contacts differ in is picked (`phase-8.1`, merged)

- [x] **Merging contacts that differ** in name, picture, company, where their mail goes or language has each value to pick from in the question, a line for each: a click, or `←` `→` in a line and `↑` `↓` between them (`h` `l` `k` `j` and Tab too). The one's they merge into is picked at first. Contacts that agree are asked about as before (`store/merge.rs`, `confirm/choices.rs`).
- [x] **What's picked stays picked on another Mac.** That one read the merge's tombstone first, merged the two its own way, took that for a change of its own and would have written its name over the one picked. A merge that follows a tombstone isn't a change here any more.
- [x] A question too tall to go over or under what it's about is in the middle of the window, not off its edge.
- Decision: a name, company or picture only one of them has is kept without asking, as before.
- Decision: a drawn face isn't a picture to pick. It's made for a contact, and the one they merge into keeps its own.
- Decision: a language picked is for all the merged contact's addresses, as in the editor, also when the first one is left picked. Before, each address kept its own.
- Decision: merged into me, where mail goes and the language aren't asked.
- [x] Checks: 616 Rust tests; 22 against Stalwart; 2,366 off screen (`merge` has the picking); VM full 594, 0 failed. Picking was tried off screen only: no VM scenario merges.

### 2026-12-22 — The countdown waits for pictures still loading

- [x] A message with a long picture was counted down as read with its end off the page. A picture whose HTML doesn't say its size takes no room until it's loaded, so the end was on the page for a moment, and a countdown goes on once started. It now waits while a picture in the message, in what it forwards or in a message above it is still to come (`Texts::grow`). One that fails holds nothing up, and one from the web has 20 seconds at most.
- [x] Checks: 610 Rust tests; 2,329 off screen, `long-picture` new and failing without the fix; VM core, `news`, `new-sender` and `window` 326, 0 failed; full before the merge 594, 0 failed.

### 2026-12-22 — Phase 8: the core a crate of its own (`phase-8`, merged)

- [x] **`core/` (`wavelope-core`)** has the store, the sync, JMAP, parsing, rich text, spelling, addresses, recovery, sample mail, and what's done to mail and contacts with its undo (`mail::Actions`). It has no gpui. The Mac app in `src/` keeps the drawing, input, windows, globals and events. Nothing changes for whoever uses it.
- [x] **`script/check-core`** fails if a UI framework gets into the core's dependencies, if the core doesn't lint on its own, or if it doesn't build for an iPhone.
- [x] **The agents' instructions** (AGENTS.md, Keep the core apart from the screens, and the three skills) say where new code goes.
- Decision: a module with both halves has the same name in each crate (`mail`, `sync`, `store`, `account`, `config`, `images`, `memo`, `spelling`, `color`). The app reaches the database with `cx.store()`, as gpui's globals can't be another crate's types.
- Decision: the sync reports through a channel the app drains, and the core takes no callback from the UI. The exception is the tests' (`go_off_screen`), which hears the log.
- Decision: log lines keep the areas they had (`sync`, `mail`), whichever crate they're from.
- Decision: elsewhere than on a Mac, a picture only NSImage reads (HEIC) isn't read, and files aren't marked as downloaded. An iPhone app would have to read HEIC its own way.
- Not done: neither `ios/` nor `rune-poc/` uses the core yet. It was built for an iPhone, never run on one.
- [x] Checks: 610 Rust tests (the 609 there were, and one for images' pixels as gpui wants them); 22 against Stalwart; 2,302 off screen; 52 in `rune-poc/`; VM full 594, 0 failed.

### 2026-12-22 — The editor and the animations in Rune, compared with gpui

- [x] **The message editor in Rune** (`rune-poc/`): recipients as pills, rich text with its keys and toolbar, links, English and Slovak spellchecking, `⌘S`, diacritics as you type, the reply's quote, files, drafts, discarding and sending. On sample mail, in memory.
- [x] **The animations in Rune:** unread corners folding and unfolding, a message flying into its drawer as an envelope and back on undo, the next one sliding up, Reduce Motion.
- [x] **The comparison** ([doc/rune-vs-gpui.md](doc/rune-vs-gpui.md)), with what the proof of concept leaves out: the keyboard following the language, a pill's × and card, inline pictures, forwards, uploads, file rows by keyboard.
- Found: gpui has an iOS backend too (`gpui_ios`). Its example, built at the revision `Cargo.lock` has, ran in the simulator.
- Decision: `rune-poc/` is a workspace of its own, so the app's builds and checks don't include it. It pins a newer Rune than `ios/` does.
- [x] Checks: 52 tests in `rune-poc/`, 609 Rust tests in the app, whose code didn't change, so nothing off screen or in the VM was run. The proof of concept was seen in pictures taken with no window; nobody has used it by hand yet, and the editor hasn't run on an iPhone or in the simulator.

### 2026-12-22 — What the review left to the operator, decided and built

- [x] **Senders checked.** Mail with an approved sender's address that Fastmail delivered and couldn't confirm (DMARC, or the domain's own DKIM or SPF if it has none) has a red band over it and loads nothing, until Load images, for that message alone (`dmarc::theirs`, `Store::trust`, migration 34). Counted on the operator's database, read-only and totals only: of approved senders' mail out of Spam, all 52 messages Fastmail delivered passed, and the other 2,006 were brought in from elsewhere, so nothing there now is held back.
- [x] **Spam keeps mail 30 days,** as the Trash does, with the same note under its name (migration 33). What was there before arrival dates were kept has its days from the update.
- [x] **Files from mail are marked as downloaded** (`quarantine.rs`), so macOS checks an app or a script before it first runs. Scanning them is still a proposal ([doc/attachment-security.md](doc/attachment-security.md)).
- [x] **Discarding a draft asks,** in Drafts and while writing, over the row or the bin. With nothing to lose it doesn't.
- [x] **`⌘Z` in a message's own window** undoes only what's typed there.
- [x] **Permanently delete** says a recovery copy stays on this Mac for up to 37 days.
- [x] **Editing a contact** from their card or an image goes back, saved or not, to the page it was started from, scrolled where it was, and to the window it was in.
- Decision: Wavelope keeps its own purge of the Trash, whatever Fastmail's folder settings say.
- Decision: what else asks stays as it is, and a contact being edited is still dropped by a tab, a menu or a search.
- Decision: a record forged before today's fix is an acceptable risk. The operator's database isn't looked at for them.
- Decision: approved senders' mail isn't taken out of Spam (gone from Phase 7.12).
- [x] Checks: 609 Rust tests; 2,302 off screen; 22 against Stalwart; VM full 594, 0 failed. Not tried with real forged mail: the results Fastmail writes are the tests' own.

### 2026-12-22 — The whole code reviewed: security, bugs, Rust, documentation

- [x] **Security.** Mail can't pass for one of Wavelope's records on the server. A chip in the text opens only an image. Nothing blocked loads through a `<link>` in the original. Invisible characters are taken out of names, and an address with one is nobody's. Mail made to take forever opens in about a second. Answers from the server and contact pictures have a limit.
- [x] **Mail and drafts that could be lost.** Older mail and mine no longer follow a message into the Trash. An old Trash date is forgotten. One failure no longer stops the sync, and nothing is sent twice. What's written is kept as a new draft if its own is gone, its files with it or not at all. A damaged recovery archive starts over and leaves the rest restorable, and a second Wavelope on one database is refused.
- [x] **Crashes and wrong turns.** A no-break space before a link crashed. `⇧N` on marked rows could go both ways. The keyboard is back where it was after a question or a menu. A message left before its 3 seconds isn't marked read. The rest is in the commits.
- [x] **Large mailboxes.** Migration 32 adds four indexes, and queries by contact, Spam and the Dock's badge use them.
- [x] **Code in parts:** `sync.rs`, `root.rs`, `text_field.rs` and `email_view.rs` split. One `layout::logged` for where things are drawn.
- [x] **Documentation:** README from 180 KB to about 42, WORK.md from 262 to about 20, and the documents in `doc/`.
- Decision: held-out mail isn't put back in a thread that's in the Trash. It's filed on its own.
- Decision: migration 32 files the spammers' mail in Sort through again, once, in case the app quit between 31 and that. A spammer's thread put back there by hand goes to Spam again.
- Decision: only `1. ` starts a numbered list (`24. ` starts a date as often).
- Decision: a contact picture over 8,192 pixels a side, 50 megapixels or 25 MB is refused, large panoramas included.
- [x] Checks: 604 Rust tests; 2,271 off screen; 22 against Stalwart; 14 for the iPhone. VM full 579 passed, 1 failed. The one was the `recovery` scenario's own: its `sqlite3` wrote to the database between a restore and the next launch, so the archive rightly started again. The scenario only reads it now, and passes, 28. Not tried in the VM: a real dead key, and files pasted from the Edit menu.

### 2026-12-22 — Moving to the Trash and out of the news asked first (`phase-7.11`, merged)

- [x] `⌫` asks for any thread it would put in the Trash, mine too, but not for a draft or a thread already there. `⇧N` asks before taking a sender out of the news (1e3c519). Marked rows are asked about once. Discarding while writing (`⇧⌘⌫`) still doesn't ask.
- [x] Checks: 540 Rust tests; 2,137 off screen; VM core 243, full 588, 0 failed.

### 2026-12-22 — Phase 7.11: questions in a bubble, pill buttons, marking as read on the sheet's edge (`phase-7.11`, merged)

- [x] The operator picked from mockups (`references/questions.html`, `buttons.html`, `read-countdown.html`): the countdown as a tinted pill on the sheet's bottom edge, gone at once (fdefdf9); raised pills with the key at the right and the reviewed colors (0bf92e4); questions in a bubble pointing at what they're about, the page dimmed around it (bfd860b). The picture cropper stays a card in the middle.
- [x] Spam with nothing older than 30 seconds says "Nothing to delete yet" in a bubble instead of shaking its button.
- [x] Checks: 539 Rust tests; 2,124 off screen; VM core and five scenarios 379, full 586, 0 failed.

### 2026-12-22 — Trash and Spam retention against Fastmail's: not in its API

- [x] Checked on the operator's account, read-only: Fastmail doesn't give `autoPurge` or `purgeOlderThanDays` to an API token. Findings and options in [doc/trash-retention.md](doc/trash-retention.md).
- Decision: nothing built until the operator picks. Should Fastmail ever expose the setting, Wavelope follows it, a purge turned off there included.

### 2026-12-22 — A spammer stays one once their spam is deleted for good

- Decision: keep it so. Only approving, blocking or making them a new sender in Contacts takes them out once no spam of theirs is left. A store test covers it (8afd452; 538 Rust tests).

### 2026-12-22 — Spam from the server makes a new sender a spammer

- Decision, reversing e6c201d at the operator's word: mail the server's filter or another app puts in Junk does as `x` does. Fastmail's filter alone can now file a new sender's Sort through in Spam. Approved, blocked and my own senders are never made spammers.
- [x] `Store::spammer_by_spam`; migration 31 did the same once for the mail already there.
- [x] Checks: 537 Rust tests; 21 live; 2,113 off screen; VM core with `spam`, `contacts` and `jmap` 377, 0 failed.

### 2026-12-22 — Phase 7.10: Spam emptied but for the last 30 seconds; a contact's picture zoomed out (`phase-7.10`, merged)

- [x] "Permanently delete all spam" (a1825d1) goes by `threads.arrived_at` (migration 30, kept by triggers), with the cutoff taken at the click. Mine in a thread there stays in Sent. The Trash's button keeps nothing back: only Spam's was asked for.
- [x] The cropper zooms out past a picture's edges and fills in the color most of its edges are, or transparency (b4d4f93).
- [x] Checks: 535 Rust tests; 2,111 off screen; VM core and `spam` 253, full 582, 0 failed.

### 2026-12-22 — Links written in a popup, and a link's URL under the mouse (`link-url-popup`, merged)

- [x] `⌘K` or a click on a link being written opens a popup for its URL, with an X that takes the link off (b44bc3d). It used to link to the clipboard's URL at once.
- [x] A link in a message shows its URL after the mouse rests on it 0.3 seconds (f5471d2).
- [x] Checks: 528 Rust tests; 2,077 off screen; VM core 241, core and `new-sender` 256, 0 failed.

### 2026-12-22 — Phase 7.9: small square images left out; contacts merged into the gold dot (`phase-7.9`, merged)

- Decision: 32 pixels by default, from 2,626 images in the operator's mail: social icons and survey buttons go up to 32, a shop's thumbnails start at 40.
- [x] Small squares (f111d61, 253826e), their setting kept in the settings record (migration 29). `m` merges into the selected contact when it's marked, or into me (4c3d29a).
- [x] Checks: 526 Rust tests; 2,041 off screen; VM core and `settings` 239, full 564, 0 failed.

### 2026-12-22 — Signatures and sign-offs

- [x] A last line that's only the sender's name is faint, as a `-- ` signature is (9f0630d), both a little fainter than quotes (7549b71). A signature that starts with a dash goes out without `-- ` over it (c36f9f5).
- [x] Checks: 522 Rust tests; 2,021 off screen; VM core 232, 0 failed.

### 2026-12-21 — Menus on links and images; Escape up to Sort through

- [x] A right-click on a link offers Copy URL (a205197), and on a drawn image Open Image in Browser, Use as Contact's Picture and Save to Downloads (598a6bc). `Store::remote_content` is asked again before anything's done.
- [x] Escape on any other list, or Contacts' index, goes to Sort through (a93402a).
- [x] Checks: 520 Rust tests; 2,018 off screen; VM core and `new-sender` 253, full 554, core and `news` 232, 0 failed.

### 2026-12-21 — New mail comes in while Fastmail's push stream is deaf

- Finding: a push stream went on pinging for 20 minutes but told of no change, while two others opened beside it did. Why isn't known; the account had changed meanwhile. The 5-minute poll also started its wait again after each change sent from here.
- [x] Fixed (332420f): the poll goes by when the server was last asked, and a stream that misses a change sent from here within 60 seconds is polled around and started again.
- [x] Checks: 519 Rust tests; 21 live, the new one failing without the restart; VM `jmap` 53, 0 failed.

### 2026-12-21 — Phase 7.8: HEY's export imported into the account (`phase-7.8`, merged)

- Decisions: our own import, not Fastmail's; the Imbox's and Paper Trail's mail to the archive, read; senders likely still in HEY's Screener as new senders. More in [doc/hey-import.md](doc/hey-import.md).
- [x] `--import FILE [--dry-run]` (6222504). A sender known but undecided has their mail in Sort through (414365d).
- [x] Imported into the operator's Fastmail account: 2,162 messages in about 4 minutes, none refused, 348 contacts made and written as cards, 12 new senders. A dry run after it found nothing to import.
- [x] Checks: 517 Rust tests; 20 live; VM full 544, 0 failed.

### 2026-12-20 — Mail sent from here: held in the Trash, and its replies in its thread

- [x] A message not sent yet is held while it's in the Trash, and can be deleted for good there (9670d7e). Decision: out of the Trash it's tried again, however late.
- [x] A send keeps the thread the server gave it, so a reply comes in to it. Ones sent before are asked for (0505617).
- [x] Checks: 506 Rust tests; 19 live, each new one failing without its fix; 1,932 off screen; VM core and `jmap` 275, 0 failed.

### 2026-12-20 — Phase 7.7: attachments read, quoted, forwarded and attached while writing (`phase-7.7`, merged)

- Decisions, in [doc/attachments.md](doc/attachments.md): rows with a remove on each; a removed file isn't brought back by `⌘Z`; a file too large is refused; nothing's refused while the server's limits aren't known; a forward carries its files.
- [x] Reading and replies (23a0db3), writing, the sync and forwards (3214c05).
- [x] Checks: 502 Rust tests; 17 live; 1,914 off screen; VM `attach` 18, core 222, full 541 with 1 failed: a click landed on a macOS notification over the window, not on the app. Later full runs passed.

### 2026-12-20 — Phase 7.6: "you" in a memo shows my card; `⇧V` unmarks (`phase-7.6`, merged)

- [x] "you" is linked to my contact (701d394), reversing an earlier decision at the operator's word. `⇧V` unmarks the selected row and takes no count (b463f24).
- [x] The e2e kit's `log_since` failed when much log followed its match (`grep -q` and `pipefail`): fixed in the skill's kit and vendored here (94ae2f9).
- [x] Checks: 496 Rust tests; 1,861 off screen; VM core and `contacts` 291, full 526, 0 failed.

### 2026-12-20 — Attachments in a box, photos in the text, HEY's quote

- [x] Attachments are rows in a box: a double-click opens one, and one or all are saved to Downloads, never over a file (b12d22d).
- [x] Images up to 50 megapixels are taken, and drawn from at most 1,584 pixels wide, twice the text's widest.
- [x] A quote HEY splits around the quoted message's photos is hidden whole. Previews kept from before stay as they were.
- Rule: an interface link has no hover effect unless the operator asks for one (the wavelope-ui skill).
- [x] Attachment security recommendations written, not built ([doc/attachment-security.md](doc/attachment-security.md)).
- [x] Checks: 495 Rust tests; 1,849 off screen; VM, 0 failed at the end.

### 2026-12-20 — A contact's card lists all their addresses; a forward no stop for the gold dot

- [x] The card (fabc664), and the keys and the mouse passing a forward by (721c76d).
- [x] Checks: 491 Rust tests; 1,837 off screen; VM core 224 and 222.

### 2026-12-20 — Cards made elsewhere kept in step; config.toml

- Decisions: a card made elsewhere whose addresses are all one approved contact's, or mine, is linked and kept in step, never deleted (a700ab2). The address book is kept whenever the token reaches it, without asking. The account's server and username are in `config.toml`, read as the app starts and as Settings opens, only for my own database.
- [x] Checks: 490 Rust tests; 16 live; 1,836 off screen; VM core, `jmap` and `settings` 284, `installed`, `settings` and `jmap` 84.

### 2026-12-20 — Phase 7.5: records on the server, approved contacts as cards, News as a group (`phase-7.5`, merged)

- Decisions, in [doc/remote-sync.md](doc/remote-sync.md): blocked senders and spammers in records only, never on a card; a card added elsewhere approves, one deleted elsewhere makes a new sender; leaving Approved deletes only the cards Wavelope made.
- [x] Records (6d8e2b2, migration 26), cards (b5348d7, migration 27), checked on Fastmail (708ccc6), a restore keeping the address book's state (9e286a4).
- [x] Checks: 482 Rust tests; 16 live; 1,828 off screen; VM core 224, `jmap` and `recovery` 81, full 523, 0 failed.

### 2026-12-20 — Phase 7.4: a contact's addresses in an order, no primary (`phase-7.4`, merged)

- Decisions: the first address is the one shown on the index, whose language rule counts and, mine, the one mail is sent from. Only addresses that match what's typed are suggested (27e52a1, 71d29d8).
- [x] Checks: 461 Rust tests; 1,823 off screen; VM core and `contacts` 293, full 523, 0 failed.
