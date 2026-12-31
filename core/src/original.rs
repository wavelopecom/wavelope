//! The original of a message: its HTML part as it came, as a page for a web view to show, and the
//! rules it's shown by. Nothing in it runs and nothing calls home unless it may: the page's
//! Content-Security-Policy (`page`) loads images, fonts and styles from the web only when the
//! sender's remote content is allowed (`Store::remote_content`, which fails closed), and its
//! inline images (`cid:`) then come from its attachments, as data URLs. What the policy doesn't
//! cover, a `<link>` that connects ahead (`rel=preconnect`), is taken out of the HTML. The page
//! never goes anywhere itself (`allows`).

use std::collections::HashMap;
use std::fmt::Write as _;

use anyhow::{Context as _, Result};

use crate::LogErr as _;
use crate::images::percent_decoded;
use crate::rich::strip_start;
use crate::store::{Attachment, EmailId, RemoteContent, Store};

/// The message's inline images the original shows (attachments with a content id, images, 25 MB
/// of them at most).
pub fn inline_attachments(store: &Store, email_id: EmailId) -> Vec<Attachment> {
    let attachments = store
        .attachments(email_id)
        .log_err("read the attachments")
        .unwrap_or_default();
    let mut remaining = 25 * 1024 * 1024;
    attachments
        .into_iter()
        .filter(|attachment| {
            if attachment.content_id.is_none()
                || !attachment.mime_type.starts_with("image/")
                || attachment.size > remaining
            {
                return false;
            }
            remaining -= attachment.size;
            true
        })
        .collect()
}

/// The message's inline images (`inline_attachments`), downloaded now if they weren't (the
/// sample's; the server's are by now): their content id, type and bytes.
pub fn inline_images(store: &Store, email_id: EmailId) -> Vec<(String, String, Vec<u8>)> {
    inline_attachments(store, email_id)
        .into_iter()
        .filter_map(|attachment| {
            let content_id = attachment.content_id.clone()?;
            let read = || -> Result<Vec<u8>> {
                let path = store.download(&attachment)?;
                crate::images::read_file(&path)
                    .with_context(|| format!("reading {}", path.display()))
            };
            let data = read().log_err(format_args!("read inline image {content_id}"))?;
            Some((content_id, attachment.mime_type.clone(), data))
        })
        .collect()
}

/// The page the web view loads: the HTML as it came, after a Content-Security-Policy that lets
/// nothing run, and loads nothing from the web unless `remote` allows it (images, fonts, styles,
/// media; never frames or anything else). Its inline images (`cid:`, given in `images`) become
/// data URLs (`with_images`).
pub fn page(html: &str, remote: RemoteContent, images: &[(String, String, Vec<u8>)]) -> String {
    let policy = match remote {
        RemoteContent::Allowed => {
            "default-src 'none'; style-src * 'unsafe-inline'; img-src * data:; font-src * data:; \
             media-src *"
        }
        RemoteContent::Blocked => {
            "default-src 'none'; style-src 'unsafe-inline'; img-src data:; font-src data:"
        }
    };
    // WebKit follows `<link rel=preconnect>` whatever the policy says: the sender would see the
    // message opened. Nothing else a `<link>` does is allowed here anyway.
    let body = match remote {
        RemoteContent::Allowed => html.to_string(),
        RemoteContent::Blocked => without_links(html),
    };
    let mut body = body.as_str();
    // The doctype stays first, or the page is laid out as before there were any (quirks mode);
    // ours, so that nothing of the sender's comes before the policy.
    let mut doctype = "";
    if let Some(rest) = strip_start(body.trim_start(), "<!doctype")
        && let Some((_, rest)) = rest.split_once('>')
    {
        doctype = "<!DOCTYPE html>";
        body = rest;
    }
    let body = with_images(body, images);
    // Before anything in the HTML: the parser puts it in the head, whatever follows.
    format!(
        "{doctype}<meta http-equiv=\"x-dns-prefetch-control\" content=\"off\">\
         <meta http-equiv=\"Content-Security-Policy\" content=\"{policy}; form-action 'none'; base-uri 'none'\">\
         <meta name=\"referrer\" content=\"no-referrer\">\n{body}"
    )
}

/// The most the inline images add to a page, in bytes: each is written wherever it's named.
const MOST_ADDED: usize = 32 * 1024 * 1024;

