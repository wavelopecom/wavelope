//! What's attached to a message, told apart by its name and type: what's a picture, what's listed
//! under the text, what a file is called and its kind; and copies of files saved from mail.
//!
//! A copy goes to a folder of the operator's, or all of a message's to one there named after its
//! subject (`make_folder`), under a name that isn't taken (`faktura.pdf`, then `faktura-2.pdf`,
//! as Safari names them). Each file is marked as downloaded (`quarantine.rs`), so macOS checks
//! what could run before it does.

use std::collections::{HashMap, HashSet};
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use anyhow::{Context as _, Result};

use crate::images::is_image_extension;
use crate::store::Attachment;

/// How many names `unique` tries before it gives up (`faktura-999.pdf`).
const MOST_NAMES: usize = 999;

/// The longest name a folder named after a subject has, in bytes: macOS takes 255, and `-999`
/// may follow it.
const FOLDER_NAME: usize = 200;

/// An attachment's `name` as it's shown: as its file is called once it's written
/// (`store::file_name`). As the sender wrote it, it could read as another kind of file than it
/// is: `Invoice\u{202e}fdp.app` as `Invoiceppa.pdf`. Where there's no room for all of it, it's
/// the middle that's left out, so what it ends with, which says what opens it, always shows.
pub fn shown_name(name: &str) -> String {
    crate::store::file_name(name)
}

/// Whether `attachment` is a picture by its type and by its name, which macOS picks the app to
/// open it with by: what a chip in a message's text opens with one click. Not an SVG, which a
/// browser would run the scripts of.
pub fn is_picture(attachment: &Attachment) -> bool {
    let mime = attachment.mime_type.to_ascii_lowercase();
    let extension = extension(&attachment.name);
    mime.starts_with("image/")
        && !mime.contains("svg")
        && (extension.is_empty() || (extension != "svg" && is_image_extension(&extension)))
}

/// What macOS runs, or has a program of its own run, when a file of that name is opened: apps,
/// installers, scripts Terminal runs, those of languages with a launcher of their own, what adds
/// itself to the system (a screen saver, a profile), and the shortcuts that may lead to any of
/// them on a disk.
const RUNS: [&str; 41] = [
    "app",
    "command",
    "tool",
    "terminal",
    "term",
    "pkg",
    "mpkg",
    "dist",
    "sh",
    "bash",
    "zsh",
    "csh",
    "tcsh",
    "ksh",
    "fish",
    "py",
    "pyc",
    "pyw",
    "rb",
    "pl",
    "php",
    "tcl",
    "jar",
    "jnlp",
    "scpt",
    "scptd",
    "applescript",
    "workflow",
    "action",
    "shortcut",
    "prefpane",
    "saver",
    "mobileconfig",
    "bundle",
    "plugin",
    "kext",
    "osax",
    "inetloc",
    "fileloc",
    "webloc",
    "url",
];

/// Whether opening the file at `path` might run something: by its name, which is what macOS
/// goes by, or with no extension by what it starts with (a script's `#!`, a program's own mark).
/// Such a file is shown in the Finder, never opened from mail (doc/attachment-security.md). One
/// that can't be read is taken for one.
pub fn runs(path: &Path) -> bool {
    let name = path.file_name().unwrap_or_default().to_string_lossy();
    match extension(name.trim_end_matches([' ', '.'])).as_str() {
        "" => starts_a_program(path).unwrap_or(true),
        extension => RUNS.contains(&extension.trim()),
    }
}

/// Whether the file at `path` starts as a script or a Mac's program does.
fn starts_a_program(path: &Path) -> io::Result<bool> {
    use std::io::Read as _;

    let mut start = Vec::new();
    fs::File::open(path)?.take(4).read_to_end(&mut start)?;
    Ok(start.starts_with(b"#!")
        || matches!(
            start[..],
            // Mach-O, 32 and 64 bits, either way around, and one for several processors.
            [0xfe, 0xed, 0xfa, 0xce | 0xcf]
                | [0xce | 0xcf, 0xfa, 0xed, 0xfe]
                | [0xca, 0xfe, 0xba, 0xbe | 0xbf]
        ))
}

/// Said under a message's files once one was shown in the Finder: `name`, as it's shown.
pub fn not_opened(name: &str) -> String {
    format!("{name} could run on this Mac, so it wasn't opened. It's in the Finder.")
}

/// A file name's extension, in lowercase; empty without one.
fn extension(name: &str) -> String {
    let extension = Path::new(name).extension().and_then(|e| e.to_str());
    extension.unwrap_or_default().to_ascii_lowercase()
}

