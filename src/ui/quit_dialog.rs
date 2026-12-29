// SPDX-License-Identifier: GPL-3.0-only

//! The confirmation Linux asks before the last window closes with tabs open. macOS asks through
//! the native quit alert, so only Linux sets `quit_confirmation`; the view itself is shared so
//! every platform type-checks and can capture it.

use elaris_ui::El;
use elaris_ui_kit::{Button, ButtonVariant, Dialog};

use crate::app::AppState;
use crate::ui::components::widgets;
use crate::ui::theme::{self, Theme};

pub(super) fn view(state: &AppState, theme: &Theme, overlays: &mut Vec<El>) {
    if !state.quit_confirmation {
        return;
    }
    let count = state.browser.tabs().len();
    let label = if count == 1 {
        "1 tab".to_owned()
    } else {
        format!("{count} tabs")
    };
    let kit = theme.dialog_kit();
    Dialog::new("quit-confirmation", "Quit Elaris?")
        .open(true)
        .fit()
        .width(theme::PAGE_DIALOG_WIDTH)
        .click_outside(false)
        .on_close(|state: &mut AppState| state.quit_confirmation = false)
        .child(widgets::dialog_message(
            theme,
            format!("You have {label} open."),
        ))
        .child(widgets::dialog_actions(
            &kit,
            [
                Button::new("Cancel")
                    .variant(ButtonVariant::Neutral)
                    .on_press(|state: &mut AppState| state.quit_confirmation = false)
                    .build(&kit)
                    .press_on_return(),
                Button::new("Quit Elaris")
                    .variant(ButtonVariant::Danger)
                    .on_press_tx(AppState::confirm_window_close)
                    .build(&kit)
                    .autofocus()
                    .default_button(),
            ],
        ))
        .build(&kit, overlays);
}
