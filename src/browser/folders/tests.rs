// SPDX-License-Identifier: GPL-3.0-only

use super::{Browser, Node};
use crate::tab::{FolderId, Tab, TabId, TabSection};

fn browser(count: usize) -> (Browser, Vec<TabId>) {
    let mut browser = Browser::default();
    let tabs = (0..count)
        .map(|index| browser.open_tab(&format!("{index}.example")).unwrap())
        .collect();
    (browser, tabs)
}

fn ids(browser: &Browser) -> Vec<TabId> {
    browser.tabs().iter().map(Tab::id).collect()
}

fn order(browser: &Browser) -> Vec<(TabId, Option<FolderId>)> {
    browser
        .tabs()
        .iter()
        .map(|tab| (tab.id(), tab.folder()))
        .collect()
}

/// Without folders, each section's root is exactly its flat tabs.
fn assert_roots_match_flat(browser: &Browser) {
    for section in super::TREE_SECTIONS {
        let flat: Vec<_> = browser
            .section_tabs(section)
            .map(|tab| Node::Tab(tab.id()))
            .collect();
        assert_eq!(browser.section_root(section), flat);
    }
    assert!(browser.tabs().iter().all(|tab| tab.folder().is_none()));
}

#[test]
fn a_new_folder_holds_a_split_where_its_first_tab_was() {
    let (mut browser, tabs) = browser(4);
    let folder = browser
        .create_folder(&[tabs[1], tabs[2]], "  Work  ")
        .unwrap();
    assert_eq!(browser.folder(folder).unwrap().name, "Work");
    assert_eq!(
        order(&browser),
        [
            (tabs[0], None),
            (tabs[1], Some(folder)),
            (tabs[2], Some(folder)),
            (tabs[3], None)
        ]
    );
    assert!(browser.create_folder(&[TabId::next()], "x").is_none());
    assert_eq!(browser.folders().len(), 1);
}

#[test]
fn moves_inside_a_section_keep_membership_and_stay_in_the_folder() {
    let (mut browser, tabs) = browser(5);
    let folder = browser.create_folder(&[tabs[1]], "").unwrap();
    browser.move_into_folder(&[tabs[2]], folder);
    assert_eq!(
        browser.folder(folder).unwrap().name,
        super::DEFAULT_FOLDER_NAME
    );

    // Asked for the end of the list, the member stops at its folder's end.
    browser
        .move_tab_to(tabs[1], TabSection::Regular, 4)
        .unwrap();
    assert_eq!(ids(&browser), [tabs[0], tabs[2], tabs[1], tabs[3], tabs[4]]);
    assert_eq!(browser.tab(tabs[1]).unwrap().folder(), Some(folder));

    // A tab outside asked into the middle of the folder lands at an edge, here the start.
    browser
        .move_tab_to(tabs[4], TabSection::Regular, 2)
        .unwrap();
    assert_eq!(ids(&browser), [tabs[0], tabs[4], tabs[2], tabs[1], tabs[3]]);
    assert_eq!(browser.tab(tabs[4]).unwrap().folder(), None);
}

#[test]
fn descendants_follow_nested_moves_in_tab_order_without_inspecting_siblings() {
    let (mut browser, tabs) = browser(12);
    let sibling = browser.create_folder(&tabs[..8], "sibling").unwrap();
    let parent = browser.create_folder(&tabs[8..10], "parent").unwrap();
    let child = browser.create_folder(&tabs[10..11], "child").unwrap();
    let leaf = browser.create_folder(&tabs[11..], "leaf").unwrap();
    assert!(browser.move_folder(leaf, Some(child), 1));
    assert!(browser.move_folder(child, Some(parent), 1));
    let members = |browser: &Browser, id| browser.folder_tabs(id).map(Tab::id).collect::<Vec<_>>();
    assert_eq!(
        members(&browser, parent),
        [tabs[8], tabs[10], tabs[11], tabs[9]]
    );
    assert_eq!(members(&browser, sibling), tabs[..8]);
    assert!(browser.move_folder(child, Some(sibling), 0));
    assert_eq!(members(&browser, parent), tabs[8..10]);
    assert_eq!(members(&browser, child), tabs[10..]);
}

