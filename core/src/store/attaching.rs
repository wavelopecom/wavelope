//! A draft's own attachments (doc/attachments.md, Writing): a file attached is copied at once
//! into `Attachments/` beside the database, a folder of its own as a download has
//! (`<id>-…/<name>`), and gets a row with `path` and no `blob_id` until the sync uploads it.
//! The draft is complete here, offline or with no account, whatever becomes of the file it came
//! from. A forward's files are rows with the original's `blob_id` and no file: the server has
//! them, and a message may refer to any blob in its account (RFC 8620 §6).
//!
//! Each change to them is a revision of the draft for the server (`Change::Draft`). A draft
//! discarded keeps its rows for ⌘Z (`DeletedDraft`), and its copies with them: what's left of a
//! copy no row names any more is cleared as the app starts (`sweep_attachments`).

use std::collections::HashSet;
use std::ffi::OsStr;
use std::fs;
use std::io::Write;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};

use anyhow::{Context as _, Result, bail, ensure};
use rusqlite::params;
use tempfile::TempDir;

use super::{Attachment, Change, EmailId, RESTORED_AT, Store, cache::file_name};

/// How the folder of a file copied starts, till it's an attachment's (`<id>-…`).
const UNATTACHED: &str = "0-";

/// Attaching a folder is refused with this: only a file can be.
#[derive(Debug)]
pub struct IsFolder;

impl std::fmt::Display for IsFolder {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        write!(f, "A folder can't be attached")
    }
}

impl std::error::Error for IsFolder {}

/// A file copied into a folder of its own in `Attachments/`, no row's yet: dropped, it goes.
struct Copied {
    dir: TempDir,
    /// Its name in the folder.
    name: String,
    /// As big as it was copied.
    size: u64,
}

impl Store {
    /// Attaches the file at `source` to draft `id`, copied now: its row, as it is. A folder is
    /// refused (`IsFolder`), as is a draft that's left Drafts.
    pub fn attach_file(&self, id: EmailId, source: &Path) -> Result<Attachment> {
        let meta = fs::metadata(source).with_context(|| format!("reading {}", source.display()))?;
        if meta.is_dir() {
            return Err(IsFolder.into());
        }
        ensure!(meta.is_file(), "{} isn't a file", source.display());
        let name = source
            .file_name()
            .map(|name| name.to_string_lossy().into_owned())
            .unwrap_or_else(|| "attachment".into());
        self.attach(id, &name, &mime_type_of(&name), |path| {
            copy_file(source, path)
        })
    }

    /// Attaches `data` to draft `id` as a file named `name` of `mime_type` (a picture pasted).
    pub fn attach_data(
        &self,
        id: EmailId,
        name: &str,
        mime_type: &str,
        data: &[u8],
    ) -> Result<Attachment> {
        self.attach(id, name, mime_type, |path| {
            Ok(fs::File::create_new(path)?.write_all(data)?)
        })
    }

    /// A row for a file attached to draft `id`, its copy written by `write`. It's written before
    /// the database is locked: a big file from a slow disk takes longer than the sync's own
    /// writes would wait.
    fn attach(
        &self,
        id: EmailId,
        name: &str,
        mime_type: &str,
        write: impl FnOnce(&Path) -> Result<()>,
    ) -> Result<Attachment> {
        self.ensure_draft(id)?;
        let copied = self.copy_in(name, write)?;
        self.in_transaction(|store| {
            store.ensure_draft(id)?;
            let attachment = store.add_attachment(id, name, mime_type, copied.size, None)?;
            let path = copied.become_of(attachment)?;
            store.connection.execute(
                "UPDATE attachments SET path = ?2 WHERE id = ?1",
                params![
                    attachment,
                    path.to_str().context("invalid attachment path")?,
                ],
            )?;
            store.record_change(id, Change::Draft)?;
            log::debug!(
                "attached {} to draft {id} as attachment {attachment}",
                path.display()
            );
            store
                .attachment(attachment)?
                .context("the attachment is gone")
        })
    }

