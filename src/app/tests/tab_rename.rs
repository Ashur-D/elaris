// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use crate::engine::TabUpdate;
use crate::tab::TabSection;
use elaris_session::internal::{InternalPage, InternalRoute};
use elaris_ui::TextEdit;

const PAGE: &str = "https://mail.example/";

fn renamed(state: &mut AppState, tab: TabId, name: &str) {
    state.start_tab_rename(tab, &mut Tx::default());
    state.tab_name_input = TextEdit::new(name.to_owned());
    state.commit_tab_rename();
}

fn titled(url: &str, title: &str) -> (AppState, TabId) {
    let mut state = AppState::new(Some(url));
    let tab = state.browser.active_tab().unwrap().id();
    state
        .browser
        .tab_mut(tab)
        .unwrap()
        .update(TabUpdate::Title(title.into()));
    (state, tab)
}

#[test]
fn the_name_field_starts_on_the_shown_name_and_names_the_tab() {
    let (mut state, tab) = titled(PAGE, "Inbox");
    state.start_tab_rename(tab, &mut Tx::default());
    let input = &state.tab_name_input;
    assert_eq!(input.text, "Inbox");
    assert_eq!((input.anchor, input.focus), (0, input.text.len()));

    let revision = state.browser.session_revision();
    state.tab_name_input = TextEdit::new(" Mail ".to_owned());
    state.commit_tab_rename();
    let found = state.browser.tab(tab).unwrap();
    assert_eq!((found.label(), found.title.as_str()), ("Mail", "Inbox"));
    assert_ne!(state.browser.session_revision(), revision);
    assert_eq!(state.renaming_tab, None);
}

#[test]
fn keeping_the_page_title_or_cancelling_names_nothing() {
    let (mut state, tab) = titled(PAGE, "Inbox");
    renamed(&mut state, tab, "Inbox");
    assert_eq!(state.browser.tab(tab).unwrap().custom_title(), None);

    state.start_tab_rename(tab, &mut Tx::default());
    state.tab_name_input = TextEdit::new("Mail".to_owned());
    state.cancel_tab_rename();
    state.commit_tab_rename();
    assert_eq!(state.browser.tab(tab).unwrap().custom_title(), None);
}

#[test]
fn a_blank_name_gives_back_the_live_page_title() {
    let (mut state, tab) = titled(PAGE, "Inbox");
    renamed(&mut state, tab, "Mail");
    state
        .browser
        .tab_mut(tab)
        .unwrap()
        .update(TabUpdate::Title("Inbox (2)".into()));
    assert_eq!(state.browser.tab(tab).unwrap().label(), "Mail");
    renamed(&mut state, tab, "   ");
    let found = state.browser.tab(tab).unwrap();
    assert_eq!((found.custom_title(), found.label()), (None, "Inbox (2)"));
}

#[test]
fn the_name_survives_navigation_internal_pages_and_a_pinned_reset() {
    let (mut state, tab) = titled(PAGE, "Inbox");
    state
        .browser
        .move_tab_to(tab, TabSection::Pinned, 0)
        .unwrap();
    renamed(&mut state, tab, "Mail");
    state
        .browser
        .navigate(tab, "https://mail.example/deep")
        .unwrap();
    state
        .browser
        .navigate_internal(tab, InternalRoute::Page(InternalPage::Settings))
        .unwrap();
    assert_eq!(state.browser.tab(tab).unwrap().label(), "Mail");
    state
        .browser
        .navigate(tab, "https://other.example/")
        .unwrap();
    state.browser.reset_to_pinned_page(tab, true).unwrap();
    let found = state.browser.tab(tab).unwrap();
    assert_eq!((found.url.as_str(), found.label()), (PAGE, "Mail"));
    state.browser.force_sleep_tab(tab);
    state
        .browser
        .move_tab_to(tab, TabSection::Favourite, 0)
        .unwrap();
    assert_eq!(state.browser.tab(tab).unwrap().label(), "Mail");
}

#[test]
fn the_name_comes_back_with_a_reopened_tab_and_a_copied_folder() {
    let (mut state, tab) = titled(PAGE, "Inbox");
    let other = state.browser.open_tab("https://other.example/").unwrap();
    renamed(&mut state, tab, "Mail");
    let folder = state.browser.create_folder(&[tab], "Work").unwrap();
    let (copy, _) = state.browser.duplicate_folder(folder).unwrap();
    let copied = state.browser.folder_tabs(copy).next().unwrap();
    assert_eq!(copied.custom_title(), Some("Mail"));

    state.activate(other);
    state.close(tab);
    let reopened = state.reopen_recently_closed(0).unwrap();
    let found = state.browser.tab(reopened).unwrap();
    assert_eq!((found.label(), found.title.as_str()), ("Mail", "Inbox"));
}

#[test]
fn the_session_keeps_the_name_apart_from_the_page_title() {
    let (mut state, tab) = titled(PAGE, "Inbox");
    let pinned = state.browser.open_tab("https://news.example/").unwrap();
    state
        .browser
        .move_tab_to(pinned, TabSection::Pinned, 0)
        .unwrap();
    renamed(&mut state, tab, "Mail");
    renamed(&mut state, pinned, "News");
    let saved = state.session_snapshot();
    let bytes = elaris_session::encode(std::slice::from_ref(&saved), true).unwrap();
    let decoded = elaris_session::decode(&bytes).unwrap().unwrap();

    let mut restored = AppState::new(None);
    restored.restore_session(&decoded[0]);
    let names: Vec<_> = restored
        .browser
        .tabs()
        .iter()
        .map(|tab| (tab.custom_title(), tab.title.as_str()))
        .collect();
    assert!(names.contains(&(Some("Mail"), "Inbox")), "{names:?}");
    assert!(
        names.iter().any(|(name, _)| *name == Some("News")),
        "{names:?}"
    );

    renamed(&mut state, tab, "");
    renamed(&mut state, pinned, "");
    let cleared = state.session_snapshot();
    let bytes = elaris_session::encode(&[cleared], true).unwrap();
    assert!(!String::from_utf8(bytes).unwrap().contains("custom_title"));
}
