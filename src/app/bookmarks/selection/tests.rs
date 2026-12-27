// SPDX-License-Identifier: GPL-3.0-only

use super::*;

fn link(bookmarks: &mut Bookmarks, parent: BookmarkId, name: &str) -> BookmarkId {
    bookmarks
        .add_link(parent, name, &format!("https://{name}.example/"), 0)
        .unwrap()
}

#[test]
fn ranges_keep_their_anchor_and_only_listed_items_remain_selected() {
    let mut bookmarks = Bookmarks::default();
    let [a, b, c, d] = ["a", "b", "c", "d"].map(|name| link(&mut bookmarks, BookmarkId::BAR, name));
    let mut page = Page::default();
    let bar = bookmarks.roots()[0];
    page.refresh(&bookmarks, 0, bar, "");
    let cmd = Mods {
        cmd: true,
        ..Mods::default()
    };
    let shift = Mods {
        shift: true,
        ..Mods::default()
    };
    assert!(page.select_row(b, cmd));
    page.select_row(d, shift);
    assert_eq!(page.selection(), HashSet::from([b, c, d]));
    page.select_row(a, shift);
    assert_eq!(page.selection(), HashSet::from([a, b]));
    page.select_row(b, cmd);
    assert_eq!(page.selection(), HashSet::from([a]));
    page.select_all();
    page.set_dialog(Some(SelectionDialog::Delete));
    page.refresh(&bookmarks, 0, bar, "c.example");
    assert_eq!(page.selection(), HashSet::from([c]));
    assert_eq!(page.dialog(), None);
    page.refresh(&bookmarks, 0, bar, "");
    page.select_row(d, shift);
    assert_eq!(page.selection(), HashSet::from([d]));
    page.open_folder(BookmarkId::BAR);
    assert!(!page.select_row(b, Mods::default()));
    assert_eq!(page.selected_count(), 0);
}

#[test]
fn dragging_a_range_adjusts_the_original_index_and_keeps_list_order() {
    let mut state = AppState::new(None);
    let [a, b, c, d] =
        ["a", "b", "c", "d"].map(|name| link(&mut state.bookmarks(), BookmarkId::BAR, name));
    let ids = HashSet::from([c, a]);
    state.drop_bookmarks(&ids, d, DropPosition::Below);
    let order = |state: &AppState| {
        state
            .bookmarks()
            .bar()
            .iter()
            .map(|item| item.id)
            .collect::<Vec<_>>()
    };
    assert_eq!(order(&state), [b, d, a, c]);
    state.drop_bookmarks(&ids, b, DropPosition::Above);
    assert_eq!(order(&state), [a, c, b, d]);
    state.drop_bookmarks(&ids, BookmarkId::OTHER, DropPosition::Inside);
    assert_eq!(order(&state), [b, d]);
    assert_eq!(state.bookmarks().parent(c), Some((BookmarkId::OTHER, 1)));
}

#[test]
fn overlapping_search_results_open_once_move_together_and_require_delete_confirmation() {
    let mut state = AppState::new(Some("elaris://bookmarks"));
    let (folder, direct, nested, other) = {
        let mut bookmarks = state.bookmarks();
        let folder = bookmarks.add_folder(BookmarkId::BAR, "Example", 0).unwrap();
        let direct = link(&mut bookmarks, folder, "direct");
        let nested = bookmarks.add_folder(folder, "Nested", 0).unwrap();
        bookmarks
            .add_link(nested, "Deep", "https://deep.test/", 0)
            .unwrap();
        let other = link(&mut bookmarks, BookmarkId::OTHER, "other");
        state
            .bookmarks
            .page
            .refresh(&bookmarks, 0, bookmarks.roots()[0], "example");
        (folder, direct, nested, other)
    };
    state.bookmarks.page.select_all();
    assert_eq!(state.bookmarks.page.selected_count(), 3);
    state.open_selected_bookmarks();
    assert_eq!(state.browser.tabs().len(), 3);
    let before = state.bookmarks().clone();
    state.drop_bookmarks(
        &state.bookmarks.page.selection(),
        nested,
        DropPosition::Inside,
    );
    assert_eq!(*state.bookmarks(), before);
    state.choose_bookmark_destination();
    state.move_selected_bookmarks();
    assert_eq!(state.bookmarks().parent(folder), Some((BookmarkId::BAR, 0)));
    assert_eq!(state.bookmarks().parent(direct), Some((folder, 0)));
    assert_eq!(state.bookmarks().parent(other), Some((BookmarkId::BAR, 1)));
    let mut tx = Tx::default();
    state.delete_selected_bookmarks(&mut tx);
    assert_eq!(state.bookmarks.page.dialog(), Some(SelectionDialog::Delete));
    assert_eq!(state.bookmarks().bar().len(), 2);
    state.confirm_delete_bookmarks(&mut tx);
    assert!(state.bookmarks().bar().is_empty());
    assert_eq!(state.bookmarks.page.selected_count(), 0);
}

#[test]
fn a_busy_save_keeps_the_selected_destination_for_retry() {
    let mut state = AppState::new(Some("elaris://bookmarks"));
    let list = state.bookmarks.shared_list();
    let id = link(&mut list.lock(), BookmarkId::BAR, "move");
    state.bookmarks.page.rows(&list.lock(), 0);
    state.bookmarks.page.select_all();
    let destination = SelectionDialog::Move(BookmarkId::OTHER);
    state.bookmarks.page.set_dialog(Some(destination));
    let writer = list.writer();
    state.move_selected_bookmarks();
    assert_eq!(state.bookmarks.page.dialog(), Some(destination));
    assert!(state.bookmarks.page.selected(id));
    assert!(state.bookmarks.error.is_some());
    drop(writer);
    state.move_selected_bookmarks();
    assert_eq!(state.bookmarks.page.dialog(), None);
    assert_eq!(list.lock().parent(id), Some((BookmarkId::OTHER, 0)));
}

#[test]
fn stale_and_protected_items_never_partially_move_or_delete() {
    let mut bookmarks = Bookmarks::default();
    let id = link(&mut bookmarks, BookmarkId::BAR, "kept");
    let before = bookmarks.clone();
    for invalid in [BookmarkId::BAR, BookmarkId::from_raw(999)] {
        let ids = HashSet::from([id, invalid]);
        assert!(bookmarks.move_many(&ids, BookmarkId::OTHER, None).is_err());
        assert!(bookmarks.remove_many(&ids).is_err());
        assert_eq!(bookmarks, before);
    }
}