/// `html` with its inline images as data URLs, `cid:` and the content id wherever one is a URL:
/// an attribute, quoted or not, or a style's `url()`. Only those that are images by their type.
fn with_images(html: &str, images: &[(String, String, Vec<u8>)]) -> String {
    let by_id: HashMap<&str, (&str, &[u8])> = (images.iter())
        .filter(|(_, mime_type, _)| {
            // It goes in the page: nothing that could end the attribute.
            mime_type.strip_prefix("image/").is_some_and(|subtype| {
                !subtype.is_empty()
                    && (subtype.bytes()).all(|b| b.is_ascii_alphanumeric() || b"+.-".contains(&b))
            })
        })
        .map(|(id, mime_type, data)| (id.as_str(), (mime_type.as_str(), data.as_slice())))
        .collect();
    let mut out = String::with_capacity(html.len());
    if by_id.is_empty() {
        out.push_str(html);
        return out;
    }
    let mut left = MOST_ADDED;
    let mut kept = 0;
    let lower = html.to_ascii_lowercase();
    for (at, scheme) in lower.match_indices("cid:") {
        if at < kept {
            continue;
        }
        let before = &lower[..at];
        let ends: &[char] = match before.chars().next_back() {
            Some('"') => &['"'],
            Some('\'') => &['\''],
            Some('=') => &[' ', '\t', '\r', '\n', '>'],
            Some('(') => &[')'],
            // A quote in a style that's an attribute itself.
            Some(';') if before.ends_with("&quot;") || before.ends_with("&#39;") => &['&'],
            _ => continue,
        };
        // No longer than one is.
        let start = at + scheme.len();
        let Some(length) = (html[start..].char_indices())
            .take(1_000)
            .find_map(|(length, c)| ends.contains(&c).then_some(length))
        else {
            continue;
        };
        // Its special characters may be written as in any URL: `a%40b` for `a@b`.
        let id = &html[start..start + length];
        let Some((mime_type, data)) =
            (by_id.get(id)).or_else(|| by_id.get(percent_decoded(id).as_str()))
        else {
            continue;
        };
        let size = data.len().div_ceil(3) * 4 + mime_type.len() + 13;
        let Some(rest) = left.checked_sub(size) else {
            continue;
        };
        left = rest;
        out.push_str(&html[kept..at]);
        let _ = write!(out, "data:{mime_type};base64,{}", base64(data));
        kept = start + length;
    }
    out.push_str(&html[kept..]);
    out
}

/// `html` with no `<link>` elements: each made one that means nothing (`<x-link`).
fn without_links(html: &str) -> String {
    const TAG: &str = "<link";
    let mut out = String::with_capacity(html.len());
    let mut kept = 0;
    // ASCII, so its places in the lowercase copy are the HTML's.
    for (at, _) in html.to_ascii_lowercase().match_indices(TAG) {
        out.push_str(&html[kept..at]);
        out.push_str("<x-link");
        kept = at + TAG.len();
    }
    out.push_str(&html[kept..]);
    out
}

/// Standard base64, with padding.
fn base64(data: &[u8]) -> String {
    const ALPHABET: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(data.len().div_ceil(3) * 4);
    for chunk in data.chunks(3) {
        let bytes = [
            chunk[0],
            *chunk.get(1).unwrap_or(&0),
            *chunk.get(2).unwrap_or(&0),
        ];
        let n = u32::from_be_bytes([0, bytes[0], bytes[1], bytes[2]]);
        for (index, shift) in [18, 12, 6, 0].into_iter().enumerate() {
            if index <= chunk.len() {
                out.push(ALPHABET[(n >> shift & 63) as usize] as char);
            } else {
                out.push('=');
            }
        }
    }
    out
}

