// SPDX-License-Identifier: GPL-3.0-only

//! The Clear Browsing Data dialog, shared by Settings and the history page.

use elaris_core::settings::BrowsingDataKind;
use elaris_ui::col;
use elaris_ui_kit::{Button, ButtonVariant, Dialog, SegmentedControl};

use crate::app::{AppState, ClearDataDialog, ClearRange};
use crate::ui::components::widgets;
use crate::ui::theme;

const DIALOG_WIDTH: f32 = 440.0;

pub(super) fn description(kind: BrowsingDataKind, range: ClearRange) -> &'static str {
    match kind {
        BrowsingDataKind::History if range == ClearRange::AllTime => {
            "Remove visits and archived tabs. Regular tabs won’t reopen on restart. Bookmarks stay saved."
        }
        BrowsingDataKind::History => "Remove visits and archived tabs. Bookmarks stay saved.",
        BrowsingDataKind::SiteData => "Remove data saved by websites. This can sign you out.",
        BrowsingDataKind::Cache => "Delete local copies of images and other page files.",
        BrowsingDataKind::DownloadHistory => {
            "Remove finished downloads from the list but keep the files."
        }
    }
}

pub(super) fn dialog(dialog: ClearDataDialog, cx: &mut super::PageContext) {
    let theme = cx.theme;
    let kit = theme.dialog_kit();
    let selected = ClearRange::ALL
        .iter()
        .position(|range| *range == dialog.range);
    let range = SegmentedControl::new(&ClearRange::ALL.map(ClearRange::label), selected)
        .label("Time range")
        .width(None)
        .on_pick(|state: &mut AppState, index, _| {
            state.update_clear_data(|dialog| dialog.range = ClearRange::ALL[index]);
        })
        .build(&kit);
    let clearing = cx.state.clearing_data();
    let options = BrowsingDataKind::ALL.map(|kind| {
        let label = kind.label();
        let control = cx.switch(
            &format!("clear-data-{}", kind.key()),
            label,
            move |s| s.clear_data.is_some_and(|dialog| dialog.selected(kind)),
            move |state, _, _| {
                state.update_clear_data(|dialog| dialog.toggle(kind));
            },
        );
        widgets::switch_setting(cx, label, description(kind, dialog.range), control)
    });
    let actions = widgets::dialog_actions(
        &kit,
        [
            Button::new("Cancel")
                .variant(ButtonVariant::Neutral)
                .on_press(|state: &mut AppState| state.clear_data = None)
                .build(&kit)
                .autofocus(),
            Button::new(if clearing {
                "Clearing…"
            } else {
                "Clear Data"
            })
            .variant(ButtonVariant::Danger)
            .disabled(clearing || !dialog.has_selection())
            .on_press_tx(AppState::confirm_clear_data)
            .build(&kit),
        ],
    );
    Dialog::new("clear-data", "Clear browsing data")
        .open(true)
        .fit()
        .width(DIALOG_WIDTH)
        .click_outside(false)
        .on_close(|state: &mut AppState| state.clear_data = None)
        .child(widgets::dialog_fields(
            "clear-data-options",
            col()
                .w_full()
                .gap(theme::PAGE_ROW_GAP)
                .child(range)
                .child(widgets::group(theme).children(widgets::padded_rows(theme, options))),
            &kit,
        ))
        .child(actions)
        .build(&kit, cx.overlays);
}
