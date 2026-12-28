// SPDX-License-Identifier: GPL-3.0-only

//! Bookmarks: saved links in a tree of folders, kept in an editable TOML file.
//!
//! Two folders always exist and can't be removed or moved: the Bookmarks Bar, whose items the
//! horizontal layout shows in its bar, and Other Bookmarks. Every node has an ID that is never
//! reused, so a stale ID can only miss.

use std::collections::HashSet;
use std::io;
use std::path::Path;
use std::sync::Arc;

use serde::{Deserialize, Serialize};

mod file;
mod merge;

pub use merge::FolderMerge;

/// The file's format; a newer one is not read, so it is never overwritten with less.
const VERSION: u32 = 1;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct BookmarkId(u64);

impl BookmarkId {
    /// The Bookmarks Bar folder.
    pub const BAR: Self = Self(1);
    /// The Other Bookmarks folder.
    pub const OTHER: Self = Self(2);

    pub fn get(self) -> u64 {
        self.0
    }

    pub fn from_raw(raw: u64) -> Self {
        Self(raw)
    }

    /// One of the two folders that always exist.
    pub fn is_root(self) -> bool {
        self == Self::BAR || self == Self::OTHER
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Bookmark {
    pub id: BookmarkId,
    pub title: String,
    /// When it was added, in seconds since the Unix epoch.
    #[serde(default)]
    pub added: u64,
    /// The page's icon, kept so lists can show it without the page open.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub favicon: Option<Favicon>,
    #[serde(flatten)]
    pub kind: Kind,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Kind {
    Link { url: String },
    Folder { children: Vec<Bookmark> },
}

impl Bookmark {
    fn new(next_id: &mut u64, title: &str, kind: Kind, added: u64) -> Self {
        let id = BookmarkId(*next_id);
        *next_id += 1;
        Self {
            id,
            title: title.trim().to_owned(),
            added,
            favicon: None,
            kind,
        }
    }

    pub fn url(&self) -> Option<&str> {
        match &self.kind {
            Kind::Link { url } => Some(url),
            Kind::Folder { .. } => None,
        }
    }

    pub fn children(&self) -> &[Bookmark] {
        match &self.kind {
            Kind::Folder { children } => children,
            Kind::Link { .. } => &[],
        }
    }

    pub fn is_folder(&self) -> bool {
        matches!(self.kind, Kind::Folder { .. })
    }

    /// What the bar and lists call it: its title, or its site until it has one.
    pub fn label(&self) -> &str {
        match self.url() {
            Some(url) if !self.has_title() => crate::address::compact_address(url),
            _ => self.title.trim(),
        }
    }

    /// Whether it has a title of its own. A link's address saved as its title, as a tab names a
    /// page before it has one, is none.
    pub fn has_title(&self) -> bool {
        let title = self.title.trim();
        !title.is_empty() && Some(title) != self.url().map(str::trim)
    }

    /// A link still without a title or icon, which loading its page would give it.
    pub fn missing_details(&self) -> bool {
        self.url().is_some() && (!self.has_title() || self.favicon.is_none())
    }

    fn children_mut(&mut self) -> Option<&mut Vec<Bookmark>> {
        match &mut self.kind {
            Kind::Folder { children } => Some(children),
            Kind::Link { .. } => None,
        }
    }
}

/// A page icon, at most [`Favicon::MAX`] pixels on a side, as RGBA rows.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Favicon {
    pub width: u32,
    pub height: u32,
    #[serde(with = "hex")]
    pub rgba: Arc<[u8]>,
}

impl Favicon {
    /// Larger icons are scaled down to this, which lists never draw bigger.
    pub const MAX: u32 = 32;

    /// An icon from a page's RGBA pixels, scaled down if larger than [`Favicon::MAX`]; none if
    /// the pixels don't fill the size.
    pub fn new(width: u32, height: u32, rgba: &[u8]) -> Option<Self> {
        let expected = (width as usize)
            .checked_mul(height as usize)?
            .checked_mul(4)?;
        if width == 0 || height == 0 || rgba.len() != expected {
            return None;
        }
        if width.max(height) <= Self::MAX {
            return Some(Self {
                width,
                height,
                rgba: Arc::from(rgba),
            });
        }
        let scale = width.max(height) as f32 / Self::MAX as f32;
        let (new_width, new_height) = (
            ((width as f32 / scale).round() as u32).max(1),
            ((height as f32 / scale).round() as u32).max(1),
        );
        let mut scaled = Vec::with_capacity(new_width as usize * new_height as usize * 4);
        for y in 0..new_height {
            let source_y = ((y as f32 * scale) as u32).min(height - 1);
            for x in 0..new_width {
                let source_x = ((x as f32 * scale) as u32).min(width - 1);
                let at = (source_y as usize * width as usize + source_x as usize) * 4;
                scaled.extend_from_slice(&rgba[at..at + 4]);
            }
        }
        Some(Self {
            width: new_width,
            height: new_height,
            rgba: scaled.into(),
        })
    }
}

/// Bytes as lowercase hex, which keeps icons compact in the JSON.
mod hex {
    use serde::{Deserialize, Deserializer, Serializer, de::Error};
    use std::sync::Arc;

    /// Every save encodes every icon again, so this allocates once, not once per byte.
    pub(super) fn encode(bytes: &[u8]) -> String {
        const DIGITS: &[u8; 16] = b"0123456789abcdef";
        let mut text = String::with_capacity(bytes.len() * 2);
        for byte in bytes {
            text.push(char::from(DIGITS[usize::from(byte >> 4)]));
            text.push(char::from(DIGITS[usize::from(byte & 0xf)]));
        }
        text
    }

    pub(super) fn decode(text: &str) -> Result<Vec<u8>, &'static str> {
        if !text.len().is_multiple_of(2) || !text.bytes().all(|byte| byte.is_ascii_hexdigit()) {
            return Err("invalid hex");
        }
        (0..text.len())
            .step_by(2)
            .map(|at| u8::from_str_radix(&text[at..at + 2], 16).map_err(|_| "invalid hex"))
            .collect()
    }

    pub(super) fn serialize<S: Serializer>(bytes: &[u8], serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(&encode(bytes))
    }

    pub(super) fn deserialize<'de, D: Deserializer<'de>>(
        deserializer: D,
    ) -> Result<Arc<[u8]>, D::Error> {
        decode(&String::deserialize(deserializer)?)
            .map(Arc::from)
            .map_err(D::Error::custom)
    }
}

/// Why a change could not be made.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Error {
    NotFound,
    NotAFolder,
    /// The Bookmarks Bar and Other Bookmarks stay where they are.
    Root,
    /// A folder can't go inside itself.
    IntoItself,
}

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Self::NotFound => "That bookmark no longer exists",
            Self::NotAFolder => "Bookmarks can only go in folders",
            Self::Root => "The Bookmarks Bar and Other Bookmarks can't be changed",
            Self::IntoItself => "A folder can't go inside itself",
        })
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Bookmarks {
    version: u32,
    next_id: u64,
    bar: Bookmark,
    other: Bookmark,
}

