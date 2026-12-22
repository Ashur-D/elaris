// SPDX-License-Identifier: GPL-3.0-only

use super::*;

#[test]
fn history_import_counts_only_new_addresses_after_storage_confirms_the_write() {
    let root = tempfile::tempdir().unwrap();
    let paths = crate::storage::Paths::for_profile_root(root.path());
    let storage = crate::storage::Storage::open(paths).unwrap();
    let visits = vec![("https://history.test/".into(), "Example".into(), 1234, 2)];
    assert_eq!(storage.history().import(visits.clone()).unwrap(), 1);
    assert_eq!(storage.history().import(visits).unwrap(), 0);
    assert_eq!(storage.history().recent(10).len(), 1);
}

#[test]
fn importing_into_existing_folders_preserves_order_and_separates_groups() {
    let mut state = AppState::new_in(
        &crate::profiles::ProfileShared::detached(),
        Some("https://current.test/"),
    );
    let active = state.browser.active_tab().unwrap().id();
    let folder = state.browser.create_folder(&[active], "Existing").unwrap();
    let tabs = ["Research", "", "Research"]
        .into_iter()
        .enumerate()
        .map(|(index, name)| OpenTab {
            url: format!("https://example.test/{index}"),
            title: index.to_string(),
            kind: TabKind::Regular,
            group: name.into(),
        })
        .collect();
    assert_eq!(state.restore_imported_tabs(tabs), (3, 0));
    assert_eq!(state.browser.active_tab().unwrap().folder(), Some(folder));
    let pages = &state.browser.tabs()[1..];
    assert_eq!(
        pages
            .iter()
            .map(|tab| tab.title.as_str())
            .collect::<Vec<_>>(),
        ["0", "1", "2"]
    );
    assert_eq!(pages[1].folder(), None);
    assert_ne!(pages[0].folder(), pages[2].folder());
}

#[test]
fn dia_export_merges_deferred_tabs_and_groups_without_replacing_the_active_page() {
    let root = tempfile::tempdir().unwrap();
    let path = root.path().join("tabs.md");
    std::fs::write(&path, "# Pinned Tabs\n- [Pin](https://p.test)\n# Open Tabs\n## Research\n- [First](https://one.test)\n- [Second](https://two.test)").unwrap();
    let mut state = AppState::new_in(
        &crate::profiles::ProfileShared::detached(),
        Some("https://current.test/"),
    );
    let active = state.browser.active_tab().unwrap().id();
    let tabs = elaris_bookmark_import::read_dia_export(&path).unwrap();
    assert_eq!(state.restore_imported_tabs(tabs.clone()), (3, 0));
    assert_eq!(state.restore_imported_tabs(tabs), (0, 3));
    assert_eq!(state.browser.active_tab().unwrap().id(), active);
    let pinned = &state.browser.tabs()[0];
    assert_eq!(pinned.section(), TabSection::Pinned);
    assert_eq!(pinned.pinned_page().unwrap().url, "https://p.test/");
    assert!(
        state
            .browser
            .tabs()
            .iter()
            .filter(|tab| tab.id() != active)
            .all(|tab| tab.engine.deferred_load)
    );
    let saved = state.session_snapshot();
    let mut reopened = AppState::new_in(&crate::profiles::ProfileShared::detached(), None);
    reopened.restore_session(&saved);
    assert_eq!(reopened.browser.tabs().len(), 4);
    assert_eq!(reopened.browser.folders()[0].name, "Research");
    assert_eq!(reopened.browser.tabs()[3].title, "Second");
    assert_eq!(
        reopened.browser.active_tab().unwrap().url,
        "https://current.test/"
    );
}

#[test]
fn a_tab_only_import_on_first_run_keeps_the_page_blank_until_selection() {
    let mut state = AppState::new_in(&crate::profiles::ProfileShared::detached(), None);
    let tab = OpenTab {
        url: "https://site.test/".into(),
        title: "Page".into(),
        kind: TabKind::Regular,
        group: String::new(),
    };
    let tabs = vec![tab.clone(), tab];
    assert_eq!(state.restore_imported_tabs(tabs.clone()), (2, 0));
    assert_eq!(state.restore_imported_tabs(tabs), (0, 2));
    assert!(state.browser.active_tab().is_none());
    assert!(
        state
            .browser
            .tabs()
            .iter()
            .all(|tab| tab.engine.deferred_load)
    );
    assert!(state.session_snapshot().blank);
}

#[test]
fn import_message_names_what_came_over() {
    assert_eq!(
        super::imported_message(1, 0, "Arc"),
        "Imported 1 bookmark from Arc"
    );
    assert_eq!(
        super::imported_message(0, 24845, "Helium"),
        "Imported 24,845 history items from Helium"
    );
    assert_eq!(
        super::imported_message(3, 1, "Zen"),
        "Imported 3 bookmarks and 1 history item from Zen"
    );
}
