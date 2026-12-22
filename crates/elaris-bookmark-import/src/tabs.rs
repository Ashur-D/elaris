// SPDX-License-Identifier: GPL-3.0-only

mod chromium;
mod dia;
#[cfg(test)]
mod tests;

use std::path::{Path, PathBuf};

use serde_json::Value;

use crate::source::{chromium_profile, read_limited, support_dir};
use crate::{Error, MAX_FILE_BYTES, Source, arc};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TabKind {
    Regular,
    Pinned,
    Favourite,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OpenTab {
    pub url: String,
    pub title: String,
    pub kind: TabKind,
    pub group: String,
}

impl OpenTab {
    pub(crate) fn new(address: &str, title: &str, kind: TabKind, group: &str) -> Option<Self> {
        let url = url::Url::parse(address).ok()?;
        if !matches!(url.scheme(), "http" | "https")
            || !url.username().is_empty()
            || url.password().is_some()
        {
            return None;
        }
        Some(Self {
            url: url.into(),
            title: title.trim().chars().take(1024).collect(),
            kind,
            group: group.trim().chars().take(128).collect(),
        })
    }
}

impl Source {
    pub(crate) fn tab_file(self) -> Option<PathBuf> {
        match self {
            Self::Arc => self.find(),
            Self::Ardia => {
                let home = PathBuf::from(std::env::var_os("HOME")?);
                let path = support_dir(&home).join("com.ardia.browser/session.json");
                path.is_file().then_some(path)
            }
            Self::Safari => {
                let home = PathBuf::from(std::env::var_os("HOME")?);
                [
                    "Library/Safari",
                    "Library/Containers/com.apple.Safari/Data/Library/Safari",
                ]
                .map(|dir| home.join(dir).join("LastSession.plist"))
                .into_iter()
                .find(|path| path.is_file())
            }
            _ if let Some(data) = self.chromium_data() => {
                if self == Self::Dia {
                    dia::session(&data)
                } else {
                    chromium::session(&chromium_profile(&data)?)
                }
            }
            _ => {
                let profile = self.firefox_profile()?;
                [
                    "sessionstore.jsonlz4",
                    "sessionstore-backups/recovery.jsonlz4",
                    "sessionstore-backups/recovery.baklz4",
                    "sessionstore-backups/previous.jsonlz4",
                ]
                .into_iter()
                .map(|file| profile.join(file))
                .filter(|path| path.is_file())
                .max_by_key(|path| path.metadata().and_then(|m| m.modified()).ok())
            }
        }
    }

    pub fn load_tabs(self) -> Result<Vec<OpenTab>, Error> {
        let path = self.tab_file().ok_or(Error::NotFound(self.label()))?;
        let bytes = read_limited(&path)?;
        match self {
            Self::Arc => arc::tabs(&bytes),
            Self::Ardia => ardia(&bytes),
            Self::Safari => safari(&bytes),
            Self::Dia if path.ends_with("StorableProfileContainers.json") => {
                dia::containers(&bytes)
            }
            _ if self.chromium_data().is_some() => chromium::parse(&bytes),
            _ => firefox(&bytes),
        }
    }
}

fn ardia(bytes: &[u8]) -> Result<Vec<OpenTab>, Error> {
    let root: Value = serde_json::from_slice(bytes).map_err(Error::invalid)?;
    let tabs = root["tabs"].as_array().ok_or_else(|| Error::invalid("missing Ardia tabs"))?;
    let by_id: std::collections::HashMap<_, _> = tabs.iter()
        .filter_map(|tab| Some((tab["id"].as_str()?, tab))).collect();
    let mut result = Vec::new();
    for window in root["windows"].as_array().into_iter().flatten().filter(|w| w["kind"] == "main") {
        for id in window["tabIds"].as_array().into_iter().flatten().filter_map(Value::as_str) {
            let Some(tab) = by_id.get(id) else { continue };
            if tab["windowId"] != window["id"] {
                continue;
            }
            let kind = if tab["pin"].is_string() { TabKind::Pinned } else { TabKind::Regular };
            let title = tab["customTitle"].as_str().or_else(|| tab["title"].as_str()).unwrap_or_default();
            if let Some(tab) = OpenTab::new(tab["url"].as_str().unwrap_or_default(), title, kind, "") {
                result.push(tab);
            }
        }
    }
    Ok(result)
}

pub fn read_dia_export(path: &Path) -> Result<Vec<OpenTab>, Error> {
    let bytes = read_limited(path)?;
    let tabs = if path
        .extension()
        .is_some_and(|ext| ext.eq_ignore_ascii_case("json"))
    {
        dia::containers(&bytes)?
    } else {
        dia::markdown(std::str::from_utf8(&bytes).map_err(Error::invalid)?)
    };
    if tabs.is_empty() {
        return Err(Error::invalid("no web tabs found in this Dia export"));
    }
    Ok(tabs)
}

fn firefox(bytes: &[u8]) -> Result<Vec<OpenTab>, Error> {
    let block = bytes
        .strip_prefix(b"mozLz40\0")
        .ok_or_else(|| Error::invalid("not a Firefox session"))?;
    let size = block
        .first_chunk::<4>()
        .map(|size| u32::from_le_bytes(*size))
        .filter(|&size| u64::from(size) <= MAX_FILE_BYTES)
        .ok_or_else(|| Error::invalid("invalid session length"))?;
    let json = lz4_flex::block::decompress(&block[4..], size as usize).map_err(Error::invalid)?;
    let document: Value = serde_json::from_slice(&json).map_err(Error::invalid)?;
    let windows = document["windows"]
        .as_array()
        .ok_or_else(|| Error::invalid("missing windows"))?;
    let mut result = Vec::new();
    for window in windows.iter().filter(|w| w["isPrivate"] != true) {
        for tab in window["tabs"].as_array().into_iter().flatten() {
            if tab["isPrivate"] == true {
                continue;
            }
            let Some(entries) = tab["entries"].as_array() else {
                continue;
            };
            let index = tab["index"].as_u64().unwrap_or(entries.len() as u64);
            let Some(page) = index.checked_sub(1).and_then(|i| entries.get(i as usize)) else {
                continue;
            };
            let kind = if tab["pinned"] == true {
                TabKind::Pinned
            } else {
                TabKind::Regular
            };
            let group = window["groups"]
                .as_array()
                .into_iter()
                .flatten()
                .find(|group| !tab["groupId"].is_null() && group["id"] == tab["groupId"])
                .and_then(|group| group["name"].as_str())
                .unwrap_or_default();
            if let Some(tab) = OpenTab::new(
                page["url"].as_str().unwrap_or_default(),
                page["title"].as_str().unwrap_or_default(),
                kind,
                group,
            ) {
                result.push(tab);
            }
        }
    }
    Ok(result)
}

fn safari(bytes: &[u8]) -> Result<Vec<OpenTab>, Error> {
    use plist::Value;
    let root = Value::from_reader(std::io::Cursor::new(bytes)).map_err(Error::invalid)?;
    let windows = root
        .as_dictionary()
        .and_then(|d| d.get("SessionWindows"))
        .and_then(Value::as_array)
        .ok_or_else(|| Error::invalid("missing Safari windows"))?;
    let mut result = Vec::new();
    for window in windows.iter().filter_map(Value::as_dictionary) {
        if window.get("IsPrivateWindow").and_then(Value::as_boolean) == Some(true) {
            continue;
        }
        for tab in window
            .get("TabStates")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .filter_map(Value::as_dictionary)
        {
            let text = |key: &str| tab.get(key).and_then(Value::as_string).unwrap_or_default();
            let kind = if tab.get("IsPinned").and_then(Value::as_boolean) == Some(true) {
                TabKind::Pinned
            } else {
                TabKind::Regular
            };
            if let Some(tab) = OpenTab::new(text("TabURL"), text("TabTitle"), kind, "") {
                result.push(tab);
            }
        }
    }
    Ok(result)
}