impl Default for Bookmarks {
    fn default() -> Self {
        let folder = |id, title: &str| Bookmark {
            id,
            title: title.to_owned(),
            added: 0,
            favicon: None,
            kind: Kind::Folder {
                children: Vec::new(),
            },
        };
        Self {
            version: VERSION,
            next_id: 3,
            bar: folder(BookmarkId::BAR, "Bookmarks Bar"),
            other: folder(BookmarkId::OTHER, "Other Bookmarks"),
        }
    }
}

impl Bookmarks {
    /// The Bookmarks Bar and Other Bookmarks, in that order.
    pub fn roots(&self) -> [&Bookmark; 2] {
        [&self.bar, &self.other]
    }

    pub fn bar(&self) -> &[Bookmark] {
        self.bar.children()
    }

    pub fn get(&self, id: BookmarkId) -> Option<&Bookmark> {
        self.roots().into_iter().find_map(|root| find(root, id))
    }

    /// The folder holding `id`, and its position there.
    pub fn parent(&self, id: BookmarkId) -> Option<(BookmarkId, usize)> {
        fn search(folder: &Bookmark, id: BookmarkId) -> Option<(BookmarkId, usize)> {
            let children = folder.children();
            if let Some(index) = children.iter().position(|child| child.id == id) {
                return Some((folder.id, index));
            }
            children.iter().find_map(|child| search(child, id))
        }
        self.roots().into_iter().find_map(|root| search(root, id))
    }

