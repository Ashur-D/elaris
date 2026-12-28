// SPDX-License-Identifier: GPL-3.0-only

//! The Downloads page: every transfer, running ones first, with a filter. The sidebar panel stays
//! the quick view; this is where a long list is searched and managed.

use elaris_ui::{El, Key};
use elaris_ui_kit::{Button, ButtonVariant};

use crate::app::AppState;
use crate::ui::components::widgets;
use crate::ui::downloads::list;
use crate::ui::theme::Theme;
use crate::ui::{DOWNLOADS_SCROLL, DOWNLOADS_SEARCH, icons};

use super::PageContext;
use super::layout::PageLayout;

const SEARCH_WIDTH: f32 = 520.0;

pub(super) fn view(cx: &mut PageContext) -> PageLayout {
    let (state, theme) = (cx.state, cx.theme);
    let filter = cx.route.query().unwrap_or_default();
    let rows = state.downloads_page.rows(&state.browser, filter);
    let (total, active) = (rows.transfers.len(), rows.active);
    let filtering = !filter.trim().is_empty();

    let content = if total == 0 {
        empty(state, filtering, cx)
    } else {
        widgets::group(theme).child(list::page(rows, theme, cx.reduced_motion, cx.narrow()))
    };
    PageLayout::new(DOWNLOADS_SCROLL, &icons::DOWNLOAD, content)
        .description(summary(state, total, active, filtering))
        .toolbar(search(state, theme))
}

fn summary(state: &AppState, total: usize, active: usize, filtering: bool) -> String {
    let noun = |count: usize| if count == 1 { "download" } else { "downloads" };
    match (total, active, filtering) {
        (0, _, false) if state.browser.private => "Not saved in private windows.".into(),
        (0, _, false) => "Everything you download, in one place.".into(),
        (0, _, true) => "Nothing matches your filter.".into(),
        (total, 0, false) => format!("{total} {}", noun(total)),
        (total, active, false) => format!("{total} {}, {active} in progress", noun(total)),
        (total, _, true) => format!("{total} matching {}", noun(total)),
    }
}

fn empty(state: &AppState, filtering: bool, cx: &PageContext) -> El {
    if filtering {
        return widgets::list_message(
            &icons::SEARCH,
            "No matching downloads",
            "Try another name or site.",
            cx,
        )
        .child(
            Button::new("Clear Filter")
                .variant(ButtonVariant::Neutral)
                .on_press_tx(AppState::clear_downloads_filter)
                .build(&cx.kit),
        );
    }
    let detail = if state.browser.private {
        "Files you download in this private window appear here until it closes."
    } else {
        "Files you download appear here."
    };
    widgets::list_message(&icons::DOWNLOAD, "No downloads yet", detail, cx).key("downloads-empty")
}

fn search(state: &AppState, theme: &Theme) -> El {
    let field = widgets::search_editor(
        theme,
        &state.downloads_page.input,
        DOWNLOADS_SEARCH,
        "Filter downloads",
        |state| &mut state.downloads_page.input,
    )
    .on_input_change(AppState::downloads_filter_changed)
    .on_input_key(|_: &mut AppState, event, tx| {
        if event.key == Key::Escape {
            tx.focus(crate::ui::VIEWPORT, false);
            true
        } else {
            false
        }
    });
    widgets::search_field(
        theme,
        field,
        DOWNLOADS_SEARCH,
        "downloads-search-clear",
        !state.downloads_page.input.text.is_empty(),
        AppState::clear_downloads_filter,
    )
    .max_w(SEARCH_WIDTH)
    .shrink()
}
