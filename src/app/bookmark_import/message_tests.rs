// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use elaris_bookmark_import::TabFolder;
use elaris_session::folder_style::FolderColor;

#[test]
fn history_import_counts_only_new_addresses_after_storage_confirms_the_write() {
    let root = tempfile::tempdir().unwrap();
    let paths = crate::storage::Paths::for_profile_root(root.path());
    let storage = crate::storage::Storage::open(paths).unwrap();
    let visits = vec![("https://history.test/".into(), "Example".into(), 1234, 2)];
    assert_eq!(storage.history().import(visits.clone()).unwrap(), 1);
    assert_eq!(storage.history().import(visits).unwrap(), 0);
    assert_eq!(storage.history().frequent(10).len(), 1);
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
        .filter_map(|(index, name)| {
            let url = format!("https://example.test/{index}");
            OpenTab::new(&url, &index.to_string(), TabKind::Regular, name)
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
fn imported_folders_nest_and_keep_their_look_through_a_restart() {
    let folder = |key: &str, collapsed, color| TabFolder {
        key: key.into(),
        name: "Work".into(),
        collapsed,
        color,
    };
    let outer = folder("1", true, Some(FolderColor::Teal));
    let inner = folder("2", false, None);
    let page = |address: &str, folders: &[&TabFolder]| OpenTab {
        folders: folders.iter().map(|folder| (*folder).clone()).collect(),
        ..OpenTab::new(address, "Page", TabKind::Pinned, "").unwrap()
    };
    let mut wandered = page("https://a.test/later", &[&outer]);
    wandered.pinned_url = Some("https://a.test/".into());
    wandered.custom_title = Some("Mine".into());
    let deep: Vec<_> = (0..9)
        .map(|n| folder(&n.to_string(), false, None))
        .collect();
    let tabs = vec![
        wandered,
        page("https://b.test/", &[&outer, &inner]),
        page("https://c.test/", &[&outer]),
        // A neighbour of the same name is still another folder.
        page("https://d.test/", &[&folder("3", false, None)]),
        page("https://e.test/", &deep.iter().collect::<Vec<_>>()),
    ];
    let mut state = AppState::new_in(&crate::profiles::ProfileShared::detached(), None);
    assert_eq!(state.restore_imported_tabs(tabs.clone()), (5, 0));
    assert_eq!(state.restore_imported_tabs(tabs), (0, 5));
    let saved = state.session_snapshot();
    let mut reopened = AppState::new_in(&crate::profiles::ProfileShared::detached(), None);
    reopened.restore_session(&saved);
    for browser in [&state.browser, &reopened.browser] {
        let depths: Vec<_> = browser
            .tabs()
            .iter()
            .map(|tab| {
                tab.folder()
                    .map_or(0, |folder| browser.folder_depth(folder))
            })
            .collect();
        assert_eq!(
            depths,
            [1, 2, 1, 1, crate::browser::folders::MAX_FOLDER_DEPTH]
        );
        let folders = browser.section_folders(TabSection::Pinned);
        assert_eq!(folders.len(), 3 + crate::browser::folders::MAX_FOLDER_DEPTH);
        let first = browser.folder(folders[0].0).unwrap();
        assert!(first.collapsed);
        assert_eq!(first.color, Some(FolderColor::Teal));
        let tab = &browser.tabs()[0];
        assert_eq!(tab.url, "https://a.test/later");
        assert_eq!(tab.pinned_page().unwrap().url, "https://a.test/");
        assert_eq!(tab.label(), "Mine");
    }
}

#[test]
fn a_pin_comes_over_even_when_its_page_is_open_in_an_ordinary_tab() {
    let mut state = AppState::new_in(&crate::profiles::ProfileShared::detached(), None);
    let tab = |kind| OpenTab::new("https://site.test/", "Page", kind, "").unwrap();
    assert_eq!(
        state.restore_imported_tabs(vec![tab(TabKind::Regular)]),
        (1, 0)
    );
    let pin = vec![tab(TabKind::Pinned)];
    assert_eq!(state.restore_imported_tabs(pin.clone()), (1, 0));
    assert_eq!(state.restore_imported_tabs(pin), (0, 1));
}

#[test]
fn a_tab_only_import_on_first_run_keeps_the_page_blank_until_selection() {
    let mut state = AppState::new_in(&crate::profiles::ProfileShared::detached(), None);
    let tab = OpenTab::new("https://site.test/", "Page", TabKind::Regular, "").unwrap();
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

#[test]
fn an_ordinary_tab_leaves_a_pin_for_the_pin_it_came_from() {
    let mut state = AppState::new_in(&crate::profiles::ProfileShared::detached(), None);
    let tab = |kind| OpenTab::new("https://site.test/", "", kind, "").unwrap();
    let pin = vec![tab(TabKind::Pinned)];
    assert_eq!(state.restore_imported_tabs(pin), (1, 0));
    let both = vec![tab(TabKind::Regular), tab(TabKind::Pinned)];
    assert_eq!(state.restore_imported_tabs(both), (0, 2));
}

#[test]
fn a_page_open_in_another_profile_still_comes_over_into_the_one_importing() {
    let mut state = AppState::new_in(&crate::profiles::ProfileShared::detached(), None);
    let work = crate::profiles::other_profile_id();
    state.browser.add_profile(work, None);
    let space = state.browser.active_space();
    for (kind, section, url) in [
        (TabKind::Regular, TabSection::Regular, "https://site.test/"),
        (TabKind::Pinned, TabSection::Pinned, "https://pin.test/"),
    ] {
        state
            .browser
            .restore_tab_into(url, "Work's", true, section, space, work)
            .unwrap();
        let tabs = vec![OpenTab::new(url, "Page", kind, "").unwrap()];
        assert_eq!(state.restore_imported_tabs(tabs.clone()), (1, 0));
        assert_eq!(state.restore_imported_tabs(tabs), (0, 1));
        for owner in [ProfileId::DEFAULT, work] {
            let copies = state.browser.space_tabs();
            let copies = copies.filter(|tab| tab.url == url && tab.profile() == owner);
            assert_eq!(copies.count(), 1);
        }
    }
}

#[test]
fn each_browser_lists_every_kind_of_item_it_can_and_cannot_hand_over() {
    for source in Source::ALL {
        let report = Report {
            source: Some((source, ImportOptions::ALL.for_source(source))),
            bookmarks: Tally::of(1200, 0),
            ..Default::default()
        };
        let status = report.status(source.label(), false);
        let rows = status.rows.iter().map(|row| (row.name, &*row.outcome));
        let history = match source {
            Source::Ardia => "Can’t be imported from Ardia",
            _ => "None found",
        };
        assert_eq!(
            rows.collect::<Vec<_>>(),
            [
                ("Bookmarks", "1,200 added"),
                ("Open tabs", "None found"),
                ("Recent history", history),
            ]
        );
    }
}

#[test]
fn a_result_never_counts_what_was_skipped_unread_or_switched_off_as_imported() {
    let outcomes = |report: Report| {
        let rows = report.status("Chrome", false).rows;
        rows.into_iter().map(|row| row.outcome).collect::<Vec<_>>()
    };
    let missing = |added, skipped| Tally {
        incomplete: true,
        ..Tally::of(added, skipped)
    };
    let report = Report {
        source: Some((
            Source::Chrome,
            ImportOptions {
                history: false,
                ..ImportOptions::ALL
            },
        )),
        bookmarks: missing(3, 2),
        tabs: missing(0, 0),
        ..Default::default()
    };
    assert_eq!(
        outcomes(report),
        [
            "3 added · 2 already in Elaris · some missing",
            "Couldn’t import",
            "Not selected"
        ]
    );

    // A browser with a profile that wouldn't open may still hold more of everything.
    let mut report = Report {
        source: Some((Source::Chrome, ImportOptions::ALL)),
        tabs: Tally::of(4, 0),
        ..Default::default()
    };
    report.missing_profiles();
    assert_eq!(
        outcomes(report),
        [
            "Couldn’t import",
            "4 added · some missing",
            "Couldn’t import"
        ]
    );
}

#[test]
fn a_repeat_import_groups_the_digits_of_what_was_already_there() {
    let report = Report {
        history: Tally::of(0, 12408),
        ..Default::default()
    };
    let status = report.status("Chrome", false);
    assert_eq!(
        status.message,
        "Nothing new from Chrome · 12,408 already in Elaris"
    );
}

#[test]
fn a_picked_file_lists_only_what_it_held_and_an_empty_result_lists_nothing() {
    let report = Report {
        tabs: Tally::of(2, 0),
        ..Default::default()
    };
    let status = report.status("Dia", true);
    assert!(status.source.is_none());
    assert_eq!(status.rows.len(), 1);
    assert_eq!(status.rows[0].name, "Open tabs");

    let report = Report {
        source: Some((Source::Chrome, ImportOptions::ALL)),
        ..Default::default()
    };
    let status = report.status("Chrome", false);
    assert!(status.failed && status.rows.is_empty());
}

#[test]
fn keeping_dia_tabs_out_is_a_choice_rather_than_a_failure() {
    let mut data = Loaded {
        try_dia: true,
        ..Default::default()
    };
    data.report.source = Some((Source::Dia, ImportOptions::ALL));
    data.report.bookmarks.added = 1;
    data.skip_dia_tabs();
    let status = data.report.status("Dia", false);
    assert!(status.dia_export && !status.partial && !data.try_dia);
    assert_eq!(status.rows[1].outcome, "Not selected");
}