    /// The file named `name` that `write` writes, in a new folder in `Attachments/`: attachment
    /// 0's, which none is, so what a crash leaves of it is cleared (`sweep_attachments`).
    fn copy_in(&self, name: &str, write: impl FnOnce(&Path) -> Result<()>) -> Result<Copied> {
        let root = self.attachments_dir();
        fs::create_dir_all(&root)?;
        ensure!(
            root.symlink_metadata()?.is_dir(),
            "invalid attachment folder"
        );
        let dir = tempfile::Builder::new()
            .prefix(UNATTACHED)
            .permissions(fs::Permissions::from_mode(0o700))
            .tempdir_in(&root)?;
        let name = file_name(name);
        let path = dir.path().join(&name);
        write(&path)?;
        let size = fs::metadata(&path)?.len();
        Ok(Copied { dir, name, size })
    }

    /// Rows for `files` (another message's: a forward's), on draft `id`: each the same blob,
    /// no file of its own (opened, it downloads as any attachment does), or for one that's still
    /// to upload, a copy of its file. One that's neither is left out. Returns them.
    pub fn carry_attachments(&self, id: EmailId, files: &[Attachment]) -> Result<Vec<Attachment>> {
        self.in_transaction(|store| {
            store.ensure_draft(id)?;
            let mut carried = Vec::new();
            for file in files {
                let (name, mime_type) = (&file.name, &file.mime_type);
                let blob = file.blob_id.as_deref();
                let copy = file.path.as_deref().filter(|path| path.is_file());
                let attachment = match (blob, copy) {
                    (Some(blob), _) => {
                        store.add_attachment(id, name, mime_type, file.size, Some(blob))?
                    }
                    (None, Some(path)) => {
                        let copied = store.attach(id, name, mime_type, |to| copy_file(path, to))?;
                        copied.id
                    }
                    (None, None) => continue,
                };
                if let Some(content_id) = &file.content_id {
                    store.set_content_id(attachment, content_id)?;
                }
                carried.push(
                    store
                        .attachment(attachment)?
                        .context("the attachment is gone")?,
                );
            }
            if !carried.is_empty() {
                store.record_change(id, Change::Draft)?;
            }
            Ok(carried)
        })
    }

    /// Takes attachment `attachment` off draft `id`, for good, and its copy here with it (none
    /// is left another row's: each has a folder of its own).
    pub fn remove_attachment(&self, id: EmailId, attachment: i64) -> Result<()> {
        let removed = self.in_transaction(|store| {
            store.ensure_draft(id)?;
            let Some(row) = store
                .attachment(attachment)?
                .filter(|row| row.email_id == id)
            else {
                return Ok(None);
            };
            store
                .connection
                .execute("DELETE FROM attachments WHERE id = ?1", [attachment])?;
            store.record_change(id, Change::Draft)?;
            Ok(Some(row))
        })?;
        if let Some(row) = removed {
            log::debug!("removed attachment {attachment} from draft {id}");
            self.remove_download(&row);
        }
        Ok(())
    }

    /// The blob attachment `attachment` was uploaded as, while it's still the file uploaded
    /// (`path`: not replaced meanwhile).
    pub fn set_uploaded(&self, attachment: i64, path: &Path, blob_id: &str) -> Result<bool> {
        let path = path.to_str().context("invalid attachment path")?;
        let updated = self.connection.execute(
            "UPDATE attachments SET blob_id = ?3 WHERE id = ?1 AND path = ?2 AND blob_id IS NULL",
            params![attachment, path, blob_id],
        )?;
        Ok(updated > 0)
    }

    /// Forgets the blob of attachment `attachment` (the server's lost it): its file, if it's
    /// here, is uploaded again.
    pub fn forget_blob(&self, attachment: i64) -> Result<()> {
        self.connection.execute(
            "UPDATE attachments SET blob_id = NULL WHERE id = ?1",
            [attachment],
        )?;
        Ok(())
    }

