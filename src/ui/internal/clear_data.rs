// SPDX-License-Identifier: GPL-3.0-only

//! The Clear Browsing Data dialog, shared by Settings and the history page.

use elaris_core::settings::BrowsingDataKind;
use elaris_ui::tok::type_;
use elaris_ui::{col, row, text};
use elaris_ui_kit::{Button, ButtonVariant, Dialog, SegmentedControl};

use crate::app::{AppState, ClearDataDialog, ClearRange};
use crate::ui::components::widgets;
use crate::ui::theme;

const DIALOG_WIDTH: f32 = 440.0;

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
    let mut option = |kind: BrowsingDataKind| {
        let label = kind.label();
        row()
            .w_full()
            .center_y()
            .child(text(label).font(type_::BODY).color(theme.text).grow(1.0))
            .child(cx.switch(
                &format!("clear-data-{}", kind.key()),
                label,
                move |s| s.clear_data.is_some_and(|dialog| dialog.selected(kind)),
                move |state, _, _| {
                    state.update_clear_data(|dialog| dialog.toggle(kind));
                },
            ))
    };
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
        .child(
            col()
                .w_full()
                .shrink()
                .min_h(0.0)
                .scroll(elaris_ui::ScrollSpec::default())
                .px(theme::DIALOG_INSET)
                .gap(theme::PAGE_ROW_GAP)
                .child(range)
                .child(option(BrowsingDataKind::History))
                .child(option(BrowsingDataKind::SiteData))
                .child(option(BrowsingDataKind::Cache))
                .child(option(BrowsingDataKind::DownloadHistory)),
        )
        .child(actions)
        .build(&kit, cx.overlays);
}
