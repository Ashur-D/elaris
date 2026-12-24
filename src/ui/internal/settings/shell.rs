// SPDX-License-Identifier: GPL-3.0-only

//! The Settings frame: a sidebar of search and categories beside the page, which scrolls on its
//! own. In narrow panes the sidebar becomes a strip above the page.

use elaris_ui::tok::{space, type_};
use elaris_ui::{El, Key, ScrollSpec, Tx, col, row, text};

use crate::app::AppState;
use crate::ui::components::widgets;
use crate::ui::internal::PageContext;
use crate::ui::theme;

use super::entry::Category;
use super::nav::nav;
use super::results::results;
use super::search;
use super::{CATEGORIES, SCROLL};

pub(super) const SEARCH_FIELD: &str = "settings-search-field";
const NAV_SCROLL: &str = "settings-nav-scroll";

pub(super) fn shell(cx: &mut PageContext, current: &'static Category) -> El {
    let query = cx.state.settings_search.text.trim();
    let nav = nav(CATEGORIES, current.nav.key, cx);
    let body = if query.is_empty() {
        page(cx, current)
    } else {
        results(cx, query)
    };
    let mut content = content(body, inset(cx));
    if !cx.theme.dark {
        content = content.fill(cx.theme.settings_panel);
    }
    if cx.side_nav {
        let sidebar = col()
            .key("settings-sidebar")
            .fill(cx.theme.overlay_control)
            .w(theme::SETTINGS_SIDEBAR_WIDTH)
            .h_full()
            .min_h(0.0)
            .px(space::S3 + space::S1 / 2.0)
            .pt(theme::PAGE_TOP_PADDING + space::S1)
            .gap(space::S3 + space::S1)
            .child(
                text("Settings")
                    .font(theme::PAGE_CATEGORY_TITLE)
                    .color(cx.theme.text)
                    .role("heading")
                    .px(theme::PAGE_NAV_ROW_PADDING),
            )
            .child(search_field(cx))
            .child(
                col()
                    .key(NAV_SCROLL)
                    .w_full()
                    .grow(1.0)
                    .min_h(0.0)
                    .pb(space::S6)
                    .scroll(ScrollSpec {
                        stick_bottom: false,
                    })
                    .child(nav),
            );
        row()
            .key("settings")
            .w_full()
            .h_full()
            .min_h(0.0)
            .child(sidebar)
            .child(content.grow(1.0).min_w(0.0).h_full())
    } else {
        if cx.narrow() && query.is_empty() && current.nav.key != "settings-general" {
            content = super::super::overflow(content.h_full(), theme::PAGE_MIN_WIDTH)
                .key("settings-overflow");
        }
        let strip = col()
            .key("settings-strip")
            .fill(cx.theme.overlay_control)
            .w_full()
            .px(space::S3)
            .pt(space::S3)
            .gap(space::S2)
            .child(search_field(cx))
            .child(nav)
            .pb(space::S2);
        col()
            .key("settings")
            .w_full()
            .h_full()
            .min_h(0.0)
            .child(strip)
            .child(content.w_full().grow(1.0).min_h(0.0))
    }
}

/// The scrolling column, its content centred and capped in width.
fn content(body: El, inset: f32) -> El {
    col()
        .key(SCROLL)
        .scroll(ScrollSpec {
            stick_bottom: false,
        })
        .child(
            row().w_full().justify_center().child(
                col()
                    .w_full()
                    .max_w(theme::PAGE_CONTENT_WIDTH)
                    .px(inset)
                    .pt(inset)
                    .pb(theme::PAGE_CATEGORY_GAP)
                    .child(body),
            ),
        )
}

fn inset(cx: &PageContext) -> f32 {
    if cx.narrow() {
        space::S2
    } else if cx.compact {
        space::S3
    } else {
        theme::PAGE_SECTION_GAP
    }
}

pub(super) fn control_width(cx: &PageContext) -> f32 {
    theme::PAGE_CONTROL_WIDTH.min(cx.width - 2.0 * (inset(cx) + theme::PAGE_GROUP_PADDING))
}

/// A page's heading and summary above its sections.
fn page(cx: &mut PageContext, current: &Category) -> El {
    col()
        .key(current.nav.key)
        .w_full()
        .gap(theme::PAGE_SECTION_GAP)
        .child(heading(current.nav.title, current.summary, cx))
        .children((current.sections)(cx))
}

/// The category glyph is already visible in navigation. Keep one reading edge
/// from the page title through section titles and preference labels.
pub(super) fn heading(title: &str, summary: &str, cx: &PageContext) -> El {
    col()
        .w_full()
        .px(theme::PAGE_GROUP_PADDING)
        .gap(theme::PAGE_ROW_COPY_GAP)
        .child(
            text(title)
                .role("heading")
                .font(if cx.compact {
                    theme::PAGE_CATEGORY_TITLE
                } else {
                    theme::PAGE_TITLE
                })
                .color(cx.theme.text)
                .wrap(),
        )
        .child(
            text(summary)
                .key("internal-page-description")
                .font(type_::BODY)
                .color(cx.theme.text_muted)
                .wrap(),
        )
}

/// Results and pages share one scrolling column, so whichever replaces the other starts at its
/// top instead of partway down.
pub(super) fn show_from_top(tx: &mut Tx) {
    tx.scroll_to_instant(SCROLL, 0.0, 0.0);
}

/// Empties the search, which brings back the page its results covered.
pub(super) fn clear_search(state: &mut AppState, tx: &mut Tx) {
    state.settings_search.clear();
    show_from_top(tx);
}

fn search_field(cx: &PageContext) -> El {
    let theme = cx.theme;
    let input = widgets::search_editor(
        theme,
        &cx.state.settings_search,
        SEARCH_FIELD,
        "Search settings",
        |state| &mut state.settings_search,
    )
    .on_input_change(|_: &mut AppState, tx| show_from_top(tx))
    .on_input_key(|state: &mut AppState, event, tx| match event.key {
        Key::Enter => {
            let first = search::search(&state.settings_search.text, state, CATEGORIES)
                .into_iter()
                .next();
            if let Some(hit) = first {
                state.open_setting(hit.category, hit.target, tx);
            }
            true
        }
        Key::Escape if !state.settings_search.text.is_empty() => {
            clear_search(state, tx);
            true
        }
        _ => false,
    });
    widgets::search_field(
        theme,
        input,
        SEARCH_FIELD,
        "settings-clear-search",
        !cx.state.settings_search.text.is_empty(),
        clear_search,
    )
    .fill(theme.settings_panel)
    .border(1.0, theme.separator)
}
