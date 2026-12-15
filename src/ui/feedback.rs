// SPDX-License-Identifier: GPL-3.0-only

use elaris_ui::tok::{space, type_};
use elaris_ui::{El, col, row, text};
use elaris_ui_kit::{Button, ButtonVariant, Dialog, SegmentedControl, Switch, TextArea, TextInput};

use crate::app::{AppState, feedback};
use crate::ui::{
    components::controls,
    icons,
    theme::{self, Theme},
};

pub(super) fn trigger(state: &AppState, theme: &Theme) -> Option<El> {
    feedback::available(state).then(|| {
        controls::icon_button(
            "sidebar-feedback",
            "Send feedback",
            &icons::FEEDBACK,
            theme::ICON_BUTTON,
            theme,
        )
        .on_press(feedback::open)
    })
}

pub(super) fn view(state: &AppState, theme: &Theme, overlays: &mut Vec<El>) {
    let report = &state.feedback;
    if !report.open || !feedback::available(state) {
        return;
    }
    let kit = theme.kit(theme.overlay_panel);
    let content = match &report.result {
        Some(Ok(url)) => {
            let url = url.clone();
            let copy = url.clone();
            let link = url.clone();
            col()
                .w_full()
                .gap(space::S3)
                .child(
                    text("Your public GitHub issue was created.")
                        .color(theme.text)
                        .wrap(),
                )
                .child(text(url).color(theme.text_muted).wrap())
                .child(
                    row()
                        .w_full()
                        .gap(space::S2)
                        .justify_end()
                        .child(
                            Button::new("Copy link")
                                .on_press_tx(move |_: &mut AppState, tx| tx.copy(&copy))
                                .build(&kit),
                        )
                        .child(
                            Button::new("View issue")
                                .variant(ButtonVariant::Submit)
                                .on_press(move |state: &mut AppState| {
                                    let _ = state.open_tab_in_front(&link);
                                    feedback::close(state);
                                })
                                .build(&kit),
                        ),
                )
        }
        _ => {
            let kind =
                SegmentedControl::new(&["Bug", "Suggestion"], Some(usize::from(report.suggestion)))
                    .label("Feedback type")
                    .on_pick(|state: &mut AppState, index, _| {
                        if !state.feedback.sending {
                            state.feedback.suggestion = index == 1;
                        }
                    })
                    .build(&kit);
            let title = TextInput::new(&report.title)
                .label("Title")
                .placeholder("Short title (100 characters max)")
                .width(None)
                .read_only(report.sending)
                .on_edit(|state: &mut AppState| &mut state.feedback.title)
                .build(&kit)
                .key("feedback-title")
                .autofocus();
            let description = TextArea::new(&report.description)
                .label("Description")
                .placeholder("What happened, or what would you change?")
                .width(None)
                .read_only(report.sending)
                .on_edit(|state: &mut AppState| &mut state.feedback.description)
                .build(&kit)
                .key("feedback-description");
            let consent = "I understand this will be public on GitHub.";
            let consent_row = row()
                .w_full()
                .gap(space::S2)
                .center_y()
                .child(
                    text(consent)
                        .font(type_::BODY)
                        .color(theme.text)
                        .wrap()
                        .grow(1.0),
                )
                .child(
                    Switch::new(report.consent)
                        .standard()
                        .label(consent)
                        .hide_label()
                        .on_toggle(|state: &mut AppState| {
                            if !state.feedback.sending {
                                state.feedback.consent = !state.feedback.consent;
                            }
                        })
                        .build(&kit),
                );
            let error = match report.result {
                Some(Err(error)) => Some(
                    text(error)
                        .font(type_::BODY)
                        .color(theme.danger)
                        .wrap()
                        .role("alert"),
                ),
                _ => None,
            };
            col().w_full().gap(space::S3)
                .child(text("This creates a public GitHub issue. Don’t include private links, account details or other sensitive information.").font(type_::BODY).color(theme.text_muted).wrap())
                .child(kind)
                .child(title)
                .child(description)
                .child(text(format!("Included: Elaris {} on {}. No browsing data or logs.", feedback::VERSION, feedback::OS)).font(type_::LABEL).color(theme.text_muted).wrap())
                .child(consent_row)
                .children(error)
                .child(row().w_full().gap(space::S2).justify_end()
                    .child(Button::new("Close").on_press(feedback::close).build(&kit))
                    .child(Button::new(if report.sending { "Sending…" } else { "Create public issue" })
                        .variant(ButtonVariant::Submit)
                        .disabled(!report.can_submit())
                        .on_press(feedback::submit)
                        .build(&kit)))
        }
    };
    Dialog::new("feedback", "Send feedback")
        .open(true)
        .fit()
        .width(440.0)
        .click_outside(false)
        .on_close(feedback::close)
        .child(
            col()
                .w_full()
                .px(theme::PAGE_SECTION_GAP)
                .pb(theme::PAGE_SECTION_GAP)
                .child(content),
        )
        .build(&kit, overlays);
}