    /// The folders from a root down to the one holding `id`, for a breadcrumb.
    pub fn path(&self, id: BookmarkId) -> Vec<&Bookmark> {
        fn visit<'a>(node: &'a Bookmark, id: BookmarkId, path: &mut Vec<&'a Bookmark>) -> bool {
            if node.id == id {
                return true;
            }
            if node.children().is_empty() {
                return false;
            }
            path.push(node);
            for child in node.children() {
                if visit(child, id, path) {
                    return true;
                }
            }
            path.pop();
            false
        }
        let mut path = Vec::new();
        for root in self.roots() {
            if visit(root, id, &mut path) {
                break;
            }
        }
        path
    }

    /// The first bookmark of this address, if any.
    pub fn find_url(&self, url: &str) -> Option<&Bookmark> {
        self.links().find(|link| link.url() == Some(url))
    }

    /// Every link, depth first, as they are listed.
    pub fn links(&self) -> impl Iterator<Item = &Bookmark> {
        self.items().filter(|item| !item.is_folder())
    }

    fn items(&self) -> impl Iterator<Item = &Bookmark> {
        let mut roots = self.roots().into_iter();
        let mut siblings: &[Bookmark] = &[];
        let mut pending = Vec::new();
        std::iter::from_fn(move || {
            if siblings.is_empty() {
                siblings = pending.pop().unwrap_or_default();
            }
            let node = siblings.split_off_first().or_else(|| roots.next())?;
            let children = node.children();
            if !children.is_empty() {
                if !siblings.is_empty() {
                    pending.push(siblings);
                }
                siblings = children;
            }
            Some(node)
        })
        .filter(|node| !node.id.is_root())
    }

    /// Every folder, each with how deep it sits, for a folder picker.
    pub fn folders(&self) -> Vec<(usize, &Bookmark)> {
        self.folders_except(&HashSet::new())
    }

    /// Folder picker destinations, skipping the edited folder and its subtree.
    pub fn folders_excluding(&self, editing: Option<BookmarkId>) -> Vec<(usize, &Bookmark)> {
        self.folders_except(&editing.into_iter().collect())
    }

    /// A move cannot target a selected folder or one of its descendants.
    pub fn folders_except(&self, ids: &HashSet<BookmarkId>) -> Vec<(usize, &Bookmark)> {
        fn walk<'a>(
            folder: &'a Bookmark,
            depth: usize,
            out: &mut Vec<(usize, &'a Bookmark)>,
            ids: &HashSet<BookmarkId>,
        ) {
            if ids.contains(&folder.id) {
                return;
            }
            out.push((depth, folder));
            for child in folder.children().iter().filter(|child| child.is_folder()) {
                walk(child, depth + 1, out, ids);
            }
        }
        let mut folders = Vec::new();
        for root in self.roots() {
            walk(root, 0, &mut folders, ids);
        }
        folders
    }

    /// Links and folders whose title or address contains every word of `query`, ignoring case.
    pub fn search(&self, query: &str) -> Vec<&Bookmark> {
        let words: Vec<String> = query.split_whitespace().map(str::to_lowercase).collect();
        if words.is_empty() {
            return Vec::new();
        }
        // Reuse one buffer for ASCII rows. Lowercase Unicode fields separately
        // to preserve contextual casing and expansions.
        let mut haystack = String::new();
        self.items()
            .filter(|link| {
                let url = link.url().unwrap_or_default();
                haystack.clear();
                if link.title.is_ascii() && url.is_ascii() {
                    haystack.push_str(&link.title);
                    haystack.push(' ');
                    haystack.push_str(url);
                    haystack.make_ascii_lowercase();
                } else {
                    haystack.push_str(&link.title.to_lowercase());
                    haystack.push(' ');
                    haystack.push_str(&url.to_lowercase());
                }
                words.iter().all(|word| haystack.contains(word))
            })
            .collect()
    }

    /// Selected links and immediate links in selected folders, once per bookmark.
    pub fn selected_urls<'a>(
        &'a self,
        ids: &'a HashSet<BookmarkId>,
    ) -> impl Iterator<Item = &'a str> {
        let mut seen = HashSet::new();
        self.items()
            .filter(move |item| ids.contains(&item.id))
            .flat_map(|item| std::iter::once(item).chain(item.children()))
            .filter_map(move |item| item.url().filter(|_| seen.insert(item.id)))
    }

    /// Adds a link at the end of `folder`.
    pub fn add_link(
        &mut self,
        folder: BookmarkId,
        title: &str,
        url: &str,
        added: u64,
    ) -> Result<BookmarkId, Error> {
        self.insert(
            folder,
            title,
            Kind::Link {
                url: url.to_owned(),
            },
            added,
        )
    }

    /// Adds an empty folder at the end of `folder`.
    pub fn add_folder(
        &mut self,
        folder: BookmarkId,
        title: &str,
        added: u64,
    ) -> Result<BookmarkId, Error> {
        self.insert(
            folder,
            title,
            Kind::Folder {
                children: Vec::new(),
            },
            added,
        )
    }

    fn insert(
        &mut self,
        folder: BookmarkId,
        title: &str,
        kind: Kind,
        added: u64,
    ) -> Result<BookmarkId, Error> {
        let (children, next_id) = self.for_insert(folder)?;
        let bookmark = Bookmark::new(next_id, title, kind, added);
        let id = bookmark.id;
        children.push(bookmark);
        Ok(id)
    }

    fn for_insert(&mut self, folder: BookmarkId) -> Result<(&mut Vec<Bookmark>, &mut u64), Error> {
        let children = find_mut(&mut self.bar, folder)
            .or_else(|| find_mut(&mut self.other, folder))
            .ok_or(Error::NotFound)?
            .children_mut()
            .ok_or(Error::NotAFolder)?;
        Ok((children, &mut self.next_id))
    }

    /// Fills in what bookmarks of `url` lack: an empty title from `title`, a missing icon from
    /// `favicon`. Reports whether any changed; a title the user gave is never replaced.
    pub fn fill_details(
        &mut self,
        url: &str,
        title: Option<&str>,
        favicon: Option<&Favicon>,
    ) -> bool {
        self.fill_details_from(|address| (address == url).then_some((title, favicon)))
    }

    /// Apply a batch of titles and icons in one pass, including repeated bookmarks.
    pub fn fill_details_from<'a>(
        &mut self,
        lookup: impl Fn(&str) -> Option<(Option<&'a str>, Option<&'a Favicon>)>,
    ) -> bool {
        fn walk<'a>(
            node: &mut Bookmark,
            lookup: &impl Fn(&str) -> Option<(Option<&'a str>, Option<&'a Favicon>)>,
        ) -> bool {
            let mut changed = false;
            if let Some((title, favicon)) = node.url().and_then(lookup) {
                if let Some(title) = title.map(str::trim).filter(|title| !title.is_empty())
                    && !node.has_title()
                    && node.title != title
                {
                    node.title = title.to_owned();
                    changed = true;
                }
                if node.favicon.is_none()
                    && let Some(favicon) = favicon
                {
                    node.favicon = Some(favicon.clone());
                    changed = true;
                }
            }
            if let Some(children) = node.children_mut() {
                for child in children {
                    changed |= walk(child, lookup);
                }
            }
            changed
        }
        walk(&mut self.bar, &lookup) | walk(&mut self.other, &lookup)
    }

    /// Renames a bookmark, and changes a link's address when `url` is given.
    pub fn edit(&mut self, id: BookmarkId, title: &str, url: Option<&str>) -> Result<(), Error> {
        if id.is_root() {
            return Err(Error::Root);
        }
        let bookmark = self.get_mut(id).ok_or(Error::NotFound)?;
        bookmark.title = title.trim().to_owned();
        if let (Some(new_url), Kind::Link { url }) = (url, &mut bookmark.kind)
            && new_url != url
        {
            *url = new_url.to_owned();
            bookmark.favicon = None;
        }
        Ok(())
    }

    /// Removes a bookmark, and everything in it if it is a folder.
    pub fn remove(&mut self, id: BookmarkId) -> Result<Bookmark, Error> {
        if id.is_root() {
            return Err(Error::Root);
        }
        let (parent, index) = self.parent(id).ok_or(Error::NotFound)?;
        let children = self
            .get_mut(parent)
            .and_then(Bookmark::children_mut)
            .ok_or(Error::NotFound)?;
        Ok(children.remove(index))
    }

    pub fn remove_many(&mut self, ids: &HashSet<BookmarkId>) -> Result<(), Error> {
        self.take_selected(ids, None).map(drop)
    }

    /// A drag uses the index before removal. A folder picker appends only newcomers.
    pub fn move_many(
        &mut self,
        ids: &HashSet<BookmarkId>,
        folder: BookmarkId,
        index: Option<usize>,
    ) -> Result<(), Error> {
        let target = self.get(folder).ok_or(Error::NotFound)?;
        if !target.is_folder() {
            return Err(Error::NotAFolder);
        }
        if ids.contains(&folder) || self.path(folder).iter().any(|item| ids.contains(&item.id)) {
            return Err(Error::IntoItself);
        }
        let at = index.map_or(target.children().len(), |index| {
            target
                .children()
                .iter()
                .take(index)
                .filter(|child| !ids.contains(&child.id))
                .count()
        });
        let moved = self.take_selected(ids, index.is_none().then_some(folder))?;
        let children = self
            .get_mut(folder)
            .and_then(Bookmark::children_mut)
            .ok_or(Error::NotFound)?;
        children.splice(at..at, moved);
        Ok(())
    }

    fn take_selected(
        &mut self,
        ids: &HashSet<BookmarkId>,
        keep_in: Option<BookmarkId>,
    ) -> Result<Vec<Bookmark>, Error> {
        fn take(
            folder: &mut Bookmark,
            ids: &HashSet<BookmarkId>,
            keep_in: Option<BookmarkId>,
            out: &mut Vec<Bookmark>,
        ) {
            let keep = keep_in == Some(folder.id);
            if let Some(children) = folder.children_mut() {
                let mut remaining = Vec::with_capacity(children.len());
                for mut item in std::mem::take(children) {
                    if ids.contains(&item.id) {
                        if !keep {
                            out.push(item);
                            continue;
                        }
                    } else {
                        take(&mut item, ids, keep_in, out);
                    }
                    remaining.push(item);
                }
                *children = remaining;
            }
        }
        if ids.iter().any(|id| id.is_root()) {
            return Err(Error::Root);
        }
        if self.items().filter(|item| ids.contains(&item.id)).count() != ids.len() {
            return Err(Error::NotFound);
        }
        let mut out = Vec::new();
        take(&mut self.bar, ids, keep_in, &mut out);
        take(&mut self.other, ids, keep_in, &mut out);
        Ok(out)
    }

    /// Moves a bookmark into `folder` at `index`, which counts the folder's items without it.
    pub fn move_to(
        &mut self,
        id: BookmarkId,
        folder: BookmarkId,
        index: usize,
    ) -> Result<(), Error> {
        if id.is_root() {
            return Err(Error::Root);
        }
        let target = self.get(folder).ok_or(Error::NotFound)?;
        if !target.is_folder() {
            return Err(Error::NotAFolder);
        }
        if folder == id || self.path(folder).iter().any(|ancestor| ancestor.id == id) {
            return Err(Error::IntoItself);
        }
        let node = self.remove(id)?;
        let children = self
            .get_mut(folder)
            .and_then(Bookmark::children_mut)
            .ok_or(Error::NotFound)?;
        let index = index.min(children.len());
        children.insert(index, node);
        Ok(())
    }

    fn get_mut(&mut self, id: BookmarkId) -> Option<&mut Bookmark> {
        find_mut(&mut self.bar, id).or_else(|| find_mut(&mut self.other, id))
    }

    /// The legacy JSON format, retained for migration tests.
    #[cfg(test)]
    fn encode(&self) -> String {
        serde_json::to_string_pretty(self).unwrap_or_default()
    }

    /// Reads the legacy JSON file; none yet means none saved.
    pub fn load_legacy(path: &Path) -> io::Result<Self> {
        let text = match std::fs::read_to_string(path) {
            Ok(text) => text,
            Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(Self::default()),
            Err(error) => return Err(error),
        };
        Self::decode(&text)
    }

    fn decode(text: &str) -> io::Result<Self> {
        let bookmarks: Self = serde_json::from_str(text)
            .map_err(|error| io::Error::new(io::ErrorKind::InvalidData, error))?;
        if bookmarks.version > VERSION {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "bookmarks were saved by a newer Elaris",
            ));
        }
        Ok(bookmarks)
    }
}

