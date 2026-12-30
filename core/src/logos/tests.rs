use std::collections::HashMap;

use super::*;
use crate::store::{ContactEdit, ContactId, PictureEdit};

/// A network of these records and files: `None`, it can't be reached.
#[derive(Default)]
struct Fake {
    texts: HashMap<String, Option<String>>,
    files: HashMap<String, Result<Vec<u8>, bool>>,
    asked: Vec<String>,
    gone: bool,
}

const REJECT: &str = "v=DMARC1; p=reject";
const SVG: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 20 10"><rect width="20" height="10" fill="#f00"/></svg>"##;

impl Fake {
    fn new() -> Self {
        let mut fake = Self::default();
        fake.text(HAS_RECORDS, "v=spf1 -all");
        fake
    }

    fn text(&mut self, name: &str, text: &str) {
        self.texts.insert(name.into(), Some(text.into()));
    }

    /// `domain` publishes a logo at `https://<domain>/logo.svg`.
    fn publishes(&mut self, domain: &str) {
        let url = format!("https://{domain}/logo.svg");
        self.text(
            &format!("default._bimi.{domain}"),
            &format!("v=BIMI1; l={url}"),
        );
        self.text(&format!("_dmarc.{domain}"), REJECT);
        self.files.insert(url, Ok(SVG.into()));
    }

    fn find(&mut self, domain: &str) -> Found {
        Lookup::new(self).find(domain)
    }
}

impl Network for Fake {
    fn txt(&mut self, name: &str) -> Result<Vec<String>> {
        self.asked.push(name.into());
        match self.texts.get(name) {
            _ if self.gone => Ok(Vec::new()),
            None => Ok(Vec::new()),
            Some(Some(text)) => Ok(vec![text.clone()]),
            Some(None) => anyhow::bail!("no answer"),
        }
    }

    fn get(&mut self, url: &str) -> Result<Vec<u8>, Unfetched> {
        self.asked.push(url.into());
        match self.files.get(url) {
            Some(Ok(bytes)) => Ok(bytes.clone()),
            Some(Err(true)) => Err(Unfetched::Gone("404".into())),
            Some(Err(false)) | None => Err(Unfetched::Failed(anyhow::anyhow!("no answer"))),
        }
    }
}

fn at(found: &Found) -> Option<&str> {
    match found {
        Found::Logo { at, .. } => Some(at),
        _ => None,
    }
}

#[test]
fn a_domains_logo_is_its_own_or_its_organizations() {
    let mut net = Fake::new();
    net.publishes("brand.sk");
    assert_eq!(at(&net.find("brand.sk")), Some("brand.sk"));
    // One under it: the organization's, by its policy.
    assert_eq!(at(&net.find("news.brand.sk")), Some("brand.sk"));
    // One that says it has none, has none.
    net.text("default._bimi.plain.brand.sk", "v=BIMI1; l=;");
    assert!(matches!(net.find("plain.brand.sk"), Found::None));
    // Its own goes before the organization's.
    net.publishes("shop.brand.sk");
    assert_eq!(at(&net.find("shop.brand.sk")), Some("shop.brand.sk"));
    // Forged mail let through: no logo.
    net.text("_dmarc.shop.brand.sk", "v=DMARC1; p=none");
    assert!(matches!(net.find("shop.brand.sk"), Found::None));
    // Nothing there: one question, and whether DNS answers.
    net.asked.clear();
    assert!(matches!(net.find("other.sk"), Found::None));
    assert_eq!(net.asked, ["default._bimi.other.sk", HAS_RECORDS]);
}

#[test]
fn what_cant_be_found_out_isnt_taken_for_none() {
    let mut net = Fake::new();
    net.publishes("brand.sk");
    let url = "https://brand.sk/logo.svg".to_string();
    net.files.insert(url.clone(), Err(false));
    assert!(matches!(net.find("brand.sk"), Found::Failed(_)));
    net.files.insert(url.clone(), Err(true));
    assert!(matches!(net.find("brand.sk"), Found::None));
    // Not a logo that can be used: a picture of another kind.
    net.files
        .insert(url, Ok(b"\x89PNG\r\n\x1a\n and more".to_vec()));
    assert!(matches!(net.find("brand.sk"), Found::None));
    net.text("default._bimi.brand.sk", "v=BIMI1; l=http://brand.sk/a.svg");
    assert!(matches!(net.find("brand.sk"), Found::None));
    net.texts.insert("default._bimi.brand.sk".into(), None);
    assert!(matches!(net.find("brand.sk"), Found::Failed(_)));
    // No DNS: the resolver says every name has nothing.
    net.gone = true;
    assert!(matches!(net.find("brand.sk"), Found::Failed(_)));
}

#[test]
fn a_logo_is_drawn_whole_on_white_whatever_its_own_size() {
    let check = |bytes: &[u8]| {
        let image = image::load_from_memory(&drawn(bytes).unwrap()).unwrap();
        let image = image.to_rgba8();
        assert_eq!(image.dimensions(), (SIDE, SIDE));
        let (red, white) = ([255, 0, 0, 255], [255; 4]);
        // Twice as wide as it's high: to both sides, white over and under it.
        assert_eq!(image.get_pixel(2, SIDE / 2).0, red);
        assert_eq!(image.get_pixel(SIDE - 3, SIDE / 2).0, red);
        assert_eq!(image.get_pixel(SIDE / 2, 10).0, white);
        assert_eq!(image.get_pixel(SIDE / 2, SIDE - 10).0, white);
    };
    check(SVG.as_bytes());
    let packed = |bytes: &[u8]| {
        use std::io::Write as _;
        let mut packed = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::fast());
        packed.write_all(bytes).unwrap();
        packed.finish().unwrap()
    };
    check(&packed(SVG.as_bytes()));
    // Small as it comes, and huge unpacked: refused.
    let bomb = packed(&vec![b' '; LARGEST_UNPACKED as usize + 10]);
    assert!(bomb.len() < 100_000);
    assert!(drawn(&bomb).is_err());
    assert!(drawn(b"<html>not a logo</html>").is_err());
}

