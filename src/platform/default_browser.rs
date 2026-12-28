// SPDX-License-Identifier: GPL-3.0-only

//! Whether Elaris opens web links by default, and the request that makes it so.

#[cfg(target_os = "linux")]
use super::linux::default_browser as platform;
#[cfg(target_os = "macos")]
use super::macos::default_browser as platform;

#[cfg(target_os = "windows")]
mod platform {
    pub(super) fn other_browser() -> Option<String> {
        None
    }

    pub(super) fn is_default() -> Option<bool> {
        None
    }

    pub(super) fn set_default(_: Option<&str>) -> Result<(), String> {
        Err("The Windows UI-only build cannot register as a default browser.".to_owned())
    }
}

/// Whether Elaris is the default web browser, or `None` when the system cannot say.
pub(crate) fn is_default() -> Option<bool> {
    platform::is_default()
}

/// Asks the system to make Elaris the default web browser.
pub(crate) fn make_default() -> Result<(), String> {
    platform::set_default(None)
}

pub(crate) fn previous_browser() -> Result<String, String> {
    platform::other_browser()
        .filter(|id| !id.is_empty())
        .ok_or_else(|| "Could not identify your current browser.".to_owned())
}

pub(crate) fn restore(browser: &str) -> Result<(), String> {
    if is_default() != Some(true) {
        return Err("Elaris is no longer the default browser.".into());
    }
    platform::set_default(Some(browser))?;
    if platform::other_browser().as_deref() != Some(browser) {
        return Err("Could not restore your previous default browser.".into());
    }
    Ok(())
}
