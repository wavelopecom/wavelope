# MacOS email client

- Supports only [JMAP](https://jmap.io/)
- Will be used together with [Fastmail](https://www.fastmail.com/)
- Tech stack: Rust + GPUI. In a similar fashion as another project of mine

## Motivation

HEY.com is OK as an email service/client, but it's not fitting me precisely. Some things are plain annoying and I miss the delightful feeling of rolling my own solutions for my own problems.

## Features

- Reviewing spam messages is a pain. I want to see the sender details easily, be able to copy the sender email address easily. HEY doesn't allow me.
- Spellcheck and language selection as in another project of mine. Defaults per sender and per domain (`.sk` = Slovak).
- Signature per language.
- "Power through all" in inbox missed shortcuts to archive and/or mark as seen and archive at the same time. Also the index view with all new emails open is a bad idea. Instead we enter the oldest new email in full, and marking that email (Read, Archive, Spam, etc.) moves to the next email. Cmd+Z for undo of the last action.
- Open an email in a new window from anywhere, especially useful on the Feeds page.
- One key shortcuts. For example, when viewing an email, "a" or "cmd+a" (when there is no input focus, that captures the keys, then use plain letters, like "a" for shortcuts, otherwise when inside a text input field allow cmd+ prefix to trigger the same) should archive the email, instead of HEY's m+v+p dance I have to do.
- No Screener, but mark new senders, I have not approved yet, on the inbox, and perhaps have a separate section for them. Such unapproved/unscreened senders email content never downloads any images or other external assets.
- Attachments are never downloaded by default, only on demand, when I want to open one. File name and size are shown at all times.
- BM25 full text search via https://sqlite.org/fts5.html
- Offline first - all interactions are against local SQLite database and sync is done over JMAP in the background.

## Misc ideas

### Attachment security

Scan attachments before they're opened or saved, and refuse to open what could run code, as [doc/attachment-security.md](doc/attachment-security.md) recommends.

### CLI (for agents) and URI scheme

Out of the box CLI support, with a skill so that agents can use the mail fully, like for example telling my agent "find me an email that mentions Vitamin C". Or "find these contacts, merge them and find a profile picture and set it".

With that it would be useful to have a wavelope:// link scheme supported on the mac, so that the agent can give me links the app can open, like to an email or draft. A link icon can be in the top right corner of the app, upon clicking it, the wavelope:// link for the current screen is copied to the clipboard.

When running in preview mode, or with different database, the link should carry that information, maybe as URL parameters, so agents can clearly identify exactly what it refers to.

Clicking on such link in macos and from the terminal should open the app on that page.

The first iteration of the CLI should now allow emailing sending, only writing drafts.

The agent should be able to get to all email raw details (headers, etc.) to be able to debug/analyze a spam email, etc.

## Peak

Hovering over top menu items brings up a few latest messages in some sort of a fan out list. Useful for quickly checking on News or jumping to recent email.

## IMAP and STMP integration and multi account support

Use case: I want to connect my Gmail account. The advantage to just getting it forwarded to my main account I already use with Wavelope is that I'll also see the spam folder. Plus this greatly expands the usefulness of this app to other people. Initially go with plain server/username/password authentication via https://myaccount.google.com/apppasswords

Initially we can just receive all email into a single inbox.

We should also allow to select the sender when writing or replying to emails.

Planned, not built: [doc/imap.md](doc/imap.md).

## RSS integration into the News (and possibly rename News into Feed)

TODO

## Regex contact email addresses

I'd like a way for changing senders like no-reply-*@anthropic.com to land under the same contact. Since "*" is an allowed character in the email address, it can't be as simple as adding another address into the contact like this.
