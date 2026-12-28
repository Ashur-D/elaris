// SPDX-License-Identifier: GPL-3.0-only

//! Settings navigation. The same ordered destinations form a grouped rail or a compact strip.

use std::cell::Cell;

use elaris_ui::tok::{space, type_};
use elaris_ui::{
    Color, Current, Cursor, El, Icon, Live, ScrollPos, ScrollSpec, Spring, Tx, col, el, icon, row,
    text,
};

use crate::app::AppState;
use crate::ui::internal::PageContext;
use crate::ui::theme;

use super::entry::Category;
use super::{ABOUT_CATEGORY, SCROLL, SECTION_PREFIX, style};

pub(crate) struct NavItem {
    pub(crate) key: &'static str,
    pub(crate) title: &'static str,
    pub(super) short: &'static str,
    pub(crate) icon: &'static Icon,
}

pub(super) fn nav(
    categories: &[Category],
    selected: &str,
    mut index: Option<El>,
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
    let browsing = cx.state.settings_search.text.trim().is_empty();
    let mut nav = col().key("page-nav").w_full().label("Settings categories");
    let count = visible.len();
    let choices = visible.iter().enumerate().map(|(index, category)| {
        let item = &category.nav;
        let active = browsing && item.key == selected;
        let entry = destination(cx, item, active)
            .h(theme::PAGE_NAV_ROW_HEIGHT)
            .position_in_set(index + 1, count);
        (item.key, active, entry)
    });
    if cx.side_nav {
        let mut primary = col().w_full().gap(space::S1 / 2.0).pb(space::S3);
        let mut utility = col().w_full().gap(space::S1 / 2.0);
        for (key, active, entry) in choices {
            if utility_category(key) {
                utility = utility.child(entry);
            } else {
                primary = primary.child(entry);
                if active {
                    primary = primary.children(index.take());
                }
            }
        }
        return nav
            .grow(1.0)
            .min_h(0.0)
            .gap(space::S2)
            .child(
                col()
                    .key("settings-nav-scroll")
                    .w_full()
                    .grow(1.0)
                    .min_h(0.0)
                    .scroll(ScrollSpec::default())
                    .scroll_edge_fade(space::S2)
                    .child(primary),
            )
            .child(el().w_full().h(1.0).fill(cx.theme.separator))
            .child(utility);
    }
    let mut list = col().w_full().gap(theme::PAGE_NAV_GAP);
    let mut strip = row().w_full().gap(theme::PAGE_NAV_GAP);
    const MIN_DESTINATION_WIDTH: f32 = 72.0;
    let scroll = cx.width < theme::PAGE_MIN_WIDTH + theme::PAGE_SECTION_GAP * 2.0;
    let available = if scroll {
        theme::PAGE_MIN_WIDTH + theme::PAGE_SECTION_GAP
    } else {
        cx.width - 2.0 * space::S3
    };
    let capacity = (available / MIN_DESTINATION_WIDTH) as usize;
    let rows = count.div_ceil(capacity.max(1));
    let per_row = count.div_ceil(rows.max(1));

    for (index, (_, _, entry)) in choices.enumerate() {
        strip = strip.child(entry.grow(1.0));
        if (index + 1).is_multiple_of(per_row) || index + 1 == count {
            list = list.child(strip);
            strip = row().w_full().gap(theme::PAGE_NAV_GAP);
        }
    }
    if scroll {
        nav = nav.w_full().scroll_x().scroll_edge_fade(space::S2);
        list = list.w(available);
    }
    nav.child(list)
}

fn utility_category(key: &str) -> bool {
    matches!(
        key,
        "settings-advanced" | "settings-experimental" | ABOUT_CATEGORY
    )
}