#[test]
fn a_failure_is_tried_again_sooner_than_an_answer_is_asked_for_again() {
    let now = Utc::now();
    let days = |found: &Found, failures: u32| {
        (due_after(found, failures, "brand.sk", now) - now).num_minutes() as f32 / (24. * 60.)
    };
    let logo = Found::Logo {
        at: "brand.sk".into(),
        url: String::new(),
        picture: Vec::new(),
    };
    assert!((7. ..=8.).contains(&days(&logo, 0)));
    assert!((30. ..=34.5).contains(&days(&Found::None, 0)));
    let failed = Found::Failed(anyhow::anyhow!("no answer"));
    let waits: Vec<f32> = (1..9).map(|n| days(&failed, n) * 24.).collect();
    assert!((1. ..=1.2).contains(&waits[0]), "{waits:?}");
    assert!(waits.windows(2).all(|pair| pair[0] <= pair[1]), "{waits:?}");
    assert!(waits[7] <= 28., "{waits:?}");
}

fn contact(store: &Store, name: &str, address: &str, picture: PictureEdit) -> ContactId {
    let edit = ContactEdit {
        name: name.into(),
        addresses: vec![address.into()],
        picture,
        ..Default::default()
    };
    store.save_contact(&edit).unwrap()
}

#[test]
fn a_pass_looks_up_whats_due_and_stops_when_the_networks_gone() {
    let store = Store::open_in_memory().unwrap();
    let brand = contact(&store, "Brand", "news@mail.brand.sk", PictureEdit::Keep);
    contact(&store, "Brand", "shop@brand.sk", PictureEdit::Keep);
    contact(&store, "Jana", "jana@gmail.com", PictureEdit::Keep);
    contact(&store, "Other", "hi@other.sk", PictureEdit::Keep);
    let mut net = Fake::new();
    net.publishes("brand.sk");
    let mut changes = 0;
    let go = |net: &mut Fake, changes: &mut i32| {
        pass(&store, net, Duration::ZERO, &|| false, &mut || {
            *changes += 1
        })
        .unwrap()
    };
    let passed = go(&mut net, &mut changes);
    assert_eq!(
        (passed.looked_up, passed.with_logo, passed.failed),
        (3, 2, 0)
    );
    assert_eq!(changes, 2);
    let fetched = |net: &Fake| net.asked.iter().filter(|a| a.starts_with("https")).count();
    assert_eq!(fetched(&net), 1, "both domains' is one file");
    assert_eq!(store.logos().unwrap()[&brand].found_at, "brand.sk");
    // Nothing's due again yet.
    net.asked.clear();
    assert_eq!(go(&mut net, &mut changes), Passed::default());
    assert!(net.asked.is_empty());
    // A provider's domain was never asked for.
    assert!(!net.asked.iter().any(|name| name.contains("gmail")));

    // The network gone: a few tries, and the rest left as due.
    for n in 0..10 {
        let address = format!("hi@new{n}.sk");
        contact(&store, "New", &address, PictureEdit::Keep);
    }
    net.gone = true;
    let passed = go(&mut net, &mut changes);
    assert!(passed.away);
    assert_eq!(passed.looked_up, GIVES_UP_AFTER);
    assert_eq!(store.due_logos(Utc::now()).unwrap().len(), 6);
    assert_eq!(changes, 2);
}

#[test]
fn a_pictures_source_is_said() {
    let store = Store::open_in_memory().unwrap();
    let logo = Logo {
        domain: "mail.brand.sk".into(),
        found_at: "brand.sk".into(),
        off: false,
    };
    let off = Logo {
        off: true,
        ..logo.clone()
    };
    let id = contact(&store, "Brand", "news@mail.brand.sk", PictureEdit::Keep);
    let mut brand = store.contact(id).unwrap().unwrap();
    let of = |contact: &Contact, logo: Option<&Logo>| PictureSource::of(contact, logo);
    assert_eq!(of(&brand, None), Some(PictureSource::Drawn));
    assert_eq!(of(&brand, Some(&off)), Some(PictureSource::Drawn));
    let source = of(&brand, Some(&logo)).unwrap();
    assert_eq!(source.says().1, "Published by brand.sk.");
    // Their own goes before it.
    brand.has_picture = true;
    assert_eq!(of(&brand, Some(&logo)), Some(PictureSource::Set));
    brand.has_picture = false;
    (brand.approved, brand.spam) = (false, true);
    assert_eq!(of(&brand, None), Some(PictureSource::Spammer));
}

/// By hand: what real brands publish now, by the real DNS and their real sites.
/// `cargo test -p wavelope-core real_brands -- --ignored --nocapture`
#[test]
#[ignore = "asks the network"]
fn real_brands_have_logos() {
    let mut real = Real;
    let mut lookup = Lookup::new(&mut real);
    for domain in ["linkedin.com", "email.apple.com", "paypal.com"] {
        let found = lookup.find(domain);
        println!("{domain}: {:?}", at(&found));
        assert!(at(&found).is_some(), "{domain}: {found:?}");
    }
    // One with no record, one that's no domain.
    for domain in ["example.com", "no-such-domain-wavelope.com"] {
        let found = lookup.find(domain);
        assert!(matches!(found, Found::None), "{domain}: {found:?}");
    }
}
