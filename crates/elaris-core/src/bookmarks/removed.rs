// SPDX-License-Identifier: GPL-3.0-only

use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use super::{Bookmark, BookmarkId, Bookmarks, Error};

/// Bookmarks taken out together, with where each was, so they can be put back.
#[derive(Clone, Debug)]
pub struct Removed {
    items: Vec<(Place, Bookmark)>,
    /// The first ID given to anything added after the removal.
    next_id: u64,
    /// Surviving copies of removed URLs, for when a reload replaces every ID.
    remaining_urls: HashMap<String, usize>,
}

#[derive(Clone, Debug)]
struct Place {
    /// The folders that held it, from the root down.
    folders: Vec<BookmarkId>,
    index: usize,
    /// First slot of this consecutive selection, even if Undo skips its first links.
    run_start: usize,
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
    let mut run_start = 0;
    for (index, child) in children.iter().enumerate() {
        if ids.contains(&child.id) {
            out.push(Place {
                folders: path.clone(),
                index,
                run_start,
                siblings: Arc::clone(
                    siblings.get_or_insert_with(|| children.iter().map(|child| child.id).collect()),
                ),
            });
        } else {
            run_start = index + 1;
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

/// An absent place means the original folder is gone or the list was reloaded.
type Batch<'a> = Vec<(Option<&'a Place>, Bookmark)>;

fn restore_into(folder: &mut Bookmark, batches: &mut HashMap<BookmarkId, Batch<'_>>) {
    let id = folder.id;
    let Some(children) = folder.children_mut() else {
        return;
    };
    let batch = batches.remove(&id);
    if !batches.is_empty() {
        for child in &mut *children {
            restore_into(child, batches);
        }
    }
    let Some(batch) = batch else { return };

    // The original siblings are shared and the batch is in their order. Each run
    // goes after its preceding survivor, even when the survivors have moved.
    let positions: HashMap<_, _> = children
        .iter()
        .enumerate()
        .map(|(i, child)| (child.id, i))
        .collect();
    let capacity = children.len() + batch.len();
    let mut after = HashMap::<BookmarkId, Vec<Bookmark>>::new();
    let mut leading = Vec::new();
    let mut fallback = Vec::new();
    let mut at = 0;
    let mut previous = None;
    let mut cursor = 0;
    for (place, item) in batch {
        let Some(place) = place else {
            fallback.push(item);
            continue;
        };
        for sibling in &place.siblings[cursor..place.index] {
            if positions.contains_key(sibling) {
                previous = Some(*sibling);
            }
        }
        cursor = place.index + 1;
        if let Some(id) = previous {
            after.entry(id).or_default().push(item);
        } else {
            if leading.is_empty() {
                at = place.siblings[cursor..]
                    .iter()
                    .find_map(|id| positions.get(id).copied())
                    .unwrap_or_else(|| place.run_start.min(children.len()));
            }
            leading.push(item);
        }
    }

    // Insert the leading run first. A moved sibling can now immediately precede
    // it, and that sibling's own run must stay next to it.
    if !leading.is_empty() {
        children.splice(at..at, leading);
    }
    if !after.is_empty() {
        let original = std::mem::take(children);
        children.reserve(capacity);
        for child in original {
            let run = after.remove(&child.id);
            children.push(child);
            if let Some(run) = run {
                children.extend(run);
            }
        }
    }
    children.extend(fallback);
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
        let mut remaining_urls: HashMap<_, usize> = items
            .iter()
            .filter_map(Bookmark::url)
            .map(|url| (url.to_owned(), 0))
            .collect();
        if !remaining_urls.is_empty() {
            for url in self.links().filter_map(Bookmark::url) {
                if let Some(count) = remaining_urls.get_mut(url) {
                    *count += 1;
                }
            }
        }
        Ok(Removed {
            items: places.into_iter().zip(items).collect(),
            next_id,
            remaining_urls,
        })
    }

    /// Puts removed bookmarks back beside their old neighbours, or at the end of the closest
    /// folder still there, and returns how many it put back. A page bookmarked again since keeps
    /// its newer bookmark. `reloaded` says the list was read again, which gave every bookmark a new
    /// ID, so they go to the end of their root folder.
    pub fn restore(&mut self, removed: &Removed, reloaded: bool) -> usize {
        let mut present = HashSet::from([BookmarkId::BAR, BookmarkId::OTHER]);
        let mut newer = HashMap::<&str, usize>::new();
        for item in self.items() {
            present.insert(item.id);
            if (reloaded || item.id.0 >= removed.next_id)
                && let Some(url) = item.url()
            {
                *newer.entry(url).or_default() += 1;
            }
        }

        let mut batches = HashMap::<BookmarkId, Batch<'_>>::new();
        let mut next_id = self.next_id;
        let mut restored = 0;
        for (place, item) in &removed.items {
            let bookmarked_again = item.url().is_some_and(|url| {
                // Reloaded IDs cannot distinguish old duplicate links from new ones.
                let surviving = if reloaded {
                    removed.remaining_urls.get(url).copied().unwrap_or_default()
                } else {
                    0
                };
                newer.get(url).copied().unwrap_or_default() > surviving
            });
            if bookmarked_again || (!reloaded && present.contains(&item.id)) {
                continue;
            }
            let mut item = item.clone();
            let known = if reloaded {
                renumber(&mut item, &mut next_id);
                &place.folders[..1]
            } else {
                &place.folders[..]
            };
            let Some(&folder) = known.iter().rev().find(|id| present.contains(*id)) else {
                continue;
            };
            let in_place = !reloaded && place.folders.last() == Some(&folder);
            batches
                .entry(folder)
                .or_default()
                .push((in_place.then_some(place), item));
            restored += 1;
        }
        self.next_id = next_id;
        restore_into(&mut self.bar, &mut batches);
        restore_into(&mut self.other, &mut batches);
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
    fn a_reloaded_list_distinguishes_existing_duplicate_links_from_new_ones() {
        for bookmarked_again in [false, true] {
            let mut list = Bookmarks::default();
            let url = "https://example.org/";
            let removed_id = list.add_link(BookmarkId::BAR, "Removed", url, 7).unwrap();
            list.add_link(BookmarkId::OTHER, "Survivor", url, 8)
                .unwrap();
            let removed = list.remove_many(&HashSet::from([removed_id])).unwrap();
            if bookmarked_again {
                list.add_link(BookmarkId::OTHER, "Newer", url, 9).unwrap();
            }
            let mut reloaded = Bookmarks::decode_toml(&list.encode_toml(), Some(&list)).unwrap();
            assert_eq!(
                reloaded.restore(&removed, true),
                usize::from(!bookmarked_again)
            );
            assert_eq!(reloaded.links().count(), 2);
            assert_eq!(
                titles(&reloaded, BookmarkId::BAR),
                if bookmarked_again {
                    vec![]
                } else {
                    vec!["Removed"]
                }
            );
            assert_eq!(reloaded.restore(&removed, true), 0);
        }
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
    fn a_large_flat_selection_returns_in_order_before_new_links() {
        let mut list = Bookmarks::default();
        let mut ids: Vec<_> = (0..4096)
            .map(|n| {
                let url = format!("https://example.org/{n}");
                list.add_link(BookmarkId::BAR, "page", &url, 7).unwrap()
            })
            .collect();
        let removed = list.remove_many(&ids.iter().copied().collect()).unwrap();
        let new = links(&mut list, BookmarkId::BAR, &["new"])[0];
        list.add_link(BookmarkId::OTHER, "mine", "https://example.org/1", 8)
            .unwrap();
        ids.remove(1);
        assert_eq!(list.restore(&removed, false), ids.len());
        ids.push(new);
        assert!(list.bar().iter().map(|item| item.id).eq(ids));
        assert_eq!(list.restore(&removed, false), 0);
    }

    #[test]
    fn reordered_survivors_keep_their_runs_when_two_runs_share_a_gap() {
        let mut list = Bookmarks::default();
        let bar = BookmarkId::BAR;
        let ids = links(&mut list, bar, &["a", "b", "c", "d", "e"]);
        let removed = list
            .remove_many(&HashSet::from([ids[0], ids[2], ids[4]]))
            .unwrap();
        list.move_to(ids[3], bar, 0).unwrap();
        assert_eq!(list.restore(&removed, false), 3);
        assert_eq!(titles(&list, bar), ["d", "e", "a", "b", "c"]);
    }

    #[test]
    fn missing_folder_contents_follow_siblings_without_surviving_neighbours() {
        let mut list = Bookmarks::default();
        let bar = BookmarkId::BAR;
        let folder = list.add_folder(bar, "folder", 0).unwrap();
        let inside = links(&mut list, folder, &["x"])[0];
        let beside = links(&mut list, bar, &["a"])[0];
        let removed = list.remove_many(&HashSet::from([inside, beside])).unwrap();
        list.remove(folder).unwrap();
        assert_eq!(list.restore(&removed, false), 2);
        assert_eq!(titles(&list, bar), ["a", "x"]);
    }

    #[test]
    fn a_missing_subfolder_and_its_siblings_restore_into_one_folder() {
        let mut list = Bookmarks::default();
        let bar = BookmarkId::BAR;
        let folder = list.add_folder(bar, "folder", 0).unwrap();
        let inside = links(&mut list, folder, &["x", "y"]);
        let beside = links(&mut list, bar, &["a", "b", "c"]);
        let removed = list
            .remove_many(&HashSet::from([inside[0], inside[1], beside[0], beside[2]]))
            .unwrap();
        list.remove(folder).unwrap();
        links(&mut list, bar, &["new"]);
        assert_eq!(list.restore(&removed, false), 4);
        assert_eq!(titles(&list, bar), ["a", "b", "c", "new", "x", "y"]);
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
    fn skipped_first_links_do_not_push_the_rest_past_a_new_bookmark() {
        for (skipped, expected) in [(1, vec!["b", "c", "new"]), (2, vec!["c", "new"])] {
            let mut list = Bookmarks::default();
            let names = ["a", "b", "c"];
            let bar = BookmarkId::BAR;
            let ids = links(&mut list, bar, &names);
            let removed = list.remove_many(&ids.into_iter().collect()).unwrap();
            links(&mut list, bar, &["new"]);
            links(&mut list, BookmarkId::OTHER, &names[..skipped]);
            assert_eq!(list.restore(&removed, false), names.len() - skipped);
            assert_eq!(titles(&list, bar), expected);
        }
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
