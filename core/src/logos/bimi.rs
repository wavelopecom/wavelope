//! Which logo a domain publishes, as its DNS records say (BIMI, Brand Indicators for Message
//! Identification): a TXT record at `default._bimi.<domain>`, `v=BIMI1; l=https://…/logo.svg`.
//! A domain without one has its organization's (`mail.example.com`, `example.com`'s), and either
//! counts only while the domain has mail that isn't from it refused or put in Spam (DMARC
//! `reject` or `quarantine`): that's what BIMI asks of who publishes a logo. Only what records
//! mean is here, from their text: no network.
//!
//! The certificate a record can name (`a=`) isn't checked: a logo's only shown for a sender
//! approved already. Nor is one picked by the part before the `@` (`lps=`): next to no one has it.

/// Where a domain's logo record is.
pub fn logo_name(domain: &str) -> String {
    format!("default._bimi.{domain}")
}

/// Where a domain's DMARC record is.
pub fn dmarc_name(domain: &str) -> String {
    format!("_dmarc.{domain}")
}

/// Domains anyone can have an address at: the provider's logo says nothing of who writes.
const PROVIDERS: &[&str] = &[
    "aol.com",
    "atlas.cz",
    "atlas.sk",
    "azet.sk",
    "centrum.cz",
    "centrum.sk",
    "email.cz",
    "fastmail.com",
    "fastmail.fm",
    "gmail.com",
    "gmx.at",
    "gmx.com",
    "gmx.de",
    "gmx.net",
    "googlemail.com",
    "hey.com",
    "hotmail.co.uk",
    "hotmail.com",
    "hotmail.sk",
    "icloud.com",
    "inmail.sk",
    "live.com",
    "mac.com",
    "mail.com",
    "mail.ru",
    "me.com",
    "msn.com",
    "orangemail.sk",
    "outlook.com",
    "outlook.cz",
    "outlook.sk",
    "pm.me",
    "pobox.sk",
    "post.cz",
    "post.sk",
    "proton.me",
    "protonmail.com",
    "qq.com",
    "seznam.cz",
    "stonline.sk",
    "tuta.com",
    "tuta.io",
    "tutanota.com",
    "volny.cz",
    "web.de",
    "yahoo.co.uk",
    "yahoo.com",
    "yahoo.de",
    "yahoo.fr",
    "yandex.com",
    "yandex.ru",
    "ymail.com",
    "zoho.com",
    "zoznam.sk",
];

/// Names that aren't in the world's DNS, or are the local network's: never asked for.
const LOCAL: &[&str] = &[
    "arpa",
    "home",
    "internal",
    "invalid",
    "lan",
    "local",
    "localhost",
    "onion",
    "test",
];

/// The domain an address's logo is looked up for: none at a provider's (`PROVIDERS`), or where
/// there's nothing to ask.
pub fn domain_of(address: &str) -> Option<String> {
    let (_, domain) = address.trim().rsplit_once('@')?;
    let domain = domain.trim_end_matches('.').to_ascii_lowercase();
    let label = |label: &str| {
        (1..=63).contains(&label.len())
            && (label.bytes()).all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
    };
    let last = domain.rsplit('.').next()?;
    let asked = domain.contains('.')
        && domain.len() <= 230
        && domain.split('.').all(label)
        && !last.bytes().all(|b| b.is_ascii_digit())
        && !LOCAL.contains(&last)
        && !PROVIDERS.contains(&domain.as_str());
    asked.then_some(domain)
}

/// `domain` and those over it, but for the last (`com`), nearest first: eight at most.
pub fn up_from(domain: &str) -> Vec<&str> {
    let mut up = vec![domain];
    let mut rest = domain;
    while let Some((_, over)) = rest.split_once('.')
        && over.contains('.')
    {
        up.push(over);
        rest = over;
    }
    // Of a very long one, its own and those nearest the top.
    if up.len() > 8 {
        up.drain(1..up.len() - 7);
    }
    up
}