#[test]
fn a_membership_change_at_the_same_place_still_applies() {
    let (mut browser, tabs) = browser(3);
    let folder = browser.create_folder(&[tabs[1]], "F").unwrap();
    let revision = browser.session_revision();
    // Index 2 is just past the folder: joining it there keeps the same flat order.
    browser
        .place_tab(tabs[2], TabSection::Regular, 2, Some(folder))
        .unwrap();
    assert_eq!(browser.tab(tabs[2]).unwrap().folder(), Some(folder));
    assert_eq!(ids(&browser), tabs);
    assert_ne!(browser.session_revision(), revision);
    browser
        .place_tab(tabs[2], TabSection::Regular, 2, None)
        .unwrap();
    assert_eq!(browser.tab(tabs[2]).unwrap().folder(), None);
    assert_eq!(ids(&browser), tabs);
}

#[test]
fn leaving_the_section_ends_membership_and_favourites_join_no_folder() {
    let (mut browser, tabs) = browser(3);
    let folder = browser.create_folder(&[tabs[0], tabs[1]], "F").unwrap();
    browser.move_tab_to(tabs[0], TabSection::Pinned, 0).unwrap();
    assert_eq!(browser.tab(tabs[0]).unwrap().folder(), None);
    // A pinned tab cannot join a regular folder.
    browser
        .place_tab(tabs[0], TabSection::Pinned, 0, Some(folder))
        .unwrap();
    assert_eq!(browser.tab(tabs[0]).unwrap().folder(), None);
    // Nor can a favourite join any folder; the pinned folder it left stays, empty.
    let pinned = browser.create_folder(&[tabs[0]], "P").unwrap();
    browser
        .place_tab(tabs[0], TabSection::Favourite, 0, Some(pinned))
        .unwrap();
    assert_eq!(browser.tab(tabs[0]).unwrap().folder(), None);
    assert_eq!(browser.folder_tabs(pinned).count(), 0);
    assert_eq!(ids(&browser), [tabs[0], tabs[1], tabs[2]]);

    // Back out of favourites, it lands where asked and the folders keep their tabs.
    browser
        .move_tab_to(tabs[0], TabSection::Regular, 2)
        .unwrap();
    assert_eq!(ids(&browser), [tabs[1], tabs[2], tabs[0]]);
    assert_eq!(browser.folder_tabs(folder).count(), 1);
}

#[test]
fn tabs_opened_from_a_regular_folder_join_it_but_not_from_a_pinned_one() {
    let (mut browser, tabs) = browser(3);
    let folder = browser.create_folder(&[tabs[0]], "F").unwrap();
    let copy = browser.duplicate_tab(tabs[0]).unwrap();
    assert_eq!(ids(&browser), [tabs[0], copy, tabs[1], tabs[2]]);
    assert_eq!(browser.tab(copy).unwrap().folder(), Some(folder));

    browser.move_tab_to(tabs[1], TabSection::Pinned, 0).unwrap();
    browser.create_folder(&[tabs[1]], "P").unwrap();
    let copy = browser.duplicate_tab(tabs[1]).unwrap();
    assert_eq!(browser.tab(copy).unwrap().section(), TabSection::Regular);
    assert_eq!(browser.tab(copy).unwrap().folder(), None);
    assert_eq!(browser.tabs().last().unwrap().id(), copy);
}

#[test]
fn a_new_tab_after_a_folder_lands_past_it_at_the_root() {
    let (mut browser, tabs) = browser(2);
    let folder = browser.create_folder(&[tabs[1]], "F").unwrap();
    let fresh = browser.open_tab("fresh.example").unwrap();
    assert_eq!(ids(&browser), [tabs[0], tabs[1], fresh]);
    assert_eq!(browser.tab(fresh).unwrap().folder(), None);
    assert_eq!(
        browser.section_root(TabSection::Regular),
        [Node::Tab(tabs[0]), Node::Folder(folder), Node::Tab(fresh)]
    );
}

