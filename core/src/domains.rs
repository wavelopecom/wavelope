//! Domains as they're read and as they are: where a link leads against what its text says
//! (`misleads`), and a domain written with letters that look like another's (`lookalike`).

use unicode_script::{Script, UnicodeScript as _};
use url::{Host, Url};

/// The host `url` opens, as a browser reads it (its user name and what a backslash hides aside),
/// in lowercase, an international one in its `xn--` form. For a `mailto:`, its first address's
/// domain. None without one.
fn of_url(url: &str) -> Option<String> {
    let url = Url::parse(url).ok()?;
    if url.scheme() == "mailto" {
        let address = url.path().replace("%40", "@");
        let (_, domain) = address.split(',').next()?.rsplit_once('@')?;
        return Some(plain(domain));
    }
    url.host_str().map(plain)
}

/// `domain` as domains are compared: in ASCII and lowercase, without a dot at its end.
fn plain(domain: &str) -> String {
    let domain = domain.trim().trim_end_matches('.');
    match Host::parse(domain) {
        Ok(host) => host.to_string(),
        Err(_) => domain.to_lowercase(),
    }
}

/// The host a link opens, where its text says another: `www.bank.example` over
/// `https://elsewhere.example/`. None where the text names no host, or this one, or one of the
/// two is within the other (`shop.example` over `news.shop.example`: a domain's owner has all
/// that's under it).
pub(crate) fn misleads(text: &str, url: &str) -> Option<String> {
    let said = hosts_in(text);
    if said.is_empty() {
        return None;
    }
    let real = of_url(url).filter(|real| !real.is_empty())?;
    let bare = |host: &str| host.strip_prefix("www.").unwrap_or(host).to_string();
    let within = |one: &str, other: &str| {
        one.strip_suffix(other)
            .is_some_and(|rest| rest.is_empty() || rest.ends_with('.'))
    };
    let real_bare = bare(&real);
    (said.iter())
        .map(|said| bare(said))
        .any(|said| !within(&said, &real_bare) && !within(&real_bare, &said))
        .then_some(real)
}

/// What ends a file's name and no domain: `report.pdf` says no host.
const FILES: [&str; 40] = [
    "pdf", "doc", "docx", "xls", "xlsx", "ppt", "pptx", "odt", "ods", "txt", "rtf", "csv", "html",
    "htm", "php", "asp", "aspx", "jsp", "js", "jsx", "ts", "tsx", "json", "xml", "yml", "yaml",
    "css", "rb", "jpg", "jpeg", "png", "gif", "svg", "heic", "webp", "mp3", "exe", "dmg", "pkg",
    "log",
];

/// The hosts a link's text names, to compare (`plain`): a URL's, an e-mail address's, or a
/// domain's alone.
fn hosts_in(text: &str) -> Vec<String> {
    if !text.contains(['.', '。', '．', '｡']) && !text.contains("://") {
        return Vec::new();
    }
    // What a browser takes for a dot in a domain.
    let text = text.replace(['。', '．', '｡'], ".");
    text.split(|c: char| c.is_whitespace() || "<>()[]{}\"'|,;“”„‘’«»".contains(c))
        .flat_map(|word| {
            let (url, rest) = match word.split_once("://") {
                Some((_, rest)) => (true, rest),
                None => (false, word),
            };
            let host = rest.split(['/', '?', '#', '\\']).next().unwrap_or(rest);
            let host = host.rsplit_once('@').map_or(host, |(_, host)| host);
            // Before a port, or after a word and a colon.
            host.split(':').map(move |host| (url, host))
        })
        .map(|(url, host)| (url, host.trim_matches(|c: char| !c.is_alphanumeric())))
        .filter(|(url, host)| (*url && !host.is_empty()) || looks_like_a_host(host))
        .map(|(_, host)| plain(host))
        .collect()
}

fn looks_like_a_host(host: &str) -> bool {
    let Some((before, last)) = host.rsplit_once('.') else {
        return false;
    };
    let ends_it = last.starts_with("xn--")
        || (last.chars().count() >= 2 && last.chars().all(char::is_alphabetic));
    ends_it
        && !FILES.contains(&last.to_ascii_lowercase().as_str())
        && before.split('.').all(|label| {
            // Not only letters: vowels that are marks of their own (in Hindi).
            !label.is_empty()
                && label
                    .chars()
                    .all(|c| c.is_alphanumeric() || c == '-' || !c.is_ascii())
        })
}

