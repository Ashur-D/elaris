// SPDX-License-Identifier: GPL-3.0-only

//! The Downloads page: every transfer, running ones first, with a filter. The sidebar panel stays
//! the quick view; this is where a long list is searched and managed.

use elaris_core::downloads::Download;
use elaris_ui::{El, Key, col, row};
use elaris_ui_kit::{Button, ButtonVariant};

use crate::app::AppState;
use crate::app::downloads_page::PAGE_SIZE;
use crate::ui::components::widgets;
use crate::ui::downloads::download_row;
use crate::ui::theme::{self, Theme};
use crate::ui::{DOWNLOADS_SCROLL, DOWNLOADS_SEARCH, icons};

use super::PageContext;
use super::layout::PageLayout;

const SEARCH_WIDTH: f32 = 520.0;

pub(super) fn view(cx: &mut PageContext) -> PageLayout {
    let (state, theme) = (cx.state, cx.theme);
    let page = &state.downloads_page;
    let filter = state.downloads_route_filter().unwrap_or_default();
    let found = state.browser.search_downloads(filter, page.limit());
    let filtering = !filter.trim().is_empty();

    let mut content = col()
        .key("downloads-content")
        .w_full()
        .gap(theme::PAGE_SECTION_GAP);
    if found.rows.is_empty() {
        content = content.child(empty(state, filtering, cx));
    } else {
        let (active, finished) = found.rows.split_at(found.active.min(found.rows.len()));
        let earlier = if state.browser.private {
            "This session"
        } else {
            "Earlier"
        };
        for (title, rows) in [("In progress", active), (earlier, finished)] {
            if !rows.is_empty() {
                content = content.child(section(state, title, rows, theme, cx.reduced_motion));
            }
        }
        if found.total > found.rows.len() {
            let more = (found.total - found.rows.len()).min(PAGE_SIZE);
            content = content.child(
                row().w_full().justify_center().child(
                    Button::new(format!("Show {more} more"))
                        .variant(ButtonVariant::Ghost)
                        .on_press(|state: &mut AppState| {
                            let shown = state.downloads_page.limit();
                            state.downloads_page.shown = shown + PAGE_SIZE;
                        })
                        .build(&cx.kit),
                ),
            );
        }
    }
    PageLayout::new(DOWNLOADS_SCROLL, &icons::DOWNLOAD, content)
        .description(summary(state, found.total, found.active, filtering))
        .toolbar(search(state, theme))
}

fn summary(state: &AppState, total: usize, active: usize, filtering: bool) -> String {
    let noun = |count: usize| if count == 1 { "download" } else { "downloads" };
    match (total, active, filtering) {
        (0, _, false) if state.browser.private => "Not saved in private windows.".into(),
        (0, _, false) => "Files you download appear here.".into(),
        (0, _, true) => "Nothing matches your filter.".into(),
        (total, 0, false) => format!("{total} {}", noun(total)),
        (total, active, false) => format!("{total} {}, {active} in progress", noun(total)),
        (total, _, true) => format!("{total} matching {}", noun(total)),
    }
}

fn section(state: &AppState, title: &str, rows: &[Download], theme: &Theme, reduced: bool) -> El {
    let list = widgets::group(theme)
        .role("list")
        .label(title.to_owned())
        .children(
            rows.iter()
                .map(|download| download_row(state, download, theme, reduced, false)),
        );
    widgets::section(format!("downloads-section-{title}"), title, theme, list)
}

fn empty(state: &AppState, filtering: bool, cx: &PageContext) -> El {
    let theme = cx.theme;
    if filtering {
        return widgets::message(
            &icons::SEARCH,
            "No matching downloads",
            "Try another name or site.",
            theme,
        )
        .child(
            Button::new("Clear Filter")
                .variant(ButtonVariant::Ghost)
                .on_press_tx(AppState::clear_downloads_filter)
                .build(&cx.kit),
        );
    }
    let detail = if state.browser.private {
        "Files you download in this private window appear here until it closes."
    } else {
        "Files you download appear here."
    };
    widgets::message(&icons::DOWNLOAD, "No downloads yet", detail, theme).key("downloads-empty")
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