/// Whether an inline image's alt text is its file's name, as HEY writes a photo in the text
/// (`alt="IMG_1234.jpg"`): a file of the sender's, listed under the text too.
pub fn names_file(alt: &str, name: &str) -> bool {
    // As it's shown, both: what's invisible in one doesn't make it another's.
    !alt.trim().is_empty() && shown_name(alt).eq_ignore_ascii_case(&shown_name(name))
}

/// Whether `attachment` is listed in its message's box, by the message alone (never by whether
/// its images load): a file; an inline image its text doesn't show (`inline`: the content ids
/// it shows, with their alt text, `Rich::inline_images`); one it shows that names its file
/// (`names_file`); one that's no picture, whatever the text says (`is_picture`); one whose
/// download or decoding failed (`failed`, by content id).
pub fn listed(
    attachment: &Attachment,
    inline: &HashMap<String, String>,
    failed: &HashSet<String>,
) -> bool {
    let Some(content_id) = &attachment.content_id else {
        return true;
    };
    match inline.get(content_id) {
        None => true,
        Some(alt) => {
            names_file(alt, &attachment.name)
                || !is_picture(attachment)
                || failed.contains(content_id)
        }
    }
}

/// What kind of file one is, for its icon.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Kind {
    Picture,
    Archive,
    Document,
    Other,
}

/// `attachment`'s kind, by its name and its type. By its name too for a picture: a program called
/// an image isn't one.
pub fn kind(attachment: &Attachment) -> Kind {
    let mime = attachment.mime_type.to_ascii_lowercase();
    let extension = extension(&attachment.name);
    let extension = extension.as_str();
    let says = |words: &[&str]| words.iter().any(|word| mime.contains(word));
    if is_picture(attachment) || is_image_extension(extension) {
        Kind::Picture
    } else if says(&["zip", "compressed", "x-tar", "x-7z", "x-rar"])
        || ARCHIVES.contains(&extension)
    {
        Kind::Archive
    } else if mime == "application/pdf"
        || mime.starts_with("text/")
        || says(&["document", "msword", "spreadsheet", "ms-excel"])
        || DOCUMENTS.contains(&extension)
    {
        Kind::Document
    } else {
        Kind::Other
    }
}

/// The extensions of archives, and of documents (`kind`).
const ARCHIVES: [&str; 8] = ["zip", "gz", "tgz", "tar", "7z", "rar", "bz2", "xz"];
const DOCUMENTS: [&str; 13] = [
    "pdf", "txt", "rtf", "doc", "docx", "odt", "pages", "md", "csv", "xls", "xlsx", "ods",
    "numbers",
];

/// `name`, then `name-2`, `name-3`… before its extension (`faktura-2.pdf`), as Safari names
/// what's already there.
fn unique(name: &str) -> impl Iterator<Item = String> + '_ {
    let (stem, extension) = match name.rsplit_once('.') {
        Some((stem, extension)) if !stem.is_empty() => (stem, Some(extension)),
        _ => (name, None),
    };
    std::iter::once(name.to_string()).chain((2..=MOST_NAMES).map(move |n| match extension {
        Some(extension) => format!("{stem}-{n}.{extension}"),
        None => format!("{stem}-{n}"),
    }))
}

/// Copies the file at `from` into `dir` as `name` (one that stays inside it: `file_name`), or
/// the first name after it that isn't taken. Never writes over a file. Returns where it is.
pub fn save_copy(from: &Path, dir: &Path, name: &str) -> Result<PathBuf> {
    let source = fs::File::open(from).with_context(|| format!("reading {}", from.display()))?;
    save(source, dir, name)
}

/// Writes `bytes` into `dir` as `name`, as `save_copy` copies a file: an image in a message's
/// text, saved to Downloads.
pub fn save_bytes(bytes: &[u8], dir: &Path, name: &str) -> Result<PathBuf> {
    save(bytes, dir, name)
}

fn save(mut source: impl io::Read, dir: &Path, name: &str) -> Result<PathBuf> {
    fs::create_dir_all(dir).with_context(|| format!("making {}", dir.display()))?;
    for name in unique(&crate::store::file_name(name)) {
        let path = dir.join(name);
        let mut file = match fs::File::create_new(&path) {
            Ok(file) => file,
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists => continue,
            Err(error) => return Err(error).with_context(|| format!("writing {}", path.display())),
        };
        // Marked first: there's never a moment it could be opened without.
        let written = crate::quarantine::mark(&path).and_then(|()| {
            io::copy(&mut source, &mut file).with_context(|| format!("writing {}", path.display()))
        });
        if let Err(error) = written {
            // Not half a file, nor one macOS wouldn't check.
            let _ = fs::remove_file(&path);
            return Err(error);
        }
        return Ok(path);
    }
    anyhow::bail!("every name for it is taken")
}