#[test]
fn a_tab_from_another_window_lands_past_the_folder_before_it() {
    let (mut source, from) = browser(1);
    let (mut destination, tabs) = browser(3);
    let folder = destination.create_folder(&tabs, "F").unwrap();
    source
        .hand_over_tab(&mut destination, from[0], TabSection::Regular, 1)
        .unwrap();
    assert_eq!(ids(&destination), [tabs[0], tabs[1], tabs[2], from[0]]);
    assert_eq!(destination.tab(from[0]).unwrap().folder(), None);
    assert_eq!(destination.folder_tabs(folder).count(), 3);
    assert_roots_match_flat(&source);
}

#[test]
fn sorting_keeps_a_scattered_split_whole_but_not_one_crossing_folders() {
    use super::FolderSort;
    let (mut browser, tabs) = browser(3);
    let [a, b, c] = [tabs[0], tabs[1], tabs[2]];
    for (tab, title) in [(a, "c"), (b, "b"), (c, "a")] {
        browser.tab_mut(tab).unwrap().title = title.to_owned();
    }
    let folder = browser.create_folder(&tabs, "F").unwrap();
    let sub = browser
        .create_empty_folder(TabSection::Regular, Some(folder), "Sub")
        .unwrap();
    assert!(browser.move_folder(sub, Some(folder), 1));
    browser.activate_tab(a);
    browser.place_split(a, 0);
    browser.place_split(c, 1);
    let children = |browser: &Browser| browser.folder(folder).unwrap().children.clone();
    assert_eq!(
        children(&browser),
        [Node::Tab(a), Node::Folder(sub), Node::Tab(b), Node::Tab(c)]
    );

    browser.sort_folder(folder, FolderSort::Title);
    assert_eq!(
        children(&browser),
        [Node::Tab(b), Node::Folder(sub), Node::Tab(a), Node::Tab(c)],
        "the split sorts by its first pane and lands in pane order"
    );

    browser.move_into_folder(&[c], sub);
    browser.sort_folder(folder, FolderSort::Title);
    assert_eq!(
        children(&browser),
        [Node::Tab(b), Node::Folder(sub), Node::Tab(a)],
        "a split crossing folders sorts pane by pane"
    );
}

#[test]
fn duplicating_copies_the_tree_after_itself_as_new_deferred_tabs() {
    let (mut browser, tabs) = browser(4);
    browser.activate_tab(tabs[3]);
    browser.tab_mut(tabs[1]).unwrap().title = "One".to_owned();
    let folder = browser.create_folder(&tabs[1..3], "Work").unwrap();
    let sub = browser
        .create_empty_folder(TabSection::Regular, Some(folder), "Sub")
        .unwrap();
    let empty = browser
        .create_empty_folder(TabSection::Regular, Some(sub), "Empty")
        .unwrap();
    browser.move_into_folder(&[tabs[2]], sub);
    browser.set_folder_collapsed(folder, true);

    let (copy, _) = browser.duplicate_folder(folder).unwrap();
    assert_eq!(
        browser.section_root(TabSection::Regular),
        [
            Node::Tab(tabs[0]),
            Node::Folder(folder),
            Node::Folder(copy),
            Node::Tab(tabs[3])
        ]
    );
    let copied = browser.folder(copy).unwrap().clone();
    assert_eq!((copied.name.as_str(), copied.collapsed), ("Work", true));
    let [Node::Tab(one), Node::Folder(copied_sub)] = copied.children[..] else {
        panic!(
            "the copy keeps the original's entries: {:?}",
            copied.children
        );
    };
    let copied_sub = browser.folder(copied_sub).unwrap().clone();
    assert_eq!(copied_sub.name, "Sub");
    assert_ne!(copied_sub.id, sub);
    let [Node::Folder(copied_empty), Node::Tab(two)] = copied_sub.children[..] else {
        panic!("the subfolder keeps its entries: {:?}", copied_sub.children);
    };
    assert_ne!(copied_empty, empty);
    assert!(browser.folder(copied_empty).unwrap().children.is_empty());

    assert!(!tabs.contains(&one) && !tabs.contains(&two));
    for (copy, original) in [(one, tabs[1]), (two, tabs[2])] {
        let copy = browser.tab(copy).unwrap();
        assert_eq!(copy.url, browser.tab(original).unwrap().url);
        assert!(copy.engine.deferred_load && !copy.engine.opened);
    }
    assert_eq!(browser.tab(one).unwrap().title, "One");
    assert_eq!(browser.active_tab().map(Tab::id), Some(tabs[3]));
    assert_eq!(browser.tabs().len(), 6);
}

