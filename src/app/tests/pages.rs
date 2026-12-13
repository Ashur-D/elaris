// SPDX-License-Identifier: GPL-3.0-only

//! Internal pages as tabs: deep links, session restore, and the filter a page keeps in its route.

use super::*;

fn address(state: &AppState) -> String {
    state.browser.active_tab().unwrap().url.clone()
}

#[test]
fn a_deep_link_survives_session_restore_with_its_section_and_filter() {
    let mut state = AppState::new(Some("elaris://settings/privacy"));
    state
        .browser
        .open_tab("elaris://downloads?q=report")
        .unwrap();
    assert_eq!(state.settings_category(), "settings-privacy");
    let saved = state.session_snapshot();

    let mut restored = AppState::new(None);
    restored.restore_session(&saved);
    let addresses: Vec<_> = restored
        .browser
        .tabs()
        .iter()
        .map(|tab| tab.url.as_str())
        .collect();
    assert!(addresses.contains(&"elaris://settings/privacy"));
    assert!(addresses.contains(&"elaris://downloads?q=report"));
    let settings = restored
        .browser
        .tabs()
        .iter()
        .find(|tab| tab.url == "elaris://settings/privacy")
        .map(crate::tab::Tab::id)
        .unwrap();
    restored.browser.activate_tab(settings);
    assert_eq!(restored.settings_category(), "settings-privacy");
}

#[test]
fn each_settings_tab_keeps_its_own_category() {
    let mut state = AppState::new(Some("elaris://settings/appearance"));
    let first = state.browser.active_tab().unwrap().id();
    let second = state.browser.open_tab("elaris://settings/about").unwrap();
    state.browser.activate_tab(second);
    assert_eq!(state.settings_category(), "settings-about");
    state.browser.activate_tab(first);
    assert_eq!(state.settings_category(), "settings-appearance");

    state.show_settings_category("settings-sites");
    assert_eq!(address(&state), "elaris://settings/sites");
    state.browser.go_back(first);
    assert_eq!(address(&state), "elaris://settings/appearance");
}

#[test]
fn the_downloads_filter_follows_the_route_both_ways() {
    let state = AppState::new(Some("elaris://downloads"));
    let tab = state.browser.active_tab().unwrap().id();
    let mut runtime = elaris_ui::Runtime::new(
        state,
        crate::ui::view,
        (900.0, 600.0),
        elaris_ui::Env::default(),
    );
    runtime.frame(0.0);
    runtime.update(|state, tx| {
        state
            .downloads_page
            .input
            .replace_text("annual report".to_owned());
        state.downloads_filter_changed(tx);
    });
    assert_eq!(
        address(&runtime.state),
        "elaris://downloads?q=annual%20report"
    );

    // Typing edits the page in place: Back leaves it rather than undoing keystrokes.
    assert!(!runtime.state.browser.active_tab().unwrap().can_go_back);

    // A route change from elsewhere, such as a deep link, reaches the field.
    let route =
        elaris_session::internal::InternalRoute::parse("elaris://downloads?q=photo").unwrap();
    runtime.state.browser.navigate_internal(tab, route).unwrap();
    runtime.state.sync_downloads_filter();
    assert_eq!(runtime.state.downloads_page.input.text, "photo");
    runtime.state.browser.go_back(tab);
    runtime.state.sync_downloads_filter();
    assert_eq!(runtime.state.downloads_page.input.text, "annual report");
}
