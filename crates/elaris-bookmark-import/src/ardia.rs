// SPDX-License-Identifier: GPL-3.0-only

//! Ardia's `bookmarks-cache.json`: for each profile, a list of folders and links rooted at its bar
//! and other folders. A folder names what it holds by id, or in older files holds it in place.

use std::collections::{HashMap, HashSet};

use serde_json::Value;

use crate::{Error, Import, Node};

const MAX_DEPTH: usize = 32;

pub(crate) fn parse(bytes: &[u8]) -> Result<Import, Error> {
    let mut import = Import::default();
    for (_, tree) in profiles(bytes)? {
        import.bar.extend(tree.bar);
        import.other.extend(tree.other);
    }
    Ok(import)
}

pub(crate) fn profiles(bytes: &[u8]) -> Result<Vec<(String, Import)>, Error> {
    let document: Value = serde_json::from_slice(bytes).map_err(Error::invalid)?;
    let trees = document["trees"]
        .as_object()
        .ok_or_else(|| Error::invalid("it isn't an Ardia bookmarks file"))?;
    let mut profiles = Vec::new();
    for (id, rows) in trees {
        let Some(rows) = rows.as_array().filter(|_| !id.starts_with("incognito:")) else {
            continue;
        };
        let mut import = Import::default();
        let mut tree = Tree {
            rows: rows
                .iter()
                .filter_map(|row| Some((row["id"].as_str()?, row)))
                .collect(),
            seen: HashSet::new(),
        };
        for root in rows.iter().filter(|row| row["parentId"].is_null()) {
            let children = tree.children(root, 0);
            let id = root["id"].as_str().unwrap_or_default();
            if id.starts_with("bar@") {
                import.bar.extend(children);
            } else {
                import.other.extend(children);
            }
        }
        profiles.push((id.clone(), import));
    }
    Ok(profiles)
}

struct Tree<'a> {
    rows: HashMap<&'a str, &'a Value>,
    /// Rows already placed, so one named twice comes over once and a loop ends.
    seen: HashSet<&'a str>,
}

impl<'a> Tree<'a> {
    fn children(&mut self, folder: &'a Value, depth: usize) -> Vec<Node> {
        if depth >= MAX_DEPTH {
            return Vec::new();
        }
        folder["children"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|child| {
                let row = match child.as_str() {
                    Some(id) => *self.rows.get(id).filter(|_| self.seen.insert(id))?,
                    None => child,
                };
                self.node(row, depth)
            })
            .collect()
    }

    fn node(&mut self, row: &'a Value, depth: usize) -> Option<Node> {
        let title = row["title"].as_str().unwrap_or_default();
        // Added times are in milliseconds.
        let added = row["addedAt"].as_u64().unwrap_or(0) / 1000;
        if let Some(url) = row["url"].as_str() {
            return Some(Node::link(title, url, added));
        }
        row["children"]
            .is_array()
            .then(|| Node::folder(title, added, self.children(row, depth + 1)))
    }
}
