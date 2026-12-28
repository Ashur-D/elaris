// SPDX-License-Identifier: GPL-3.0-only

use std::fs::{self, File};
use std::io::{self, Read};
use std::path::Path;
use std::time::SystemTime;

use elaris_core::settings::{ContentBlockList, MAX_CONTENT_BLOCKER_LIST_BYTES};
use serde_json::Value;

use super::{List, MAX_CUSTOM_LISTS, Manager, builtin, download, remote, store};

fn read(path: &Path, limit: u64) -> io::Result<Option<(String, SystemTime)>> {
    let metadata = match fs::symlink_metadata(path) {
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(None),
        result => result?,
    };
    if !metadata.is_file() || metadata.len() > limit {
        return Ok(None);
    }
    let mut contents = String::new();
    File::open(path)?
        .take(limit + 1)
        .read_to_string(&mut contents)?;
    if contents.len() as u64 > limit {
        return Ok(None);
    }
    Ok(Some((contents, metadata.modified()?)))
}

fn legacy_list(value: &Value, subscription: bool) -> Option<List> {
    let id = value.get("identifier")?.as_str()?;
    if !store::valid_id(id) || !value.get("enabled")?.as_bool()? {
        return None;
    }
    if subscription {
        let url = download::subscription_url(value.get("url")?.as_str()?).ok()?;
        Some(remote(id, &url))
    } else {
        let name = value.get("name")?.as_str()?.trim();
        if name.is_empty() || name.len() > 1024 || name.contains('\0') {
            return None;
        }
        Some(List {
            identifier: id.into(),
            name: name.into(),
            url: None,
        })
    }
}

impl Manager {
    pub(super) fn migrate(&mut self, settings: &Path, lists: &Path) -> Result<(), String> {
        let marker = self.root.join("ladybird-migrated");
        if marker.try_exists().map_err(|error| error.to_string())? {
            return Ok(());
        }
        for list in ContentBlockList::ALL.map(builtin) {
            self.copy_legacy(lists, list, false)?;
        }
        if let Some((text, _)) =
            read(settings, 16 * 1024 * 1024).map_err(|error| error.to_string())?
        {
            let document = match serde_json::from_str::<Value>(&text) {
                Ok(document) => document,
                Err(error) => {
                    elaris_core::log::warn!(
                        "storage",
                        "could not read the old content blocker settings: {error}"
                    );
                    return Ok(());
                }
            };
            let blockers = &document["contentBlockers"];
            for (key, subscription) in [("customSubscriptions", true), ("localLists", false)] {
                let Some(entries) = blockers[key].as_array() else {
                    continue;
                };
                for value in entries {
                    if self.custom.len() == MAX_CUSTOM_LISTS {
                        break;
                    }
                    if let Some(list) = legacy_list(value, subscription) {
                        self.copy_legacy(lists, list, true)?;
                    }
                }
            }
        }
        File::create(marker).map_err(|error| error.to_string())?;
        Ok(())
    }

    fn copy_legacy(&mut self, dir: &Path, mut list: List, custom: bool) -> Result<(), String> {
        let old_path = dir.join(format!("{}.txt", list.identifier));
        if custom && !list.identifier.starts_with("list-") {
            list.identifier = format!("list-{}", list.identifier);
        }
        if !store::valid_id(&list.identifier) || store::path(&self.root, &list).exists() {
            return Ok(());
        }
        let prepared = read(&old_path, MAX_CONTENT_BLOCKER_LIST_BYTES)
            .ok()
            .flatten()
            .and_then(|(text, time)| download::prepare(&text).ok().map(|data| (data, time)));
        if let Some((data, time)) = prepared {
            store::save(&self.root, &list, &data.rules, data.skipped, Some(time))?;
        } else if custom && list.url.is_some() {
            store::save(&self.root, &list, "", 0, None)?;
        } else {
            return Ok(());
        }
        if custom {
            self.custom.push(list);
        }
        Ok(())
    }
}