fn find(node: &Bookmark, id: BookmarkId) -> Option<&Bookmark> {
    if node.id == id {
        return Some(node);
    }
    node.children().iter().find_map(|child| find(child, id))
}

fn find_mut(node: &mut Bookmark, id: BookmarkId) -> Option<&mut Bookmark> {
    if node.id == id {
        return Some(node);
    }
    node.children_mut()?
        .iter_mut()
        .find_map(|child| find_mut(child, id))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample() -> (Bookmarks, BookmarkId, BookmarkId, BookmarkId) {
        let mut bookmarks = Bookmarks::default();
        let news = bookmarks.add_folder(BookmarkId::BAR, "News", 1).unwrap();
        let bbc = bookmarks
            .add_link(news, "BBC", "https://bbc.co.uk/", 2)
            .unwrap();
        let docs = bookmarks
            .add_link(BookmarkId::OTHER, " Docs ", "https://docs.rs/", 3)
            .unwrap();
        (bookmarks, news, bbc, docs)
    }

    #[test]
    fn links_and_folders_are_added_where_asked_with_ids_never_reused() {
        let (mut bookmarks, news, bbc, docs) = sample();
        assert_eq!(bookmarks.bar()[0].id, news);
        assert_eq!(
            bookmarks.get(bbc).unwrap().url(),
            Some("https://bbc.co.uk/")
        );
        assert_eq!(bookmarks.get(docs).unwrap().title, "Docs");
        assert_eq!(bookmarks.parent(bbc), Some((news, 0)));
        assert_eq!(
            bookmarks.add_link(bbc, "x", "https://x/", 0),
            Err(Error::NotAFolder)
        );
        bookmarks.remove(docs).unwrap();
        let next = bookmarks
            .add_link(BookmarkId::OTHER, "", "https://e.com/", 4)
            .unwrap();
        assert!(next.get() > docs.get());
        assert_eq!(bookmarks.get(next).unwrap().label(), "e.com");
    }

    #[test]
    fn links_are_listed_bar_first_and_found_by_address_and_words() {
        let (bookmarks, _, bbc, docs) = sample();
        let links: Vec<_> = bookmarks.links().map(|link| link.id).collect();
        assert_eq!(links, [bbc, docs]);
        assert_eq!(bookmarks.find_url("https://docs.rs/").unwrap().id, docs);
        assert_eq!(bookmarks.search("bbc CO").len(), 1);
        assert!(bookmarks.search("bbc docs").is_empty());
        assert!(bookmarks.search("  ").is_empty());
    }

    #[test]
    fn traversal_resumes_siblings_at_each_depth_before_the_next_root() {
        let (mut bookmarks, news, bbc, docs) = sample();
        let nested = bookmarks.add_folder(news, "Nested", 0).unwrap();
        let first = bookmarks
            .add_link(nested, "Docs", "https://docs.rs/", 0)
            .unwrap();
        let empty = bookmarks.add_folder(news, "Empty", 0).unwrap();
        let last = bookmarks.add_folder(BookmarkId::BAR, "Last", 0).unwrap();
        assert_eq!(
            bookmarks.items().map(|item| item.id).collect::<Vec<_>>(),
            [news, bbc, nested, first, empty, last, docs]
        );
        assert_eq!(bookmarks.find_url("https://docs.rs/").unwrap().id, first);
    }

    #[test]
    fn paths_and_picker_skip_unrelated_branches_and_preserve_folder_depth() {
        let (mut bookmarks, news, bbc, docs) = sample();
        let nested = bookmarks.add_folder(news, "Nested", 4).unwrap();
        let sibling = bookmarks.add_folder(BookmarkId::BAR, "Sibling", 5).unwrap();
        let destinations: Vec<_> = bookmarks
            .folders_excluding(Some(news))
            .into_iter()
            .map(|(depth, folder)| (depth, folder.id))
            .collect();
        assert_eq!(
            destinations,
            [(0, BookmarkId::BAR), (1, sibling), (0, BookmarkId::OTHER)]
        );
        assert_eq!(bookmarks.folders_excluding(Some(bbc)), bookmarks.folders());
        assert_eq!(
            bookmarks
                .path(docs)
                .iter()
                .map(|f| f.id)
                .collect::<Vec<_>>(),
            [BookmarkId::OTHER]
        );
        assert!(bookmarks.path(BookmarkId::OTHER).is_empty());
        bookmarks.remove(news).unwrap();
        assert!(bookmarks.path(nested).is_empty());
    }

    #[test]
    fn search_preserves_unicode_casing_and_clears_previous_fields() {
        let (mut bookmarks, _, _, _) = sample();
        let id = bookmarks
            .add_link(BookmarkId::BAR, "ΟΣ Résumé", "https://example.com/Été", 0)
            .unwrap();
        let matches = bookmarks.search("ος RÉSUMÉ été");
        assert_eq!(matches.iter().map(|b| b.id).collect::<Vec<_>>(), [id]);
        assert!(bookmarks.search("résumé docs").is_empty());
    }

    #[test]
    fn moves_keep_roots_in_place_and_folders_out_of_themselves() {
        let (mut bookmarks, news, bbc, docs) = sample();
        bookmarks.move_to(docs, news, 0).unwrap();
        assert_eq!(bookmarks.parent(docs), Some((news, 0)));
        assert_eq!(bookmarks.parent(bbc), Some((news, 1)));
        let inner = bookmarks.add_folder(news, "Inner", 5).unwrap();
        assert_eq!(bookmarks.move_to(news, inner, 0), Err(Error::IntoItself));
        assert_eq!(bookmarks.move_to(news, news, 0), Err(Error::IntoItself));
        assert_eq!(
            bookmarks.move_to(BookmarkId::BAR, BookmarkId::OTHER, 0),
            Err(Error::Root)
        );
        assert_eq!(bookmarks.remove(BookmarkId::OTHER), Err(Error::Root));
        assert_eq!(
            bookmarks.path(bbc).iter().map(|f| f.id).collect::<Vec<_>>(),
            [BookmarkId::BAR, news]
        );
        let folders: Vec<_> = bookmarks
            .folders()
            .iter()
            .map(|(depth, folder)| (*depth, folder.id))
            .collect();
        assert_eq!(
            folders,
            [
                (0, BookmarkId::BAR),
                (1, news),
                (2, inner),
                (0, BookmarkId::OTHER)
            ]
        );
    }

    #[test]
    fn changing_a_bookmark_address_clears_only_its_old_favicon() {
        let mut bookmarks = Bookmarks::default();
        let url = "https://example.com/";
        let id = bookmarks
            .add_link(BookmarkId::BAR, "Example", url, 0)
            .unwrap();
        let icon = Favicon::new(1, 1, &[1, 2, 3, 255]).unwrap();
        bookmarks.fill_details(url, None, Some(&icon));
        bookmarks.edit(id, "Renamed", Some(url)).unwrap();
        assert_eq!(bookmarks.get(id).unwrap().favicon, Some(icon.clone()));
        bookmarks.edit(id, "Renamed", None).unwrap();
        assert_eq!(bookmarks.get(id).unwrap().favicon, Some(icon));
        bookmarks
            .edit(id, "Renamed", Some("https://example.org/"))
            .unwrap();
        assert!(bookmarks.get(id).unwrap().favicon.is_none());
        assert!(bookmarks.get(id).unwrap().missing_details());
    }

    #[test]
    fn edits_rename_and_readdress_but_never_a_root() {
        let (mut bookmarks, news, bbc, _) = sample();
        bookmarks
            .edit(bbc, "BBC News", Some("https://bbc.com/"))
            .unwrap();
        assert_eq!(bookmarks.get(bbc).unwrap().url(), Some("https://bbc.com/"));
        bookmarks.edit(news, "Daily", Some("ignored")).unwrap();
        assert_eq!(bookmarks.get(news).unwrap().title, "Daily");
        assert_eq!(bookmarks.edit(BookmarkId::BAR, "x", None), Err(Error::Root));
    }

    #[test]
    fn page_details_fill_only_what_is_missing() {
        let mut bookmarks = Bookmarks::default();
        let blank = bookmarks
            .add_link(BookmarkId::BAR, "", "https://www.google.com/search?q=hi", 0)
            .unwrap();
        let named = bookmarks
            .add_link(
                BookmarkId::OTHER,
                "Mine",
                "https://www.google.com/search?q=hi",
                0,
            )
            .unwrap();
        assert_eq!(bookmarks.get(blank).unwrap().label(), "google.com");
        let addressed = bookmarks
            .add_link(
                BookmarkId::BAR,
                "https://a.example/x",
                "https://a.example/x",
                0,
            )
            .unwrap();
        assert_eq!(bookmarks.get(addressed).unwrap().label(), "a.example");
        assert!(bookmarks.fill_details("https://a.example/x", Some("A"), None));
        assert_eq!(bookmarks.get(addressed).unwrap().title, "A");
        assert!(bookmarks.get(blank).unwrap().missing_details());
        let icon = Favicon::new(1, 1, &[1, 2, 3, 4]).unwrap();
        assert!(bookmarks.fill_details(
            "https://www.google.com/search?q=hi",
            Some("hi - Google Search"),
            Some(&icon)
        ));
        assert_eq!(bookmarks.get(blank).unwrap().title, "hi - Google Search");
        assert_eq!(bookmarks.get(named).unwrap().title, "Mine");
        assert_eq!(bookmarks.get(named).unwrap().favicon, Some(icon.clone()));
        assert!(!bookmarks.get(blank).unwrap().missing_details());
        assert!(!bookmarks.fill_details(
            "https://www.google.com/search?q=hi",
            Some("x"),
            Some(&icon)
        ));
    }

    #[test]
    fn large_icons_are_scaled_down_and_short_pixels_refused() {
        let big = Favicon::new(64, 64, &[7; 64 * 64 * 4]).unwrap();
        assert_eq!(
            (big.width, big.height, big.rgba.len()),
            (32, 32, 32 * 32 * 4)
        );
        assert_eq!(Favicon::new(2, 2, &[0; 3]), None);
        assert_eq!(Favicon::new(0, 2, &[]), None);
    }

    #[test]
    fn every_icon_byte_is_saved_as_two_lowercase_hex_digits() {
        let bytes: Vec<u8> = (0..=255).collect();
        let text: String = bytes.iter().map(|byte| format!("{byte:02x}")).collect();
        assert_eq!(hex::encode(&bytes), text);
        assert_eq!(hex::decode(&text).unwrap(), bytes);
    }

    #[test]
    fn the_file_round_trips_and_a_newer_one_is_refused() {
        let (mut bookmarks, _, bbc, _) = sample();
        let icon = Favicon::new(1, 1, &[255, 0, 16, 128]).unwrap();
        bookmarks.fill_details("https://bbc.co.uk/", None, Some(&icon));
        assert!(bookmarks.encode().contains("\"ff001080\""));
        let decoded = Bookmarks::decode(&bookmarks.encode()).unwrap();
        assert_eq!(decoded, bookmarks);
        assert_eq!(decoded.get(bbc).unwrap().favicon, Some(icon));
        let newer = bookmarks
            .encode()
            .replace("\"version\": 1", "\"version\": 9");
        assert!(Bookmarks::decode(&newer).is_err());
        let missing = std::env::temp_dir().join("elaris-no-bookmarks-here.json");
        assert_eq!(
            Bookmarks::load_legacy(&missing).unwrap(),
            Bookmarks::default()
        );
    }
}
