// SPDX-License-Identifier: GPL-3.0-only

//! Adding imported bookmarks to Elaris without disturbing what is there.

use elaris_core::bookmarks::{BookmarkId, Bookmarks, Error, FolderMerge};

use crate::{Import, Node};

/// Folders nest no deeper than this; anything below is flattened into its parent.
const MAX_DEPTH: usize = 32;
/// Where bookmarks from other browsers go when a file has no bar of its own.
const OTHER_TITLE: &str = "Other bookmarks";

/// What an import changed.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Summary {
    pub added: usize,
    /// Links already in Elaris, which are not added twice.
    pub skipped: usize,
}

/// Adds `import` in a folder named "Imported from `source`" in Other Bookmarks. Importing again
/// fills the same folder and skips links it already holds, so it can be repeated safely.
pub fn merge(
    bookmarks: &mut Bookmarks,
    import: Import,
    source: &str,
    now: u64,
) -> Result<Summary, Error> {
    merge_ref(bookmarks, &import, source, now)
}

/// Like [`merge`], retaining the input for retries against a newer bookmark list.
pub fn merge_ref(
    bookmarks: &mut Bookmarks,
    import: &Import,
    source: &str,
    now: u64,
) -> Result<Summary, Error> {
    bookmarks.merge_into(BookmarkId::OTHER, |other| {
        let mut summary = Summary::default();
        let mut folder = other.folder(&format!("Imported from {source}"), now);
        add_all(&mut folder, &import.bar, now, 0, &mut summary);
        if !import.bar.is_empty() && !import.other.is_empty() {
            let mut others = folder.folder(OTHER_TITLE, now);
            add_all(&mut others, &import.other, now, 0, &mut summary);
        } else {
            add_all(&mut folder, &import.other, now, 0, &mut summary);
        }
        summary
    })
}

fn add_all(
    folder: &mut FolderMerge<'_>,
    nodes: &[Node],
    now: u64,
    depth: usize,
    summary: &mut Summary,
) {
    for node in nodes {
        let added = if node.added == 0 { now } else { node.added };
        match &node.url {
            Some(url) => {
                if folder.add_link(&node.title, url, added) {
                    summary.added += 1;
                } else if !url.trim().is_empty() {
                    summary.skipped += 1;
                }
            }
            None if depth >= MAX_DEPTH => add_all(folder, &node.children, now, depth + 1, summary),
            None => {
                let mut target = folder.folder(&node.title, added);
                add_all(&mut target, &node.children, now, depth + 1, summary);
            }
        }
    }
}
