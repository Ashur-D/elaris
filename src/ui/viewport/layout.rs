// SPDX-License-Identifier: GPL-3.0-only

mod grid;

use super::arrange;
use super::divider::preview_divider;
use super::overlay::{indicator, labeled_indicator};
use super::panel::Panel;
use super::panes::DropPreview;
use crate::app::AppState;
use crate::browser::split;
use crate::ui::theme::{self, Theme};
use elaris_ui::El;

fn slot(panel: El, weight: f32) -> El {
    panel.w(0.0).grow(weight).min_w(0.0).h_full().min_h(0.0)
}

fn page_layout(state: &AppState) -> El {
    elaris_ui::row()
        .key("page-layout")
        // Switching to an internal page reparents the layout. A fading parent
        // would keep the outgoing pane alive even with its own transition disabled.
        .transition(elaris_ui::Transition::none())
        .scale(
            if state.browser.peek.is_some() && state.browser.extension_popup().is_none() {
                theme::PEEK_BACKGROUND_SCALE
            } else {
                1.0
            },
        )
        .w_full()
        .h_full()
        .min_w(0.0)
        .on_layout_tx(|state: &mut AppState, rect, tx| {
            if state.split_rect == rect {
                tx.live_only();
            } else {
                // Refresh chrome that depends on the measured pane geometry.
                tx.wake_after(std::time::Duration::ZERO);
            }
            state.split_rect = rect;
            state.browser.set_viewport([rect[2], rect[3]]);
        })
        .h(0.0)
        .grow(1.0)
        .min_h(0.0)
}

pub(super) fn view(
    state: &AppState,
    cx: &mut elaris_ui::Cx<AppState>,
    theme: &Theme,
    overlays: &mut Vec<El>,
    reduced_motion: bool,
    radius: f32,
) -> El {
    let panes = state.browser.visible_tabs();
    let preview = state.split_preview;
    let split = state.browser.displayed_split();
    let layout = page_layout(state);
    let panel = Panel::new(state, theme, radius, split.is_some());
    let preview_side = match preview {
        Some(DropPreview::Side(side)) => Some(side),
        _ => None,
    };
    // A split's row over the page lights the whole page, which that split would replace.
    let page_preview = (preview == Some(DropPreview::Page)).then(|| {
        let [_, _, width, height] = state.split_rect;
        indicator(theme, radius)
            .key("page-drop-preview")
            .absolute(0.0, 0.0)
            .size(width, height)
    });
    let Some(split) = split else {
        let page = slot(panel.view(panes[0], 0, cx, overlays, reduced_motion), 1.0);
        let preview_pane = || slot(panel.preview(), 1.0);
        let layout = match preview_side {
            Some(0) => layout
                .child(preview_pane())
                .child(preview_divider(state, theme))
                .child(page),
            Some(1) => layout
                .child(page)
                .child(preview_divider(state, theme))
                .child(preview_pane()),
            _ => layout.child(page),
        };
        return layout.children(page_preview);
    };
    let append_preview = (preview_side == Some(panes.len())).then(|| {
        let [_, _, width, height] = state.split_rect;
        let [x, y, w, h] = split
            .grown()
            .pane_rect([0.0, 0.0, width, height], panes.len());
        labeled_indicator(theme, radius, "Add Pane")
            .key("split-add-preview")
            .absolute(x, y)
            .size(w, h)
            .border(2.0, theme.focus)
    });
    arrange::card(state, theme, overlays);
    let arranging = arrange::preview(state, &split, theme, radius, reduced_motion);
    let layout = grid::view(layout, state, theme, &split, |side| {
        panel.view(panes[side], side, cx, overlays, reduced_motion)
    });
    layout
        .children(add_split_pane_button(state, theme))
        .children(arranging)
        .children(append_preview)
        .children(page_preview)
}

fn add_split_pane_button(state: &AppState, theme: &Theme) -> Option<El> {
    let split = state.browser.displayed_split()?;
    let room = split.pane_count < state.browser.split_view_limit.min(split::MAX_PANES);
    (room && !split.panes().contains(&None)).then(|| {
        crate::ui::components::controls::floating_icon_button(
            "add-split-pane",
            "Add Pane",
            &crate::ui::icons::PLUS,
            theme::ICON_BUTTON,
            theme,
        )
        .pin(
            None,
            Some(theme::VIEWPORT_INSET),
            Some(theme::VIEWPORT_INSET),
            None,
        )
        .on_press_tx(|state: &mut AppState, tx| state.add_split_pane(false, tx))
    })
}