/// A new folder in `dir` for a message's attachments, named after its `subject` (without its
/// `Re:` and `Fwd:`, one that stays inside `dir`, at most `FOLDER_NAME` bytes; none: Attachments),
/// or the first name after it that isn't taken. Returns where it is.
pub fn make_folder(dir: &Path, subject: &str) -> Result<PathBuf> {
    fs::create_dir_all(dir).with_context(|| format!("making {}", dir.display()))?;
    let mut bytes = 0;
    let subject: String = crate::format::bare_subject(subject)
        .chars()
        .take_while(|c| {
            bytes += c.len_utf8();
            bytes <= FOLDER_NAME
        })
        .collect();
    let name = match subject.trim() {
        "" => "Attachments".to_string(),
        subject => crate::store::file_name(subject),
    };
    // A folder's name has no extension: `Faktúra 2026_11-2`, not `Faktúra 2026_11-2.11`.
    let names =
        std::iter::once(name.clone()).chain((2..=MOST_NAMES).map(|n| format!("{name}-{n}")));
    for name in names {
        let path = dir.join(name);
        match fs::create_dir(&path) {
            Ok(()) => return Ok(path),
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists => continue,
            Err(error) => return Err(error).with_context(|| format!("making {}", path.display())),
        }
    }
    anyhow::bail!("every name for its folder is taken")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sample;
    use crate::store::{Mailbox, Store};

    #[test]
    fn downloads_on_demand_once() {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::open(&dir.path().join("mail.sqlite")).unwrap();
        sample::seed(&store).unwrap();
        let email = store
            .emails(Mailbox::Inbox, 100)
            .unwrap()
            .into_iter()
            .find(|email| email.attachments > 0)
            .unwrap();
        let attachment = store.attachments(email.id).unwrap().remove(0);
        assert_eq!(attachment.path, None);
        assert_eq!(store.downloaded(&attachment), None);
        let path = store.download(&attachment).unwrap();
        assert_eq!(store.downloaded(&attachment), Some(path.clone()));
        assert!(crate::quarantine::read(&path).is_some(), "marked");
        assert!(path.starts_with(dir.path().canonicalize().unwrap().join("Attachments")));
        assert_eq!(std::fs::metadata(&path).unwrap().len(), attachment.size);
        let stored = store.attachment(attachment.id).unwrap().unwrap();
        assert_eq!(stored.path.as_deref(), Some(path.as_path()));
        assert_eq!(store.download(&stored).unwrap(), path);
    }

    #[test]
    fn what_macos_would_run_isnt_opened() {
        let dir = tempfile::tempdir().unwrap();
        let runs = |name: &str, bytes: &[u8]| {
            let path = dir.path().join(name);
            fs::write(&path, bytes).unwrap();
            runs(&path)
        };
        for name in [
            "Invoice.pdf.app",
            "photo.command",
            "Setup.PKG",
            "colors.terminal",
            "notes.sh",
            "Office.fileloc",
            "Wi-Fi.mobileconfig",
            "photo.command ",
        ] {
            assert!(runs(name, b"x"), "{name}");
        }
        for name in [
            "Invoice.pdf",
            "photo.jpg",
            "notes.txt",
            "Plan.app.pdf",
            "a.zip",
            "b.dmg",
        ] {
            // By its name alone: a text editor opens a script called a text file.
            assert!(!runs(name, b"#!/bin/sh"), "{name}");
        }
        // With no extension, by what's in it.
        assert!(runs("install", b"#!/bin/sh\n"));
        assert!(runs("tool", &[0xcf, 0xfa, 0xed, 0xfe, 7]));
        assert!(!runs("README", b"Read me first."));
        assert!(!runs("empty", b""));
        assert!(super::runs(&dir.path().join("gone")));
    }

    fn attachment(name: &str, mime_type: &str) -> Attachment {
        Attachment {
            id: 1,
            email_id: crate::store::EmailId(1),
            name: name.into(),
            mime_type: mime_type.into(),
            size: 1,
            blob_id: None,
            path: None,
            content_id: None,
        }
    }

    #[test]
    fn a_message_lists_its_files_and_the_photos_that_name_theirs() {
        let inline_as = |content_id: &str, name: &str| Attachment {
            content_id: Some(content_id.into()),
            ..attachment(name, "image/jpeg")
        };
        let photo = inline_as("photo", "IMG_1234.jpg");
        let logo = inline_as("logo", "logo.png");
        let unshown = inline_as("unshown", "map.png");
        let file = attachment("faktura.pdf", "application/pdf");
        let inline = HashMap::from([
            ("photo".to_string(), " img_1234.JPG ".to_string()),
            ("logo".to_string(), "Acme".to_string()),
        ]);
        let none = HashSet::new();
        assert!(listed(&file, &inline, &none));
        // In the text and named by its file: a photo of the sender's, listed too.
        assert!(listed(&photo, &inline, &none));
        // A newsletter's logo, drawn or a chip: not a file to list.
        assert!(!listed(&logo, &inline, &none));
        // An inline image the text never shows is listed, as a file.
        assert!(listed(&unshown, &inline, &none));
        // One that failed to load is.
        assert!(listed(&logo, &inline, &HashSet::from(["logo".to_string()])));
        assert!(!names_file("", "IMG_1234.jpg"));
        // What's no picture is, whatever the text shows it as.
        let script = Attachment {
            mime_type: "image/png".into(),
            ..inline_as("logo", "logo.command")
        };
        assert!(listed(&script, &inline, &none));
    }

    #[test]
    fn a_name_is_shown_as_its_file_is_called() {
        assert_eq!(shown_name("Faktúra 11.pdf"), "Faktúra 11.pdf");
        // Drawn as `Invoiceppa.pdf`.
        assert_eq!(shown_name("Invoice\u{202e}fdp.app"), "Invoice_fdp.app");
        assert_eq!(shown_name("a/b\nc.pdf"), "a_b_c.pdf");
        // Cut before its extension, however far that is.
        let long = shown_name(&format!("Invoice.pdf{}.command", " ".repeat(300)));
        assert!(long.starts_with("Invoice.pdf ") && long.ends_with(" .command"));
        assert!(
            names_file("IMG_1.jpg", "IMG\u{200b}_1.jpg") == names_file("IMG_1.jpg", "IMG__1.jpg")
        );
    }

    #[test]
    fn a_picture_is_one_by_its_type_and_its_name() {
        for name in ["photo.png", "IMG_1234.JPG", "Photo", "a.b.heic"] {
            assert!(is_picture(&attachment(name, "image/jpeg")), "{name}");
        }
        for name in [
            "photo.command",
            "photo.png.app",
            "photo.svg",
            "photo.html",
            "photo.terminal",
        ] {
            assert!(!is_picture(&attachment(name, "image/png")), "{name}");
        }
        assert!(!is_picture(&attachment("photo.png", "application/x-sh")));
        assert!(!is_picture(&attachment("photo", "image/svg+xml")));
    }

    #[test]
    fn each_file_has_its_kind() {
        let any = "application/octet-stream";
        for (name, mime, of) in [
            ("faktura.pdf", "application/pdf", Kind::Document),
            ("notes.docx", any, Kind::Document),
            ("logo.zip", "application/zip", Kind::Archive),
            ("backup.tar.gz", any, Kind::Archive),
            ("hero.jpg", "image/jpeg", Kind::Picture),
            ("wave.svg", any, Kind::Picture),
            ("data.bin", any, Kind::Other),
            ("photo.command", "image/png", Kind::Other),
        ] {
            assert_eq!(kind(&attachment(name, mime)), of, "{name}");
        }
    }

    #[test]
    fn a_copy_never_writes_over_a_file_and_a_folder_takes_the_subject() {
        let dir = tempfile::tempdir().unwrap();
        let from = dir.path().join("source.pdf");
        fs::write(&from, b"pdf").unwrap();
        let downloads = dir.path().join("Downloads");
        let first = save_copy(&from, &downloads, "faktura.pdf").unwrap();
        let second = save_copy(&from, &downloads, "faktura.pdf").unwrap();
        assert_eq!(first, downloads.join("faktura.pdf"));
        assert_eq!(second, downloads.join("faktura-2.pdf"));
        assert_eq!(fs::read(&second).unwrap(), b"pdf");
        assert!(crate::quarantine::read(&second).is_some(), "marked");
        // No extension, and one that only starts with a dot (hidden, kept inside).
        assert_eq!(
            save_copy(&from, &downloads, "README").unwrap(),
            downloads.join("README")
        );
        assert_eq!(
            save_copy(&from, &downloads, "README").unwrap(),
            downloads.join("README-2")
        );
        assert_eq!(
            save_copy(&from, &downloads, "../.secret").unwrap(),
            downloads.join("_.secret")
        );
        let folder = make_folder(&downloads, "Fwd: Faktúra 2026/11").unwrap();
        assert_eq!(folder, downloads.join("Faktúra 2026_11"));
        let again = make_folder(&downloads, "Re: Faktúra 2026/11").unwrap();
        assert_eq!(again, downloads.join("Faktúra 2026_11-2"));
        assert_eq!(
            make_folder(&downloads, "Re:").unwrap(),
            downloads.join("Attachments")
        );
        let long = make_folder(&downloads, &"a".repeat(300)).unwrap();
        assert_eq!(long.file_name().unwrap().len(), FOLDER_NAME);
        // In bytes, never half a character.
        let slovak = make_folder(&downloads, &"ľ".repeat(300)).unwrap();
        assert_eq!(
            slovak.file_name().unwrap().to_str(),
            Some("ľ".repeat(100).as_str())
        );
    }
}