/// A record's tags, `name=value` by semicolons, if its first is `v=<version>`.
fn tags<'a>(text: &'a str, version: &str) -> Option<Vec<(String, &'a str)>> {
    let tags: Vec<(String, &str)> = (text.split(';'))
        .filter_map(|tag| tag.split_once('='))
        .map(|(name, value)| (name.trim().to_ascii_lowercase(), value.trim()))
        .collect();
    let (name, value) = tags.first()?;
    (name == "v" && value.eq_ignore_ascii_case(version)).then_some(tags)
}

fn tag<'a>(tags: &[(String, &'a str)], name: &str) -> Option<&'a str> {
    (tags.iter())
        .find(|(this, _)| this == name)
        .map(|&(_, value)| value)
}

/// The one record of `version` among the texts at a name, others there (an SPF record a wildcard
/// brings) passed over: two count as none.
fn only<'a>(texts: &'a [String], version: &str) -> Option<Vec<(String, &'a str)>> {
    let mut found = texts.iter().filter_map(|text| tags(text, version));
    let first = found.next()?;
    found.next().is_none().then_some(first)
}

/// What a domain says of its logo.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Record {
    /// It's at this URL.
    Logo(String),
    /// It has a record, and no logo in it (`l=` left empty): its organization's isn't its either.
    Declined,
}

/// The logo record among the texts at `logo_name`, if there's one.
pub fn record(texts: &[String]) -> Option<Record> {
    let tags = only(texts, "BIMI1")?;
    Some(match tag(&tags, "l").unwrap_or_default() {
        "" => Record::Declined,
        url => Record::Logo(url.to_string()),
    })
}

/// What a domain has done with mail that isn't from it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Policy {
    enforced: bool,
    /// Whether it's a domain others have theirs under (`psd`): `y` it is, `n` it's an
    /// organization's own.
    suffix: Option<bool>,
}

/// The DMARC policy among the texts at `dmarc_name`, if there's one.
pub fn policy(texts: &[String]) -> Option<Policy> {
    let tags = only(texts, "DMARC1")?;
    let is = |name: &str, value: &str| {
        tag(&tags, name).is_some_and(|this| this.eq_ignore_ascii_case(value))
    };
    let whole = tag(&tags, "pct").is_none_or(|pct| pct == "100");
    let refused = is("p", "reject") || (is("p", "quarantine") && whole);
    Some(Policy {
        enforced: refused && !is("sp", "none"),
        suffix: match tag(&tags, "psd") {
            Some(psd) if psd.eq_ignore_ascii_case("y") => Some(true),
            Some(psd) if psd.eq_ignore_ascii_case("n") => Some(false),
            _ => None,
        },
    })
}

/// The organization `domain` is of, by the DMARC policies of it and those over it (`up_from`, in
/// its order): the one that says it's its own, else the one under one others have theirs under,
/// else the highest with a policy, else itself.
fn organization<'a>(up: &[(&'a str, Option<Policy>)]) -> &'a str {
    let mut highest = up[0].0;
    for (index, (name, policy)) in up.iter().enumerate() {
        match policy.as_ref().map(|policy| policy.suffix) {
            Some(Some(false)) => return name,
            Some(Some(true)) => return up[index.saturating_sub(1)].0,
            Some(None) => highest = name,
            None => {}
        }
    }
    highest
}

