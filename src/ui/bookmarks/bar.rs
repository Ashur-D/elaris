// SPDX-License-Identifier: GPL-3.0-only

use elaris_core::bookmarks::{Bookmark, BookmarkId, Bookmarks};
use elaris_ui::tok::{space, type_};
use elaris_ui::{Align, El, Side, row, text};

use super::menu::{folder_items, sized_mark};
use crate::app::AppState;
use crate::ui::components::menu::Menu;
use crate::ui::theme::{self, Theme};

pub(in crate::ui) fn bar(state: &AppState, theme: &Theme, overlays: &mut Vec<El>) -> El {
    let bookmarks = state.bookmarks();
    let mut bar = row()
        .key("bookmarks-bar")
        .w_full()
        .h(theme::BOOKMARKS_BAR_HEIGHT)
        .px(space::S2)
        .gap(space::S1 / 2.0)
        .center_y()
        .scroll_x()
        .role("toolbar")
        .label("Bookmarks bar")
        .on_secondary_press(|state: &mut AppState, press, _| state.open_context_menu(None, press));
    if state.connected_tabs() {
        bar = bar.fill(theme.tab_active.alpha(1.0));
    }
    if bookmarks.bar().is_empty() {
        return bar.child(
            button(theme, "Manage Bookmarks")
                .key("bookmarks-bar-manage")
                .child(label(theme, "Manage Bookmarks"))
                .on_press_tx(crate::app::open_bookmarks),
        );
    }
    for item in bookmarks.bar() {
        let button = chip(state, item, theme);
        bar = bar.child(if item.is_folder() {
            folder_menu(state, &bookmarks, item.id, button, theme, overlays)
        } else {
            button
        });
    }
    bar
}

fn button(theme: &Theme, title: &str) -> El {
    row()
        .max_w(theme::BOOKMARKS_BAR_ITEM_MAX)
        .h_full()
        .px(space::S1)
        .gap(space::S1)
        .center_y()
        .radius(theme::HORIZONTAL_TAB_RADIUS)
        .continuous_corners()
        .hover(theme.hover)
        .press(theme.press)
        .focusable(true)
        .focus_ring(theme::FOCUS_WIDTH, 1.0, theme.focus)
        .role("button")
        .label(title)
}

fn label(theme: &Theme, title: &str) -> El {
    text(title.to_owned())
        .font(type_::LABEL)
        .color(theme.text)
        .single_line()
        .truncate()
        .shrink()
}

fn chip(state: &AppState, bookmark: &Bookmark, theme: &Theme) -> El {
    let id = bookmark.id;
    let chip = button(theme, bookmark.label())
        .key(format!("bookmark-{}", id.get()))
        .help(bookmark.url().unwrap_or(bookmark.label()))
        .child(sized_mark(state, bookmark, theme, theme::MENU_ICON))
        .child(label(theme, bookmark.label()));
    if bookmark.is_folder() {
        chip.on_press(move |state: &mut AppState| {
            let was_sidebar = std::mem::take(&mut state.bookmarks.sidebar_menu);
            let open = &mut state.bookmarks.open_folders;
            let was_open = !was_sidebar && open.first() == Some(&id);
            open.clear();
            if !was_open {
                open.push(id);
            }
        })
    } else {
        chip.on_press_tx(move |state: &mut AppState, tx| state.open_bookmark(id, false, tx))
            .on_middle_press(move |state: &mut AppState, tx| state.open_bookmark(id, true, tx))
    }
}

fn folder_menu(
    state: &AppState,
    bookmarks: &Bookmarks,
    root: BookmarkId,
    trigger: El,
    theme: &Theme,
    layer: &mut Vec<El>,
) -> El {
    let open = !state.bookmarks.sidebar_menu && state.bookmarks.open_folders.first() == Some(&root);
    let mut menu = Menu::new(format!("bookmark-folder-{}", root.get()))
        .trigger(trigger)
        .open(open)
        .placement(Side::Bottom, Align::Start)
        .min_width(theme::BOOKMARKS_MENU_WIDTH)
        .on_close(|state: &mut AppState| state.bookmarks.open_folders.clear());
    let stack = &state.bookmarks.open_folders;
    let shown = stack.last().copied().filter(|_| open);
    if let Some(folder) = shown.and_then(|id| bookmarks.get(id)) {
        let back = (stack.len() > 1).then(|| {
            bookmarks
                .get(stack[stack.len() - 2])
                .map_or_else(String::new, |above| above.label().to_owned())
        });
        menu = folder_items(menu, state, folder, back, theme);
    }
    menu.build(state, theme, layer)
}
