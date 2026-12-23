// SPDX-License-Identifier: GPL-3.0-only

use std::rc::Rc;

use elaris_core::bookmarks::{Bookmark, BookmarkId, Bookmarks};
use elaris_ui::tok::space;
use elaris_ui::{El, GrowthSpec, ScrollSpec, col, el, icon, row, text};

use super::{PageContext, drag, selection};
use crate::app::{AppState, bookmarks::Rows};
use crate::ui::icons;
use crate::ui::theme::{self, Theme};

const TOP_ROWS: usize = 4;
const SCROLL: &str = "bookmarks-folders-scroll";

pub(super) fn view(rows: Rc<Rows>, bookmarks: &Bookmarks, revision: u64, cx: &PageContext) -> El {
    let count = rows.folders.len();
    let step = theme::PAGE_NAV_ROW_HEIGHT + theme::PAGE_NAV_GAP;
    let scroll = if cx.side_nav {
        "internal-page-nav"
    } else {
        SCROLL
    };
    let navigation = Rc::clone(&rows);
    let tree = col()
        .key("bookmarks-folders")
        .w_full()
        .gap(theme::PAGE_NAV_GAP)
        .role("tree")
        .label("Bookmark folders")
        .on_key(move |state: &mut AppState, event, tx| {
            selection::key(state, event, tx)
                || super::navigate(event, tx, scroll, "bookmarks-folder-", count, |i| {
                    navigation.folders[i].id
                })
        });
    if count <= TOP_ROWS {
        return tree.children((0..count).map(|i| {
            folder_row(cx.state, &rows, bookmarks, i, cx.theme).position_in_set(i + 1, count)
        }));
    }
    let keys = Rc::clone(&rows);
    let theme = cx.theme.clone();
    let tree = tree
        .growth(GrowthSpec::default())
        .virtual_rows(
            count,
            theme::PAGE_NAV_ROW_HEIGHT,
            move |_: &AppState, i| format!("bookmarks-folder-{}", keys.folders[i].id.get()).into(),
            move |state: &AppState, i| folder_row(state, &rows, &state.bookmarks(), i, &theme),
        )
        .virtual_rows_version(revision)
        .virtual_overscan(theme::LIST_OVERSCAN, theme::LIST_REMOUNT_EDGE)
        .virtual_row_set_pos(move |i| Some((i + 1, Some(count))));
    if cx.side_nav {
        return tree;
    }
    col()
        .key(SCROLL)
        .w_full()
        .h(TOP_ROWS as f32 * step - theme::PAGE_NAV_GAP)
        .scroll(ScrollSpec {
            stick_bottom: false,
        })
        .scroll_edge_fade(space::S2)
        .child(tree)
}

fn folder_row(state: &AppState, rows: &Rows, tree: &Bookmarks, i: usize, theme: &Theme) -> El {
    let depth = rows.folders[i].depth;
    let indent = (depth as f32 * theme::BOOKMARKS_TREE_INDENT)
        .min(theme::PAGE_LIST_MIN_WIDTH * theme::FOLDER_INDENT_SHARE);
    rows.folder(tree, i).map_or_else(el, |folder| {
        let row = entry(folder, rows.open_id(), indent, theme);
        drag::attach(row, state, folder, drag::Site::Tree(depth), theme)
    })
}

fn entry(folder: &Bookmark, open: BookmarkId, indent: f32, theme: &Theme) -> El {
    let id = folder.id;
    let selected = id == open;
    let mut entry = row()
        .key(format!("bookmarks-folder-{}", id.get()))
        .w_full()
        .h(theme::PAGE_NAV_ROW_HEIGHT)
        .pl(theme::PAGE_NAV_ROW_PADDING + indent)
        .pr(theme::PAGE_NAV_ROW_PADDING)
        .gap(space::S2)
        .center_y()
        .radius(theme::PAGE_GROUP_RADIUS - theme::PAGE_NAV_INSET)
        .continuous_corners()
        .role("treeitem")
        .label(folder.label())
        .checked(selected)
        .focusable(true)
        .focus_ring(theme::FOCUS_WIDTH, 1.0, theme.focus)
        .hover(theme.hover)
        .press(theme.press)
        .on_press_tx(move |state: &mut AppState, tx| super::select_folder(state, id, tx))
        .child(
            icon(&icons::FOLDER, theme::ICON)
                .color(if selected { theme.accent } else { theme.icon })
                .a11y_hidden(),
        )
        .child(
            text(folder.label().to_owned())
                .font(theme::row_type(selected))
                .color(theme.text)
                .single_line()
                .truncate()
                .grow(1.0)
                .min_w(0.0),
        );
    if selected {
        entry = entry.fill(theme.accent.alpha(theme::PAGE_HIGHLIGHT_ALPHA));
    }
    entry
}
