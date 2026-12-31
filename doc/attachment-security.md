# Opening and saving email attachments safely

Recommendations of December 20, 2026. Built since: the quarantine mark (`core/src/quarantine.rs`), on every attachment downloaded and every copy saved, before there's anything in it; and names shown as their files are called (`attachments::shown_name`), without the invisible characters that make `fdp.app` read as `ppa.pdf`, a long one without its middle, never its extension; and what macOS would run shown in the Finder, not opened (`attachments::runs`: by its extension, or without one by what it starts with). Not built: the scan, and what goes by a file's contents against its name.

Attachments download only when they're asked for. A double-click on an ordinary PDF should download it, scan it and open it, with no question from Wavelope. The same checks go for every sender, approved ones too: someone who trusts a sender to show pictures hasn't agreed to run code from them.

## What Wavelope should allow

| Result | Open | Save to Downloads |
| --- | --- | --- |
| A document or image, nothing detected | Yes | Yes |
| A program, script or installer, nothing detected | No, offer to save it | Yes, quarantined |
| Malware detected | No, the download is discarded | No |
| Couldn't be checked | No, say why and offer to try again | Not until it's checked |

- **What a file is** goes by its name, its declared type and its contents together: `Invoice.pdf.app` can wear a document's icon. What might run code never opens from Wavelope, whatever the scanner says. That's for the Finder.
- **Save all** saves what passes and lists each file it left out, with the reason.
- **Couldn't be checked** isn't passed: no scanner, old definitions, a timeout, a scan limit, an encrypted archive.

## Where to scan

[The download worker](../src/downloads.rs) has the attachment as bytes in memory. Scan those in the background before [`Store::save_download`](../core/src/store/cache.rs) writes them, the first file there is of them, and write exactly the bytes that passed. A file downloaded already skips the worker, so check it before it's used again if it has no result, has changed or needs a new scan. That covers opening, saving, Save all, and inline images in the [message](../src/email_view.rs) and in its [original](../src/original.rs).

Start with ClamAV's daemon on this Mac, over a Unix socket with [INSTREAM](https://docs.clamav.net/manual/Usage/ClamdProtocol.html), so no attachment leaves the Mac. [FreshClam](https://docs.clamav.net/manual/Usage/SignatureManagement.html) updates its definitions, [once or twice a day](https://docs.clamav.net/faq/faq-cvd.html): check that the daemon has loaded them. A new threat can still get past them.

The daemon [writes the stream to a temporary file](https://github.com/Cisco-Talos/clamav/blob/main/clamd/server-th.c#L835) of its own. If that's too much, try its [memory-buffer API](https://github.com/Cisco-Talos/clamav/blob/main/libclamav/clamav.h) in a separate helper, and check what it writes as it unpacks archives.

## Why quarantine isn't enough

The mark stays with the file, so macOS checks it whenever it's opened. For a program, [Gatekeeper](https://support.apple.com/guide/security/gatekeeper-and-runtime-protection-sec5599b66df/web) checks its signature and notarization, may ask, and can [refuse it or move it to the Trash](https://support.apple.com/en-us/102445). An ordinary PDF opens without any of that, so the mark does little against one that exploits a bug in its reader.

## How to verify

- A clean PDF opens and saves with no question, and both the cached file and the copy are quarantined.
- A harmless script disguised as a document doesn't run, though the scan is clean.
- With a detection, a timeout, no scanner, old definitions or an archive half scanned, no new file reaches the cache, Downloads or the page.
- A mixed Save all, a file downloaded earlier, and inline images in both views each go by the same result.
