// SPDX-License-Identifier: GPL-3.0-only

//! Default web browser through NSWorkspace. LaunchServices accepts the request only from a bundled app
//! whose Info.plist declares the web URL schemes, so `cargo run` builds report that they cannot be set.

use block2::RcBlock;
use objc2_05::rc::autoreleasepool;
use objc2_app_kit_02::NSWorkspace;
use objc2_foundation_02::{NSBundle, NSError, NSString, NSURL};
use std::sync::mpsc;
use std::time::Duration;

const SAMPLE_WEB_URL: &str = "https://example.com/";
const WEB_SCHEMES: [&str; 2] = ["http", "https"];

/// The app bundle that is running, with symlinks resolved so it compares equal to the handler's path.
fn own_bundle_path() -> Option<String> {
    let bundle_url = unsafe { NSBundle::mainBundle().bundleURL() };
    let resolved = unsafe { bundle_url.URLByResolvingSymlinksInPath() }?;
    unsafe { resolved.path() }.map(|path| path.to_string())
}

fn handler_path() -> Option<String> {
    let sample = NSString::from_str(SAMPLE_WEB_URL);
    let web_url = unsafe { NSURL::URLWithString(&sample) }?;
    let workspace = unsafe { NSWorkspace::sharedWorkspace() };
    let handler = unsafe { workspace.URLForApplicationToOpenURL(&web_url) }?;
    let handler = unsafe { handler.URLByResolvingSymlinksInPath() }?;
    Some(unsafe { handler.path() }?.to_string())
}

pub(crate) fn is_default() -> Option<bool> {
    autoreleasepool(|_| Some(handler_path()? == own_bundle_path()?))
}

pub(crate) fn other_browser() -> Option<String> {
    autoreleasepool(|_| {
        let handler = handler_path()?;
        if handler == own_bundle_path()? {
            return None;
        }
        let path = NSString::from_str(&handler);
        let bundle = unsafe { NSBundle::bundleWithPath(&path) }?;
        Some(unsafe { bundle.bundleIdentifier() }?.to_string())
    })
}

pub(crate) fn set_default(browser: Option<&str>) -> Result<(), String> {
    autoreleasepool(|_| request_change(browser))
}

fn request_change(browser: Option<&str>) -> Result<(), String> {
    let workspace = unsafe { NSWorkspace::sharedWorkspace() };
    let bundle_url = match browser {
        None => unsafe { NSBundle::mainBundle().bundleURL() },
        Some(id) => {
            unsafe { workspace.URLForApplicationWithBundleIdentifier(&NSString::from_str(id)) }
                .ok_or("Your previous browser is no longer installed.")?
        }
    };
    let (send, replies) = mpsc::channel();
    for scheme in WEB_SCHEMES {
        let send = send.clone();
        let completion = RcBlock::new(move |error: *mut NSError| {
            let error = unsafe { error.as_ref() }.map(|e| e.localizedDescription().to_string());
            let _ = send.send(error);
        });
        let scheme = NSString::from_str(scheme);
        unsafe {
            workspace.setDefaultApplicationAtURL_toOpenURLsWithScheme_completionHandler(
                &bundle_url,
                &scheme,
                Some(&*completion),
            );
        }
    }
    drop(send);
    let mut failure = None;
    for _ in WEB_SCHEMES {
        let error = replies
            .recv_timeout(Duration::from_secs(300))
            .map_err(|_| "macOS didn’t confirm the default browser change.")?;
        failure = failure.or(error);
    }
    if let Some(error) = failure {
        return Err(error);
    }
    Ok(())
}