/// The organization of the domain first in `up`, if mail that isn't from either is refused or
/// put in Spam: each policy they have says so, and there's one.
pub fn protected<'a>(up: &[(&'a str, Option<Policy>)]) -> Option<&'a str> {
    let organization = organization(up);
    let own = up.first()?.1.as_ref();
    let over = (up.iter())
        .find(|(name, _)| *name == organization)
        .and_then(|(_, policy)| policy.as_ref());
    let mut policies = own.into_iter().chain(over).peekable();
    (policies.peek().is_some() && policies.all(|policy| policy.enforced)).then_some(organization)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn texts(texts: &[&str]) -> Vec<String> {
        texts.iter().map(|text| text.to_string()).collect()
    }

    #[test]
    fn an_addresss_domain_is_asked_for_unless_its_a_providers_or_not_in_dns() {
        let domain = |address: &str| domain_of(address);
        assert_eq!(
            domain("News@Mail.Brand.Example."),
            Some("mail.brand.example".into())
        );
        for address in [
            "someone@gmail.com",
            "someone@zoznam.sk",
            "printer@office.local",
            "me@localhost",
            "x@10.0.0.1",
            "x@brand..com",
            "x@značka.sk",
            "nobody",
        ] {
            assert_eq!(domain(address), None, "{address}");
        }
        // Exact names only: a company's own at a name like a provider's is its.
        assert!(domain("x@notgmail.com").is_some());
    }

    #[test]
    fn those_over_a_domain_go_up_to_the_last_but_one() {
        assert_eq!(up_from("brand.sk"), ["brand.sk"]);
        assert_eq!(
            up_from("a.mail.brand.sk"),
            ["a.mail.brand.sk", "mail.brand.sk", "brand.sk"]
        );
        let long = up_from("a.b.c.d.e.f.g.h.i.brand.sk");
        assert_eq!((long.len(), long[0].len(), long[7]), (8, 26, "brand.sk"));
    }

    #[test]
    fn a_record_names_a_logo_or_declines_one() {
        let logo = |list: &[&str]| record(&texts(list));
        let url = Some(Record::Logo("https://brand.sk/logo.svg".into()));
        assert_eq!(logo(&["v=BIMI1; l=https://brand.sk/logo.svg; a="]), url);
        assert_eq!(
            logo(&["V=bimi1;L= https://brand.sk/logo.svg ;avp=brand;x"]),
            url
        );
        // Others at the name are passed over, two of its own are none.
        let ours = "v=BIMI1; l=https://brand.sk/logo.svg";
        assert_eq!(logo(&["v=spf1 -all", ours]), url);
        assert_eq!(logo(&[ours, ours]), None);
        assert_eq!(logo(&["v=BIMI1; l=; a=;"]), Some(Record::Declined));
        assert_eq!(logo(&["v=BIMI1"]), Some(Record::Declined));
        assert_eq!(logo(&["l=https://brand.sk/logo.svg; v=BIMI1"]), None);
        assert_eq!(logo(&[]), None);
    }

    fn up<'a>(list: &[(&'a str, &str)]) -> Vec<(&'a str, Option<Policy>)> {
        (list.iter())
            .map(|&(name, text)| (name, policy(&texts(&[text]))))
            .collect()
    }

    #[test]
    fn a_logo_counts_only_where_forged_mail_is_turned_away() {
        let alone = |policy: &str| protected(&up(&[("brand.sk", policy)])).is_some();
        assert!(alone("v=DMARC1; p=reject"));
        assert!(alone("v=DMARC1; p=quarantine; pct=100; sp=reject"));
        assert!(!alone("v=DMARC1; p=none"));
        assert!(!alone("v=DMARC1; p=reject; sp=none"));
        assert!(!alone("v=DMARC1; p=quarantine; pct=20"));
        assert!(!alone(""));
        // A domain's own policy and its organization's both.
        let both =
            |own: &str, over: &str| protected(&up(&[("mail.brand.sk", own), ("brand.sk", over)]));
        let (reject, none) = ("v=DMARC1; p=reject", "v=DMARC1; p=none");
        assert_eq!(both("", reject), Some("brand.sk"));
        assert_eq!(both(reject, reject), Some("brand.sk"));
        assert_eq!(both(none, reject), None);
        assert_eq!(both(reject, none), None);
    }

    #[test]
    fn an_organization_is_the_highest_with_a_policy_unless_one_says_otherwise() {
        let reject = "v=DMARC1; p=reject";
        let of = |list: &[(&'static str, &str)]| organization(&up(list));
        assert_eq!(of(&[("a.brand.sk", ""), ("brand.sk", "")]), "a.brand.sk");
        assert_eq!(of(&[("a.brand.sk", ""), ("brand.sk", reject)]), "brand.sk");
        // Under a suffix others have theirs under: the one below it.
        let suffix = "v=DMARC1; p=reject; psd=y";
        let list = [
            ("a.brand.co.uk", ""),
            ("brand.co.uk", ""),
            ("co.uk", suffix),
        ];
        assert_eq!(of(&list), "brand.co.uk");
        let own = "v=DMARC1; p=reject; psd=n";
        assert_eq!(
            of(&[("a.brand.sk", own), ("brand.sk", reject)]),
            "a.brand.sk"
        );
    }
}
