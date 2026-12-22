// SPDX-License-Identifier: GPL-3.0-only

use serde_json::Value;

use super::{OpenTab, TabKind};
use crate::{Error, MAX_FILE_BYTES};

pub(super) fn parse(bytes: &[u8]) -> Result<Vec<OpenTab>, Error> {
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
