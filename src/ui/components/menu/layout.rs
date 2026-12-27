// SPDX-License-Identifier: GPL-3.0-only

//! The registered browser layout presets shared by the sidebar menus.

use elaris_core::settings::{BookmarksBar, LAYOUT_PRESETS};
use elaris_ui::Tx;

use crate::app::AppState;

use super::{Menu, MenuItem};

pub(crate) fn layout_presets(state: &AppState, menu: Menu, close: fn(&mut AppState)) -> Menu {
    let items = LAYOUT_PRESETS
        .iter()
        .map(|preset| {
            let id = preset.id;
            MenuItem::new(preset.label)
                .checked(state.layout_preset() == Some(id))
                .on_select_tx(move |state: &mut AppState, tx: &mut Tx| {
                    state.open_menu_submenu = None;
                    close(state);
                    state.set_layout_preset(id);
                    // Apply the new viewport once, without intermediate page sizes.
                    tx.instant();
                })
        })
        .collect::<Vec<_>>();
    let menu = menu.submenu("Browser Layout", items);
    if !state.horizontal_tabs() {
        return menu;
    }
    let toggle = state.toggled_bookmarks_bar();
    menu.submenu(
        "Show Bookmarks Bar",
        BookmarksBar::ALL.map(|mode| {
            let item = MenuItem::new(mode.label())
                .checked(state.settings.bookmarks_bar == mode)
                .on_select(move |state: &mut AppState| {
                    state.open_menu_submenu = None;
                    close(state);
                    state.set_bookmarks_bar(mode);
                });
            if mode == toggle {
                item.shortcut_of(crate::shortcuts::Shortcut::ToggleBookmarksBar)
            } else {
                item
            }
        }),
    )
}
