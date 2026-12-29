// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use crate::omnibox;
use elaris_core::settings::{BookmarksBar, TabLayout};
use elaris_ui::{Key, KeyEvent, Mods, Runtime};

fn focused(runtime: &mut Runtime<AppState>) -> Option<String> {
    let mut key = None;
    runtime.update(|_, tx| key = tx.focused().map(str::to_owned));
    key
}

fn settle_frames(runtime: &mut Runtime<AppState>) {
    for _ in 0..30 {
        runtime.frame(0.016);
    }
}

fn horizontal_state(url: &str) -> AppState {
    let mut state = AppState::new(Some(url));
    state.set_tab_layout(TabLayout::Horizontal);
    state.settings.bookmarks_bar = BookmarksBar::Hidden;
    state.set_compact_tabs(false);
    state
}

#[test]
fn horizontal_omnibox_click_inside_address_bar_stays_open() {
    let mut runtime = Runtime::new(
        horizontal_state("https://example.com/article"),
        crate::ui::view,
        (960.0, 540.0),
        elaris_ui::Env::new(true, 2.0),
    );
    runtime.poll = Some(crate::app::poll);
    runtime.frame(0.0);
    runtime.update(|state, tx| {
        state.open_omnibox(omnibox::Mode::Current);
        tx.focus("omnibox-input", false);
    });
    runtime.frame(0.0);
    assert!(runtime.state.omnibox.open);
    let ([x, y, w, h], _) = runtime.presented("toolbar-address-bar").unwrap();
    let (cx, cy) = (x + w * 0.5, y + h * 0.5);
    runtime.pointer_move(cx, cy);
    runtime.pointer_down(cx, cy);
    runtime.pointer_up(cx, cy);
    runtime.frame(0.016);
    assert!(
        runtime.state.omnibox.open,
        "clicking inside the row-2 horizontal address bar dismissed the omnibox (bar y={y}..{})",
        y + h
    );
}

#[test]
fn switching_to_new_tab_in_horizontal_mode_focuses_omnibox_input() {
    let mut runtime = Runtime::new(
        horizontal_state("https://one.example"),
        crate::ui::view,
        (960.0, 540.0),
        elaris_ui::Env::new(true, 2.0),
    );
    runtime.poll = Some(crate::app::poll);
    runtime.frame(0.0);
    let page = runtime.state.browser.active_tab().unwrap().id();
    runtime.update(crate::app::new_tab);
    let blank = runtime.state.browser.active_tab().unwrap().id();
    settle_frames(&mut runtime);
    let ([px, py, pw, ph], _) = runtime
        .presented(&crate::ui::horizontal_tabs::key(page))
        .unwrap();
    runtime.pointer_move(px + pw / 2.0, py + ph / 2.0);
    runtime.pointer_down(px + pw / 2.0, py + ph / 2.0);
    runtime.pointer_up(px + pw / 2.0, py + ph / 2.0);
    settle_frames(&mut runtime);
    assert!(!runtime.state.omnibox.open);
    assert_eq!(focused(&mut runtime).as_deref(), Some(crate::ui::VIEWPORT));

    let ([bx, by, bw, bh], _) = runtime
        .presented(&crate::ui::horizontal_tabs::key(blank))
        .unwrap();
    runtime.pointer_move(bx + bw / 2.0, by + bh / 2.0);
    runtime.pointer_down(bx + bw / 2.0, by + bh / 2.0);
    runtime.pointer_up(bx + bw / 2.0, by + bh / 2.0);
    settle_frames(&mut runtime);
    assert!(runtime.state.omnibox.open);
    for (idx, ch) in ["e", "l", "a", "r", "i", "s"].into_iter().enumerate() {
        runtime.key(KeyEvent {
            key: Key::Text(ch.into()),
            mods: Mods::default(),
        });
        runtime.frame(0.016 * (idx as f64 + 2.0));
    }
    assert_eq!(
        focused(&mut runtime).as_deref(),
        Some("omnibox-input"),
        "switching to a New Tab should focus omnibox-input"
    );
    assert_eq!(runtime.state.omnibox.input.text, "elaris");
}

