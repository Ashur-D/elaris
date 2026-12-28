// SPDX-License-Identifier: GPL-3.0-only

use std::path::{Path, PathBuf};

use pulldown_cmark::{Event, Parser, Tag, TagEnd};
use serde_json::Value;

use super::{OpenTab, TabKind, chromium};
use crate::{
    Error,
    source::{chromium_profile, read_limited},
};

pub(super) fn session(data: &Path) -> Option<PathBuf> {
    let profile = chromium_profile(data);
    if profile
        .as_ref()
        .is_some_and(|p| p.join("tabs.db").is_file())
    {
        return None;
    }
    let containers = data.parent()?.join("StorableProfileContainers.json");
    if containers.is_file() {
        return Some(containers);
    }
    chromium::session(&profile?)
}

pub(super) fn containers(bytes: &[u8]) -> Result<Vec<OpenTab>, Error> {
    let root: Value = serde_json::from_slice(bytes).map_err(Error::invalid)?;
    let containers = root["containers"]
        .as_array()
        .ok_or_else(|| Error::invalid("not a Dia tab export"))?;
    let mut result = Vec::new();
    for (index, container) in containers.iter().enumerate() {
        let id = &container["id"];
        let section = &id["container"];
        let kind = if section.get("favorites").is_some() {
            TabKind::Favourite
        } else if section.get("pinned").is_some() {
            TabKind::Pinned
        } else if section.get("window").is_some() {
            TabKind::Regular
        } else {
            continue;
        };
        let group = id["profileID"]
            .as_str()
            .filter(|s| *s != "Default")
            .unwrap_or_default();
        for tab in container["tabs"].as_array().into_iter().flatten() {
            for item in tab["contents"].as_array().into_iter().flatten() {
                let web = &item["variant"]["webContent"]["_0"];
                if let Some(url) = web["url"].as_str()
                    && let Some(mut page) =
                        OpenTab::new(url, web["title"].as_str().unwrap_or_default(), kind, group)
                {
                    page.profile = id["profileID"].as_str().unwrap_or("Default").to_owned();
                    if kind == TabKind::Regular {
                        page.window = section["window"]["_0"]
                            .as_str()
                            .map_or_else(|| index.to_string(), str::to_owned);
                    }
                    result.push(page);
                }
            }
        }
    }
    Ok(result)
}

pub(super) fn markdown(text: &str) -> Vec<OpenTab> {
    let mut tabs = Vec::new();
    let mut headings = Vec::new();
    let mut heading = None;
    let mut link = None;
    let mut title = String::new();
    for event in Parser::new(text) {
        match event {
            Event::Start(Tag::Heading { level, .. }) => {
                heading = Some(level);
                title.clear();
            }
            Event::Start(Tag::Link { dest_url, .. }) => {
                link = Some(dest_url);
                title.clear();
            }
            Event::Text(value) | Event::Code(value) if heading.is_some() || link.is_some() => {
                title.push_str(&value);
            }
            Event::End(TagEnd::Heading(_)) => {
                if let Some(level) = heading.take() {
                    headings.retain(|(parent, _)| *parent < level);
                    headings.push((level, std::mem::take(&mut title)));
                }
            }
            Event::End(TagEnd::Link) => {
                let Some(url) = link.take() else { continue };
                let mut kind = TabKind::Regular;
                let mut folders = Vec::new();
                for (_, name) in &headings {
                    kind = match name.trim().to_ascii_lowercase().as_str() {
                        "favorites" | "favourites" => TabKind::Favourite,
                        "pinned" | "pinned tabs" => TabKind::Pinned,
                        "tabs" | "open tabs" | "unpinned tabs" => TabKind::Regular,
                        _ => {
                            folders.push(super::TabFolder::named(name));
                            continue;
                        }
                    };
                    folders.clear();
                }
                if let Some(mut tab) = OpenTab::new(&url, &title, kind, "") {
                    tab.folders = folders;
                    tabs.push(tab);
                }
            }
            _ => {}
        }
    }
    tabs
}

pub fn read_dia_export(path: &Path) -> Result<Vec<OpenTab>, Error> {
    let bytes = read_limited(path)?;
    let tabs = if path
        .extension()
        .is_some_and(|ext| ext.eq_ignore_ascii_case("json"))
    {
        containers(&bytes)?
    } else {
        markdown(std::str::from_utf8(&bytes).map_err(Error::invalid)?)
    };
    if tabs.is_empty() {
        return Err(Error::invalid("no web tabs found in this Dia export"));
    }
    Ok(tabs)
}