/// What a click on a link in the original does: one to the web or an address opens in the
/// browser (or the mail app); the page itself only ever loads the HTML it was given.
pub fn allows(url: &str, link: bool) -> Option<bool> {
    if url == "about:blank" && !link {
        return Some(true);
    }
    let opens = crate::rich::external_link(url);
    (link && opens).then_some(false)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_page_runs_nothing_and_loads_from_the_web_only_when_allowed() {
        let html = r#"<html><head><title>Hi</title></head><body><img src="cid:logo@x">
            <img src="https://example.com/pixel.gif"></body></html>"#;
        let images = [("logo@x".to_string(), "image/png".into(), b"PNG".to_vec())];
        let blocked = page(html, RemoteContent::Blocked, &[]);
        assert!(blocked.starts_with(
            "<meta http-equiv=\"x-dns-prefetch-control\" content=\"off\">\
             <meta http-equiv=\"Content-Security-Policy\""
        ));
        assert!(blocked.contains("default-src 'none'; style-src 'unsafe-inline'; img-src data:"));
        assert!(blocked.contains("cid:logo@x"));
        let allowed = page(html, RemoteContent::Allowed, &images);
        assert!(allowed.contains("img-src * data:"));
        assert!(!allowed.contains("script-src"));
        assert!(allowed.contains(r#"src="data:image/png;base64,UE5H""#));
    }

    /// WebKit connects for one whatever the Content-Security-Policy says.
    #[test]
    fn a_blocked_page_connects_nowhere_ahead() {
        let html = "<LINK rel=preconnect href='https://t.example.com'>ľ<link\nrel=icon>";
        let blocked = page(html, RemoteContent::Blocked, &[]);
        assert!(
            blocked.ends_with(
                "<x-link rel=preconnect href='https://t.example.com'>ľ<x-link\nrel=icon>"
            )
        );
        assert!(page(html, RemoteContent::Allowed, &[]).ends_with(html));
    }

    #[test]
    fn inline_images_do_not_replace_partial_ids_or_inject_attributes() {
        let html = r#"<img src="cid:logo2"><img src="cid:bad">"#;
        let images = [
            ("logo".into(), "image/png".into(), vec![1]),
            ("bad".into(), "image/png\" title=\"extra".into(), vec![1]),
        ];
        let rendered = page(html, RemoteContent::Allowed, &images);
        assert!(rendered.ends_with(html));
        assert!(rendered.contains("form-action 'none'"));
    }

    #[test]
    fn an_inline_image_is_found_however_its_named() {
        let images = [
            ("a@b".into(), "image/png".into(), b"Man".to_vec()),
            ("50%25".into(), "image/gif".into(), b"Ma".to_vec()),
        ];
        let (png, gif) = ("data:image/png;base64,TWFu", "data:image/gif;base64,TWE=");
        for (html, shown) in [
            ("<img src=\"cid:a@b\">", format!("<img src=\"{png}\">")),
            ("<img src='CID:a@b'>", format!("<img src='{png}'>")),
            // As RFC 2392 writes it.
            ("<img src='cid:a%40b'>", format!("<img src='{png}'>")),
            ("<img src='cid:50%25'>", format!("<img src='{gif}'>")),
            ("<img src=cid:a@b>ľ", format!("<img src={png}>ľ")),
            ("<img src=cid:a@b alt=x>", format!("<img src={png} alt=x>")),
            (
                "<td style='background: url(cid:a@b) red'>",
                format!("<td style='background: url({png}) red'>"),
            ),
            (
                "<td style=\"background: url(&quot;cid:a%40b&quot;)\">",
                format!("<td style=\"background: url(&quot;{png}&quot;)\">"),
            ),
        ] {
            assert_eq!(with_images(html, &images), shown);
        }
        for html in [
            "<p>cid:a@b",
            "<img src='cid:a@bc'>",
            "<img src='cid:",
            "<img src='xcid:a@b'>",
        ] {
            assert_eq!(with_images(html, &images), html);
        }
    }

    #[test]
    fn a_page_with_a_doctype_is_laid_out_by_the_standards() {
        for html in [
            "<!DOCTYPE html><p>Hi",
            "\r\n <!doctype HTML PUBLIC '-//W3C//DTD XHTML 1.0 Strict//EN'><p>Hi",
        ] {
            let page = page(html, RemoteContent::Blocked, &[]);
            assert!(
                page.starts_with("<!DOCTYPE html><meta http-equiv="),
                "{page}"
            );
            assert!(page.ends_with(">\n<p>Hi"), "{page}");
        }
        for html in ["<p>Hi", "<p><!DOCTYPE html>", "<!doctype"] {
            assert!(page(html, RemoteContent::Blocked, &[]).starts_with("<meta http-equiv="));
        }
    }

    #[test]
    fn a_page_of_nothing_but_inline_images_stays_small() {
        let images = [("a".into(), "image/png".into(), vec![0; 1024 * 1024])];
        let html = "<img src='cid:a'>".repeat(50_000);
        let page = page(&html, RemoteContent::Allowed, &images);
        assert!(page.len() < html.len() + MOST_ADDED + 1_000);
        assert!(page.contains("base64") && page.contains("cid:a"));
        let html = "'cid:".repeat(200_000);
        assert_eq!(with_images(&html, &images), html);
    }

    #[test]
    fn base64_pads_to_four() {
        assert_eq!(base64(b""), "");
        assert_eq!(base64(b"M"), "TQ==");
        assert_eq!(base64(b"Ma"), "TWE=");
        assert_eq!(base64(b"Man"), "TWFu");
        assert_eq!(base64(b"hello world"), "aGVsbG8gd29ybGQ=");
    }

    #[test]
    fn a_link_opens_in_the_browser_and_the_page_goes_nowhere() {
        assert_eq!(allows("about:blank", false), Some(true));
        assert_eq!(allows("https://example.com/", true), Some(false));
        assert_eq!(allows("mailto:jana@example.sk", true), Some(false));
        // Not a click: a redirect, a form, a frame.
        assert_eq!(allows("https://example.com/", false), None);
        assert_eq!(allows("file:///etc/passwd", true), None);
        assert_eq!(allows("javascript:alert(1)", true), None);
    }
}
