// SPDX-License-Identifier: GPL-3.0-only

//! Native macOS window restoration owned by AppKit.

#![cfg_attr(elaris_ui = "linux", allow(dead_code))]

use elaris_ui::WindowHandle as RuneWindowHandle;
use elaris_ui::raw_window_handle::RawWindowHandle;
use objc2_app_kit_02::{NSView, NSWindowFrameAutosaveName};
use objc2_foundation_02::NSString;

const FRAME_NAME: &str = "ElarisMainWindow";

pub(crate) fn with_window<T>(
    window: &RuneWindowHandle,
    operation: impl FnOnce(&objc2_app_kit_02::NSWindow) -> T,
) -> Option<T> {
    window
        .with_raw_handle(|handle| {
            let RawWindowHandle::AppKit(handle) = handle.as_raw() else {
                return None;
            };
            // SAFETY: Rune retains the AppKit view for this main-thread callback.
            let view = unsafe { &*handle.ns_view.as_ptr().cast::<NSView>() };
            let window = view.window()?;
            Some(operation(&window))
        })
        .ok()
        .flatten()
}

/// Setup shares a native window with the browser, but never its saved frame.
pub(crate) fn install(window: &RuneWindowHandle, onboarding: bool) {
    with_window(window, |native| {
        if onboarding {
            // Rune centres using AppKit's upper-quarter convention. Use the
            // geometric centre of the usable screen for the welcome panel.
            // SAFETY: Rune calls this hook on the main thread with a live window.
            unsafe {
                if let Some(screen) = native.screen() {
                    let area = screen.visibleFrame();
                    let size = native.frame().size;
                    native.setFrameOrigin(objc2_foundation_02::NSPoint::new(
                        area.origin.x + (area.size.width - size.width) * 0.5,
                        area.origin.y + (area.size.height - size.height) * 0.5,
                    ));
                }
            }
        } else {
            track_frame(native, true);
        }
        activate_at_launch(native);
    });
}

pub(crate) fn finish_setup(window: &RuneWindowHandle) {
    with_window(window, |native| track_frame(native, false));
}

fn track_frame(native: &objc2_app_kit_02::NSWindow, restore: bool) {
    let name: &NSWindowFrameAutosaveName = &NSString::from_str(FRAME_NAME);
    // SAFETY: these AppKit frame operations run on the main thread for a live Rune window.
    unsafe {
        if restore {
            native.setFrameUsingName(name);
        } else {
            // Assigning an autosave name also restores its frame. Seed it with
            // the current centre so Rune expands from the actual setup panel.
            native.saveFrameUsingName(name);
        }
        native.setFrameAutosaveName(name);
    }
}

/// Brings Elaris to the front when its first window opens. macOS doesn't activate an app that a
/// terminal launches, so without this the window opens behind the terminal and looks like it never
/// appeared. Later windows keep the user's focus where it is.
fn activate_at_launch(window: &objc2_app_kit_02::NSWindow) {
    use objc2_app_kit_02::NSApplication;
    use objc2_foundation_02::MainThreadMarker;
    use std::sync::Once;

    static LAUNCH: Once = Once::new();
    LAUNCH.call_once(|| {
        if let Some(main) = MainThreadMarker::new() {
            #[allow(deprecated)]
            NSApplication::sharedApplication(main).activateIgnoringOtherApps(true);
        }
        // App activation alone does not make this window key or order it above the
        // launching app. Rune's on_window hook runs after the native window is shown.
        window.makeKeyAndOrderFront(None);
    });
}

pub(crate) fn application_active() -> bool {
    use objc2_app_kit_02::NSApplication;
    use objc2_foundation_02::MainThreadMarker;

    // SAFETY: the marker keeps this AppKit query on the main thread.
    MainThreadMarker::new()
        .is_none_or(|main| unsafe { NSApplication::sharedApplication(main).isActive() })
}