#[test]
fn a_duplicated_pinned_folder_keeps_each_tabs_pinned_page() {
    let (mut browser, tabs) = browser(1);
    browser.move_tab_to(tabs[0], TabSection::Pinned, 0).unwrap();
    let home = browser.tab(tabs[0]).unwrap().url.clone();
    browser.tab_mut(tabs[0]).unwrap().url = "https://moved.example/".to_owned();
    let folder = browser.create_folder(&tabs, "Pins").unwrap();

    let (copy, _) = browser.duplicate_folder(folder).unwrap();
    let [Node::Tab(tab)] = browser.folder(copy).unwrap().children[..] else {
        panic!("the copy holds one tab");
    };
    let tab = browser.tab(tab).unwrap();
    assert_eq!(tab.section(), TabSection::Pinned);
    assert_eq!(tab.url, "https://moved.example/");
    assert_eq!(
        tab.pinned_page().map(|page| page.url.as_str()),
        Some(home.as_str())
    );
}

#[test]
fn duplicating_copies_only_splits_wholly_inside_the_folder() {
    let (mut browser, tabs) = browser(4);
    let [a, b, c, d] = [tabs[0], tabs[1], tabs[2], tabs[3]];
    let split = |tabs: &[TabId]| crate::browser::split::Split::of(tabs, 0.3).unwrap();
    browser.parked_splits.push(split(&[b, a]));
    browser.split = Some(split(&[c, d]));
    browser.activate_tab(c);
    let folder = browser.create_folder(&[a, b, c], "F").unwrap();
    let splits = browser.splits().count();

    let (copy, _) = browser.duplicate_folder(folder).unwrap();
    let copies: Vec<TabId> = browser.folder_tabs(copy).map(Tab::id).collect();
    assert_eq!(browser.splits().count(), splits + 1);
    assert_eq!(browser.split_members(copies[0]), [copies[1], copies[0]]);
    let copied = browser.splits().last().unwrap();
    assert_eq!(copied.dividers[0], 0.3);
    assert_eq!(browser.split_members(copies[2]), [copies[2]]);
    assert_eq!(browser.active_tab().map(Tab::id), Some(c));
    assert_eq!(browser.split_members(c), [c, d]);
}

