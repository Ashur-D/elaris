// SPDX-License-Identifier: GPL-3.0-only

//! Settings navigation. The same ordered destinations form a grouped rail or a compact strip.

use elaris_ui::tok::{space, type_};
use elaris_ui::{Color, El, Icon, Spring, col, el, icon, row, text};

use crate::app::AppState;
use crate::ui::internal::PageContext;
use crate::ui::theme;

use super::entry::Category;
use super::{SECTION_PREFIX, style};

pub(crate) struct NavItem {
    pub(crate) key: &'static str,
    pub(crate) title: &'static str,
    pub(super) short: &'static str,
    pub(crate) icon: &'static Icon,
    /// Starts a new group on wide screens. The compact strip omits group captions.
    pub(super) group: Option<&'static str>,
}

pub(super) fn nav(
    categories: &[Category],
    selected: &str,
    sections: &[El],
    cx: &PageContext,
) -> El {
    let visible = categories
        .iter()
        .filter(|category| {
            category.nav.key == selected
                // Keyboard shortcuts register no entries but always have a page.
                || category.entries.is_empty()
                || category
                    .entries
                    .iter()
                    .any(|entry| (entry.visible)(cx.state))
        })
        .collect::<Vec<_>>();
    let categories = visible.as_slice();
    let count = categories.len();
    let browsing = cx.state.settings_search.text.trim().is_empty();
    let mut list = col().w_full().gap(if cx.side_nav {
        space::S1 / 2.0
    } else {
        theme::PAGE_NAV_GAP
    });
    let mut strip = row().w_full().gap(theme::PAGE_NAV_GAP);
    const MIN_DESTINATION_WIDTH: f32 = 72.0;
    let scroll = !cx.side_nav && cx.width < theme::PAGE_MIN_WIDTH + theme::PAGE_SECTION_GAP * 2.0;
    let available = if scroll {
        theme::PAGE_MIN_WIDTH + theme::PAGE_SECTION_GAP
    } else {
        cx.width - 2.0 * space::S3
    };
    let capacity = (available / MIN_DESTINATION_WIDTH) as usize;
    let rows = count.div_ceil(capacity.max(1));
    let per_row = count.div_ceil(rows.max(1));

    for (index, category) in categories.iter().enumerate() {
        let item = &category.nav;
        if cx.side_nav
            && let Some(group) = item.group
            && (index == 0 || categories[index - 1].nav.group != Some(group))
        {
            list = list.child(
                text(group)
                    .role("heading")
                    .font(type_::SECTION)
                    .color(cx.theme.text_muted)
                    .px(theme::PAGE_NAV_ROW_PADDING)
                    .pt(if index == 0 { 0.0 } else { space::S3 })
                    .pb(space::S1),
            );
        }
        let entry = destination(cx, item, browsing && item.key == selected)
            .position_in_set(index + 1, count);
        if cx.side_nav {
            list = list.child(entry.h(theme::PAGE_NAV_ROW_HEIGHT));
        } else {
            strip = strip.child(entry.h(theme::PAGE_NAV_ROW_HEIGHT).grow(1.0));
            if (index + 1).is_multiple_of(per_row) || index + 1 == count {
                list = list.child(strip);
                strip = row().w_full().gap(theme::PAGE_NAV_GAP);
            }
        }
    }

    if cx.side_nav && sections.len() > 1 {
        list = list.children(section_index(cx, sections));
    }
    let list = if scroll {
        row()
            .w_full()
            .scroll_x()
            .scroll_edge_fade(space::S2)
            .child(list.w(available))
    } else {
        list
    };
    col()
        .key("page-nav")
        .w_full()
        .label("Settings categories")
        .child(list)
}

