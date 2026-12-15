// SPDX-License-Identifier: GPL-3.0-only

//! The confirmation Close Folder and Tabs asks before it closes anything.

use elaris_ui::tok::{space, type_};
use elaris_ui::{El, Tx, col, row, text};
use elaris_ui_kit::{Button, ButtonVariant, Dialog};

use crate::app::AppState;
use crate::ui::theme::{self, Theme};

pub(super) fn view(state: &AppState, theme: &Theme, overlays: &mut Vec<El>) {
    let Some(folder) = state.folder_close_prompt() else {
        return;
    };
    let Some(found) = state.browser.folder(folder) else {
        return;
    };
    let count = state.folder_close_targets(folder).len();
    let tabs = if count == 1 {
        "1 tab".to_owned()
    } else {
        format!("{count} tabs")
    };
    let kit = theme.kit(theme.overlay_panel);
    Dialog::new(
        "folder-close-confirmation",
        format!("Close \u{201c}{}\u{201d}?", found.name),
    )
    .open(true)
    .fit()
    .width(theme::PAGE_DIALOG_WIDTH)
    .click_outside(false)
    .on_close(AppState::cancel_folder_close)
    .child(
        col()
            .w_full()
            .gap(space::S3)
            .px(theme::DIALOG_INSET)
            .pb(theme::DIALOG_INSET)
            .child(
                text(format!(
                    "The folder, its subfolders and its {tabs} will close. Undo brings them back."
                ))
                .font(type_::BODY)
                .color(theme.text_muted)
                .wrap(),
            )
            .child(
                row()
                    .gap(space::S2)
                    .justify_end()
                    .child(
                        Button::new("Cancel")
                            .variant(ButtonVariant::Neutral)
                            .on_press(AppState::cancel_folder_close)
                            .build(&kit)
                            .press_on_return(),
                    )
                    .child(
                        Button::new("Close Folder")
                            .variant(ButtonVariant::Danger)
                            .on_press_tx(move |state: &mut AppState, tx: &mut Tx| {
                                state.close_folder(folder, tx);
                            })
                            .build(&kit)
                            .autofocus()
                            .default_button(),
                    ),
            ),
    )
    .build(&kit, overlays);
}
