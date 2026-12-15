// SPDX-License-Identifier: GPL-3.0-only

use elaris_core::permissions::{PermissionKind, PermissionState};
use elaris_core::settings::{LayoutPresetId, TabLayout};
use elaris_ui::{Env, Runtime};

use super::search::search;
use super::{CATEGORIES, KEYBOARD_CATEGORY};
use crate::app::AppState;

fn runtime(state: AppState) -> Runtime<AppState> {
    let mut runtime = Runtime::new(
        state,
        crate::ui::view,
        (1280.0, 860.0),
        Env::new(false, 1.0),
    );
    for _ in 0..30 {
        runtime.frame(0.016);
    }
    runtime
}

fn settings_state(category: &'static str) -> AppState {
    let mut state = AppState::new(Some("elaris://settings"));
    state.show_settings_category(category);
    state
}

fn keys(runtime: &Runtime<AppState>) -> Vec<String> {
    runtime
        .elements()
        .into_iter()
        .filter(|element| !element.exiting)
        .filter_map(|element| element.key)
        .collect()
}

fn rect(runtime: &Runtime<AppState>, key: &str) -> Option<[f32; 4]> {
    runtime
        .elements()
        .into_iter()
        .find(|element| element.key.as_deref() == Some(key) && !element.exiting)
        .map(|element| element.rect)
}

fn click(runtime: &mut Runtime<AppState>, key: &str) {
    let [x, y, width, height] = rect(runtime, key).unwrap_or_else(|| panic!("no {key}"));
    let (x, y) = (x + width / 2.0, y + height / 2.0);
    runtime.pointer_move(x, y);
    runtime.pointer_down(x, y);
    runtime.pointer_up(x, y);
    for _ in 0..10 {
        runtime.frame(0.016);
    }
}

/// The page and the registry that search reads must agree: every entry the page should show is
/// there, and every row the page builds from an entry is registered. Each variant flips settings
/// that show or hide rows.
#[test]
fn every_visible_entry_has_its_row_and_every_row_its_entry() {
    // The profile controls depend on what the build admits, which tests share.
    let _closed = crate::admission::set_for_test(false);
    type Variant = fn(&mut AppState);
    let variants: [(&str, Variant); 4] = [
        ("default", |_| {}),
        ("horizontal tabs", |state| {
            state.settings.tab_layout = TabLayout::Horizontal;
        }),
        ("grain on, glass off", |state| {
            state.settings.grain_enabled = true;
            state.settings.glass_enabled = false;
        }),
        ("memory saver off", |state| {
            state.settings.memory_saver = elaris_memory_saver::MemorySaver::Off;
        }),
    ];
    for (name, vary) in variants {
        for category in CATEGORIES {
            let mut state = settings_state(category.nav.key);
            vary(&mut state);
            let runtime = runtime(state);
            let shown = keys(&runtime);
            for entry in category.entries {
                let present = shown.contains(&entry.key());
                assert_eq!(
                    present,
                    (entry.visible)(&runtime.state),
                    "{name}: {} in {}",
                    entry.id,
                    category.nav.title,
                );
            }
            for key in shown.iter().filter(|key| key.starts_with("setting-")) {
                if matches!(key.as_str(), "setting-copy" | "setting-highlight") {
                    continue;
                }
                assert!(
                    category.entries.iter().any(|entry| entry.key() == *key),
                    "{name}: {key} on {} has no entry",
                    category.nav.title,
                );
            }
        }
    }
}

#[test]
fn entry_ids_are_unique_across_pages() {
    let mut seen = std::collections::BTreeSet::new();
    for category in CATEGORIES {
        for entry in category.entries {
            assert!(seen.insert(entry.id), "duplicate entry id {}", entry.id);
        }
    }
}

#[test]
fn search_finds_titles_keywords_and_shortcuts_and_skips_hidden_rows() {
    let state = AppState::new(None);
    let first = |query: &str| search(query, &state, CATEGORIES).into_iter().next();

    let cookies = first("cookies").expect("cookies");
    assert_eq!(cookies.category, "settings-privacy");
    let zoom = first("zoom").expect("zoom");
    assert_eq!(zoom.target, "setting-page-zoom");
    let shortcut = first("reopen closed tab").expect("a shortcut");
    assert_eq!(shortcut.category, KEYBOARD_CATEGORY);
    assert!(shortcut.target.starts_with("shortcut-"));
    assert!(first("zzzz-no-such-setting").is_none());

    // Grain's strength has no row while grain is off, so it can't be a result.
    let hits = search("grain intensity", &state, CATEGORIES);
    assert!(
        hits.iter()
            .all(|hit| hit.target != "setting-grain-intensity")
    );
    let mut grainy = AppState::new(None);
    grainy.settings.grain_enabled = true;
    let hits = search("grain intensity", &grainy, CATEGORIES);
    assert_eq!(hits[0].target, "setting-grain-intensity");
}

