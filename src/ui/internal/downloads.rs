// SPDX-License-Identifier: GPL-3.0-only

//! The Downloads page: every transfer, running ones first, with a filter. The sidebar panel stays
//! the quick view; this is where a long list is searched and managed.

use elaris_ui::{El, Key, TextEdit};

use crate::app::AppState;
use crate::ui::components::widgets;
use crate::ui::downloads::{empty_detail, list};
use crate::ui::{DOWNLOADS_SCROLL, DOWNLOADS_SEARCH, icons};

use super::PageContext;
use super::layout::PageLayout;

pub(super) fn view(cx: &mut PageContext) -> PageLayout {
    let (state, theme) = (cx.state, cx.theme);
    let filter = cx.route.query().unwrap_or_default();
    let rows = state.downloads_page.rows(&state.browser, filter);
    let (total, active) = (rows.transfers.len(), rows.active);
    let filtering = !filter.trim().is_empty();

    let content = if total == 0 {
        empty(filtering, cx)
    } else {
        let list = list::page(rows, theme, cx.reduced_motion, cx.narrow());
        widgets::section_frame(theme).child(widgets::group(theme).child(list))
    };
    let mut summary = match (total, filtering) {
        (0, _) => "Search by name or site.".to_owned(),
        (1, true) => "1 match".to_owned(),
        (_, true) => format!("{total} matches"),
        (1, false) => "1 download".to_owned(),
        (_, false) => format!("{total} downloads"),
    };
    if active > 0 && !cx.narrow() {
        summary.push_str(&format!(" · {active} in progress"));
    }
    if state.browser.private {
        if cx.narrow() || total == 0 {
            summary = "Private session".to_owned();
        } else {
            summary.push_str(" · Private session");
        }
    }
    PageLayout::new(DOWNLOADS_SCROLL, content)
        .description(summary)
        .toolbar(search(cx))
}

fn empty(filtering: bool, cx: &PageContext) -> El {
    if filtering {
        return widgets::list_message(
            &icons::SEARCH,
            "No matching downloads",
            "Check the spelling or try a shorter search.",
            cx,
        )
        .child(
            cx.clear_search_button(
                "Clear Search",
                DOWNLOADS_SEARCH,
                AppState::clear_downloads_filter,
            )
            .key("downloads-empty-clear"),
        );
    }
    let detail = empty_detail(cx.state.browser.private);
    widgets::list_message(&icons::DOWNLOAD, "No downloads yet", detail, cx).key("downloads-empty")
}

fn search(cx: &PageContext) -> El {
    let tab = cx.tab;
    let inactive;
    let input = if cx.side == cx.state.browser.focused_side() {
        &cx.state.downloads_page.input
    } else {
        inactive = TextEdit::new(cx.route.query().unwrap_or_default());
        &inactive
    };
    let field = widgets::search_editor(
        cx.theme,
        input,
        DOWNLOADS_SEARCH,
        "Search downloads",
        |state| &mut state.downloads_page.input,
    )
    .on_focus_change(move |state: &mut AppState, focused, _| {
        if focused
            && state
                .browser
                .active_tab()
                .is_some_and(|active| active.id() != tab)
        {
            state.activate(tab);
        }
    })
    .on_input_change(AppState::downloads_filter_changed)
    .on_input_key(|_: &mut AppState, event, tx| {
        if event.key == Key::Escape {
            tx.focus(crate::ui::VIEWPORT, false);
            true
        } else {
            false
        }
    });
    cx.search_field(
        field,
        DOWNLOADS_SEARCH,
        "downloads-search-clear",
        !input.text.is_empty(),
        AppState::clear_downloads_filter,
    )
}
