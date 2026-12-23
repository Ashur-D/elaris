// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use crate::profiles::ProfileShared;
use elaris_core::bookmarks::BookmarkId;

#[test]
fn bookmark_selection_tracks_filtered_folders_and_links_across_virtual_windows() {
    let mut state = AppState::new_in(&ProfileShared::detached(), Some("elaris://bookmarks"));
    let (folder, last) = {
        let mut tree = state.bookmarks();
        let folder = tree.add_folder(BookmarkId::BAR, "Reading", 0).unwrap();
        for i in 0..150 {
            tree.add_link(folder, "Reading", &format!("https://read.test/{i}"), 0)
                .unwrap();
        }
        let last = tree
            .add_link(BookmarkId::OTHER, "Reading later", "https://later.test/", 0)
            .unwrap();
        (folder, last)
    };
    state.bookmarks.page.search.replace_text("reading");
    state.bookmarks.page.editing_multiple = true;
    let mut ui = scene(state, (700.0, 840.0));
    ui.set_full_keyboard_access(true);
    let row = |id: BookmarkId| format!("bookmarks-row-{}", id.get());
    assert!(ui.presented(&row(last)).is_none());
    ui.update(|_, tx| tx.focus(row(folder), true));
    ui.frame(0.0);
    press(&mut ui, Key::Enter);
    assert!(ui.state.bookmarks.page.selected(folder));
    press(&mut ui, Key::End);
    assert_eq!(ui.presented_focus_key(), Some(row(last).as_str()));
    press(&mut ui, Key::Enter);
    assert!(ui.state.bookmarks.page.selected(last));
    assert_eq!(ui.state.bookmarks.page.selected_count(), 2);
    assert!(ui.presented(&row(folder)).is_none());
    ui.update(|_, tx| tx.focus(crate::ui::BOOKMARKS_SEARCH, false));
    ui.frame(0.0);
    press(&mut ui, Key::End);
    press(&mut ui, Key::Text(" later".into()));
    assert_eq!(ui.state.bookmarks.page.search.text, "reading later");
    assert_eq!(ui.state.bookmarks.page.selected_count(), 1);
    assert!(ui.state.bookmarks.page.selected(last));
    inside(
        ui.presented(&row(last)).unwrap().0,
        ui.presented(crate::ui::BOOKMARKS_SCROLL).unwrap().0,
    );
}

#[test]
fn keyboard_navigation_reaches_unmounted_folders_and_resets_after_searching() {
    let state = AppState::new_in(&ProfileShared::detached(), Some("elaris://bookmarks"));
    let mut first_link = None;
    {
        let mut tree = state.bookmarks();
        for i in 0..250 {
            tree.add_folder(BookmarkId::BAR, &format!("Folder {i}"), 0)
                .unwrap();
            let id = tree
                .add_link(
                    BookmarkId::OTHER,
                    &format!("Saved {i}"),
                    &format!("https://example.org/{i}"),
                    0,
                )
                .unwrap();
            first_link.get_or_insert(id);
        }
    }
    let mut ui = scene(state, (700.0, 740.0));
    ui.set_full_keyboard_access(true);
    ui.update(|_, tx| tx.focus("bookmarks-folder-1", true));
    ui.frame(0.0);
    assert!(ui.presented("bookmarks-folder-2").is_none());
    press(&mut ui, Key::End);
    assert_eq!(ui.presented_focus_key(), Some("bookmarks-folder-2"));
    inside(
        ui.presented("bookmarks-folder-2").unwrap().0,
        ui.presented("bookmarks-folders-scroll").unwrap().0,
    );
    press(&mut ui, Key::Home);
    assert_eq!(ui.presented_focus_key(), Some("bookmarks-folder-1"));
    press(&mut ui, Key::End);
    press(&mut ui, Key::Enter);
    assert_eq!(ui.state.bookmarks.page.folder, BookmarkId::OTHER);
    let first = format!("bookmarks-row-{}", first_link.unwrap().get());
    ui.update(|_, tx| tx.focus(&first, true));
    ui.frame(0.0);
    press(&mut ui, Key::End);
    let last = ui.state.bookmarks().roots()[1]
        .children()
        .last()
        .unwrap()
        .id;
    let key = format!("bookmarks-row-{}", last.get());
    assert_eq!(ui.presented_focus_key(), Some(key.as_str()));
    inside(
        ui.presented(&key).unwrap().0,
        ui.presented(crate::ui::BOOKMARKS_SCROLL).unwrap().0,
    );
    assert!(ui.presented(&first).is_none());
    ui.update(|_, tx| tx.focus(crate::ui::BOOKMARKS_SEARCH, false));
    ui.frame(0.0);
    press(&mut ui, Key::Text("saved".into()));
    assert_eq!(ui.state.bookmarks.page.search.text, "saved");
    inside(
        ui.presented(&first).expect("first matching link").0,
        ui.presented(crate::ui::BOOKMARKS_SCROLL).unwrap().0,
    );
}

