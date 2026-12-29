// SPDX-License-Identifier: GPL-3.0-only

//! Tracks the menu row under the pointer or keyboard focus for animated icons.

use elaris_ui::{El, Tx};

use crate::app::AppState;

/// The row-key prefix for the open menu, or "" when none is open.
pub(crate) fn scope(state: &AppState) -> &'static str {
    if state.context_menu().is_some() {
        "sidebar-context-menu-item"
    } else if state.page_menu.open() {
        "page-context-menu-item"
    } else if state.bookmarks.sidebar_menu {
        "bookmarks-sidebar-menu-item"
    } else if !state.bookmarks.open_folders.is_empty() {
        // Each bar folder's menu is keyed by its folder.
        "bookmark-folder-"
    } else if state.bookmarks.row_menu.is_some() {
        "bookmarks-menu-"
    } else if state
        .bookmarks
        .editor
        .as_ref()
        .is_some_and(|editor| editor.folder_menu_open)
    {
        "bookmark-editor-folder-item"
    } else if state.translate_menu.is_some() {
        "translate-menu-item"
    } else {
        ""
    }
}

fn highlight(state: &mut AppState, row: Option<&str>) -> bool {
    if state.context_menu_highlight.as_deref() == row {
        return false;
    }
    state.context_menu_highlight = row.map(str::to_owned);
    true
}

pub(crate) fn poll(state: &mut AppState, tx: &mut Tx) -> bool {
    let scope = scope(state);
    let changed = if scope.is_empty() {
        state.context_menu_focus = None;
        highlight(state, None)
    } else {
        let focused = tx.focused().filter(|key| key.starts_with(scope));
        if focused == state.context_menu_focus.as_deref() {
            return false;
        }
        state.context_menu_focus = focused.map(str::to_owned);
        focused.is_some() && highlight(state, focused)
    };
    if changed {
        tx.animated();
    }
    changed
}

pub(super) fn hover_row(state: &mut AppState, key: &str, inside: bool, tx: &mut Tx) {
    let scope = scope(state);
    let current = state.context_menu_highlight.as_deref() == Some(key);
    if !scope.is_empty() && key.starts_with(scope) && inside != current {
        highlight(state, inside.then_some(key));
        tx.animated();
    } else {
        tx.live_only();
    }
}

pub(crate) fn track(panel: El) -> El {
    panel.on_hover_change(|state: &mut AppState, inside, tx| {
        if !inside && highlight(state, None) {
            tx.animated();
        } else {
            tx.live_only();
        }
    })
}
