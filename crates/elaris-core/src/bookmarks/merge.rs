// SPDX-License-Identifier: GPL-3.0-only

use std::collections::{HashMap, HashSet};

use super::{Bookmark, BookmarkId, Bookmarks, Error, Kind};

/// An append-only view. Child positions stay valid throughout a merge, even when
/// multiple batches of entries arrive for the same folder.
pub struct FolderMerge<'a> {
    children: &'a mut Vec<Bookmark>,
    next_id: &'a mut u64,
    index: &'a mut Index,
}

#[derive(Default)]
struct Index {
    links: HashSet<String>,
    folders: HashMap<String, (usize, Option<Index>)>,
}

impl Index {
    fn new(children: &[Bookmark]) -> Self {
        let mut index = Self::default();
        for (i, child) in children.iter().enumerate() {
            if let Some(url) = child.url() {
                index.links.insert(url.trim().to_owned());
            } else {
                index
                    .folders
                    .entry(child.title.clone())
                    .or_insert((i, None));
            }
        }
        index
    }
}

impl Bookmarks {
    /// Index only the folders visited by this merge. No index survives ordinary edits.
    pub fn merge_into<T>(
        &mut self,
        folder: BookmarkId,
        merge: impl FnOnce(&mut FolderMerge<'_>) -> T,
    ) -> Result<T, Error> {
        let (children, next_id) = self.for_insert(folder)?;
        let mut index = Index::new(children);
        Ok(merge(&mut FolderMerge {
            children,
            next_id,
            index: &mut index,
        }))
    }
}

impl FolderMerge<'_> {
    /// Returns the first child folder of this name, creating it if necessary.
    pub fn folder(&mut self, title: &str, added: u64) -> FolderMerge<'_> {
        let title = title.trim();
        let (position, index) = self
            .index
            .folders
            .entry(title.to_owned())
            .or_insert_with(|| {
                let position = self.children.len();
                self.children.push(Bookmark::new(
                    self.next_id,
                    title,
                    Kind::Folder {
                        children: Vec::new(),
                    },
                    added,
                ));
                (position, None)
            });
        let children = self.children[*position]
            .children_mut()
            .expect("indexed folder");
        FolderMerge {
            index: index.get_or_insert_with(|| Index::new(children)),
            children,
            next_id: self.next_id,
        }
    }

    /// Compare URLs as they will be read back from bookmarks.toml.
    pub fn add_link(&mut self, title: &str, url: &str, added: u64) -> bool {
        let url = url.trim();
        if url.is_empty() || !self.index.links.insert(url.to_owned()) {
            return false;
        }
        self.children.push(Bookmark::new(
            self.next_id,
            title,
            Kind::Link {
                url: url.to_owned(),
            },
            added,
        ));
        true
    }
}
