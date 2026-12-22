// SPDX-License-Identifier: GPL-3.0-only

use elaris::engine_api::{DatalistSuggestion, FormPicker};
use elaris_ui::{Align, El, GrowthSpec, Side, col, el, text, tok::type_};
use elaris_ui_kit::popover::fit_scroll;

use super::{ActivePicker, reply};
use crate::app::AppState;
use crate::ui::{
    components::{controls, surface, widgets},
    theme::{self, Theme},
    viewport,
};

#[cfg(test)]
mod tests;

const ANCHOR: &str = "page-datalist-input";

fn suggestion(state: &AppState, index: usize) -> Option<&DatalistSuggestion> {
    match &state.form_picker.as_ref()?.picker {
        FormPicker::Datalist { rows, .. } => rows.get(index),
        _ => None,
    }
}

fn key(item: &DatalistSuggestion) -> String {
    format!("page-suggestion-{}", item.id)
}

pub(super) fn view(
    state: &AppState,
    active: &ActivePicker,
    rows: &[DatalistSuggestion],
    [x, y, width, height]: [f32; 4],
    theme: &Theme,
    overlays: &mut Vec<El>,
) {
    let (tab, request_id) = (active.tab, active.request_id);
    overlays.push(
        el().key(ANCHOR)
            .absolute(x, y)
            .size(width, height)
            .instant_changes(),
    );
    let width = width.clamp(theme::MENU_MIN_WIDTH, 480.0);
    let selected = rows.iter().find(|item| item.highlighted).map(key);
    let row_theme = theme.clone();
    let list = col()
        .key("page-suggestions")
        .w_full()
        .growth(GrowthSpec::default())
        .virtual_rows(
            rows.len(),
            theme::MENU_ROW_HEIGHT,
            |state: &AppState, index| {
                suggestion(state, index)
                    .map_or_else(|| format!("missing-{index}"), key)
                    .into()
            },
            move |state: &AppState, index| {
                let Some(item) = suggestion(state, index) else {
                    return el();
                };
                let id = item.id;
                option(item, width, &row_theme).on_background_press(move |state: &mut AppState| {
                    reply(state, tab, request_id, Some(id.to_string().into_bytes()));
                })
            },
        )
        .reveal_selected(true)
        .virtual_selected_row(selected.as_deref());
    let mut panel = surface::popover(
        widgets::block_pointer(col()),
        theme::MENU_RADIUS,
        theme.overlay_panel,
        theme,
    )
    .key("page-datalist")
    .role("listbox")
    .label("Suggestions")
    .w(width)
    .min_h(0.0)
    .padding(theme::MENU_INSET)
    .preserve_focus_on_press(true)
    .instant_changes()
    .anchored_fit(ANCHOR, Side::Bottom, Align::Start, theme::MENU_GAP)
    .anchored_in(viewport::page_focus_key(&state.browser))
    .on_any_press(move |state: &mut AppState, _, point, _| {
        if !(0.0..point.w).contains(&point.x) || !(0.0..point.h).contains(&point.y) {
            reply(state, tab, request_id, None);
        }
    })
    .child(fit_scroll(list).h(rows.len().min(8) as f32 * theme::MENU_ROW_HEIGHT));
    if let Some(key) = selected {
        panel = panel.active_descendant(key);
    }
    overlays.push(panel);
}

fn option(item: &DatalistSuggestion, width: f32, theme: &Theme) -> El {
    let has_label = !item.label.is_empty() && item.label != item.value;
    let mut entry = controls::result_row(theme, item.highlighted, theme::MENU_ITEM_RADIUS)
        .role("option")
        .label(if has_label {
            format!("{}, {}", item.value, item.label)
        } else {
            item.value.clone()
        })
        .focus_selected(item.highlighted)
        .h(theme::MENU_ROW_HEIGHT)
        .px(theme::MENU_ROW_PADDING)
        .gap(theme::MENU_ICON_GAP)
        .child(
            text(item.value.clone())
                .font(type_::BODY)
                .color(theme.text)
                .single_line()
                .grow(1.0)
                .min_w(0.0)
                .truncate(),
        );
    if has_label {
        entry = entry.child(
            text(item.label.clone())
                .font(type_::LABEL)
                .color(theme.text_muted)
                .single_line()
                .max_w(width * 0.4)
                .truncate(),
        );
    }
    entry
}