#[test]
fn duplicating_never_copies_an_empty_pane_or_a_one_tab_split() {
    use crate::browser::split::{MAX_PANES, Split};
    let (mut browser, tabs) = browser(4);
    let [a, b, c, d] = [tabs[0], tabs[1], tabs[2], tabs[3]];
    let with_picker = |members: &[TabId]| {
        let mut panes = [None; MAX_PANES];
        for (pane, tab) in panes.iter_mut().zip(members) {
            *pane = Some(*tab);
        }
        Split {
            panes,
            pane_count: members.len() + 1,
            dividers: std::array::from_fn(|i| if i == 0 { 0.4 } else { 0.0 }),
            rows: None,
        }
    };
    browser.split = Some(with_picker(&[a]));
    browser.parked_splits.push(with_picker(&[b, c]));
    browser.activate_tab(a);
    let folder = browser.create_folder(&[a, b, c, d], "F").unwrap();
    let parked = browser.parked_splits.len();

    let (copy, _) = browser.duplicate_folder(folder).unwrap();
    let copies: Vec<TabId> = browser.folder_tabs(copy).map(Tab::id).collect();
    assert_eq!(browser.parked_splits.len(), parked + 1);
    let copied = browser.parked_splits.last().unwrap();
    assert_eq!(copied.panes(), [Some(copies[1]), Some(copies[2])]);
    assert_eq!(copied.dividers[0], 0.4);
    assert_eq!(browser.split_members(copies[0]), [copies[0]]);
    assert!(
        browser
            .splits()
            .filter(|split| split.tabs().any(|tab| copies.contains(&tab)))
            .all(|split| split.tabs().count() >= 2 && split.panes().iter().all(Option::is_some))
    );
}

#[test]
fn a_duplicate_leaves_out_only_the_tab_it_cannot_copy() {
    let (mut browser, tabs) = browser(3);
    browser.activate_tab(tabs[2]);
    let folder = browser.create_folder(&tabs[..2], "F").unwrap();
    browser.tab_mut(tabs[1]).unwrap().url = "blob:https://a.example/1".into();

    let (copy, left) = browser.duplicate_folder(folder).unwrap();
    assert_eq!(left, 1);
    let copied: Vec<String> = browser
        .folder_tabs(copy)
        .map(|tab| tab.url.clone())
        .collect();
    assert_eq!(copied, [browser.tab(tabs[0]).unwrap().url.clone()]);
    assert_eq!(browser.active_tab().map(Tab::id), Some(tabs[2]));
}

#[test]
fn a_window_showing_no_tab_still_shows_none_after_a_duplicate() {
    let (mut browser, tabs) = browser(2);
    let folder = browser.create_folder(&tabs, "F").unwrap();
    browser.show_no_tab();
    let (copy, _) = browser.duplicate_folder(folder).unwrap();
    assert!(browser.active_tab().is_none());
    assert_eq!(browser.folder_tabs(copy).count(), 2);
}

#[test]
fn without_folders_the_roots_follow_every_open_close_and_move() {
    let (mut browser, tabs) = browser(4);
    assert_roots_match_flat(&browser);
    browser.move_tab_to(tabs[2], TabSection::Pinned, 0).unwrap();
    browser
        .move_tab_to(tabs[3], TabSection::Favourite, 0)
        .unwrap();
    browser
        .move_tab_to(tabs[0], TabSection::Regular, 1)
        .unwrap();
    let fresh = browser.open_tab("fresh.example").unwrap();
    let copy = browser.duplicate_tab(tabs[2]).unwrap();
    browser.close_tab(tabs[1]);
    assert_eq!(ids(&browser), [tabs[3], tabs[2], tabs[0], fresh, copy]);
    assert_roots_match_flat(&browser);

    // A tab moved within the flat order stays there when the next one opens.
    browser.move_tab_to(copy, TabSection::Regular, 0).unwrap();
    let last = browser.open_tab("last.example").unwrap();
    assert_eq!(
        ids(&browser),
        [tabs[3], tabs[2], copy, tabs[0], fresh, last]
    );
    assert_roots_match_flat(&browser);
}

#[test]
fn ungrouping_the_last_folder_leaves_a_plain_tree() {
    let (mut browser, tabs) = browser(3);
    let folder = browser.create_folder(&[tabs[0], tabs[1]], "F").unwrap();
    browser.ungroup_folder(folder);
    assert!(browser.folders().is_empty());
    assert_roots_match_flat(&browser);
    let fresh = browser.open_tab("fresh.example").unwrap();
    browser.move_tab_to(fresh, TabSection::Regular, 1).unwrap();
    assert_eq!(ids(&browser), [tabs[0], fresh, tabs[1], tabs[2]]);
    assert_roots_match_flat(&browser);
}
