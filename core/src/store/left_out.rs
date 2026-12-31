//! The server's messages that can't be brought in: too large for one answer, or that can't be read
//! or stored (`sync::or_left_out`). They're left out for the rest to come in, and kept here by
//! their ids for Settings to say how many there are; the log says which, and why. One that comes
//! in after all, or goes from the server, isn't any more. The same Wavelope would fail the same,
//! so they're only asked for again as they change on the server, or by another version.

use std::collections::BTreeSet;

use anyhow::Result;
use serde::{Deserialize, Serialize};

use super::Store;

/// Where they're kept in `sync_state`, as `LeftOut` in JSON.
const KEY: &str = "left_out";
const VERSION: &str = env!("CARGO_PKG_VERSION");

#[derive(Default, Serialize, Deserialize)]
struct LeftOut {
    /// The Wavelope that tried them all last.
    #[serde(default)]
    version: String,
    #[serde(default)]
    ids: BTreeSet<String>,
}

impl Store {
    /// How many of the server's messages couldn't be brought in.
    pub fn left_out(&self) -> Result<usize> {
        Ok(self.read_left_out()?.ids.len())
    }

    /// The server's messages `asked` for came, but for those `left` out.
    pub(crate) fn note_left_out(&self, asked: &[String], left: &[String]) -> Result<()> {
        self.in_transaction(|store| {
            let mut kept = store.read_left_out()?;
            if kept.ids.is_empty() {
                if left.is_empty() {
                    return Ok(());
                }
                kept.version = VERSION.into();
            }
            for id in asked {
                kept.ids.remove(id);
            }
            kept.ids.extend(left.iter().cloned());
            store.save_left_out(&kept)
        })
    }

    /// Those another version of Wavelope left out, for this one to try.
    pub(crate) fn left_out_before(&self) -> Result<Vec<String>> {
        let kept = self.read_left_out()?;
        let before = kept.version != VERSION;
        Ok(kept.ids.into_iter().filter(|_| before).collect())
    }

    /// This Wavelope has tried them all.
    pub(crate) fn tried_left_out(&self) -> Result<()> {
        self.in_transaction(|store| {
            let mut kept = store.read_left_out()?;
            kept.version = VERSION.into();
            store.save_left_out(&kept)
        })
    }

    fn read_left_out(&self) -> Result<LeftOut> {
        let kept = self.sync_value(KEY)?;
        Ok(kept
            .and_then(|kept| serde_json::from_str(&kept).ok())
            .unwrap_or_default())
    }

    fn save_left_out(&self, left: &LeftOut) -> Result<()> {
        if left.ids.is_empty() {
            return self.delete_sync_value(KEY);
        }
        self.set_sync_value(KEY, &serde_json::to_string(left)?)
    }
}