/// The `xn--` form of the domain `email` is at, where it mixes scripts: `аpple.com` with a
/// Cyrillic `а` is `xn--pple-43d.com`, and so is one all in Cyrillic under `.com`. Chinese,
/// Japanese and Korean go with Latin letters, which none of theirs look like.
pub fn lookalike(email: &str) -> Option<String> {
    let domain = crate::address::domain(email);
    if domain.is_ascii() || !mixes_scripts(&domain) {
        return None;
    }
    let host = Host::parse(&domain).ok()?.to_string();
    (host != domain).then_some(host)
}

fn mixes_scripts(domain: &str) -> bool {
    use Script::{Bopomofo, Common, Han, Hangul, Hiragana, Inherited, Katakana, Latin, Unknown};

    let scripts = || {
        (domain.chars().map(|c| c.script()))
            .filter(|script| !matches!(script, Common | Inherited | Unknown))
    };
    let east_asian = |script| matches!(script, Han | Hiragana | Katakana | Hangul | Bopomofo);
    match scripts().find(|&script| script != Latin && !east_asian(script)) {
        // With it, nothing but it.
        Some(other) => scripts().any(|script| script != other),
        None => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_link_that_says_another_host_misleads() {
        let real = |text: &str, url: &str| misleads(text, url);
        let elsewhere = "https://elsewhere.example/login?to=bank.example";
        for text in [
            "Log in at www.bank.example",
            "bank.example",
            "BANK.EXAMPLE",
            "https://bank.example/login",
            "http://bank.example:8080",
            "http://10.0.0.1/",
            "support@bank.example",
            "(bank.example)",
            "Visit:bank.example.",
            "bank。example",
            "банк.рф",
            "elsewhere.example or bank.example",
            "notelsewhere.example",
        ] {
            let host = Some("elsewhere.example".to_string());
            assert_eq!(real(text, elsewhere), host, "{text}");
        }
        // As a browser reads the link: what's before the @ is a user name, a backslash a slash.
        for url in [
            "https://bank.example@elsewhere.example/",
            "https://elsewhere.example\\@bank.example/",
            "HTTPS://ELSEWHERE.example./",
            "mailto:help@elsewhere.example?subject=bank.example",
            "mailto:help%40elsewhere.example",
        ] {
            let host = Some("elsewhere.example".to_string());
            assert_eq!(real("bank.example", url), host, "{url}");
        }
    }

    #[test]
    fn a_link_that_says_its_host_or_none_doesnt() {
        for (text, url) in [
            ("Log in", "https://bank.example/"),
            ("bank.example", "https://www.bank.example/login"),
            (
                "www.bank.example/login…",
                "https://bank.example/login/again",
            ),
            ("shop.example", "https://news.shop.example/a"),
            ("news.shop.example", "https://shop.example/a"),
            ("me@example.com", "mailto:me@example.com"),
            ("münchen.example", "https://xn--mnchen-3ya.example/"),
            ("xn--mnchen-3ya.example", "https://münchen.example/"),
            ("report.pdf", "https://files.example/1"),
            ("Version 2.10.1", "https://files.example/1"),
            ("Read more... e.g. here", "https://files.example/1"),
            ("5.30 p.m.", "https://files.example/1"),
            ("bank.example", "mailto:?subject=Hi"),
        ] {
            assert_eq!(misleads(text, url), None, "{text} over {url}");
        }
    }

    #[test]
    fn a_domain_that_mixes_scripts_has_its_other_form() {
        for (email, form) in [
            // A Cyrillic а among Latin letters.
            ("billing@\u{430}pple.example", "xn--pple-43d.example"),
            // All of the name Cyrillic, under a Latin ending.
            (
                "a@\u{441}\u{43e}\u{440}\u{430}.example",
                "xn--80a1agc.example",
            ),
            // A Greek omicron.
            ("a@g\u{3bf}ogle.example", "xn--gogle-rce.example"),
        ] {
            assert_eq!(lookalike(email).as_deref(), Some(form), "{email}");
        }
        for email in [
            "a@apple.example",
            "a@münchen.example",
            "a@žltý-kôň.example",
            "a@почта.рф",
            "a@日本語.example",
            "a@xn--pple-43d.example",
            "none",
        ] {
            assert_eq!(lookalike(email), None, "{email}");
        }
    }
}
