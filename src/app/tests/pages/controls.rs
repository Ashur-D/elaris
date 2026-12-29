// SPDX-License-Identifier: GPL-3.0-only

use super::super::settings_shots::fixture;
use super::*;
use crate::app::ExtensionFilter;
use crate::ui::{DOWNLOADS_SEARCH, EXTENSIONS_SEARCH, TASK_MANAGER_SEARCH};
use elaris_ui::{Env, Runtime};

fn click(ui: &mut Runtime<AppState>, [x, y, w, h]: [f32; 4]) {
    let (x, y) = (x + w / 2.0, y + h / 2.0);
    ui.pointer_down(x, y);
    ui.pointer_up(x, y);
    settle(ui);
}

#[test]
fn an_empty_download_search_keeps_the_field_in_place_and_clears_the_route() {
    let mut ui = shown(fixture("page-downloads-filtered"));
    let top = ui.presented(DOWNLOADS_SEARCH).unwrap().0[1];
    ui.update(|state, tx| {
        state.downloads_page.input.replace_text("no-such-file");
        state.downloads_filter_changed(tx);
    });
    settle(&mut ui);
    assert_eq!(ui.presented(DOWNLOADS_SEARCH).unwrap().0[1], top);
    press_by_keyboard(&mut ui, "downloads-empty-clear");
    assert_eq!(address(&ui.state), "elaris://downloads");
    assert_eq!(focused_key(&ui).as_deref(), Some(DOWNLOADS_SEARCH));
    assert_eq!(ui.presented(DOWNLOADS_SEARCH).unwrap().0[1], top);
}

#[test]
fn clearing_a_list_in_the_right_pane_keeps_keyboard_input_there() {
    for (page, field, button) in [
        (
            "page-downloads-filtered",
            DOWNLOADS_SEARCH,
            "downloads-search-clear",
        ),
        (
            "page-processes",
            TASK_MANAGER_SEARCH,
            "task-manager-empty-clear",
        ),
        (
            "page-extensions-list",
            EXTENSIONS_SEARCH,
            "extensions-reset",
        ),
    ] {
        let mut state = fixture(page);
        let left = state.browser.active_tab().unwrap().id();
        let right = state.browser.duplicate_tab(left).unwrap();
        state.place_split_tab(right, 1);
        state.activate(left);
        if field == TASK_MANAGER_SEARCH {
            state.task_manager.input.replace_text("zzzz");
        } else if field == EXTENSIONS_SEARCH {
            state.extensions_page.search.replace_text("zzzz");
            state.extensions_page.filter = ExtensionFilter::Pinned;
        }
        let mut ui = Runtime::new(state, crate::ui::view, (1600.0, 900.0), Env::default());
        settle(&mut ui);
        let edge = ui.presented("right-page-viewport").unwrap().0[0];
        let rect = ui
            .elements()
            .into_iter()
            .find(|e| e.key.as_deref() == Some(button) && e.rect[0] >= edge)
            .unwrap_or_else(|| panic!("missing {button}"))
            .rect;
        click(&mut ui, rect);
        let focused = ui.elements().into_iter().find(|e| e.focused).unwrap();
        assert_eq!(focused.key.as_deref(), Some(field), "{button}");
        assert!(focused.rect[0] >= edge, "{button}");
        match field {
            DOWNLOADS_SEARCH => {
                assert_eq!(
                    ui.state.browser.tab(right).unwrap().url,
                    "elaris://downloads"
                );
                assert_eq!(
                    ui.state.browser.tab(left).unwrap().url,
                    "elaris://downloads?q=report"
                );
                assert!(ui.presented(button).unwrap().0[0] < edge);
                ui.paste("invoice");
                settle(&mut ui);
                assert_eq!(
                    ui.state.browser.tab(right).unwrap().url,
                    "elaris://downloads?q=invoice"
                );
            }
            EXTENSIONS_SEARCH => {
                assert_eq!(ui.state.extensions_page.filter, ExtensionFilter::All);
                assert!(ui.state.extensions_page.search.text.is_empty());
            }
            _ => assert!(ui.state.task_manager.input.text.is_empty()),
        }
    }
}

#[test]
fn an_unknown_page_lets_you_correct_the_full_address() {
    let url = format!("elaris://missing/{}", "a".repeat(180));
    let mut ui = shown(AppState::new(Some(&url)));
    let message = ui
        .elements()
        .into_iter()
        .find(|e| {
            e.text
                .as_deref()
                .is_some_and(|text| text.contains(&url) && text != url)
        })
        .unwrap();
    assert!(!message.text_cut);
    assert!(message.text_size.unwrap()[0] <= message.rect[2] + 0.5);
    press_by_keyboard(&mut ui, "internal-edit-address");
    assert!(ui.state.omnibox.open);
    assert_eq!(ui.state.omnibox.input.text, url);
    assert_eq!(address(&ui.state), url);

    let mut mini = AppState::new(Some(&url));
    mini.mini = true;
    assert!(shown(mini).presented("internal-edit-address").is_none());
}

#[test]
fn editing_an_unknown_address_uses_its_own_pane() {
    let mut state = AppState::new(Some("elaris://about"));
    let left = state.browser.active_tab().unwrap().id();
    let right = state.browser.open_tab("elaris://not-a-page").unwrap();
    state.activate(left);
    state.place_split_tab(right, 1);
    state.activate(left);
    let mut ui = Runtime::new(state, crate::ui::view, (1280.0, 860.0), Env::default());
    settle(&mut ui);
    let edit = ui.presented("internal-edit-address").unwrap().0;
    click(&mut ui, edit);
    assert_eq!(ui.state.omnibox.input.text, "elaris://not-a-page");
    assert_eq!(ui.state.browser.active_tab().unwrap().id(), right);
}

#[test]
fn a_short_clear_data_dialog_keeps_the_last_switch_reachable() {
    let mut ui = shown(fixture("clear-data"));
    let last = "page-switch-0-clear-data-download_history";
    ui.update(|_, tx| tx.scroll_to_instant("clear-data-options", 0.0, 1.0e6));
    settle(&mut ui);
    let [_, top, _, height] = ui.presented("clear-data-options").unwrap().0;
    let rect = ui.presented(last).unwrap().0;
    assert!(rect[1] >= top && rect[1] + rect[3] <= top + height);
    assert!(!ui.state.clear_data.unwrap().engine.download_history);
    click(&mut ui, rect);
    assert!(ui.state.clear_data.unwrap().engine.download_history);
}
