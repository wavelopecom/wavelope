# Using Wavelope

Everything the app does, and how. [README.md](../README.md) has the short of it.

- [What it does](#what-it-does)
- [Keyboard](#keyboard)
- [Installing, and its log](#installing-and-its-log)
- [Going back to an earlier state](#going-back-to-an-earlier-state)
- [Syncing with a JMAP server](#syncing-with-a-jmap-server)
- [Importing from HEY](#importing-from-hey)

## What it does

### Tabs and drawers

- The toolbar has four tabs: Inbox, Writings, News and Contacts. Each tab's pages have drawers along the bottom. The open one is on a pill, as the open tab is. A drawer opens with a click or with `⇧` and the key on it. In the Inbox and News, the key alone moves the thread into that drawer.
- **Inbox:** the archive, Sort through (everything in the inbox, read or not, newest first), Get back to, Blocked, Spam and the Trash. They're also under search results and an open message.
- **Writings:** Sent (where it opens), Drafts and the Trash. A new message, a forward or a draft is written here.
- **News:** News archive, Latest news (where new issues land and the tab opens), Read later, Blocked, Spam and the Trash.
- **Contacts:** Approved (where it opens), New senders, Blocked, Agents and Spammers.
- Blocked, Spam and the Trash are the same from any tab, with all their mail. They open under the tab you're in, its drawers still along the bottom.
- Sort through, Get back to, Latest news, Read later and New senders show a count, or a green check when empty. Drafts, Approved, Blocked and Agents show a count, 0 included. The others show none. Drawers count threads, and Approved leaves me out.
- **Dots** after a tab's name, in its drawers' colors, say there's something in them, read or not: Inbox's yellow one in Sort through and red one in Get back to, News's turquoise one in Read later. News's blue one is for an unread issue that came since Latest news was last open for 3 seconds, and is wiped away clockwise meanwhile. Spam's drawer has a brown one that works the same way, though what `x` moves there doesn't put it on. Each Mac remembers for itself what it has shown.
- Archiving or moving is the only way out of Sort through: a message read stays where it is.
- Mail that's moved flies into its drawer, which comes up for it if the page doesn't show it.
- An empty mailbox or drawer is a drawing with one line under it.
- The Dock's badge is the number of unread messages in Sort through, new senders' among them unless Settings' Dock leaves them out, on this Mac alone. It counts messages, where the drawer counts threads.

### Lists

- A list has one sheet for each thread, ordered by when it was last written in. The sheet shows the thread's oldest unread message or, with all read, its newest. Sent shows my latest message in each thread, Drafts each draft, search each thread's best match.
- A row has the thread's subject, how many messages it has, a paperclip for attachments, the sender's picture and name, and the start of the text. Writings' lists say whom it's to instead.
- An unread message's subject is semibold and its sheet's corner is folded.
- Mailboxes other than Sort through and Get back to load as you scroll, under date headings.
- The gold dot marks the selected row. `j`, `k` or a moving mouse moves it. A `⇧`-click on a row starts marking there, as `v` does. While marking, the mouse moves the dot only with a click, which marks the row instead of opening it, or unmarks a marked one, and a `⇧`-click marks every row from the last selected one to it.

### Reading

- A thread shows every message in full, oldest first, each on its own sheet under the thread's subject. The gold dot marks the current message, which the keys act on. Moving the mouse over a sheet makes it current.
- **The subject** goes up into the toolbar as the page scrolls and stays there, on one line, in place of the tabs. The mouse on the toolbar brings the tabs back, and finding in the thread puts its field there. In a message's own window, a click on it goes back to the top.
- **A question** about the thread (Trash, Spam, deleting it for good) points at its subject. One about the sender (Block, News) points at who wrote the message, or at the subject with them off the page.
- A message is marked read 2.35 seconds after the bottom of its sheet is on the page, with a countdown on its edge. For a long message you've read on the way down, it's 1.25 seconds: its end was off the page, and you stayed on it for at least 3 seconds for each page of it before reaching that. While its pictures, or those above it, are still loading and could push it down, it waits. Leaving sooner keeps it unread, and it all starts over on coming back.
- Who wrote it is beside the sheet, theirs on the left and mine on the right, with "3 hours ago". A click on that shows full dates everywhere until clicked again.
- **The memo** at the top of a sheet lists To, Cc and, on mine, Bcc. "You" comes first. A message that names nobody says "Bcc you". A Reply-To that isn't the sender has a row of its own. A blocked contact has Blocked's icon.
- **A forward** (as Gmail, HEY, Thunderbird, Apple Mail, Outlook and Wavelope mark them, in English, Slovak and Czech) is in a box under the message it came in, with its own memo. A forward inside it has a box under that. It isn't a message of its own: keys and the mouse pass it by.
- **The quote at the end of a reply** is hidden, and so is Outlook's unmarked original. A round button or `⌃Q` shows it. A quote between the reply's own lines stays, and a forward is never hidden. So does one that ends a message that answers none, unless a line says who wrote it.
- A signature is fainter than the text, and a little smaller: from a `-- ` line, or a last line that's only the sender's name.
- **Text and HTML** show in the app's own font and colors, from a subset of HTML: paragraphs, headings, lists, quotes, links, bold, italics, data tables and images. Layout tables become paragraphs, and very deeply nested HTML falls back to its visible text, with its lines, quotes and links. A message with no text to show says so. HTML that would take too long to read (a few kilobytes can ask for gigabytes) gives way to the message's plain text, or without one shows as far as it was read, and says so.
- **The original** (`⇧O`) opens the HTML as it came in its own window, with no JavaScript. A blocked sender's mail has no original to open, and one that's open closes as they're blocked, or if it shows remote content it wouldn't load any more.
- **Finding in a thread** (`⌘F`) marks every match in the subject, the messages, their forwards and hidden quotes, ignoring case and diacritics. In a message's own window it finds in that thread, in a field of its own.
- Subject, address and body text can be selected and copied.
- Any message opens in its own window (`o`, or ⌘-click). A thread has one such window: opened again, it comes forward. Moving the message closes it.

### Remote content

- Remote images load only in my outgoing mail and in mail from approved, unblocked senders, never in Spam. Any error blocks them (`Store::remote_content`).
- My own mail that forwards or answers a message loads images only if that message would now: not if its sender isn't approved, or it's in Spam. Approving them later brings the images back. If that message isn't here any more, or I wrote mine in another app that didn't say which it was, anything forwarded or quoted in it keeps mine from loading any.
- Anyone can write an approved sender's address on their mail. If Fastmail delivered it and couldn't confirm the domain sent it, a red band over the message says so and nothing remote loads, until Load images, for that message alone. A DMARC pass confirms it. If the domain has no DMARC, so does its own DKIM signature or SPF. Mail brought in from elsewhere, which Fastmail never checked, loads as usual.
- Mail from one of my own addresses loads nothing without a DMARC pass by Fastmail. No other server's word is taken for either.
- For anyone else, an image is a chip in the text. A click opens its link in the browser, or a picture that came with the message in its app. An attachment that isn't a picture by its type and its name is never opened from a chip, only from its row.
- The original's web view follows the same rule. When remote content is blocked, it makes no connection at all.
- Files opened or saved from a message are marked as downloaded (`com.apple.quarantine`), so macOS checks an app or a script among them, and asks, before it first runs.
- Tracking pixels (smaller than 8 pixels either way) and decoration (no alt text) are left out.
- Square images up to a set size are left out too, with a link around them: 32 pixels to start with, 0 to 128 in Settings' Reading. "Square" allows a shorter side of ¾ of the longer.
- Images come only from the internet, never from an address on this Mac or the local network (loopback, private, link-local), redirects included. A picture a company keeps on an internal server doesn't load.
- An image may be up to 25 MiB and 50 megapixels, 8,192 pixels a side. SVGs can't load anything else. One that uses filters, or that would take too long or too much memory to draw, shows as an image that didn't load.

### Links and images

- A click on a link opens it in the browser. Only `http`, `https` and `mailto` links open.
- Where a link's text names an address on another host (`www.bank.example` over a link to `elsewhere.example`), the host it opens is said after it, faint, in plain text and HTML. One within the other (`shop.example` and `news.shop.example`) isn't another. The original shows links as the sender wrote them.
- The mouse resting on a link for 0.3 seconds shows the URL it opens. A right-click offers Copy URL.
- Editing a contact from their card or from an image goes back, saved or not, to the page it was started from, scrolled where it was.
- A right-click on a drawn image offers Open Image in Browser, Use as Contact's Picture, Save to Downloads and, for a square one up to 128 pixels, Ignore Images This Size and Smaller. That last one only ever raises the setting. The browser gets an image from the web by its URL, and any other as a plain image file: an SVG as a PNG, as a browser would run its scripts.

### Attachments

- A file downloads only when it's opened or saved. A download may be up to 100 MiB.
- A double-click opens a file. What macOS would run (an app, an installer, a script, or a shortcut to one) is shown in the Finder instead, and a line under the files says so. A button on its row saves a copy to Downloads. "Save all to Downloads" makes a new folder named after the subject.
- Saving never writes over a file: the next free name is used (`faktura-2.pdf`). Names are made safe and cut when too long, keeping their extension. A file's row shows the name it's saved under.
- The box lists the message's files, inline images its text doesn't show, photos whose alt text is their file name, and images that couldn't load. The list doesn't depend on whether images load.

### Sorting

- A key acts on the whole thread, from any of its messages, mine too. My own messages stay in Sent, but go to the Trash with their thread. In Spam, `t` deletes for good instead ([Trash and emptying Spam](#trash-and-emptying-spam)).
- Sorting from an open message goes back to the list, with the row that took its place selected. Not spam (`q` in Spam) stays with it instead.
- **Power through** goes on to the next thread instead, until the list's end. `p` on a list opens its first thread and goes down, toward older mail, and `P` opens its last and goes up. On an open thread they start from there. It goes through every thread in the list, read or not, with Not spam too.
- While it's on, the open drawer has a gold ring and an arrow, down or up. The other of the two keys turns it round. The same key ends it and stays on the thread, and Escape ends it on the list, as opening another list or page does. `h` and `l` skip a thread, and what's skipped isn't come back to: after the last one that way, it ends on the list. `⌘Z` goes back to the thread sorted last, with it on again.
- A move to where the thread already is, or can't go, does nothing and the message shakes. A draft can't be archived. A blocked sender's mail can only go to the Trash or be let in.
- `s` takes a thread out of the archive, Spam, Blocked or the Trash to Sort through, and a newsletter out of News archive or Read later to Latest news.
- `⌘Z` in the main window undoes the last action, on mail or contacts, one after another. In a message's own window it undoes only what's typed there. Rows marked and moved together are undone together.
- A thread that mail came in to after it was moved stays where it is when that move is undone or redone, so the new mail isn't put away with it, and a bubble beside it says so.
- What `⌘Z` or `⇧⌘Z` moved and the page doesn't show, the page goes to, with it selected. A message discarded while writing opens again, to go on with.
- `⇧⌘Z` does again what `⌘Z` undid, back and forth as often as you like, without asking again. Doing something else, such as writing a draft or editing a contact, leaves nothing to redo.
- **What asks first:** moving an approved sender's mail to Spam, blocking an approved sender, moving a sender into or out of the news, moving anything to the Trash, deleting for good, blocking or merging contacts, and replacing the mail with another account's. Return answers yes, Escape or a click elsewhere no. The answer is red when something is lost.

### Senders

- **There's no screener.** A new sender's mail lands in the inbox, their name in purple with a question mark, until they're approved (`q`) or blocked (`e`). With their message open, purple fades in from the top of the window, and under the subject a line shows their whole address, over Approve, Block and Spam (`x`). A click on the address shows their page. A domain that mixes alphabets, as one with a Cyrillic `а` does to look like another, has its `xn--` form beside it.
- **Spam** goes before a sender being new. The fade is red and the only button is Not spam, which `q` does there too: the thread goes back to the drawer `x` took it from, or to Sort through, or to Latest news for a news sender. It approves no one. You stay with it there: the message stays open, under its new drawer, and from Spam's list the page goes to that drawer's, with it selected. `e` still blocks.
- **A spammer** is a new sender whose mail was marked as spam, by `x`, the server's filter or another app. The rest of their mail in Sort through goes to Spam, and so does their later mail. They stay one until their mail is taken out of Spam or they're approved, blocked or made a new sender in Contacts. Then all of their mail that was in Spam only for that goes back where it was, or to Sort through if it came since, and `⌘Z` undoes that too. What the server's filter put in Spam stays there. Deleting their spam changes nothing. An approved sender stays approved.
- **Blocking** moves all of a sender's mail to Blocked, except what's in the Trash, and later mail goes there too. With their message open, the fade is gray and the only button is Stop blocking, which `q` does too: they're a new sender again, even if they were approved before, and each thread goes back where it was (but never into the Trash). `s` does the same and takes that thread to Sort through. Undoing either takes along what came from them since. In Contacts, `q` lets them in as approved. Nothing is sent to anyone blocked: Send is refused until they're taken out or let in, and a reply leaves them out.
- **News** (`⇧N`) sends a sender's mail to the News tab from now on, approving them. Taking them out moves their latest news to Sort through; News archive and Read later keep theirs. In News's drawers, `a`, `s` and `d` go to News's drawers.

### Threads

- A thread is in one place. A draft is a thread of its own until it's sent, then joins the thread it answers.
- A thread of only mine is in no drawer until it's put in one.
- New mail brings an archived, deleted or mine-only thread to Sort through, or to where its sender's mail goes. A thread in Get back to or Read later stays. One in Spam stays unless the sender is approved.
- A spammer's or blocked sender's message in someone else's thread is held out of it, on a thread of its own. A line under the subject links to where it was written. `s`, or letting the sender in, puts it back, unless that thread is in the Trash: then it's filed on its own.
- A message deleted alone in another app is a thread of its own in the Trash. Older mail and mine don't follow it there.

### Trash and emptying Spam

- The Trash and Spam keep a thread 30 days, then delete it for good, as the app starts and every hour. Each says so under its name. Spam counts from when the thread came there or last had a message come in. Undoing a move out of the Trash keeps the original date.
- `s` takes a thread out of the Trash, and one of only mine goes back where it was. A reply sent into a thread there brings it back. Either way, a blocked sender's messages in someone else's thread stay there. `s` on one of theirs lets them in.
- "Permanently delete all" (`⌘⌫`) empties it, but for what goes there while it asks, and a thread open there has its own button. The server destroys the mail too, and `⌘Z` can't bring it back. A recovery copy stays on this Mac for up to 37 days ([Going back to an earlier state](#going-back-to-an-earlier-state)).
- Mail of mine not sent yet isn't sent from the Trash. Out of it, it's tried again.
- A draft never goes to the Trash. `t` in Drafts, or discarding while writing, asks and deletes it, and `⌘Z` brings it back. With nothing written, it doesn't ask.
- `t` in Spam deletes the thread for good, after asking, and doesn't move it to the Trash: `⌘Z` can't bring it back. That goes for a thread in Spam wherever it's open or listed, a search's results too. Mine in it stays in Sent. A thread a message comes in to while it asks stays. Marked with mail that isn't in Spam, the question covers both, and the rest goes to the Trash.
- "Permanently delete all spam" (`⌘⌫` too) leaves what came to Spam in the last 30 seconds before that, so nothing unseen goes. Mine in a thread there stays in Sent. With nothing older, it says so and deletes nothing.

### Contacts

- Everyone who has written is a contact, and approved, in the news, blocked and spammer belong to the contact, across all their addresses. An address belongs to one contact.
- A new sender is deleted with the last of their mail deleted for good, here or on the server. Mail in the Trash still counts. If they write again, they're a new sender again. Approved, blocked and spammers stay without any mail.
- An index lists contacts alphabetically, ignoring case and diacritics, me first in Approved, then names that start with no letter under `#`. Search finds contacts in every drawer.
- `q`, `s` and `e` move the selected or marked contacts to Approved, New senders or Blocked. Blocking asks first and takes their mail along. On a contact's page they move the contact, or with rows marked, the marked mail as on any list.
- `m` merges marked contacts into the selected one if it's marked, else into the first, or into me if I'm among them. Its addresses come first, what it lacks comes from the others, and all their mail follows. Where they differ in name, picture, company, where their mail goes (Inbox, News, a new sender's, Spam, Blocked) or language, the question has each value to pick from, that one's picked at first. A language picked is for all the addresses. Merged into me, where mail goes and the language aren't asked. A drawn face isn't a picture to pick. A merge can't be undone.
- A contact's page has their card over all their mail. The card has a switch for where their mail goes, Inbox or News, which doesn't ask. `h` and `l` go to the contacts before and after.
- The mouse resting on a name, picture, address or recipient shows a small card with the one address that's of. An address too long for a row goes on to the next, so its domain always shows. A name or company too long ends in “…” and is still copied whole.
- **Editing** (`i`): name, company, addresses, language and picture. Addresses are in an order, dragged or moved with `⌥↑` and `⌥↓`. The first is shown on the index, decides the language rule and, on my card, is the one mail is sent from. An address someone else has is refused: merge instead. An address taken off that has written becomes a contact of its own. What another Mac changed meanwhile stays, unless you changed it too. Leaving with something changed, whether by Cancel, Escape, another tab, `⌘W` or `⌘Q`, asks before it's discarded.
- **Me:** my card has my signatures, one for each language. Mail from any of my addresses is mine. I can't be blocked, a spammer or in the news.
- **Pictures** can be JPEG, PNG, WebP, GIF, TIFF, BMP or HEIC, up to 8,192 pixels a side, 50 megapixels and 25 MB, placed in a circle and kept at up to 256 pixels. Zoomed out past its edges, a picture gets its own background color. Anyone without one has their company's logo or a drawn face, and every spammer has the same pile. Their page says which it is.
- **Company logos:** an approved contact without a picture gets the logo their domain publishes for its mail (BIMI), unless it's a public mail provider's. It's looked up as they're approved, then every week, or every month if there was none. Your own picture always goes first. In the editor, Remove takes a logo off for good and Use Logo puts it back. A message that may not be from them shows their face beside it, not the logo. Settings' Contact pictures turns logos off, on this Mac alone.

### Writing

- A new message is a page under Writings. A reply is written at the bottom of its thread. Escape or `⌘W` closes it and keeps the draft, unless nothing was written. If saving fails, the editor stays open with the error.
- A draft sent, changed or deleted in another app while it's open here is said to be so over the band at the bottom. What's written goes on as a draft of its own. The first `⌘Return` only points at that, as the message may have gone already, and the next one sends it.
- A new message or a forward sent goes on to its own page, in Sent, and Escape from there is Sent, with it selected. A reply stays in its thread, under Sent if it was opened from Drafts. A new message or a forward closed instead, with a draft kept, goes on to Drafts.
- A reply closed with a draft kept shows as "Draft" under the message it answers, with what's written in it. A click on it, or `r` on that message, goes on with it instead of starting another. With several, it's the one written last, and the others are in Drafts. If it's being written in another window, that window comes to the front.
- There's one reply, to everyone: the Reply-To (unless that's only me) or sender in To, everyone else in Cc, without me and anyone blocked. A follow-up to my own goes to whom it went, never its Bcc.
- **Recipients** are pills: blue for a contact, gray for an unknown address, red for one that's blocked or isn't an address. An AI agent's is outlined in the colors of the rainbow. A comma, a semicolon or leaving the field finishes one. Only approved contacts and the agents are suggested. Cc and Bcc are hidden until asked for or filled in.
- **Rich text** has no markers: bold, italic, strikethrough, monospaced, headings, lists, quotes and links. `- `, `1. ` and `> ` start lists and quotes. Images in rich text pasted from elsewhere become their alt text. It's sent as HTML and as text.
- **Links:** `⌘K` opens a field for the URL, filled from the link or the clipboard. `https://` or `mailto:` is added where it's missing. What isn't a URL is refused, and an empty field removes the link. A click on a link opens the same field.
- **A signature** goes under a `-- ` line, above the quote. One that starts with a dash (`—Me`) goes as written.
- A reply's quote starts hidden and can be edited (`⌃Q`). Inline images in it become their file names, and a reply carries no attachments.
- **Files** are attached with `⇧⌘A`, the paperclip, a drop or a paste (`⌘V`, Edit → Paste or the text's menu, in any field). A pasted image with no file becomes `Image.png`, and a file's path is never pasted. Folders are refused. Each file is copied beside the database at once, so the draft is whole offline. Removing one can't be undone.
- Files over the server's limits are refused once those are known, and Send is refused until they're removed.
- **A forward's message** is under the signature as it's read once it's sent: in its box with its memo, a message forwarded in it in a box under that, and the files, mine too, in the last one. It can't be edited or taken off. The mouse selects in it, `⌘C` copies, and its links and names work as when reading, while typing goes on in my text and `↓` goes past it to the files. Its images show only if the original's would now.
- A forward carries the message's files and the inline images its text shows, without downloading them. They're saved with its draft or not at all. A photo removed from the files goes from the message forwarded too.
- A message not sent yet says "Waiting to be sent", or "Not sent" with why and when it's tried again.

### AI agents

Claude Code and Codex, if they're on this Mac, are contacts I can write or forward mail to.

- They're looked for in the background as the app starts, where my shell finds `claude` and `codex` and in the usual folders, and listed in Contacts' Agents. Each has its own mark for a picture. An agent can't be edited, approved, blocked, merged or moved to the news. One that's gone from the Mac stays listed if it has mail.
- Pick one by name in To, Cc or Bcc. Under the message sent, "Waiting for Claude to respond…" counts the seconds. The answer comes into the thread as new mail, in the inbox. Beside it, and in the To, Cc and Bcc of a message, an agent's name has "AI" after it, outlined in the colors of the rainbow. Reply to it to go on.
- If it can't answer (it isn't signed in, or takes over 10 minutes), the line says why, with Try again. Quitting stops one that's still being asked, and it's asked again as the app starts.
- **What it's given:** the thread up to my message and the message it forwards, each with its headers as they came, where its links go, its attachments' names, types and sizes (not what's in them), and what Wavelope knows of the sender. So it can be asked "Do you think this is legit?".
- **Where that goes:** the agent runs on this Mac under my own sign-in, and sends what it's given to its service, Anthropic's or OpenAI's. Nothing is sent to one unless I write to it.
- **What it can do:** answer, and search the web and open public pages for it. It runs in an empty folder without its other tools (files, commands), connectors or my settings, so a message can't have it read my files or run anything. Claude opens pages from this Mac, over HTTPS only, so a site only my own network has may be within its reach. It's told never to put what's in my mail in a search or an address, nor to open a message's links unless I ask it to. That's an instruction, not a lock: a message written to trick it could still sway what it says, or have it give away what it was given. Codex still reads my own `~/.codex/AGENTS.md`. Nothing remote loads in an answer.
- **Written to people too:** they get the message without the agent named, and its answer comes to me alone. A message to agents alone, and every answer, stays on this Mac: only its draft was on the mail server while it was written, without the agent named, and that's deleted as it's sent.
- Mail that comes in claiming to be from an agent's address is never taken for the agent's.

### Languages and spelling

- Spellchecking is in English and Slovak (Hunspell). A message's language comes from its recipient, by rules for an address, a domain or a top-level domain, and the keyboard and signature follow it.
- `⌘S` while writing goes to the misspelled word behind the cursor and opens its suggestions.
- **Diacritics as you type:** in a Slovak message, a misspelled word typed without diacritics gets them when a space, punctuation, Return in the body, or Tab finishes it (`napriklad` → `napríklad`). It happens only when one word is clearly meant: ten times as frequent as the next, or the only possible one. `⌘Z` takes them off. Links, monospaced text and learned words are left alone, and Settings turns it off.
- The frequencies are from [FrequencyWords](https://github.com/hermitdave/FrequencyWords) by Hermit Dave (CC BY-SA 4.0), built by `script/fetch-word-frequencies`.

### Search

- Search ranks with FTS5's BM25, the subject weighing most, and ignores diacritics. Drafts are left out.
- Every word must match, by its start. `OR` in capitals means either, brackets group (up to 64 deep) and quotes make a phrase: `apple (invoice OR "payment received")`.
- In Contacts it searches names, companies and addresses with the same syntax.
- Escape goes back to where the search was opened.

### Window

- Closing the main window leaves the app running and syncing. The Dock's icon, `⌘N` or a menu bar item opens it again. What's being written is saved first, and the window stays open if that fails.
- The window opens where it was, with a place remembered for each display.
- Back and forward go through the pages shown, as in a browser, by keys or the mouse's side buttons.
- Appearance is System, Light or Dark, in the ⋮ menu. Reduce Motion turns the animations off.
- About Wavelope, in the app's menu, shows the version and the license.
- Settings (`⌘,`) has Account, Contacts, Languages, Writing, Reading, Contact pictures and Dock.

## Keyboard

Letters work when no text field has the keyboard. In a text field the `⌘` versions do the same, except the field's own `⌘A`, `⌘C`, `⌘X` and `⌘Z`. `⌫` and `⌘⌫` delete text there.

### Mail

| Key | |
|---|---|
| `a` / `⌘A` | Archive the thread and mark it read (in News's drawers: News archive) |
| `s` / `⌘S` | Sort through (in News's drawers: Latest news); a message held out of a thread, back in it |
| `d` / `⌘D` | Get back to (in News's drawers: Read later) |
| `x` / `⌘X` | Spam (asks for an approved sender) |
| `q` | Approve the sender; in Blocked, Stop blocking; in Spam, Not spam. On my own message, the newest sender's in the thread |
| `e` | Block the sender (asks for an approved one) |
| `t` / `⌘T`, `⌫` | To the Trash (asks); from Spam, deleted for good (asks); a draft, deleted |
| `⌘⌫` | On the Trash's or Spam's list: permanently delete all (asks) |
| `m` | Mark read or unread |
| `⇧N` | The sender into the news, or out of it from News's drawers (asks) |
| `c` / `⌘C` | Copy the sender's address (`⌘C` copies selected text first) |
| `o` / `⌘O`, ⌘-click | Open in a new window |
| `r` / `⌘R`, `f` | Reply to everyone, forward |
| `⌘Z`, `⇧⌘Z` | Undo the last of these, and do it again, in the main window (not under a question) |

### Moving around

| Key | |
|---|---|
| `⇧1`…`⇧4` | Inbox, Writings, News, Contacts, by the keys' places on any layout |
| `⌥Tab` / `⇧⌥Tab` | The next, previous tab |
| `Tab` / `⇧Tab` | The tab's next, previous drawer |
| `⇧A`, `⇧S`, `⇧D`, `⇧E`, `⇧X`, `⇧T` | In the Inbox: the archive, Sort through, Get back to, Blocked, Spam, the Trash |
| `⇧S`, `⇧D`, `⇧T` | In Writings: Sent, Drafts, the Trash |
| `⇧A`, `⇧S`, `⇧D`, `⇧E`, `⇧X`, `⇧T` | In News: News archive, Latest news, Read later, Blocked, Spam, the Trash |
| `⇧A`, `⇧S`, `⇧D`, `⇧F`, `⇧X` | In Contacts: Approved, New senders, Blocked, Agents, Spammers |
| Escape | Close what's open, or go a level up, to Sort through at the top |
| `⌘[` / `⌘]`, the mouse's side buttons | Back, forward; in a message's own window, `⌘[` closes it |
| `/` / `⌘F` | Search (`⌘F` on a thread finds in it) |
| `w` / `⌘N`, `⌘,`, `⌘/` | New message, Settings, the shortcuts |
| `0` / `⌘0` | The ⋮ menu, which takes `j`, `k`, `h`, `l`, `g`, `G`, Return or Space, and Escape |
| `⌘W` / `⌘M` / `⌘Q` | Close the window, minimize it, quit; with a contact's unsaved changes, `⌘W` and `⌘Q` ask first |

### Lists

| Key | |
|---|---|
| `j` / `k`, `↓` / `↑` | The next, previous row |
| `h` / `l` | The previous, next section |
| `g` / `G` | The first, last row |
| `⌃D` / `⌃U` | Half a page down, up, the selection going along |
| Return or Space | Open |
| `p` / `P` | Power through the list from its first thread down, from its last up |
| `4j`, `4a`, `5G` | A count first: that far, that many rows from the selected one, or to that row |
| `v` | Start or stop marking rows; a key then acts on all marked, and Escape unmarks them |
| `⇧`-click | Start marking at that row; while marking, mark every row from the last selected one to it |
| Click | While marking: mark that row, or unmark it |
| `⇧V` | Unmark the selected row |

### Reading

| Key | |
|---|---|
| `j` / `k`, `g` / `G` | The thread's next, previous, first, last message |
| `h` / `l` | The previous, next thread of the list |
| `p` / `P` | Power through the list from this thread, down or up; the same key again ends it |
| Space / `⇧Space`, `↓` / `↑`, `⌃D` / `⌃U` | Scroll |
| `⌃Q` | Show or hide the quote |
| `⇧O` | The original |
| `⌘F`, then Return or `⌘G`, `⇧Return` or `⇧⌘G` | Find in the thread; the next, previous match |

### Contacts

| Key | |
|---|---|
| `q`, `s`, `e` | To Approved, New senders, Blocked (asks); with mail marked on a contact's page, what they do to mail |
| `i`, `n` | Edit the contact, add one |
| `m` | On the index: merge those marked (asks) |
| `←` / `→`, `↑` / `↓` | In that question: pick the value before, after; the line above, below (`h`, `l`, `k`, `j` and Tab too) |
| `h` / `l` | On a contact's page: the previous, next contact |
| `⌥↑` / `⌥↓` | In the editor: the address up, down a place |

### Writing

| Key | |
|---|---|
| `⌘Return`, Escape, `⇧⌘⌫` | Send, close and keep the draft, discard |
| `⌘L` | Switch language |
| `⌘S` | The misspelled word behind the cursor; then 1–9 picks a suggestion, `L` learns it, `I` ignores it |
| `⌥⌘C`, `⌥⌘B` | Show Cc, Bcc, or hide it while empty |
| `⇧⌘A` | Attach files |
| `⌃Q` | Show or hide the reply's quote |
| `⌘B`, `⌘I`, `⌘⇧X`, `⌘E`, `⌘K`, `⌘\` | Bold, italic, strikethrough, monospaced, link, plain text |
| `⌘⌥1`…`⌘⌥3`, `⌘⌥0` | A heading, text |
| `⌘⇧8`, `⌘⇧7`, `⌘⇧9` | A bulleted list, a numbered list, a quote (Tab and `⇧Tab` change a list's level) |

## Installing, and its log

`script/install` builds the app and swaps it in over the one in /Applications. If Wavelope is open, it waits for it to quit and then opens the new build. `--no-build` installs the build there is, and `--to DIR` installs elsewhere and opens nothing. Only the app is replaced: the database, attachments, log and Keychain token stay. A newer build upgrades the database as it opens it, and an older build refuses a database from a newer one. When the app can't start, because of that or because another copy has the database open, and it was opened from the Dock or the Finder, an alert says why.

It signs the installed app with the first valid code-signing certificate in your Keychain, so that Always Allow for the token carries over to the next build. Xcode makes one, Apple Development, with a free account. Without a certificate the signature is ad hoc, and macOS asks for the login password again after each new build. Don't share an app signed with your certificate, which can hold your name or email address: `script/bundle` always signs ad hoc.

A new database of mine is empty. Nothing is put there but what I connect, write or import.

The log is `~/Library/Logs/Wavelope/Wavelope.log`, or `Wavelope.log` beside a database named with `--db`. A line has the time, the level, the area and what happened:

```text
2026-12-16 09:12:41.020 INFO  mail         archived email 7
2026-12-16 09:12:44.871 WARN  sync         the server refused change 4 for email 12: …
```

It has addresses and attachment names, but never a message's text or subject, a search, a token or a link. A remote image that fails is logged by its server alone. Past 5 MiB it's rotated, with three older files kept.

`script/watch-log` follows it in color. `--preview` or a file name follows another, `-n 200` starts with the last 200 lines, `--only REGEX` filters and `--problems` shows only warnings and errors.

## Going back to an earlier state

Every change to the database is kept for 30 days in `Recovery/` beside it (`NAME.Recovery/` for a database not called `mail.sqlite`, beside the file itself if its path is a link), so the database can be put back as it was at any moment since. Quit Wavelope first; the binary is `/Applications/Wavelope.app/Contents/MacOS/Wavelope`, and `--db` names another database.

```sh
Wavelope --restore-points                    # what it can be put back to
Wavelope --restore-to '2026-12-17 14:30'     # put back as it was then (or RFC 3339, seconds optional)
Wavelope --restore-to TIME --into FILE       # written to a new file instead, Wavelope open or not
Wavelope --vacuum                            # vacuum now
Wavelope --records                           # print the records kept on the server, as JSON
```

- A restore is refused while Wavelope has the database open. It's checked first, written in one transaction and archived as a change of its own, so it can be undone: it prints the time to restore to for that, with its UTC offset.
- After a restore the sync goes on from there. Mail comes back as the server has it. Contacts, signatures and the other records are written to the server as they were then. Another account connected since leaves the restored one's alone. Nothing already sent is sent again, and no id is used twice. A message that waited to be sent then and never was (deleted for good before it went, or another account connected) is sent after all, and the command says so.
- A database that's missing or damaged can be restored too. What's there is moved aside, as `mail.sqlite.damaged-…`, and the restored one takes its place, with its account and what it had to send. Whatever was waiting is looked for on the server before it's sent. The command also says the last moment the archive has.
- For a day after a restore, files no message names stay in `Attachments/`, so undoing it brings drafts back with theirs. What an AI agent was being asked then isn't asked again.
- A copy made with `--into` has no account and nothing queued, for a server or an AI agent, so it never syncs. Only you can read the file.
- Part of the archive that can't be read is left as it is and listed by `--restore-points`. Archiving goes on in a new part, and the rest can still be restored to. A restore to a time only the damaged part has is refused.
- `--records` only reads, with Wavelope open or not, and refuses a database of another version.
- `Attachments/` isn't archived. Received files are downloaded again as they're opened.
- Only the archive checkpoints SQLite's log. If it can't tell that the log is the one it was reading, it starts a new generation instead of leaving a gap a restore could cross.
- The app vacuums the database as it starts when a quarter of it and at least 64 MiB is free, and not while an account's mail is still coming in. The main window shows a screen of its own meanwhile, and `⌘Q` stops it safely.

## Syncing with a JMAP server

Settings' Account takes the server (Fastmail's to start with), the username and an API token (in Fastmail: Settings → Privacy & Security). Connect checks the token, then keeps it in the Keychain (service `Wavelope: SERVER`), never in a file.

- A token without Email access is refused. One that can't send, is read-only or can't reach contacts connects, and Settings says what it can't do.
- Connecting a database that has other mail replaces that mail, after asking. My card, signatures, language rules and settings stay.
- HTTPS is required for the server and its session's endpoints. HTTP is accepted only on loopback, for testing.
- **config.toml:** my own database's server and username are also in `~/.config/wavelope/config.toml` (or under `XDG_CONFIG_HOME`), in an `[account]` table. It's read as the app starts and as Settings opens. An empty database takes the account it names. Connect writes it, through a symlink, keeping the rest of the file. One that isn't valid TOML is never written over. Databases named with `--db` ignore it.
- `--server URL --user NAME` connects a new database without asking. It never replaces mail or changes an account.
- `WAVELOPE_JMAP_SERVER`, `WAVELOPE_JMAP_USER` and `WAVELOPE_JMAP_TOKEN` override Settings, which shows them grayed.

A token can go in the Keychain from the command line too:

```sh
security add-generic-password -s "Wavelope: https://api.fastmail.com" -a you@fastmail.com -w
```

**Mail coming in.** The first sync brings in all the account's mail, 50 messages at a time, newest first, the front drawers' before the rest, and goes on after a quit. After that the server pushes changes, or is asked every 30 seconds where it can't. It's asked every 5 minutes anyway, and a push stream that misses a change sent from here within a minute is started again. When the Mac wakes from sleep, the sync connects again and asks at once. Offline, it tries again after 2 seconds, then less often, down to every 30 seconds. A server that's busy or refuses the token is tried less often still, down to every 5 minutes. The sync state is saved only after its batch is. If the server can't say what changed, the records are read again and each stored message is checked before any is removed. An answer over 256 MiB is asked for again by halves. A message that can't be read or stored by itself is left out, and the rest come in. Settings says how many there are, and the log which and why. They're tried again when they change on the server or Wavelope is updated.

**Changes going out.** Each change is queued in the transaction that made it and sent as soon as possible. A change that's refused or fails by itself is tried again after 30 seconds, doubling up to an hour, without holding up the others. Only losing the connection stops them all. A change not sent yet wins over the server's.

**Where mail is.** Drawers are mailboxes on the server: Inbox, Archive, Junk, Trash, Sent and Drafts by role, the others by name (Get back to, News, News archive, Read later, Blocked), made when first needed.

- A conversation deleted whole is one thread in the Trash on a new Mac too, and comes back whole. A message deleted by itself is a thread of its own there.
- Other folders and labels on a message are kept. Mail in a mailbox Wavelope doesn't know shows in the archive.
- A move made by another app moves the thread here if it's the newest message that came in. Otherwise the message is put back with its thread.
- `$seen`, `$answered`, `$junk` and `$notjunk` go both ways. `wavelope_trashed_from_…`, `wavelope_blocked_from_…` and `wavelope_spam_from_…` say where a thread was before.
- Someone I've written to from another app comes in approved.

**Sending.** A draft is saved on the server as it's saved here, its files uploaded first. Edited on two Macs before they've synced, it's kept as two drafts. After a send whose answer was lost, the message is looked for by its Message-ID, wherever it is now, and whether the server has it to send, so it isn't sent twice. One the server is over a minute with is left to it for 5 minutes. Mail goes as the server's identity for its From address. A send the server refuses waits and says why.

**Records.** What isn't mail is kept on the server too, so another Mac has it: contacts worth keeping, signatures, language rules, the spellchecker's words, three settings (diacritics as you type, full dates, small square images) and when threads went to the Trash. Each is a message in a mailbox called Wavelope, which some apps show. The later revision wins between two Macs. A contact changed on both before they synced keeps what each changed, the later change where both changed the same thing, and blocked wins over anything. Deleting a contact leaves a tombstone for 90 days. See [doc/remote-sync.md](remote-sync.md).

**The address book.** With a token that reaches contacts, approved contacts and I are cards in it, so Fastmail's spam filter and the phone know them.

- Wavelope changes only the name, company, addresses, language and picture on a card.
- A card or an address added elsewhere approves that person, unless they're blocked or a spammer. A card deleted elsewhere makes them a new sender again, unless another card has an address of theirs.
- Leaving Approved deletes the cards Wavelope made. Cards made elsewhere are never deleted.
- News senders are in a group card, News. Settings has a Sieve rule to paste in Fastmail so their mail is filed while the Mac is off.

**The local server.** `script/stalwart` runs [Stalwart](https://stalw.art) in Docker, sealed: no route out, reachable only on `127.0.0.1:18080`, delivering only to example.com. Each command that starts or uses it checks the seal and stops if it's broken.

## Importing from HEY

`--import FILE` puts the mail in HEY's mbox export on the account the database syncs with, and makes its senders contacts. Quit Wavelope, look at a dry run, then import:

```sh
/Applications/Wavelope.app/Contents/MacOS/Wavelope --import ~/Downloads/HEY.mbox --dry-run
/Applications/Wavelope.app/Contents/MacOS/Wavelope --import ~/Downloads/HEY.mbox
```

The export says nothing of HEY's boxes, so places are worked out from the mail ([doc/hey-import.md](hey-import.md)):

- Mine goes to Sent, and whoever I wrote to is approved.
- Senders of newsletters are put in the news, their mail in News archive.
- A sender first seen in the export's last 30 days, never written to, is a new sender, their mail unread in Sort through.
- Everyone else is approved, their mail in the archive.
- A sender Wavelope already knows stays as they are, and their mail goes where theirs goes.

Messages are matched by Message-ID, so an import can be stopped, repeated or followed by a newer export, and only what's new is added. Nothing is ever removed. A read-only token is refused. A dry run only reads, here and on the server, and works with Wavelope open.
