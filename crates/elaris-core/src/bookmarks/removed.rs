// SPDX-License-Identifier: GPL-3.0-only

use std::collections::HashSet;
use std::sync::Arc;

use super::{Bookmark, BookmarkId, Bookmarks, Error};

/// Bookmarks taken out together, with where each was, so they can be put back.
#[derive(Clone, Debug)]
pub struct Removed {
    items: Vec<(Place, Bookmark)>,
    /// The first ID given to anything added after the removal.
    next_id: u64,
}

#[derive(Clone, Debug)]
struct Place {
    /// The folders that held it, from the root down.
    folders: Vec<BookmarkId>,
    index: usize,
    /// Everything the last folder held then, in order.
    siblings: Arc<[BookmarkId]>,
}

impl Removed {
    /// The removed bookmarks and folders, without what is inside those folders.
    pub fn items(&self) -> impl ExactSizeIterator<Item = &Bookmark> {
        self.items.iter().map(|(_, item)| item)
    }
}

fn find_places(
    folder: &Bookmark,
    ids: &HashSet<BookmarkId>,
    path: &mut Vec<BookmarkId>,
    out: &mut Vec<Place>,
) {
    path.push(folder.id);
    let children = folder.children();
    let mut siblings = None;
    for (index, child) in children.iter().enumerate() {
        if ids.contains(&child.id) {
            out.push(Place {
                folders: path.clone(),
                index,
                siblings: Arc::clone(
                    siblings.get_or_insert_with(|| children.iter().map(|child| child.id).collect()),
                ),
            });
        } else {
            find_places(child, ids, path, out);
        }
    }
    path.pop();
}

fn renumber(item: &mut Bookmark, next_id: &mut u64) {
    item.id = BookmarkId(*next_id);
    *next_id += 1;
    for child in item.children_mut().into_iter().flatten() {
        renumber(child, next_id);
    }
}

impl Bookmarks {
    /// Removes the bookmarks, and everything in those that are folders.
    pub fn remove_many(&mut self, ids: &HashSet<BookmarkId>) -> Result<Removed, Error> {
        let mut places = Vec::new();
        for root in self.roots() {
            find_places(root, ids, &mut Vec::new(), &mut places);
        }
        let next_id = self.next_id;
        let items = self.take_selected(ids, None)?;
        Ok(Removed {
            items: places.into_iter().zip(items).collect(),
            next_id,
        })
    }

