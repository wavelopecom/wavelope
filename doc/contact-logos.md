# Company logos for approved contacts (BIMI)

An approved contact with no picture of their own shows the logo their company publishes for its mail. BIMI is a TXT record at `default._bimi.<domain>` naming an SVG. Decided by the operator: BIMI only, no Gravatar; a picture chosen here always goes first; a contact's page says where their picture is from; and logos stay on this Mac, in neither the records nor Fastmail's cards.

## What shows

- **Order:** their own picture, then the logo, then the drawn face. Spammers keep the pile. Me, new senders, blocked contacts and agents never get a logo, even at a domain whose logo is already here.
- **Several addresses:** the logo of the first address, in their order, whose domain has one. Merging contacts, taking an address off, blocking and undoing need nothing done: whose logo shows is worked out from the contacts as they are (`Store::logos`).
- **Doubtful mail:** a message that may not be from who it says (`Store::doubt`) shows the face beside it, not the logo. Its row in a list still has the logo, as it has a picture of their own.
- **Their page** says "Photo", "Company logo" with the domain that publishes it, "Drawn face" or "Spammer's picture" (`PictureSource`). The card over a page doesn't.
- **The editor:** Remove takes a picture of their own off, and the logo is there then. Remove again takes the logo off, which is remembered for that contact (`contacts.logo_off`), and Use Logo puts it back.
- **Settings → Contact pictures → Show company logos** is on by default and this Mac's own. Off, nothing is looked up and the logos are deleted.

## Looking them up

`logos.rs` in the core has a thread with its own connection. It looks up each domain of an approved contact, whether or not they have a picture of their own, so that taking it off shows the logo at once. Domains where anyone can have an address (`bimi::PROVIDERS`) and names that aren't in the world's DNS are never asked for.

- **When:** as someone is approved or gets another address, then every 7 days if there was a logo and every 30 if not, up to a seventh later by the domain's name so they don't all come due together.
- **What couldn't be found out** (offline, a timeout, a server's error) keeps the logo there is, and is tried again after an hour, then twice as long each time, up to a day. Four in a row, and the rest wait five minutes. A definite "no" takes the logo away.
- **Offline**, macOS's resolver says of every name that it has no records. So a domain with none at all counts as having none only if `apple.com` has some at that moment.
- **The record:** `v=BIMI1` with a logo in `l=`. Other TXT records at the name are passed over, and two BIMI records count as none. A domain without one has its organization's, found by walking up the DMARC records, so no list of public suffixes is needed. A record with an empty `l=` declines, and the organization's isn't used.
- **DMARC must be enforced**, by the domain's own policy and its organization's: `reject` or `quarantine`, no `sp=none`, and no `pct` under 100 with quarantine.
- **The logo:** over HTTPS only, redirects too, up to 1 MB. SVG only, or SVGZ up to 4 MB unpacked, reaching for nothing outside itself. It's drawn whole on white, 256 pixels square, and kept as a PNG.
- **What goes out:** the domain, to DNS, and a request to where its record says the logo is. Nothing else of the contact.

**Left out:** the certificate (`a=`) isn't checked, as these are senders already approved at domains that enforce DMARC. A logo picked by the part before the `@` (`lps=`) isn't looked for.

## Where it's kept

Migration 37 adds `logos`, by the domain looked up: the domain whose record names it (`found_at`), the URL, the PNG (none: it has no logo), when it was checked, when it's due and how often it has failed. `Store::logo_checked` writes the picture only if it changed. A domain that's no contact's any more is forgotten when it comes due. `contact_picture` and `has_picture` still mean their own only, so records, cards and merging know nothing of logos.

## Tests

- **Core** (`logos/`, `store/logos/`): the record and DMARC rules, lookups on a made-up network, drawing, when each is due, who has one, and that logos change no record.
- **Off screen:** the `logos` scenario puts logos in the database itself, as nothing is looked up there. In the VM, `WAVELOPE_LOGOS=off` keeps the app from looking.
- **By hand:** `cargo test -p wavelope-core real_brands -- --ignored --nocapture` asks real DNS for a few well-known brands.
- **To try it in the preview:** add a contact with a made-up address at `linkedin.com`. The logo replaces the face within seconds.
