// SPDX-License-Identifier: GPL-3.0-only

use super::*;

#[test]
fn spaces_their_tabs_and_folders_survive_a_restart() {
    let mut state = AppState::new(Some("home.example"));
    let work = state
        .browser
        .create_space("Work", Some("blue".into()), None)
        .unwrap();
    state.browser.focus_space(work);
    let a = state.browser.open_tab("a.example").unwrap();
    let b = state.browser.open_tab("b.example").unwrap();
    state.browser.create_folder(&[a, b], "Pair").unwrap();
    let session = state.session_snapshot();
    let bytes = elaris_session::encode(&[session], true).unwrap();
    let session = elaris_session::decode(&bytes).unwrap().unwrap().remove(0);

    let mut restored = AppState::new(None);
    restored.restore_session(&session);
    let browser = &restored.browser;
    assert_eq!(browser.spaces().len(), 2);
    assert_eq!(browser.active_space(), work);
    assert_eq!(browser.shown_tabs().len(), 2);
    assert_eq!(browser.folders().len(), 1);
    assert_eq!(browser.tabs().len(), 3);
    let mut restored = restored;
    restored
        .browser
        .focus_space(restored.browser.spaces().first());
    assert_eq!(restored.browser.shown_tabs().len(), 1);
    assert!(
        restored.browser.shown_tabs()[0]
            .url
            .contains("home.example")
    );
}

#[test]
fn a_session_without_spaces_restores_into_the_first() {
    let state = AppState::new(Some("home.example"));
    let session = state.session_snapshot();
    assert!(session.spaces.is_empty());
    let mut restored = AppState::new(None);
    restored.restore_session(&session);
    assert_eq!(restored.browser.spaces().len(), 1);
    assert_eq!(restored.browser.shown_tabs().len(), 1);
}

#[test]
fn a_spaces_search_engine_survives_a_restart() {
    let mut state = AppState::new(Some("home.example"));
    let id = state.browser.create_space("Reading", None, None).unwrap();
    state
        .browser
        .set_space_search_engine(id, Some("brave".into()));
    let session = state.session_snapshot();

    let mut restored = AppState::new(None);
    restored.restore_session(&session);
    let space = restored.browser.spaces().get(id).unwrap();
    assert_eq!(space.search_engine.as_deref(), Some("brave"));
}
