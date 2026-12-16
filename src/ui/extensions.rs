// SPDX-License-Identifier: GPL-3.0-only

//! Browser-owned prompts. Only the native registry can issue a token for an install or permission.

use elaris_ui::tok::{space, type_};
use elaris_ui::{El, ScrollSpec, col, row, text};
use elaris_ui_kit::{Button, ButtonVariant, Dialog};

use crate::app::AppState;
use crate::engine::ViewCommand;
use crate::tab::TabId;
use crate::ui::theme::Theme;

pub(crate) fn pick_file(state: &mut AppState, tx: &mut elaris_ui::Tx) {
    use elaris::ladybird::{ExtensionCommand, ExtensionPromptKind};
    let Some(tab) = state.browser.active_tab() else {
        return;
    };
    let Some(prompt) = tab
        .extension_prompt
        .as_ref()
        .filter(|p| p.kind == ExtensionPromptKind::File)
    else {
        return;
    };
    let token = prompt.token;
    let id = tab.id();
    if let Some(tab) = state.browser.tab_mut(id) {
        tab.extension_prompt = None;
    }
    let options = elaris_ui::FileDialogOptions {
        title: "Install Extension".into(),
        ..Default::default()
    }
    .filter("Extension", &["xpi", "zip"]);
    tx.open_file(options, move |state: &mut AppState, result, tx| {
        let command = match result {
            Ok(Some(path)) => ExtensionCommand::File(token, path),
            other => {
                if let Err(error) = other {
                    state.toasts.show(tx, error.to_string());
                }
                ExtensionCommand::Answer(token, false)
            }
        };
        state.browser.send(id, ViewCommand::Extension(command));
    });
}

pub(super) fn dialog(
    id: TabId,
    prompt: &elaris::ladybird::ExtensionPrompt,
    theme: &Theme,
    scope: Option<&str>,
    layer: &mut Vec<El>,
) {
    use elaris::ladybird::{ExtensionCommand, ExtensionPromptKind};
    let (title, action) = match prompt.kind {
        ExtensionPromptKind::File => return,
        ExtensionPromptKind::Install => ("Install extension?", "Install"),
        ExtensionPromptKind::Permission => ("Extension permissions", "Allow"),
        ExtensionPromptKind::Notice => ("Extensions", "OK"),
    };
    let token = prompt.token;
    let respond = move |accepted| {
        move |state: &mut AppState| {
            let Some(tab) = state.browser.page_mut(id) else {
                return;
            };
            if tab
                .extension_prompt
                .as_ref()
                .is_some_and(|p| p.token == token)
            {
                tab.extension_prompt = None;
                state.browser.send(
                    id,
                    ViewCommand::Extension(ExtensionCommand::Answer(token, accepted)),
                );
            }
        }
    };
    let kit = theme.kit(theme.overlay_panel);
    let mut actions = row().w_full().justify_end().gap(space::S2);
    if prompt.kind != ExtensionPromptKind::Notice {
        actions = actions.child(
            Button::new("Cancel")
                .on_press(respond(false))
                .build(&kit)
                .autofocus(),
        );
    }
    let dialog = Dialog::new(format!("extension-{}-{token}", id.raw()), title);
    let dialog = match scope {
        Some(host) => dialog.scope(host),
        None => dialog,
    };
    dialog
        .open(true)
        .fit()
        .width(440.0)
        .click_outside(false)
        .on_close(respond(false))
        .child(
            col()
                .w_full()
                .shrink()
                .min_h(0.0)
                .gap(space::S3)
                .child(
                    col()
                        .w_full()
                        .shrink()
                        .min_h(0.0)
                        .scroll(ScrollSpec::default())
                        .child(
                            text(&prompt.message)
                                .font(type_::BODY)
                                .color(theme.text)
                                .wrap(),
                        ),
                )
                .child(
                    actions.child(
                        Button::new(action)
                            .variant(ButtonVariant::Submit)
                            .on_press(respond(true))
                            .build(&kit),
                    ),
                ),
        )
        .build(&kit, layer);
}