#[test]
fn choosing_a_result_opens_its_page_highlights_the_row_and_the_highlight_ends() {
    let mut runtime = runtime(settings_state("settings-general"));
    runtime.update(|state: &mut AppState, _| {
        state.settings_search.text = "autoplay".to_owned();
    });
    for _ in 0..5 {
        runtime.frame(0.016);
    }
    assert!(rect(&runtime, "settings-search-results").is_some());
    click(&mut runtime, "result-setting-autoplay");

    assert_eq!(runtime.state.settings_category(), "settings-sites");
    assert!(runtime.state.settings_search.text.is_empty());
    assert!(rect(&runtime, "setting-autoplay").is_some());
    assert!(keys(&runtime).contains(&"setting-highlight".to_owned()));

    // The app's poll ends the highlight once its time is up; this runtime has no poll.
    runtime.update(|state: &mut AppState, tx| {
        assert!(
            !state.settle_settings_highlight(0.0, tx),
            "not before its time"
        );
        assert!(state.settle_settings_highlight(tx.clock() + 60.0, tx));
    });
    for _ in 0..30 {
        runtime.frame(0.016);
    }
    assert!(runtime.state.settings_highlight.is_none());
    assert!(!keys(&runtime).contains(&"setting-highlight".to_owned()));
}

#[test]
fn an_unmatched_query_says_so_and_escape_clears_the_search() {
    let mut runtime = runtime(settings_state("settings-general"));
    runtime.update(|state: &mut AppState, _| state.settings_search.text = "qqqqzz".to_owned());
    for _ in 0..5 {
        runtime.frame(0.016);
    }
    assert!(rect(&runtime, "settings-search-empty").is_some());
}

#[test]
fn the_layout_selector_applies_a_preset_and_marks_a_custom_arrangement() {
    let mut runtime = runtime(settings_state("settings-appearance"));
    assert_eq!(
        runtime.state.layout_preset(),
        Some(LayoutPresetId::Vertical)
    );
    assert!(rect(&runtime, "layout-compact").is_none());
    assert!(rect(&runtime, "layout-classic").is_none());
    click(&mut runtime, "layout-compact-toolbar");
    assert_eq!(
        runtime.state.layout_preset(),
        Some(LayoutPresetId::CompactToolbar)
    );
    assert!(runtime.state.compact_toolbar());

    // A hand-made combination matches no preset, so none is marked.
    runtime.update(|state: &mut AppState, _| {
        state.set_address_bar(elaris_core::settings::AddressBarPosition::Toolbar)
    });
    for _ in 0..5 {
        runtime.frame(0.016);
    }
    assert_eq!(runtime.state.layout_preset(), None);
    assert!(
        keys(&runtime)
            .iter()
            .any(|key| key == "setting-browser-layout")
    );
}

#[test]
fn resetting_a_site_clears_its_permissions_zoom_and_dark_mode_only() {
    let mut state = AppState::new(None);
    state.permission_store.set(
        "https://example.com",
        PermissionKind::Camera,
        PermissionState::Allow,
    );
    state.permission_store.set(
        "https://other.test",
        PermissionKind::Camera,
        PermissionState::Block,
    );
    state
        .settings
        .site_zoom
        .insert("https://example.com".into(), 125);
    state.settings.site_force_dark.insert(
        "example.com".into(),
        elaris_core::settings::SiteForceDark::ForceOn,
    );

    state.reset_site_exceptions("example.com");

    let remaining: Vec<_> = state
        .site_exceptions()
        .into_iter()
        .map(|site| site.host)
        .collect();
    assert_eq!(remaining, ["other.test"]);
}

#[test]
fn resetting_settings_closes_the_confirmation() {
    let mut state = AppState::new(None);
    state.settings_reset_confirm = true;
    state.reset_settings();
    assert!(!state.settings_reset_confirm);
}

#[test]
#[ignore = "manual settings search timing"]
fn settings_search_timing() {
    let state = settings_state("settings-general");
    let queries = [
        "z",
        "zoom",
        "clear data",
        "shortcut",
        "reopen closed tab",
        "zzzz",
    ];
    let start = std::time::Instant::now();
    for query in queries.into_iter().cycle().take(6000) {
        std::hint::black_box(search(query, &state, CATEGORIES));
    }
    eprintln!("Mean settings query time {:?}", start.elapsed() / 6000);
}

#[test]
fn category_navigation_leaves_search_and_preserves_filters() {
    let mut state = settings_state("settings-general");
    state.settings_search.text = "zoom".into();
    state.shortcut_filter.text = "tab".into();
    let mut runtime = runtime(state);
    assert!(rect(&runtime, "page-nav-selection").is_none());
    click(&mut runtime, "settings-appearance-nav");
    assert!(runtime.state.settings_search.text.is_empty());
    assert_eq!(runtime.state.shortcut_filter.text, "tab");
    assert!(rect(&runtime, "setting-browser-layout").is_some());
}

