# Trash and Spam retention: Wavelope's and Fastmail's

Findings of 2026-12-22, on whether Fastmail could empty the Trash and Spam instead of Wavelope. Decided by the operator the same day: Wavelope keeps its own purge, 30 days, for both, and follows Fastmail's setting if an API token can ever read it.

## What Wavelope does

- `Actions::purge` (`core/src/mail.rs`) runs as the app starts and then every hour (`PURGE_EVERY`, `src/mail.rs`), and deletes what's been in the Trash or Spam for `TRASH_DAYS` (30, `core/src/store.rs`). Each says so under its name.
- **It goes by thread.** The Trash counts from `threads.trashed_at`, which is the same on every Mac (the Trash's dates record, [remote-sync.md](remote-sync.md)) and is kept when a move out of the Trash is undone. Spam counts from `threads.arrived_at`, when the thread came there or last had a message come in.
- **The server destroys the mail too:** each message deleted queues `Change::Destroy`. Mine not sent yet goes with the rest of the Trash, and mine in a thread in Spam stays in Sent.
- **What the server destroys goes here too** (`Engine::pull`, `Store::server_destroyed`), so a purge of Fastmail's own needs nothing more.

## What Fastmail does

From [Auto-purging folders and labels](https://www.fastmail.com/help/articles/9662440846735): each folder has a setting, 1 to 365 days, counted for each message from when it was put there. Pinned messages (`$flagged`) stay. The operator's Trash and Spam say about 31 days.

**An API token can't read the setting.** Checked with one read-only script on the operator's account:

- `Mailbox/get` with `properties: null` returns the standard properties alone. Naming `autoPurge` or `purgeOlderThanDays` fails with `invalidArguments`.
- The capability that carries them, `https://www.fastmail.com/dev/mail`, is refused to anyone but Fastmail's own apps (HTTP 403, `unknownCapability`). Cyrus's own is refused too.
- A web session could read them, but Fastmail's terms forbid its unpublished APIs.

## How the two meet

- Wavelope's 30 days run out before Fastmail's 31, so Wavelope decides, and its note is true. Fastmail's purge does it while no Mac runs Wavelope.
- **The operator's Fastmail setting doesn't reach Wavelope.** Set to never, Wavelope still deletes at 30 days. Set to 7, Fastmail deletes at 7 and the note is wrong.
- **Pinned mail is lost.** A message pinned on the phone and then deleted would be kept by Fastmail, but Wavelope deletes it with its thread. It neither reads nor shows `$flagged`.

Turned down: letting Fastmail do it without saying when (mine not sent would stay for good, and other servers need Wavelope's purge anyway), and a setting that copies Fastmail's (two places that drift apart).

## If Fastmail opens it

- Read both properties in `Engine::refresh_mailboxes` with `properties: null`, or by name only when the session has the capability: an unknown name fails the whole request elsewhere ([RFC 8620 §5.1](https://www.rfc-editor.org/rfc/rfc8620#section-5.1)). Add them to `jmap::Mailbox` as `#[serde(default)]` and to `mailboxes` in a new migration: unknown, off, or N days.
- While the server empties a mailbox, purge only what it never had. With its purge off, purge nothing. With the server silent, purge as today.
- The notes say the server's days, or "until you delete them".