fn section_index(cx: &PageContext, sections: &[El]) -> Option<El> {
    let mut links = sections
        .iter()
        .filter_map(El::key_ref)
        .filter_map(|key| Some((key, key.strip_prefix(SECTION_PREFIX)?)))
        .peekable();
    links.peek()?;
    let theme = cx.theme;
    let items = links.map(|(key, title)| {
        let target = key.to_owned();
        row()
            .key(format!("jump-{key}"))
            .w_full()
            .min_h(theme::PAGE_NAV_ROW_HEIGHT)
            .center_y()
            .gap(space::S2)
            .px(theme::PAGE_NAV_ROW_PADDING)
            .radius(theme::FIELD_RADIUS)
            .continuous_corners()
            .hover(theme.hover)
            .press(theme.press)
            .role("button")
            .label(format!("Jump to {title}"))
            .focusable(true)
            .focus_ring(theme::FOCUS_WIDTH, -theme::FOCUS_WIDTH, theme.focus)
            .on_press_tx(move |state: &mut AppState, tx| {
                if tx.by_keys() {
                    tx.focus(&target, true);
                }
                tx.scroll_key_to(&target, space::S3);
                state.highlight_setting(target.clone(), tx);
            })
            .child(
                icon(style::section_icon(title), theme::ICON)
                    .color(theme.icon)
                    .a11y_hidden(),
            )
            .child(
                text(title)
                    .font(type_::BODY)
                    .color(theme.text_muted)
                    .min_w(0.0)
                    .grow(1.0)
                    .wrap()
                    .a11y_hidden(),
            )
    });
    Some(
        col()
            .key("settings-section-index")
            .w_full()
            .pt(space::S3 + space::S1)
            .gap(space::S1)
            .child(el().w_full().h(1.0).fill(theme.separator))
            .child(
                text("On this page")
                    .role("heading")
                    .font(type_::SECTION)
                    .color(theme.text_muted)
                    .px(theme::PAGE_NAV_ROW_PADDING)
                    .pt(space::S2),
            )
            .child(col().w_full().children(items)),
    )
}

fn destination(cx: &PageContext, item: &NavItem, selected: bool) -> El {
    let theme = cx.theme;
    let key = item.key;
    let radius = theme::FIELD_RADIUS;
    // Anchor the highlight to the item itself. Group captions, text metrics and scroll
    // position can change without any index-to-pixel calculation getting out of sync.
    let selection = selected.then(|| {
        el().key("page-nav-selection")
            .pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0))
            .radius(radius)
            .continuous_corners()
            .linear_gradient(
                std::f32::consts::PI,
                [
                    (0.0, theme.settings_panel.alpha(0.9)),
                    (0.55, theme.accent.alpha(theme::PAGE_HIGHLIGHT_ALPHA)),
                    (1.0, theme.accent.alpha(if theme.dark { 0.6 } else { 0.48 })),
                ],
            )
            .border(1.0, theme.accent.alpha(0.24))
            // This covers the row's own ring, so it draws the ring again on top.
            .focus_ring(theme::FOCUS_WIDTH, -theme::FOCUS_WIDTH, theme.focus)
            .paint_order(-2)
            .motion(Spring::NONE)
            .inert()
            .a11y_hidden()
    });
    let mut entry = row()
        .key(format!("{key}-nav"))
        .min_w(0.0)
        .gap(space::S2 + space::S1 / 2.0)
        .center_y()
        .radius(radius)
        .continuous_corners()
        .motion(Spring::NONE)
        .role("button")
        .label(item.title)
        .help(item.title)
        .checked(selected)
        .focusable(true)
        // Drawn inside the row, since the press ripple clips the row at its edges.
        .focus_ring(theme::FOCUS_WIDTH, -theme::FOCUS_WIDTH, theme.focus)
        .hover(if selected {
            Color::TRANSPARENT
        } else {
            theme.hover
        })
        .press(theme.press)
        .on_press_tx(move |state: &mut AppState, tx| {
            state.select_settings_category(key, tx);
            super::shell::show_from_top(tx);
        })
        .children(selection);
    if !cx.reduced_motion {
        entry = entry.hover_motion(theme::HOVER_ENTER, theme::HOVER_EXIT);
    }
    if !cx.side_nav {
        return entry.justify_center().px(space::S1).child(
            text(item.short)
                .key(format!("{key}-nav-title"))
                .font(type_::LABEL)
                .color(if selected {
                    theme.text
                } else {
                    theme.text_muted
                })
                .single_line()
                .a11y_hidden(),
        );
    }
    entry = entry
        .w_full()
        .px(theme::PAGE_NAV_ROW_PADDING)
        .child(
            icon(item.icon, theme::ICON + space::S1)
                .key(format!("{key}-nav-icon"))
                .color(if selected { theme.text } else { theme.icon })
                .a11y_hidden(),
        )
        .child(
            text(item.title)
                .key(format!("{key}-nav-title"))
                .font(theme::row_type(selected))
                .grow(1.0)
                .min_w(0.0)
                .color(if selected {
                    theme.text
                } else {
                    theme.text_muted
                })
                .single_line()
                .truncate()
                .a11y_hidden(),
        );
    crate::ui::press_ripple::attach(entry, key, cx.state, theme, radius, cx.reduced_motion)
}