    /// Puts removed bookmarks back beside their old neighbours, or at the end of the closest
    /// folder still there, and returns how many it put back. A page bookmarked again since keeps
    /// its newer bookmark. `reloaded` says the list was read again, which gave every bookmark a new
    /// ID, so they go to the end of their root folder.
    pub fn restore(&mut self, removed: &Removed, reloaded: bool) -> usize {
        let newer: HashSet<String> = self
            .links()
            .filter(|link| reloaded || link.id.0 >= removed.next_id)
            .filter_map(|link| link.url().map(str::to_owned))
            .collect();
        let mut restored = 0;
        for (place, item) in &removed.items {
            if item.url().is_some_and(|url| newer.contains(url))
                || (!reloaded && self.get(item.id).is_some())
            {
                continue;
            }
            let mut item = item.clone();
            let known = if reloaded {
                renumber(&mut item, &mut self.next_id);
                &place.folders[..1]
            } else {
                &place.folders[..]
            };
            let Some(folder) = known
                .iter()
                .rev()
                .copied()
                .find(|id| self.get(*id).is_some())
            else {
                continue;
            };
            let in_place = !reloaded && place.folders.last() == Some(&folder);
            let Some(children) = self.get_mut(folder).and_then(Bookmark::children_mut) else {
                continue;
            };
            let find = |id: &BookmarkId| children.iter().position(|child| child.id == *id);
            let (before, after) = place.siblings.split_at(place.index);
            let at = if in_place {
                let previous = before.iter().rev().find_map(find);
                previous
                    .map(|index| index + 1)
                    .or_else(|| after.iter().find_map(find))
                    .unwrap_or(place.index)
                    .min(children.len())
            } else {
                children.len()
            };
            children.insert(at, item);
            restored += 1;
        }
        restored
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn titles(list: &Bookmarks, folder: BookmarkId) -> Vec<&str> {
        let children = list.get(folder).unwrap().children();
        children.iter().map(|item| item.title.as_str()).collect()
    }

    fn links(list: &mut Bookmarks, folder: BookmarkId, names: &[&str]) -> Vec<BookmarkId> {
        names
            .iter()
            .map(|name| {
                let url = format!("https://{name}.example/");
                list.add_link(folder, name, &url, 7).unwrap()
            })
            .collect()
    }

    #[test]
    fn several_items_return_to_their_exact_places_with_their_contents() {
        let mut list = Bookmarks::default();
        let ids = links(&mut list, BookmarkId::BAR, &["a", "b", "c", "d"]);
        let folder = list.add_folder(BookmarkId::BAR, "folder", 0).unwrap();
        let inner = list.add_folder(folder, "inner", 0).unwrap();
        let inside = links(&mut list, inner, &["x", "y"]);
        let other = links(&mut list, BookmarkId::OTHER, &["o"]);
        let before = list.clone();
        for selected in [
            vec![ids[0], ids[1], ids[3], folder, inside[0], other[0]],
            vec![inside[1], ids[2]],
            vec![inner],
        ] {
            let removed = list.remove_many(&selected.into_iter().collect()).unwrap();
            assert_ne!(list, before);
            list.restore(&removed, false);
            assert_eq!(list, before);
            assert_eq!(list.restore(&removed, false), 0, "nothing returns twice");
            assert_eq!(list, before);
        }
    }

    #[test]
    fn later_edits_are_kept() {
        let mut list = Bookmarks::default();
        let ids = links(&mut list, BookmarkId::BAR, &["a", "b", "c"]);
        let removed = list.remove_many(&HashSet::from([ids[1]])).unwrap();
        list.edit(ids[0], "renamed", None).unwrap();
        links(&mut list, BookmarkId::BAR, &["new"]);
        list.move_to(ids[2], BookmarkId::BAR, 0).unwrap();
        assert_eq!(list.restore(&removed, false), 1);
        assert_eq!(titles(&list, BookmarkId::BAR), ["c", "renamed", "b", "new"]);

        let removed = list.remove_many(&HashSet::from([ids[1]])).unwrap();
        let again = list
            .add_link(BookmarkId::OTHER, "mine", "https://b.example/", 9)
            .unwrap();
        assert_eq!(list.restore(&removed, false), 0);
        assert_eq!(list.find_url("https://b.example/").unwrap().id, again);
    }

    #[test]
    fn a_selection_keeps_its_order_around_a_page_bookmarked_again() {
        for (skipped, expected) in [
            (0, ["b", "c", "d"]),
            (1, ["a", "c", "d"]),
            (2, ["a", "b", "d"]),
        ] {
            let mut list = Bookmarks::default();
            let names = ["a", "b", "c", "d"];
            let ids = links(&mut list, BookmarkId::BAR, &names);
            let removed = list
                .remove_many(&ids[..3].iter().copied().collect())
                .unwrap();
            links(&mut list, BookmarkId::OTHER, &[names[skipped]]);
            assert_eq!(list.restore(&removed, false), 2);
            assert_eq!(titles(&list, BookmarkId::BAR), expected);
        }
    }

    #[test]
    fn a_missing_folder_or_reloaded_list_never_loses_the_bookmark() {
        let mut list = Bookmarks::default();
        let outer = list.add_folder(BookmarkId::OTHER, "outer", 0).unwrap();
        let inner = list.add_folder(outer, "inner", 0).unwrap();
        let id = links(&mut list, inner, &["a"])[0];
        let removed = list.remove_many(&HashSet::from([id])).unwrap();
        list.remove(inner).unwrap();
        assert_eq!(list.restore(&removed, false), 1);
        assert_eq!(titles(&list, outer), ["a"]);

        // A list read again numbers its bookmarks afresh, so an old ID can name another one.
        let mut fresh = Bookmarks::default();
        links(&mut fresh, BookmarkId::OTHER, &["p", "q", "r"]);
        assert_eq!(fresh.restore(&removed, true), 1);
        assert_eq!(titles(&fresh, BookmarkId::OTHER), ["p", "q", "r", "a"]);
        let ids: HashSet<_> = fresh.links().map(|link| link.id).collect();
        assert_eq!(ids.len(), 4);
        assert_eq!(fresh.restore(&removed, true), 0);
    }
}