pub(super) fn section_index(
    cx: &PageContext,
    category: &str,
    sections: &[El],
    selected: Option<&str>,
) -> Option<(El, impl Fn(ScrollPos) + use<>)> {
    if !cx.side_nav || sections.len() < 2 || utility_category(category) {
        return None;
    }
    let links = sections
        .iter()
        .filter_map(El::key_ref)
        .filter_map(|key| Some((key, key.strip_prefix(SECTION_PREFIX)?)))
        .collect::<Vec<_>>();
    links.first()?;
    let selected = links.iter().position(|&(key, _)| selected == Some(key));
    let top = cx.rune.layout_with(SCROLL, |r| r[1]).unwrap_or_default();
    let mut fills = Vec::with_capacity(links.len());
    let theme = cx.theme;
    let tint = theme.accent.alpha(theme::PAGE_HIGHLIGHT_ALPHA * 0.65);
    let items = links.into_iter().enumerate().map(|(i, (key, title))| {
        let target = key.to_owned();
        let start = cx
            .rune
            .layout_in_with(SCROLL, key, |r| r[1])
            .unwrap_or_default()
            - top;
        let fill = Live::new(if selected == Some(i) {
            tint
        } else {
            Color::TRANSPARENT
        });
        fills.push((start, fill.clone()));
        let link = row()
            .key(format!("jump-{key}"))
            .motion(Spring::NONE)
            .live_fill(&fill)
            .w_full()
            .min_h(theme::PAGE_NAV_ROW_HEIGHT - space::S1)
            .center_y()
            .gap(space::S2)
            .pl(space::S3)
            .pr(space::S1)
            .radius(theme::FIELD_RADIUS)
            .continuous_corners()
            .cursor(Cursor::Pointer)
            .role("button")
            .controls(key)
            .label(format!("Jump to {title}"))
            .focusable(true)
            .focus_ring(theme::FOCUS_WIDTH, -theme::FOCUS_WIDTH, theme.focus)
            .on_press_tx(move |state: &mut AppState, tx| {
                if tx.by_keys() {
                    tx.focus(&target, true);
                }
                tx.scroll_into_view_in(SCROLL, &target);
                tx.scroll_into_view_in(SCROLL, format!("{target}/section-heading"));
                state.select_settings_section(target.clone());
            })
            .child(
                icon(style::section_icon(title), theme::ICON)
                    .color(theme.icon)
                    .a11y_hidden(),
            )
            .child(
                text(title)
                    .font(type_::LABEL)
                    .color(theme.text_muted)
                    .min_w(0.0)
                    .grow(1.0)
                    .wrap()
                    .a11y_hidden(),
            );
        if selected == Some(i) {
            link.current(Current::Location)
        } else {
            link
        }
    });
    let index = col()
        .key("settings-section-index")
        .instant_changes()
        .w_full()
        .pl(theme::PAGE_NAV_ROW_PADDING + theme::ICON / 2.0)
        .py(space::S1)
        .children(items);
    let active = Cell::new(selected);
    let follow = move |pos: ScrollPos| {
        let progress = (pos.offset[1] / pos.max[1].max(1.0)).clamp(0.0, 1.0);
        let at = progress * (pos.max[1] + pos.viewport[1]) + style::SECTION_GAP / 2.0;
        let next = fills.partition_point(|(y, _)| *y <= at).saturating_sub(1);
        let previous = active.replace(Some(next));
        if previous != Some(next) {
            if let Some(old) = previous {
                fills[old].1.set(Color::TRANSPARENT);
            }
            fills[next].1.set(tint);
        }
    };
    Some((index, follow))
}

pub(super) fn open_category(state: &mut AppState, key: &'static str, tx: &mut Tx) {
    state.select_settings_category(key, tx);
    super::shell::show_from_top(tx);
    tx.scroll_into_view(format!("{key}-nav"));
    if tx.by_keys() {
        tx.focus(format!("{key}-nav"), true);
    }
}

fn destination(cx: &PageContext, item: &NavItem, selected: bool) -> El {
    let theme = cx.theme;
    let key = item.key;
    let radius = theme::FIELD_RADIUS;
    let selection = selected.then(|| {
        el().key("page-nav-selection")
            .pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0))
            .radius(radius)
            .continuous_corners()
            .fill(theme.accent.alpha(theme::PAGE_HIGHLIGHT_ALPHA))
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
        .focusable(true)
        // Drawn inside the row, since the press ripple clips the row at its edges.
        .focus_ring(theme::FOCUS_WIDTH, -theme::FOCUS_WIDTH, theme.focus)
        .hover(if selected {
            Color::TRANSPARENT
        } else {
            theme.hover
        })
        .press(theme.press)
        .on_press_tx(move |state: &mut AppState, tx| open_category(state, key, tx))
        .children(selection);
    if selected {
        entry = entry.current(Current::Page);
    }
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
            icon(item.icon, theme::ICON + space::S1 / 2.0)
                .key(format!("{key}-nav-icon"))
                .color(if selected { theme.text } else { theme.icon })
                .a11y_hidden(),
        )
        .child(
            text(item.title)
                .key(format!("{key}-nav-title"))
                .font(if selected {
                    theme::PAGE_SECTION_TITLE
                } else {
                    theme::PAGE_ROW_TITLE
                })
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
