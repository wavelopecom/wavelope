//! What the app's badge in the Dock counts: the unread messages in Sort through, new senders'
//! among them unless Settings leaves them out.

use crate::LogErr;
use crate::store::Store;

/// The setting that says whether new senders' mail is counted. It's this Mac's, as the theme is:
/// no record on the server has it (`store::records::SETTINGS`).
const COUNTS_NEW_SENDERS_SETTING: &str = "dock_counts_new_senders";

/// Whether the badge counts new senders' mail. It does unless turned off.
pub fn counts_new_senders(store: &Store) -> bool {
    let setting = store.setting(COUNTS_NEW_SENDERS_SETTING);
    let setting = setting
        .log_err("read whether the Dock's badge counts new senders")
        .flatten();
    setting.as_deref() != Some("off")
}

pub fn set_counts_new_senders(on: bool, store: &Store) {
    let on = if on { "on" } else { "off" };
    store
        .set_setting(COUNTS_NEW_SENDERS_SETTING, on)
        .log_err("save whether the Dock's badge counts new senders");
    log::info!("new senders counted on the Dock's badge: {on}");
}

/// The count on the badge.
pub fn unread(store: &Store) -> anyhow::Result<usize> {
    store.unread_to_sort(counts_new_senders(store))
}
