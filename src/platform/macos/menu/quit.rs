// SPDX-License-Identifier: GPL-3.0-only

//! Coordinates a quit across every window, so each page can confirm it may unload first.

use objc2_app_kit_02::{NSAlert, NSAlertFirstButtonReturn, NSAlertStyle};
use objc2_foundation_02::{MainThreadMarker, NSString};

use super::{APP_HANDLES, OPEN_TAB_COUNTS, QUIT_CONFIRMED};
use crate::app::quit;

/// Rune's quit guard: a quit from the menu, the Dock or the system waits for every window's
/// pages to agree to unload, then quits from the last approval.
pub(super) fn quit_guard() -> bool {
    if QUIT_CONFIRMED.with(|confirmed| confirmed.replace(false)) {
        return true;
    }
    if quit::pending() {
        return false;
    }
    if APP_HANDLES.with_borrow(|handles| handles.is_empty()) {
        return true;
    }
    let has_open_tabs =
        OPEN_TAB_COUNTS.with(|counts| counts.borrow().values().any(|count| *count > 0));
    #[cfg(feature = "sparkle")]
    let updating = elaris_updater::sparkle::installation_pending();
    #[cfg(not(feature = "sparkle"))]
    let updating = false;
    if !updating && (!has_open_tabs || !crate::app::quit_confirmation_enabled()) {
        return true;
    }
    #[cfg(feature = "sparkle")]
    let restoring_downloads = updating
        && super::ACTIVE_DOWNLOAD_COUNTS
            .with(|counts| counts.borrow().values().any(|count| *count > 0));
    #[cfg(not(feature = "sparkle"))]
    let restoring_downloads = false;
    if (!updating || restoring_downloads) && !confirm_quit(updating) {
        quit_cancelled();
        return false;
    }
    quit::begin(quit::Action::Quit, None);
    false
}

fn confirm_quit(updating: bool) -> bool {
    let Some(mtm) = MainThreadMarker::new() else {
        return true;
    };
    // SAFETY: this runs from AppKit's quit callback on the main thread.
    let alert = unsafe { NSAlert::new(mtm) };
    unsafe {
        let (title, message, action) = if updating {
            (
                "Restart Elaris now?",
                "Restarting will interrupt active downloads.",
                "Restart",
            )
        } else {
            (
                "Quit Elaris?",
                "Your tabs will be here when you come back.",
                "Quit",
            )
        };
        alert.setMessageText(&NSString::from_str(title));
        alert.setInformativeText(&NSString::from_str(message));
        alert.setAlertStyle(NSAlertStyle::Informational);
        let quit = alert.addButtonWithTitle(&NSString::from_str(action));
        // Make Return activate Quit, matching the keyboard default in the Linux dialog.
        quit.setKeyEquivalent(&NSString::from_str("\r"));
        alert.addButtonWithTitle(&NSString::from_str("Cancel"));
        alert.runModal() == NSAlertFirstButtonReturn
    }
}

pub(crate) fn quit_confirmed() {
    QUIT_CONFIRMED.with(|confirmed| confirmed.set(true));
}

/// A page kept its window open, so the whole quit is abandoned.
pub(crate) fn quit_cancelled() {
    #[cfg(feature = "sparkle")]
    elaris_updater::sparkle::termination_cancelled();
    QUIT_CONFIRMED.with(|confirmed| confirmed.set(false));
}
