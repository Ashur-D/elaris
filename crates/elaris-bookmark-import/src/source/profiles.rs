// SPDX-License-Identifier: GPL-3.0-only

use std::fs;
use std::path::{Path, PathBuf};

use super::{Layout, read_limited};

impl Layout {
    pub(crate) fn chromium_data(self) -> Option<PathBuf> {
        let (mac, linux) = match self {
            Self::Chromium(mac, linux) => (mac, linux),
            Self::Arc => ("Arc/User Data", "arc"),
            Self::Dia => ("Dia/User Data", "dia"),
            Self::Firefox(..) | Self::Ardia | Self::Safari => return None,
        };
        let home = PathBuf::from(std::env::var_os("HOME")?);
        Some(support_dir(&home).join(if cfg!(target_os = "macos") {
            mac
        } else {
            linux
        }))
    }

    pub(crate) fn firefox_profile(self) -> Option<PathBuf> {
        let Self::Firefox(mac_dir, linux_dir) = self else {
            return None;
        };
        let home = PathBuf::from(std::env::var_os("HOME")?);
        let support = support_dir(&home);
        let profiles = if cfg!(target_os = "macos") {
            support.join(mac_dir).join("Profiles")
        } else {
            home.join(linux_dir)
        };
        last_profile(
            &profiles,
            |_| true,
            &[
                "places.sqlite",
                "sessionstore.jsonlz4",
                "sessionstore-backups/recovery.jsonlz4",
            ],
        )
    }
}

pub(super) fn has_chromium_data(data: &Path) -> bool {
    CHROMIUM_FILES.iter().any(|file| data.join(file).exists())
        || last_profile(data, chromium_name, CHROMIUM_FILES).is_some()
}

/// Where Ardia keeps its data, which on Linux is under another name.
pub(crate) fn ardia_dir(home: &Path) -> PathBuf {
    if cfg!(target_os = "macos") {
        return support_dir(home).join("com.ardia.browser");
    }
    std::env::var_os("XDG_DATA_HOME")
        .filter(|dir| !dir.is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(|| home.join(".local/share"))
        .join("ardia-gpui")
}

/// Where browsers keep their data: Application Support on macOS, the XDG config home on Linux.
pub(crate) fn support_dir(home: &Path) -> PathBuf {
    if cfg!(target_os = "macos") {
        home.join("Library/Application Support")
    } else {
        std::env::var_os("XDG_CONFIG_HOME")
            .map(PathBuf::from)
            .unwrap_or_else(|| home.join(".config"))
    }
}

pub(crate) fn chromium_file(data: &Path, file: &str) -> Option<PathBuf> {
    existing(chromium_profile(data)?.join(file))
}

const CHROMIUM_FILES: &[&str] = &[
    "Bookmarks",
    "History",
    "Sessions",
    "Current Session",
    "Last Session",
    "tabs.db",
];

fn chromium_name(name: &str) -> bool {
    name == "Default" || name.starts_with("Profile ") && !name.contains(['/', '\\'])
}

pub(crate) fn chromium_profile(data: &Path) -> Option<PathBuf> {
    if let Ok(bytes) = read_limited(&data.join("Local State"))
        && let Ok(state) = serde_json::from_slice::<serde_json::Value>(&bytes)
        && let Some(name) = state.pointer("/profile/last_used").and_then(|v| v.as_str())
        && chromium_name(name)
        && data.join(name).is_dir()
    {
        return Some(data.join(name));
    }
    last_profile(data, chromium_name, CHROMIUM_FILES)
        .or_else(|| data.is_dir().then(|| data.to_owned()))
}

fn last_profile(dir: &Path, keep: impl Fn(&str) -> bool, files: &[&str]) -> Option<PathBuf> {
    fs::read_dir(dir)
        .ok()?
        .flatten()
        .filter(|entry| keep(&entry.file_name().to_string_lossy()))
        .filter_map(|entry| {
            let path = entry.path();
            let modified = files
                .iter()
                .filter_map(|file| path.join(file).metadata().ok()?.modified().ok())
                .max()?;
            Some((modified, path))
        })
        .max()
        .map(|(_, path)| path)
}

pub(super) fn existing(path: PathBuf) -> Option<PathBuf> {
    path.is_file().then_some(path)
}