#[test]
fn tab_switcher_commit_closes_shortcuts_modal() {
    let mut state = AppState::new(Some("https://one.example"));
    state.browser.open_tab("https://two.example").unwrap();
    let mut runtime = Runtime::new(
        state,
        crate::ui::view,
        (960.0, 540.0),
        elaris_ui::Env::new(true, 2.0),
    );
    runtime.poll = Some(crate::app::poll);
    runtime.frame(0.0);
    runtime.update(|state, tx| {
        crate::ui::tab_switcher::cycle(state, false, true, tx);
        state.shortcut_cheatsheet_open = true;
    });
    runtime.frame(0.016);
    runtime.update(crate::ui::tab_switcher::commit);
    runtime.frame(0.032);
    assert!(
        !runtime.state.shortcut_cheatsheet_open,
        "committing Ctrl+Tab should close the Shortcuts modal"
    );
}

#[test]
fn open_find_closes_shortcuts_modal_and_focuses_find() {
    let mut runtime = Runtime::new(
        AppState::new(Some("elaris://about")),
        crate::ui::view,
        (960.0, 540.0),
        elaris_ui::Env::new(true, 2.0),
    );
    runtime.poll = Some(crate::app::poll);
    runtime.frame(0.0);
    runtime.update(crate::ui::toggle_shortcut_cheatsheet);
    settle_frames(&mut runtime);
    assert!(runtime.state.shortcut_cheatsheet_open);
    runtime.update(|state, tx| state.open_find(tx));
    settle_frames(&mut runtime);
    assert!(
        !runtime.state.shortcut_cheatsheet_open,
        "opening Find should close the Shortcuts modal"
    );
    assert!(runtime.state.find_open);

    let mut web = Runtime::new(
        AppState::new(Some("https://example.com")),
        crate::ui::view,
        (960.0, 540.0),
        elaris_ui::Env::new(true, 2.0),
    );
    web.poll = Some(crate::app::poll);
    web.frame(0.0);
    web.update(crate::ui::toggle_shortcut_cheatsheet);
    settle_frames(&mut web);
    web.update(|state, tx| state.open_find(tx));
    settle_frames(&mut web);
    assert!(!web.state.shortcut_cheatsheet_open);
    assert!(web.state.find_open);
    #[cfg(feature = "ladybird-bridge")]
    assert_eq!(focused(&mut web).as_deref(), Some(crate::ui::FIND_INPUT));
}

#[test]
fn find_dismisses_overlays_before_focusing_a_pages_own_search() {
    for (url, search) in [
        ("elaris://history", crate::ui::HISTORY_SEARCH),
        ("elaris://extensions", crate::ui::DISCOVER_SEARCH),
    ] {
        let mut state = AppState::new(Some(url));
        if state.active_extensions_tab().is_some() {
            state.extensions_page.list = Some(Vec::new());
            state.extensions_page.catalog.open = true;
        }
        let mut runtime = Runtime::new(state, crate::ui::view, (960.0, 540.0), Default::default());
        runtime.frame(0.0);
        for toggle in [
            crate::ui::toggle_shortcut_cheatsheet,
            crate::ui::toggle_downloads,
        ] {
            runtime.update(toggle);
            settle(&mut runtime);
            assert!(runtime.state.shortcut_cheatsheet_open || runtime.state.downloads_open);
            runtime.update(AppState::open_find);
            settle(&mut runtime);
            assert!(!runtime.state.shortcut_cheatsheet_open);
            assert!(!runtime.state.downloads_open);
            assert!(!runtime.state.find_open);
            assert_eq!(focused(&mut runtime).as_deref(), Some(search));
        }
    }
}

#[test]
fn empty_bookmarks_scope_enter_does_not_web_search() {
    let state = AppState::new(Some("https://example.com"));
    let initial = state.browser.tabs().len();
    let mut runtime = Runtime::new(
        state,
        crate::ui::view,
        (960.0, 540.0),
        elaris_ui::Env::new(true, 2.0),
    );
    runtime.poll = Some(crate::app::poll);
    runtime.frame(0.0);
    runtime.update(|state, tx| {
        state.open_bookmark_search();
        state.omnibox.input.replace_text("zzzz-no-bookmark-match");
        tx.focus("omnibox-input", false);
    });
    runtime.frame(0.016);
    assert!(runtime.state.suggestions().is_empty());
    runtime.key(KeyEvent {
        key: Key::Enter,
        mods: Mods::default(),
    });
    runtime.frame(0.032);
    assert_eq!(runtime.state.browser.tabs().len(), initial);
    assert_eq!(active_url(&runtime.state), "https://example.com");
}
