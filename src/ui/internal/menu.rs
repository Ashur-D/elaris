// SPDX-License-Identifier: GPL-3.0-only

//! The context menu for native pages: navigation, the page's own actions, and shortcuts to the
//! other internal pages.

use crate::ui::components::menu::{MenuItem, context_menu as menu, native_menus};
use elaris_ui::{El, Icon, PointerPress, Tx, el};

use crate::app::{self, AppState};
use crate::shortcuts::Shortcut;
use crate::tab::TabId;
use crate::ui::icons;
use crate::ui::theme::Theme;
use elaris_session::internal::InternalPage;

use crate::ui::viewport::menu::{KEY, page_style, with_header};

/// Internal pages the menu links to, except the one it is on.
type Open = fn(&mut AppState, &mut Tx);

const SHORTCUTS: [(InternalPage, &str, Open, &Icon, Shortcut); 4] = [
    (
        InternalPage::Settings,
        "Settings",
        app::open_settings,
        &icons::SETTINGS,
        Shortcut::OpenSettings,
    ),
    (
        InternalPage::History,
        "History",
        app::open_history,
        &icons::HISTORY,
        Shortcut::OpenHistory,
    ),
    (
        InternalPage::Bookmarks,
        "Bookmarks",
        app::open_bookmarks,
        &icons::STAR,
        Shortcut::OpenBookmarks,
    ),
    (
        InternalPage::TaskManager,
        "Task Manager",
        app::open_task_manager,
        &icons::ACTIVITY,
        Shortcut::OpenTaskManager,
    ),
];

/// Builds the menu for the internal page in tab `id`, opened at `point`.
pub(crate) fn context_menu(
    state: &AppState,
    id: TabId,
    point: PointerPress,
    theme: &Theme,
    layer: &mut Vec<El>,
) {
    let Some(tab) = state.browser.active_tab().filter(|tab| tab.id() == id) else {
        return;
    };
    let Some(route) = &tab.internal else {
        return;
    };
    let current = route.page();
    let window_height = crate::ui::window::size(state)[1];
    let mut menu = with_header(
        state,
        menu(KEY, el(), Some(point), window_height)
            .native(move |state| state.page_menu.internal_at(id, point))
            .on_close(|state: &mut AppState| state.dismiss_page_menu()),
        tab,
        theme,
        tab.can_go_back,
    );
    if native_menus(state) {
        menu = menu.separator();
    }

    let actions = current.map_or(&[][..], |page| super::page(page).actions);
    for action in actions {
        menu = menu.item(
            item(id, action.label, action.run)
                .icon(action.icon)
                .disabled(!(action.enabled)(state)),
        );
    }
    if !actions.is_empty() {
        menu = menu.separator();
    }

    // The route, not the page, so a section and `?q=` filter survive, as in the address bar.
    let address = route.address();
    menu = menu
        .item(
            item(id, "Copy Page Address", move |_, tx| tx.copy(&address))
                .icon(&icons::COPY)
                .shortcut_of(Shortcut::CopyAddress),
        )
        .nested(page_style(state, id).icon(&icons::PALETTE))
        .separator();

    for (page, label, open, icon, shortcut) in SHORTCUTS {
        if Some(page) != current {
            menu = menu.item(item(id, label, open).icon(icon).shortcut_of(shortcut));
        }
    }
    menu.build(state, theme, layer);
}

/// An item that acts only while its tab is still the active one, then closes the menu.
fn item(id: TabId, label: &str, action: impl Fn(&mut AppState, &mut Tx) + 'static) -> MenuItem {
    MenuItem::new(label).on_select_tx(move |state: &mut AppState, tx| {
        state.dismiss_page_menu();
        if state.browser.active_tab().is_some_and(|tab| tab.id() == id) {
            action(state, tx);
        }
    })
}