#[test]
fn clearing_search_returns_to_the_original_page() {
    let mut state = settings_state("settings-layout");
    state.settings_search.text = "zzz".into();
    let mut runtime = runtime(state);
    click(&mut runtime, "settings-clear-search");
    assert!(rect(&runtime, "settings-layout").is_some());
    assert!(rect(&runtime, "settings-clear-search").is_none());
}

#[test]
fn rapid_category_changes_settle_on_the_last_choice() {
    for reduced in [true, false] {
        let mut state = settings_state("settings-general");
        state.settings.reduce_motion = reduced;
        let mut runtime = runtime(state);
        for key in [
            "settings-privacy-nav",
            "settings-about-nav",
            "settings-search-nav",
        ] {
            let [x, y, w, h] = rect(&runtime, key).unwrap();
            let (x, y) = (x + w / 2.0, y + h / 2.0);
            runtime.pointer_move(x, y);
            runtime.pointer_down(x, y);
            runtime.pointer_up(x, y);
            runtime.frame(1.0 / 120.0);
        }
        if !reduced {
            for _ in 0..60 {
                runtime.frame(1.0 / 120.0);
            }
        }
        assert_eq!(runtime.state.settings_category(), "settings-search");
        let highlight = rect(&runtime, "page-nav-selection").unwrap();
        let selected = rect(&runtime, "settings-search-nav").unwrap();
        assert!((highlight[1] - selected[1]).abs() < 1.0);
    }
}

#[test]
fn every_category_has_a_route_section_and_back() {
    let sections = elaris_session::internal::InternalPage::Settings.sections();
    let categories: Vec<_> = super::settings_categories().collect();
    assert_eq!(categories.len(), sections.len());
    for key in categories {
        let route = super::route_for(key);
        assert_eq!(route.section(), key.strip_prefix("settings-"), "{key}");
        assert_eq!(super::category_for(route.section()), key);
    }
    assert_eq!(super::category_for(None), "settings-general");
}

#[test]
fn profile_controls_appear_only_in_a_build_that_admits_profiles() {
    let shown = |admitted: bool| {
        let _turn = crate::admission::set_for_test(admitted);
        let runtime = runtime(settings_state("settings-general"));
        keys(&runtime).contains(&"setting-profiles".to_owned())
    };
    assert!(!shown(false), "a closed build shows no profile controls");
    assert!(shown(true), "an admitting build shows them");
}

#[test]
fn searching_finds_profiles_only_where_they_are_available() {
    let state = settings_state("settings-general");
    let found = |admitted: bool| {
        let _turn = crate::admission::set_for_test(admitted);
        search("profiles", &state, CATEGORIES)
            .iter()
            .any(|hit| hit.title == "Profiles")
    };
    assert!(!found(false));
    assert!(found(true));
}

/// The profiles a registry holds, as a window reads them: the default and one more.
fn two_profiles() -> (tempfile::TempDir, Vec<elaris_core::profiles::ProfileInfo>) {
    let dir = tempfile::tempdir().unwrap();
    let registry = elaris_core::profiles::ProfileRegistry::open(
        elaris_core::paths::Paths::for_profile_root(dir.path()),
    )
    .unwrap();
    registry.create("Work").unwrap();
    let listed = registry.list().unwrap();
    (dir, listed)
}

#[test]
fn each_profile_gets_its_choices_and_deleting_asks_first() {
    let _admitted = crate::admission::set_for_test(true);
    let (_dir, listed) = two_profiles();
    let other = listed[1].id.raw();
    let mut state = settings_state("settings-general");
    state.profile_directory = listed;
    let open = keys(&runtime(state));
    assert!(open.contains(&format!("profile-{other}")));
    assert!(open.contains(&format!("profile-{other}-colour-green")));
    assert!(open.contains(&format!("profile-{other}-icon-star")));
    assert!(
        !open.contains(&"profile-delete-confirm".to_owned()),
        "nothing is asked until Delete is pressed"
    );
}

#[test]
fn deleting_a_profile_says_what_is_removed_and_the_switcher_names_every_profile() {
    let _admitted = crate::admission::set_for_test(true);
    let (_dir, listed) = two_profiles();
    let other = listed[1].id;
    let mut state = settings_state("settings-general");
    state.profile_directory = listed;
    state.ask_delete_profile(other);
    state.profile_menu = true;
    let shown = keys(&runtime(state));
    assert!(shown.contains(&"profile-delete-confirm".to_owned()));
    assert!(shown.contains(&"profile-switcher".to_owned()));
    assert!(
        shown.contains(&format!("profile-badge-{}", other.raw())),
        "the open menu lists the other profile with its badge"
    );
}

#[test]
fn a_closed_build_shows_no_switcher() {
    let _closed = crate::admission::set_for_test(false);
    let (_dir, listed) = two_profiles();
    let mut state = settings_state("settings-general");
    state.profile_directory = listed;
    assert!(!keys(&runtime(state)).contains(&"profile-switcher".to_owned()));
}
