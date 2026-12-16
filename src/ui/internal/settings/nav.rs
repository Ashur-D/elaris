// SPDX-License-Identifier: GPL-3.0-only

//! Category navigation: a column of icon and title beside the page in wide panes, and a row of
//! icons above it in narrow ones.

use elaris_ui::tok::space;
use elaris_ui::{Color, El, Icon, col, el, icon, row, text};

use crate::app::AppState;
use crate::ui::internal::PageContext;
use crate::ui::theme;

use super::entry::Category;

/// One destination: its key, as named by the route's section, and how it is shown.
pub(crate) struct NavItem {
    pub(crate) key: &'static str,
    pub(crate) title: &'static str,
    pub(crate) icon: &'static Icon,
}

pub(super) fn nav(categories: &[Category], selected: &str, cx: &PageContext) -> El {
    let theme = cx.theme;
    let count = categories.len();
    let current = if cx.state.settings_search.text.trim().is_empty() {
        categories.iter().position(|c| c.nav.key == selected)
    } else {
        None
    };
    let vertical = cx.side_nav;
    let height = theme::PAGE_NAV_ROW_HEIGHT + space::S1;
    let pitch = height + theme::PAGE_NAV_GAP;
    let radius = theme::PAGE_GROUP_RADIUS - theme::PAGE_NAV_INSET;
    // The highlight sits under the rows: in a column it uses an offset, in a row it shares the
    // selected item's grid cell.
    let selection = current.map(|index| {
        let base = el()
            .key("page-nav-selection")
            .h(height)
            .radius(radius)
            .continuous_corners()
            .fill(theme.accent.alpha(theme::PAGE_HIGHLIGHT_ALPHA))
            .motion(elaris_ui::Spring::NONE)
            .inert()
            .a11y_hidden();
        if vertical {
            base.pin(Some(0.0), Some(0.0), Some(0.0), None)
                .offset(0.0, index as f32 * pitch)
        } else {
            base.grid_cell(index)
        }
    });
    let rows = categories.iter().enumerate().map(|(index, category)| {
        let item = &category.nav;
        let on = Some(index) == current;
        let key = item.key;
        let mut entry = row()
            .key(format!("{key}-nav"))
            .h(height)
            .min_w(0.0)
            .gap(space::S2 + space::S1 / 2.0)
            .center_y()
            .radius(radius)
            .continuous_corners()
            .motion(elaris_ui::Spring::NONE)
            .role("button")
            .label(item.title)
            .help(item.title)
            .checked(on)
            .position_in_set(index + 1, count)
            .focusable(true)
            .focus_ring(theme::FOCUS_WIDTH, 0.0, theme.focus)
            .hover(if on { Color::TRANSPARENT } else { theme.hover })
            .press(theme.press)
            .on_press_tx(move |state: &mut AppState, tx| {
                state.select_settings_category(key, tx);
                tx.scroll_to_instant(super::SCROLL, 0.0, 0.0);
            });
        let glyph = icon(item.icon, theme::ICON + space::S1)
            .key(format!("{key}-nav-icon"))
            .color(if on { theme.accent } else { theme.icon })
            .a11y_hidden();
        if vertical {
            entry = entry
                .w_full()
                .px(theme::PAGE_NAV_ROW_PADDING)
                .child(glyph)
                .child(
                    text(item.title)
                        .key(format!("{key}-nav-title"))
                        .font(theme::row_type(on))
                        .grow(1.0)
                        .min_w(0.0)
                        .color(if on { theme.text } else { theme.text_muted })
                        .single_line()
                        .truncate()
                        .a11y_hidden(),
                );
        } else {
            entry = entry.grid_cell(index).justify_center().child(glyph);
        }
        if vertical {
            crate::ui::press_ripple::attach(entry, key, cx.state, theme, radius, cx.reduced_motion)
        } else {
            entry
        }
    });
    let list = if vertical {
        col().w_full()
    } else {
        row()
            .w_full()
            .min_w(count as f32 * theme::PAGE_NAV_ROW_HEIGHT)
            .equal_columns(count)
    }
    .gap(theme::PAGE_NAV_GAP)
    .children(selection)
    .children(rows);
    let list = if vertical {
        list
    } else {
        row()
            .w_full()
            .h(height)
            .scroll_x()
            .scroll_edge_fade(space::S2)
            .child(list)
    };
    col()
        .key("page-nav")
        .w_full()
        .label("Settings categories")
        .child(list)
}
