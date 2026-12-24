// SPDX-License-Identifier: GPL-3.0-only

//! The toolbar controls of the horizontal chrome: new tab, the toolbar row and tab overflow.

use super::{SCROLL, key};
use crate::app::{self, AppState};
use crate::tab::{FolderId, Tab, TabSection};
use crate::ui::components::controls::{CommandHint, icon_button};
use crate::ui::components::menu::{Menu, MenuItem};
use crate::ui::sidebar::hover;
use crate::ui::sidebar::tabs::tab_icon;
use crate::ui::theme::{self, Theme};
use crate::ui::toolbar::{self as areas, Bar};
use crate::ui::{icons, omnibox, viewport};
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
    .command_hint(crate::shortcuts::Shortcut::NewTab)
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
    let bar = row()
        .key("horizontal-navigation")
        .w_full()
        .h(super::navigation_height(state))
        .px(theme::HORIZONTAL_VIEWPORT_INSET)
        .gap(theme::NAV_GAP)
        .center_y()
        .window_drag()
        .on_secondary_press(|state: &mut AppState, press, _| state.open_context_menu(None, press))
        .children(navigation_contents(state, cx, theme, overlays, reduced));
    if state.connected_tabs() {
        bar.fill(theme.tab_active.alpha(1.0))
    } else {
        bar
    }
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
    covering: &std::collections::HashMap<crate::tab::TabId, FolderId>,
) -> El {
    let bounds = cx.window_layout(SCROLL);
    let hidden = state
        .browser
        .shown_tabs()
        .iter()
        .filter(|tab| {
            let Some([left, _, width, _]) = bounds else {
                return false;
            };
            let target = covering
                .get(&tab.id())
                .copied()
                .map(crate::ui::sidebar::tabs::folder_key)
                .unwrap_or_else(|| key(tab.id()));
            cx.window_layout(&target)
                .is_some_and(|r| r[0] < left - 0.5 || r[0] + r[2] > left + width + 0.5)
        })
        .collect::<Vec<_>>();
    let trigger = crate::ui::components::controls::icon_button_frame(
        "tab-overflow",
        "Hidden tabs",
        theme::ICON_BUTTON,
        theme,
    )
    .w(theme::ICON_BUTTON + theme::ROW_HEIGHT)
    .child(
        row()
            .center_y()
            .gap(theme::TAB_GAP)
            .children((!hidden.is_empty()).then(|| {
                elaris_ui::text(format!("+{}", hidden.len()))
                    .font(elaris_ui::tok::type_::LABEL)
                    .color(theme.text)
            }))
            .child(elaris_ui::icon(&icons::CHEVRON_DOWN, theme::ICON).color(theme.text_muted)),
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
    if open {
        let active = state.browser.active_tab().map(Tab::id);
        // The folders the last listed tab sat in, outermost first.
        let mut path: Vec<FolderId> = Vec::new();
        for tab in hidden {
            let id = tab.id();
            let folders = match tab.folder() {
                Some(folder) if tab.section() != TabSection::Favourite => {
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