    /// Clears what's left in `Attachments/` that no row names any more: a discarded draft's copies
    /// once its undo is gone (the app quit), a download whose message went without taking it along.
    /// Not for a day after the database was restored to an earlier moment (`RESTORED_AT`): undone,
    /// that brings back drafts whose files are here alone. Before anything else uses the folder, as
    /// the app starts. Only a folder named as Wavelope names them (`<id>-…`), and the files in it:
    /// nothing else, and nothing deeper. Folders go by their names, as the rows' paths are another
    /// folder's once the database has been moved. Returns how many went.
    pub fn sweep_attachments(&self) -> Result<usize> {
        if self.path.is_none() {
            return Ok(0);
        }
        let restored = (self.setting(RESTORED_AT)?)
            .and_then(|at| chrono::DateTime::parse_from_rfc3339(&at).ok());
        let since = restored.map(|at| chrono::Utc::now().signed_duration_since(at));
        // In the future: the clock has been set back since.
        if since.is_some_and(|since| since < chrono::TimeDelta::days(1)) {
            log::info!("restored within the last day: the files no message names are kept");
            return Ok(0);
        }
        let root = self.attachments_dir();
        let Ok(entries) = fs::read_dir(&root) else {
            return Ok(0);
        };
        let mut statement = self
            .connection
            .prepare("SELECT path FROM attachments WHERE path IS NOT NULL")?;
        let paths: Vec<String> = statement
            .query_map([], |row| row.get(0))?
            .collect::<rusqlite::Result<_>>()?;
        let named: HashSet<&OsStr> = (paths.iter())
            .filter_map(|path| Path::new(path).parent()?.file_name())
            .collect();
        let mut swept = 0;
        for entry in entries.flatten() {
            let dir = entry.path();
            let ours = (entry.file_name().to_str())
                .and_then(|name| name.split_once('-'))
                .is_some_and(|(id, _)| !id.is_empty() && id.bytes().all(|b| b.is_ascii_digit()));
            let is_dir = entry.file_type().is_ok_and(|kind| kind.is_dir());
            if !ours || !is_dir || named.contains(entry.file_name().as_os_str()) {
                continue;
            }
            for file in fs::read_dir(&dir).into_iter().flatten().flatten() {
                if file.file_type().is_ok_and(|kind| kind.is_file()) {
                    let _ = fs::remove_file(file.path());
                }
            }
            if fs::remove_dir(&dir).is_ok() {
                swept += 1;
            }
        }
        if swept > 0 {
            log::info!("cleared {swept} attachment folders no message names");
        }
        Ok(swept)
    }

    /// Fails unless `id` is a draft in Drafts.
    fn ensure_draft(&self, id: EmailId) -> Result<()> {
        if !self.in_drafts(id)? {
            bail!("it isn't in Drafts any more");
        }
        Ok(())
    }
}

impl Copied {
    /// It's attachment `attachment`'s now, its folder named so: where the file is.
    fn become_of(self, attachment: i64) -> Result<PathBuf> {
        let made = (self.dir.path().file_name())
            .and_then(|name| name.to_str()?.strip_prefix(UNATTACHED))
            .context("invalid attachment folder")?;
        let dir = self
            .dir
            .path()
            .with_file_name(format!("{attachment}-{made}"));
        fs::rename(self.dir.path(), &dir)?;
        // Not there to clear any more.
        let _ = self.dir.keep();
        Ok(dir.join(self.name))
    }
}

fn copy_file(from: &Path, to: &Path) -> Result<()> {
    fs::copy(from, to).with_context(|| format!("copying {}", from.display()))?;
    Ok(())
}

