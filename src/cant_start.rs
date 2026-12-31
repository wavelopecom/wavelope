//! The app can't start (its database is from a newer Wavelope, say, or another copy has it open):
//! opened from the Dock or the Finder, it says so in an alert, as nobody sees what it says on
//! stderr. Started from a terminal, or by the tests, that's where it's said, and nothing waits.

use objc2::MainThreadMarker;
use objc2_app_kit::{NSAlert, NSApplication};
use objc2_foundation::NSString;

/// Says why, `error`, and returns once it's been read. Before gpui has the app: the alert runs on
/// its own.
pub fn say(error: &anyhow::Error) {
    if !opened_by_macos() {
        return;
    }
    let Some(main_thread) = MainThreadMarker::new() else {
        return;
    };
    let app = NSApplication::sharedApplication(main_thread);
    let alert = NSAlert::new(main_thread);
    alert.setMessageText(&NSString::from_str("Wavelope can't start"));
    alert.setInformativeText(&NSString::from_str(&sentence(&format!("{error:#}"))));
    // Over whatever's in front: it was just asked for.
    #[allow(deprecated)]
    app.activateIgnoringOtherApps(true);
    alert.runModal();
}

/// Whether macOS opened the app: what the Dock, the Finder and `open` start is launchd's child.
fn opened_by_macos() -> bool {
    std::os::unix::process::parent_id() == 1
}

/// An error as a sentence: a capital, and a full stop.
fn sentence(error: &str) -> String {
    let mut letters = error.trim().chars();
    let first: String = letters
        .next()
        .into_iter()
        .flat_map(char::to_uppercase)
        .collect();
    let sentence = format!("{first}{}", letters.as_str());
    match sentence.ends_with(['.', '!', '?']) || sentence.is_empty() {
        true => sentence,
        false => format!("{sentence}."),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_error_is_said_as_a_sentence() {
        assert_eq!(
            sentence("the database is from a newer Wavelope (version 41; this one knows 40)"),
            "The database is from a newer Wavelope (version 41; this one knows 40)."
        );
        assert_eq!(sentence("Quit it first."), "Quit it first.");
        assert_eq!(sentence(""), "");
    }

    #[test]
    fn nothing_waits_when_a_test_or_a_terminal_starts_it() {
        assert!(!opened_by_macos());
    }
}
