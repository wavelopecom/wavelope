//! About Wavelope, in the app's menu: macOS's own panel, with the icon, the name, the version and,
//! in the copyright's line, the license, from the bundle's `Info.plist` (`script/bundle`). It
//! isn't one of gpui's windows, which would take ⌘W for the window under it: the menu's Close
//! Window (`CloseFront`) closes the panel while it has the keyboard, and is ⌘W otherwise. Off
//! screen, it's only logged.

use gpui::{App, Global};
use objc2::MainThreadMarker;
use objc2::rc::Retained;
use objc2_app_kit::{
    NSAboutPanelOptionApplicationVersion, NSAboutPanelOptionVersion, NSApplication, NSWindow,
};
use objc2_foundation::{NSDictionary, NSString};

use crate::keys::{About, CloseFront, CloseWindow};

const VERSION: &str = env!("CARGO_PKG_VERSION");

/// The panel, once it's been shown: macOS keeps the one.
struct Panel(Retained<NSWindow>);

impl Global for Panel {}

pub fn init(cx: &mut App) {
    cx.on_action(|_: &About, cx| show(cx));
    cx.on_action(|_: &CloseFront, cx| {
        if !close(cx) {
            // Once this action is done with the window it came through.
            cx.defer(|cx| cx.dispatch_action(&CloseWindow));
        }
    });
}

fn show(cx: &mut App) {
    log::info!("showed About Wavelope: {VERSION}");
    if crate::off_screen() {
        return;
    }
    let Some(main_thread) = MainThreadMarker::new() else {
        log::warn!("About Wavelope can only be shown on the main thread");
        return;
    };
    let app = NSApplication::sharedApplication(main_thread);
    let before = app.keyWindow();
    let build = build(VERSION, option_env!("WAVELOPE_BUILD").unwrap_or("dev"));
    let (version, build) = (NSString::from_str(VERSION), NSString::from_str(build));
    // SAFETY: both options are strings, as macOS has them.
    unsafe {
        let options = NSDictionary::from_slices(
            &[
                NSAboutPanelOptionApplicationVersion,
                NSAboutPanelOptionVersion,
            ],
            &[version.as_ref(), build.as_ref()],
        );
        app.orderFrontStandardAboutPanelWithOptions(&options);
    }
    // It has the keyboard now, unless it had it before: then it's the one kept.
    if let Some(panel) = app.keyWindow()
        && before.is_none_or(|before| before != panel)
    {
        cx.set_global(Panel(panel));
    }
}

/// Closes the panel if it has the keyboard: whether it did.
fn close(cx: &App) -> bool {
    let Some(Panel(panel)) = cx.try_global::<Panel>() else {
        return false;
    };
    if !panel.isKeyWindow() {
        return false;
    }
    panel.performClose(None);
    log::info!("closed About Wavelope");
    true
}

/// What's in brackets after the version: the commit it was built from (`git describe`), nothing
/// for a release's own.
fn build<'a>(version: &str, build: &'a str) -> &'a str {
    if build.strip_prefix('v') == Some(version) {
        ""
    } else {
        build
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_release_says_its_version_alone_and_any_other_build_its_commit() {
        assert_eq!(build("1.1.0", "v1.1.0"), "");
        assert_eq!(build("1.1.0", "v1.1.0-dirty"), "v1.1.0-dirty");
        assert_eq!(build("1.1.0", "v1.1.0-2-g0a1b2c3"), "v1.1.0-2-g0a1b2c3");
        assert_eq!(build("1.1.0", "dev"), "dev");
    }
}