/// A file's type by its name's extension, as macOS would say it for the common ones; anything
/// else is bytes (`application/octet-stream`).
pub fn mime_type_of(name: &str) -> String {
    let extension = Path::new(name)
        .extension()
        .and_then(|extension| extension.to_str())
        .unwrap_or_default()
        .to_ascii_lowercase();
    let kind = match extension.as_str() {
        "pdf" => "application/pdf",
        "jpg" | "jpeg" => "image/jpeg",
        "png" => "image/png",
        "gif" => "image/gif",
        "heic" => "image/heic",
        "heif" => "image/heif",
        "webp" => "image/webp",
        "tif" | "tiff" => "image/tiff",
        "bmp" => "image/bmp",
        "svg" => "image/svg+xml",
        "txt" | "text" => "text/plain",
        "md" => "text/markdown",
        "csv" => "text/csv",
        "html" | "htm" => "text/html",
        "ics" => "text/calendar",
        "vcf" => "text/vcard",
        "rtf" => "application/rtf",
        "json" => "application/json",
        "xml" => "application/xml",
        "zip" => "application/zip",
        "gz" | "tgz" => "application/gzip",
        "tar" => "application/x-tar",
        "7z" => "application/x-7z-compressed",
        "rar" => "application/vnd.rar",
        "doc" => "application/msword",
        "docx" => "application/vnd.openxmlformats-officedocument.wordprocessingml.document",
        "xls" => "application/vnd.ms-excel",
        "xlsx" => "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet",
        "ppt" => "application/vnd.ms-powerpoint",
        "pptx" => "application/vnd.openxmlformats-officedocument.presentationml.presentation",
        "odt" => "application/vnd.oasis.opendocument.text",
        "ods" => "application/vnd.oasis.opendocument.spreadsheet",
        "pages" => "application/vnd.apple.pages",
        "numbers" => "application/vnd.apple.numbers",
        "key" => "application/vnd.apple.keynote",
        "mp3" => "audio/mpeg",
        "m4a" => "audio/mp4",
        "wav" => "audio/wav",
        "mp4" | "m4v" => "video/mp4",
        "mov" => "video/quicktime",
        _ => "application/octet-stream",
    };
    kind.to_string()
}

#[cfg(test)]
mod tests {
    use chrono::Utc;

    use super::*;
    use crate::spelling::Language;
    use crate::store::Draft;

    #[test]
    fn a_file_is_copied_with_the_database_free_and_one_that_cant_be_leaves_nothing() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("mail.sqlite");
        let store = Store::open(&file).unwrap();
        let draft = Draft {
            to: String::new(),
            cc: String::new(),
            bcc: String::new(),
            subject: "Plans".into(),
            body: "Here they are.".into(),
            rich: None,
            language: Language::EnglishUs,
            in_reply_to: None,
        };
        let id = store.save_draft(None, &draft, Utc::now()).unwrap();
        // The sync's thread writes meanwhile, on a connection of its own.
        let other = rusqlite::Connection::open(&file).unwrap();
        other.busy_timeout(std::time::Duration::ZERO).unwrap();
        let attached = store
            .attach(id, "plan.pdf", "application/pdf", |path| {
                fs::write(path, b"%PDF plan")?;
                other.execute("UPDATE threads SET id = id", [])?;
                Ok(())
            })
            .unwrap();
        let path = attached.path.unwrap();
        assert_eq!(fs::read(&path).unwrap(), b"%PDF plan");
        assert_eq!(attached.size, 9);
        let folder = path.parent().unwrap().file_name().unwrap();
        let named = format!("{}-", attached.id);
        assert!(folder.to_str().unwrap().starts_with(&named));

        // Its disk pulled out half way.
        let failed = store.attach(id, "big.mov", "video/quicktime", |path| {
            fs::write(path, b"half")?;
            bail!("the disk is gone")
        });
        assert!(failed.is_err());
        assert_eq!(store.attachments(id).unwrap().len(), 1);
        let folders = fs::read_dir(store.attachments_dir()).unwrap().count();
        assert_eq!(folders, 1, "only the plan's");
        // The app killed half way: what's left is cleared as it starts.
        let left = store.attachments_dir().join("0-half");
        fs::create_dir(&left).unwrap();
        fs::write(left.join("big.mov"), b"half").unwrap();
        assert_eq!(store.sweep_attachments().unwrap(), 1);
        assert!(!left.exists() && path.exists());
    }
}