#[test]
fn split_library_controls_fit_their_own_pane() {
    let db = elaris_core::history::History::open(std::path::Path::new(":memory:")).unwrap();
    let url = "https://recent.example/";
    db.record_visit(url, "A recently visited page").unwrap();
    for width in [640.0, 720.0, 900.0] {
        let mut state = AppState::new_in(&ProfileShared::detached(), Some("elaris://bookmarks"));
        let link = state
            .bookmarks()
            .add_link(BookmarkId::BAR, "Saved page", url, 0)
            .unwrap();
        let bookmarks = state.browser.active_tab().unwrap().id();
        let history = state.browser.open_tab("elaris://history").unwrap();
        state.activate(bookmarks);
        state.place_split_tab(history, 1);
        state.history_page.page = Some(db.page("", None).unwrap());
        let mut ui = scene(state, (width, 860.0));
        let rect = |ui: &Runtime<AppState>, key: &str| {
            ui.presented(key)
                .unwrap_or_else(|| panic!("missing {key}"))
                .0
        };
        let left = rect(&ui, crate::ui::VIEWPORT);
        let right = rect(&ui, "right-page-viewport");
        for key in ["bookmarks-header", "bookmarks-folders", "bookmarks-search"] {
            inside(rect(&ui, key), left);
        }
        inside(button(&ui, "New Folder"), left);
        inside(rect(&ui, &format!("bookmarks-more-{}", link.get())), left);
        for key in [
            "history-header",
            "history-archive-toggle",
            "history-search",
            "history-clear",
            "history-clear-data",
        ] {
            inside(rect(&ui, key), right);
        }
        let select = rect(&ui, &format!("history-select:{url}"));
        let remove = rect(&ui, &format!("history-remove:{url}"));
        inside(select, right);
        assert!(select[2].min(select[3]) >= 24.0, "{select:?}");
        inside(remove, right);
        let (x, y) = (select[0] + select[2] / 2.0, select[1] + select[3] / 2.0);
        ui.pointer_down(x, y);
        ui.pointer_up(x, y);
        ui.frame(0.0);
        ui.frame(1.0);
        for key in ["history-selection-cancel", "history-selection-delete"] {
            inside(rect(&ui, key), right);
        }
    }
}

#[test]
fn long_bookmark_trees_leave_room_for_the_open_folder_and_search() {
    for width in [640.0, 1440.0] {
        let state = AppState::new_in(&ProfileShared::detached(), Some("elaris://bookmarks"));
        let first = {
            let mut tree = state.bookmarks();
            let first = tree
                .add_link(BookmarkId::BAR, "Saved", "https://saved.example/", 0)
                .unwrap();
            for i in 0..400 {
                tree.add_folder(BookmarkId::BAR, &format!("Folder {i}"), 0)
                    .unwrap();
            }
            first
        };
        let mut ui = scene(state, (width, 760.0));
        let pane = ui.presented(crate::ui::VIEWPORT).unwrap().0;
        inside(ui.presented("bookmarks-search").unwrap().0, pane);
        inside(button(&ui, "New Folder"), pane);
        inside(
            ui.presented(&format!("bookmarks-more-{}", first.get()))
                .unwrap()
                .0,
            pane,
        );
        let mounted = |ui: &Runtime<AppState>| {
            ui.elements()
                .iter()
                .filter(|e| e.role == "treeitem" && !e.exiting)
                .count()
        };
        assert!(
            (1..100).contains(&mounted(&ui)),
            "mounted {} folders",
            mounted(&ui)
        );
        let extent = 402.0 * theme::PAGE_NAV_ROW_HEIGHT + 401.0 * theme::PAGE_NAV_GAP;
        assert_eq!(ui.presented("bookmarks-folders").unwrap().0[3], extent);
        let scroll = if width > 1000.0 {
            "internal-page-nav"
        } else {
            "bookmarks-folders-scroll"
        };
        ui.update(|_, tx| tx.scroll_to_instant(scroll, 0.0, 1.0e6));
        ui.frame(0.0);
        ui.frame(1.0);
        ui.frame(0.0);
        let [x, y, w, h] = ui.presented("bookmarks-folder-2").unwrap().0;
        inside([x, y, w, h], ui.presented(scroll).unwrap().0);
        assert!((1..100).contains(&mounted(&ui)));
        ui.pointer_down(x + w / 2.0, y + h / 2.0);
        ui.pointer_up(x + w / 2.0, y + h / 2.0);
        ui.frame(0.0);
        assert_eq!(ui.state.bookmarks.page.folder, BookmarkId::OTHER);
        inside(ui.presented("bookmarks-search").unwrap().0, pane);
    }
}

#[test]
fn changing_bookmark_folders_starts_the_next_listing_at_the_top() {
    let state = AppState::new(Some("elaris://bookmarks"));
    let mut first = None;
    for parent in [BookmarkId::BAR, BookmarkId::OTHER] {
        let mut tree = state.bookmarks();
        for i in 0..200 {
            let id = tree
                .add_link(parent, "Link", &format!("https://saved.example/{i}"), 0)
                .unwrap();
            if i == 0 && parent == BookmarkId::OTHER {
                first = Some(id);
            }
        }
    }
    let mut ui = scene(state, (1200.0, 620.0));
    ui.update(|_, tx| tx.scroll_to_instant(crate::ui::BOOKMARKS_SCROLL, 0.0, 1.0e6));
    ui.frame(0.0);
    ui.frame(1.0);
    let [x, y, w, h] = ui.presented("bookmarks-folder-2").unwrap().0;
    ui.pointer_down(x + w / 2.0, y + h / 2.0);
    ui.pointer_up(x + w / 2.0, y + h / 2.0);
    ui.frame(0.0);
    ui.frame(1.0);
    ui.frame(0.0);
    assert_eq!(ui.state.bookmarks.page.folder, BookmarkId::OTHER);
    let key = format!("bookmarks-more-{}", first.unwrap().get());
    inside(
        ui.presented(&key).expect("first row of the new folder").0,
        ui.presented(crate::ui::BOOKMARKS_SCROLL).unwrap().0,
    );
}
