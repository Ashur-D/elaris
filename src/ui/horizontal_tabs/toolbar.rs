// SPDX-License-Identifier: GPL-3.0-only

//! The toolbar controls of the horizontal chrome: new tab, the toolbar row and tab overflow.

use super::{SCROLL, key};
use crate::app::{self, AppState};
use crate::tab::{FolderId, Tab, TabSection};
use crate::ui::components::controls::icon_button;
use crate::ui::components::menu::{Menu, MenuItem};
use crate::ui::sidebar::hover;
use crate::ui::sidebar::tabs::tab_icon;
use crate::ui::theme::{self, Theme};
use crate::ui::toolbar::{self as areas, Bar};
use crate::ui::{bookmarks, icons, omnibox, viewport};
use elaris_core::settings::ToolbarArea;
use elaris_ui::{Align, Cx, El, Side, row};

pub(super) fn new_tab_button(theme: &Theme) -> El {
    icon_button(
        "new-tab",
        "New Tab",
        &icons::PLUS,
        theme::ICON_BUTTON,
        theme,
    )
    .shortcut_hint("cmd+t")
    .on_press_tx(app::new_tab)
}

/// The toolbar row below the tab strip: the toolbar's start area, the address bar, and its end
/// area.
pub(super) fn navigation(
    state: &AppState,
    cx: &mut Cx<AppState>,
    theme: &Theme,
    overlays: &mut Vec<El>,
    reduced: bool,
) -> El {
    row()
        .key("horizontal-navigation")
        .w_full()
        .h(theme::HORIZONTAL_NAV_HEIGHT)
        .px(theme::SIDEBAR_PADDING)
        .gap(theme::NAV_GAP)
        .center_y()
        .window_drag()
        .children(navigation_contents(state, cx, theme, overlays, reduced))
}

pub(super) fn navigation_contents(
    state: &AppState,
    cx: &mut Cx<AppState>,
    theme: &Theme,
    overlays: &mut Vec<El>,
    reduced: bool,
) -> Vec<El> {
    let mut contents: Vec<_> =
        areas::area(state, theme, ToolbarArea::Start, Bar::Horizontal, overlays)
            .into_iter()
            .collect();
    contents.push(omnibox::address_bar(state, cx, theme, reduced, overlays));
    contents.extend(bookmarks::expand_button(state, theme));
    contents.extend(areas::area(
        state,
        theme,
        ToolbarArea::End,
        Bar::Horizontal,
        overlays,
    ));
    contents
}

pub(super) fn overflow_menu(
    state: &AppState,
    cx: &Cx<AppState>,
    theme: &Theme,
    overlays: &mut Vec<El>,
) -> El {
    let trigger = icon_button(
        "tab-overflow",
        "Hidden tabs",
        &icons::CHEVRON_DOWN,
        theme::ICON_BUTTON,
        theme,
    )
    .on_press(|state: &mut AppState| {
        state.sidebar.overflow_menu_open = !state.sidebar.overflow_menu_open;
        hover::dismiss(state);
    });
    let open = state.sidebar.overflow_menu_open;
    let mut menu = Menu::new("tab-overflow")
        .trigger(trigger)
        .placement(Side::Bottom, Align::End)
        .min_width(theme::HORIZONTAL_TAB_MAX)
        .open(open)
        .on_close(|state: &mut AppState| state.sidebar.overflow_menu_open = false);
    if open && let Some([left, _, width, _]) = cx.window_layout(SCROLL) {
        let right = left + width;
        let active = state.browser.active_tab().map(Tab::id);
        // The folders the last listed tab sat in, outermost first.
        let mut path: Vec<FolderId> = Vec::new();
        for tab in state.browser.shown_tabs() {
            let id = tab.id();
            if cx
                .window_layout(&key(id))
                .is_some_and(|rect| rect[0] >= left - 0.5 && rect[0] + rect[2] <= right + 0.5)
            {
                continue;
            }
            // The strip shows no folders around pinned tabs, so only regular tabs group.
            let folders = match tab.folder() {
                Some(folder) if tab.section() == TabSection::Regular => {
                    let mut folders = state.browser.folder_ancestors(folder);
                    folders.reverse();
                    folders.push(folder);
                    folders
                }
                _ => Vec::new(),
            };
            let shared = path
                .iter()
                .zip(&folders)
                .take_while(|(was, now)| was == now)
                .count();
            if folders.len() == shared && path.len() > shared && shared == 0 {
                menu = menu.separator();
            }
            for (level, folder) in folders.iter().enumerate().skip(shared) {
                if let Some(found) = state.browser.folder(*folder) {
                    menu = menu.nested_label(found.name.clone(), level);
                }
            }
            let depth = folders.len();
            path = folders;
            menu = menu.item(
                MenuItem::new(tab.label())
                    .lead(tab_icon(state, tab, active == Some(id), theme::ICON, theme))
                    .checked(active == Some(id))
                    .indent(depth)
                    .on_select_tx(move |state: &mut AppState, tx| {
                        state.sidebar.overflow_menu_open = false;
                        state.activate(id);
                        tx.focus(viewport::focus_key(&state.browser), false);
                    }),
            );
        }
    }
    menu.build(state, theme, overlays)
}
