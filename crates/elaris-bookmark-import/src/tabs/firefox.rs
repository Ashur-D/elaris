// SPDX-License-Identifier: GPL-3.0-only

use serde_json::Value;

use super::{OpenTab, TabKind};
use crate::{BrowserSpace, Error, MAX_FILE_BYTES};

pub(super) fn session(profile: &std::path::Path) -> Option<std::path::PathBuf> {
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

pub(super) fn parse(bytes: &[u8]) -> Result<Vec<OpenTab>, Error> {
    Ok(spaces(bytes)?.into_iter().flat_map(|s| s.tabs).collect())
}

pub(crate) fn spaces(bytes: &[u8]) -> Result<Vec<BrowserSpace>, Error> {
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
    let windows = match document["windows"].as_array() {
        Some(windows) => windows.as_slice(),
        None if document["tabs"].is_array() => std::slice::from_ref(&document),
        None => return Err(Error::invalid("missing windows")),
    };
    let mut result = Vec::new();
    for (index, window) in windows
        .iter()
        .filter(|w| w["isPrivate"] != true)
        .enumerate()
    {
        let mut spaces = Vec::new();
        let mut indices = std::collections::HashMap::new();
        for space in window["spaces"].as_array().into_iter().flatten() {
            let Some(id) = space["uuid"].as_str().or_else(|| space["id"].as_str()) else {
                continue;
            };
            if indices.contains_key(id) {
                continue;
            }
            indices.insert(id, spaces.len());
            spaces.push(BrowserSpace {
                key: format!("{index}:{id}"),
                name: space["name"].as_str().unwrap_or_default().to_owned(),
                ..Default::default()
            });
        }
        for (position, tab) in window["tabs"].as_array().into_iter().flatten().enumerate() {
            if tab["isPrivate"] == true {
                continue;
            }
            let Some(entries) = tab["entries"].as_array() else {
                continue;
            };
            let current = tab["index"].as_u64().unwrap_or(entries.len() as u64);
            let Some(page) = current.checked_sub(1).and_then(|i| entries.get(i as usize)) else {
                continue;
            };
            let kind = if tab["zenEssential"] == true {
                TabKind::Favourite
            } else if tab["pinned"] == true {
                TabKind::Pinned
            } else {
                TabKind::Regular
            };
            if let Some(mut open) = OpenTab::new(
                page["url"].as_str().unwrap_or_default(),
                page["title"].as_str().unwrap_or_default(),
                kind,
                "",
            ) {
                open.folders = folders(window, &tab["groupId"]);
                open.set_pinned_url(tab["_zenPinnedInitialState"]["url"].as_str());
                open.selected = window["selected"].as_u64() == Some(position as u64 + 1);
                let workspace = tab["zenWorkspace"].as_str().unwrap_or_default();
                let at = if workspace.is_empty() && !spaces.is_empty() {
                    0
                } else {
                    *indices.entry(workspace).or_insert_with(|| {
                        let i = spaces.len();
                        spaces.push(BrowserSpace {
                            key: format!("{index}:{workspace}"),
                            ..Default::default()
                        });
                        i
                    })
                };
                spaces[at].tabs.push(open);
            }
        }
        result.extend(spaces);
    }
    Ok(result)
}

fn folders<'a>(window: &'a Value, mut id: &'a Value) -> Vec<super::TabFolder> {
    let mut path = Vec::new();
    while !id.is_null() && path.len() < 32 {
        let find = |field: &str| {
            window[field]
                .as_array()?
                .iter()
                .find(|row| row["id"] == *id)
        };
        let Some(group) = find("folders").or_else(|| find("groups")) else {
            break;
        };
        let key = id.to_string();
        if path.iter().any(|f: &super::TabFolder| f.key == key) {
            break;
        }
        let mut folder = super::TabFolder::named(group["name"].as_str().unwrap_or_default());
        folder.key = key;
        folder.collapsed = group["collapsed"] == true;
        path.push(folder);
        id = &group["parentId"];
    }
    path.reverse();
    path
}
