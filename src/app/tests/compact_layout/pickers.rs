// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use crate::engine::{Command, Engine, FakeEngine, ViewCommand};
use elaris::engine_api::FormPicker;

#[test]
fn six_week_calendar_fits_during_the_transition_to_full_size_controls() {
    let (mut ui, _engine) = picker(
        FormPicker::Date {
            input_type: "date".into(),
            value: "2026-03-15".into(),
            minimum: String::new(),
            maximum: String::new(),
        },
        false,
    );
    for height in [360., 420., 436., 452., 464., 520.] {
        ui.set_viewport((theme::WINDOW_MIN_SIZE.0, height), 1.0);
        ui.frame(0.0);
        ui.frame(1.0);
        ui.frame(0.0);
        let days = ui
            .elements()
            .into_iter()
            .filter(|e| {
                e.role == "button"
                    && !e.exiting
                    && e.label
                        .as_deref()
                        .is_some_and(|s| s.starts_with("2026-03-"))
            })
            .collect::<Vec<_>>();
        assert_eq!(days.len(), 31);
        for day in days {
            inside(day.rect, day.visible);
        }
    }
}

#[test]
fn mini_color_picker_has_full_size_targets_and_applies_the_chosen_swatch() {
    let (mut ui, fake) = picker(
        FormPicker::Color {
            value: "#fe1234".into(),
        },
        true,
    );
    let mut labels = Vec::new();
    for swatch in ui
        .elements()
        .into_iter()
        .filter(|e| e.role == "button" && e.label.as_deref().is_some_and(|s| s.starts_with('#')))
    {
        assert!(
            swatch.visible[2] >= 24.0 && swatch.visible[3] >= 24.0,
            "{:?}",
            swatch.visible
        );
        labels.push(swatch.label.unwrap());
    }
    assert_eq!(labels.len(), 12);
    let last = &labels[11];
    click(&mut ui, last);
    click(&mut ui, "Apply");
    assert!(fake.commands.try_iter().any(|command| matches!(command,
        Command::View(_, ViewCommand::ReplyToPicker { request_id: 11, response: Some(bytes) }) if bytes == last.as_bytes()
    )));
}

fn picker(request: FormPicker, mini: bool) -> (Runtime<AppState>, FakeEngine) {
    let mut state = AppState::new(Some("https://one.example/"));
    state.mini = mini;
    state.sidebar.collapsed = mini;
    let (engine, fake) = Engine::fake();
    state.browser.connect(engine);
    let tab = state.browser.active_tab().unwrap().id();
    let mut polled = crate::browser::Polled::default();
    polled.form_pickers.push((tab, Some((11, request))));
    crate::ui::form_picker::poll(&mut state, &mut polled, &mut Tx::default());
    let size = if mini {
        theme::MINI_WINDOW_MIN_SIZE
    } else {
        theme::WINDOW_MIN_SIZE
    };
    (scene(state, size), fake)
}

fn click(ui: &mut Runtime<AppState>, name: &str) {
    let [x, y, w, h] = button(ui, name);
    let (x, y) = (x + w / 2.0, y + h / 2.0);
    ui.pointer_move(x, y);
    ui.pointer_down(x, y);
    ui.pointer_up(x, y);
    ui.frame(0.0);
    ui.frame(1.0);
}

#[test]
fn the_last_week_of_a_six_week_calendar_can_be_selected_and_applied() {
    for mini in [false, true] {
        let (mut ui, fake) = picker(
            FormPicker::Date {
                input_type: "date".into(),
                value: "2026-03-15".into(),
                minimum: String::new(),
                maximum: String::new(),
            },
            mini,
        );
        let dialog = ui.presented("page-form-picker-dialog").unwrap().0;
        for name in ["Clear", "Cancel", "Apply", "Previous month", "Next month"] {
            inside(button(&ui, name), dialog);
        }
        let day = ui
            .elements()
            .into_iter()
            .find(|e| e.label.as_deref() == Some("2026-03-01"))
            .unwrap();
        inside(day.rect, day.visible);
        let [x, y, w, h] = dialog;
        ui.wheel(x + w / 2.0, y + h / 2.0, -1000.0);
        ui.frame(0.0);
        ui.frame(1.0);
        ui.frame(0.0);
        let last = button(&ui, "2026-03-31");
        inside(last, dialog);
        assert!(last[1] + last[3] <= button(&ui, "Apply")[1]);
        click(&mut ui, "2026-03-31");
        click(&mut ui, "Apply");
        assert!(fake.commands.try_iter().any(|command| matches!(command,
            Command::View(_, ViewCommand::ReplyToPicker { request_id: 11, response: Some(bytes) }) if bytes == b"2026-03-31"
        )));
    }
}

#[test]
fn mini_color_picker_keeps_apply_and_cancel_visible() {
    let (ui, _) = picker(
        FormPicker::Color {
            value: "#fe1234".into(),
        },
        true,
    );
    let dialog = ui.presented("page-form-picker-dialog").unwrap().0;
    for name in ["Cancel", "Apply"] {
        inside(button(&ui, name), dialog);
    }
    let swatches: Vec<_> = ui
        .elements()
        .into_iter()
        .filter(|e| e.role == "button" && e.label.as_deref().is_some_and(|s| s.starts_with('#')))
        .collect();
    assert_eq!(swatches.len(), 12);
    for swatch in swatches {
        inside(swatch.rect, swatch.visible);
    }
}

#[test]
fn a_press_on_apply_does_not_submit_a_replacement_picker() {
    let color = |value: &str| FormPicker::Color {
        value: value.into(),
    };
    let (mut ui, fake) = picker(color("#0080ff"), true);
    let tab = ui.state.browser.active_tab().unwrap().id();
    let [x, y, w, h] = button(&ui, "Apply");
    let (x, y) = (x + w / 2.0, y + h / 2.0);
    ui.pointer_move(x, y);
    ui.pointer_down(x, y);
    ui.frame(0.0);
    ui.update(move |state, tx| {
        let mut polled = crate::browser::Polled::default();
        polled
            .form_pickers
            .extend([(tab, None), (tab, Some((12, color("#ff8000"))))]);
        crate::ui::form_picker::poll(state, &mut polled, tx);
    });
    ui.frame(0.0);
    ui.pointer_up(x, y);
    ui.frame(0.0);
    ui.frame(1.0);
    assert!(ui.state.form_picker.is_some());
    assert!(
        !fake
            .commands
            .try_iter()
            .any(|command| matches!(command, Command::View(_, ViewCommand::ReplyToPicker { .. })))
    );
    click(&mut ui, "Apply");
    assert!(fake.commands.try_iter().any(|command| matches!(command,
        Command::View(_, ViewCommand::ReplyToPicker { request_id: 12, response: Some(bytes) }) if bytes == b"#ff8000"
    )));
}

fn file_picker_window(mini: bool) -> (Runtime<AppState>, FakeEngine, crate::tab::TabId) {
    let mut state = AppState::new(Some("https://one.example/"));
    state.mini = mini;
    state.sidebar.collapsed = mini;
    let (engine, fake) = Engine::fake();
    state.browser.connect(engine);
    let tab = state.browser.active_tab().unwrap().id();
    let size = if mini {
        theme::MINI_WINDOW_MIN_SIZE
    } else {
        theme::WINDOW_MIN_SIZE
    };
    (scene(state, size), fake, tab)
}

fn poll_file_picker(
    ui: &mut Runtime<AppState>,
    tab: crate::tab::TabId,
    request: Option<(u64, FormPicker)>,
) {
    ui.update(move |state, tx| {
        let mut polled = crate::browser::Polled::default();
        polled.form_pickers.push((tab, request));
        crate::ui::form_picker::poll(state, &mut polled, tx);
    });
    ui.frame(0.0);
    ui.frame(1.0);
    ui.frame(0.0);
}

fn picker_replies(fake: &FakeEngine) -> Vec<(crate::tab::TabId, u64, Option<Vec<u8>>)> {
    fake.commands
        .try_iter()
        .filter_map(|command| match command {
            Command::View(
                tab,
                ViewCommand::ReplyToPicker {
                    request_id,
                    response,
                },
            ) => Some((tab, request_id, response)),
            _ => None,
        })
        .collect()
}

#[test]
fn multi_file_upload_opens_native_dialog_and_encodes_selected_paths() {
    let accept = ["pdf", "image/*", "video/mp4"].map(str::to_owned).to_vec();
    for mini in [false, true] {
        let (mut ui, fake, tab) = file_picker_window(mini);
        ui.update(|_, tx| tx.focus("reload", true));
        ui.frame(0.0);
        assert_eq!(ui.presented_focus_key(), Some("reload"));

        poll_file_picker(
            &mut ui,
            tab,
            Some((
                11,
                FormPicker::File {
                    accept: accept.clone(),
                    multiple: true,
                },
            )),
        );
        assert!(ui.presented("page-upload-files-dialog").is_none());
        assert!(ui.file_dialog_multiple());
        let (kind, options) = ui.file_dialog().unwrap();
        assert_eq!(kind, elaris_ui::FileDialogKind::Open);
        assert_eq!(options.title, "Choose files to upload");
        assert_eq!(options.filters, [("Accepted files".into(), accept.clone())]);

        ui.resolve_file_dialog_files(Some(vec!["/tmp/a.pdf".into(), "/tmp/b.png".into()]))
            .unwrap();
        ui.frame(0.0);
        ui.frame(1.0);
        ui.frame(0.0);

        assert!(ui.state.form_picker.is_none());
        assert_eq!(
            picker_replies(&fake),
            [(tab, 11, Some(b"/tmp/a.pdf\0/tmp/b.png".to_vec()))]
        );
        assert_eq!(
            ui.presented_focus_key(),
            Some(crate::ui::viewport::page_focus_key(&ui.state.browser))
        );
    }
}

#[test]
fn single_file_upload_keeps_single_select_native_dialog() {
    let accept = vec!["image/png".to_owned()];
    let (mut ui, fake, tab) = file_picker_window(false);
    ui.update(|_, tx| tx.focus("reload", true));
    ui.frame(0.0);

    poll_file_picker(
        &mut ui,
        tab,
        Some((
            14,
            FormPicker::File {
                accept: accept.clone(),
                multiple: false,
            },
        )),
    );
    assert!(ui.presented("page-upload-files-dialog").is_none());
    assert!(!ui.file_dialog_multiple());
    let (kind, options) = ui.file_dialog().unwrap();
    assert_eq!(kind, elaris_ui::FileDialogKind::Open);
    assert_eq!(options.title, "Choose a file to upload");
    assert_eq!(options.filters, [("Accepted files".into(), accept)]);

    ui.resolve_file_dialog(Some("/tmp/photo.png".into()))
        .unwrap();
    ui.frame(0.0);
    ui.frame(1.0);
    ui.frame(0.0);

    assert!(ui.state.form_picker.is_none());
    assert_eq!(
        picker_replies(&fake),
        [(tab, 14, Some(b"/tmp/photo.png".to_vec()))]
    );
    assert_eq!(
        ui.presented_focus_key(),
        Some(crate::ui::viewport::page_focus_key(&ui.state.browser))
    );
}

#[test]
fn cancelled_empty_and_invalid_file_selections_reply_none_once() {
    let (mut ui, fake, tab) = file_picker_window(false);

    // Cancelled multi-file dialog.
    poll_file_picker(
        &mut ui,
        tab,
        Some((
            21,
            FormPicker::File {
                accept: Vec::new(),
                multiple: true,
            },
        )),
    );
    ui.resolve_file_dialog_files(None).unwrap();
    ui.frame(0.0);
    ui.frame(1.0);
    assert!(ui.state.form_picker.is_none());
    assert_eq!(picker_replies(&fake), [(tab, 21, None)]);

    // Empty selection list.
    poll_file_picker(
        &mut ui,
        tab,
        Some((
            22,
            FormPicker::File {
                accept: Vec::new(),
                multiple: true,
            },
        )),
    );
    ui.resolve_file_dialog_files(Some(Vec::new())).unwrap();
    ui.frame(0.0);
    ui.frame(1.0);
    assert!(ui.state.form_picker.is_none());
    assert_eq!(picker_replies(&fake), [(tab, 22, None)]);

    // Empty and NUL-containing paths are dropped; if none remain, reply None.
    poll_file_picker(
        &mut ui,
        tab,
        Some((
            23,
            FormPicker::File {
                accept: Vec::new(),
                multiple: true,
            },
        )),
    );
    ui.resolve_file_dialog_files(Some(vec!["".into(), "bad\0path".into()]))
        .unwrap();
    ui.frame(0.0);
    ui.frame(1.0);
    assert!(ui.state.form_picker.is_none());
    assert_eq!(picker_replies(&fake), [(tab, 23, None)]);

    // Mixed valid and invalid paths keep only the valid ones.
    poll_file_picker(
        &mut ui,
        tab,
        Some((
            24,
            FormPicker::File {
                accept: Vec::new(),
                multiple: true,
            },
        )),
    );
    ui.resolve_file_dialog_files(Some(vec![
        "".into(),
        "/tmp/good.txt".into(),
        "bad\0path".into(),
    ]))
    .unwrap();
    ui.frame(0.0);
    ui.frame(1.0);
    assert!(ui.state.form_picker.is_none());
    assert_eq!(
        picker_replies(&fake),
        [(tab, 24, Some(b"/tmp/good.txt".to_vec()))]
    );

    // Cancelled single-file dialog.
    poll_file_picker(
        &mut ui,
        tab,
        Some((
            25,
            FormPicker::File {
                accept: Vec::new(),
                multiple: false,
            },
        )),
    );
    ui.resolve_file_dialog(None).unwrap();
    ui.frame(0.0);
    ui.frame(1.0);
    assert!(ui.state.form_picker.is_none());
    assert_eq!(picker_replies(&fake), [(tab, 25, None)]);
}

#[test]
fn switching_tabs_or_withdrawing_discards_late_file_dialog_answer() {
    let (mut ui, fake, tab1) = file_picker_window(false);
    let tab2 = ui.state.browser.open_tab("https://two.example/").unwrap();
    ui.state.activate(tab1);
    ui.frame(0.0);

    // 1. Tab switch followed by poll invalidates the request before the dialog resolves.
    poll_file_picker(
        &mut ui,
        tab1,
        Some((
            31,
            FormPicker::File {
                accept: Vec::new(),
                multiple: true,
            },
        )),
    );
    assert!(ui.file_dialog_multiple());
    ui.update(|state, tx| {
        state.activate(tab2);
        let mut polled = crate::browser::Polled::default();
        crate::ui::form_picker::poll(state, &mut polled, tx);
        tx.focus("reload", true);
    });
    ui.frame(0.0);
    assert!(ui.state.form_picker.is_none());
    assert_eq!(picker_replies(&fake), [(tab1, 31, None)]);
    assert_eq!(ui.presented_focus_key(), Some("reload"));

    ui.resolve_file_dialog_files(Some(vec!["/tmp/late.txt".into()]))
        .unwrap();
    ui.frame(0.0);
    ui.frame(1.0);
    assert!(picker_replies(&fake).is_empty());
    assert_eq!(ui.presented_focus_key(), Some("reload"));

    // 2. Tab switch without an intermediate poll still cancels without sending files or moving focus.
    ui.state.activate(tab1);
    ui.frame(0.0);
    poll_file_picker(
        &mut ui,
        tab1,
        Some((
            32,
            FormPicker::File {
                accept: Vec::new(),
                multiple: true,
            },
        )),
    );
    ui.update(|state, tx| {
        state.activate(tab2);
        tx.focus("reload", true);
    });
    ui.frame(0.0);
    assert_eq!(ui.presented_focus_key(), Some("reload"));

    ui.resolve_file_dialog_files(Some(vec!["/tmp/late.txt".into()]))
        .unwrap();
    ui.frame(0.0);
    ui.frame(1.0);
    assert!(ui.state.form_picker.is_none());
    assert_eq!(picker_replies(&fake), [(tab1, 32, None)]);
    assert_eq!(ui.presented_focus_key(), Some("reload"));

    // 3. Page withdrawal (None) discards a late answer without replying or moving focus.
    ui.state.activate(tab1);
    ui.frame(0.0);
    poll_file_picker(
        &mut ui,
        tab1,
        Some((
            33,
            FormPicker::File {
                accept: Vec::new(),
                multiple: true,
            },
        )),
    );
    poll_file_picker(&mut ui, tab1, None);
    assert!(ui.state.form_picker.is_none());
    assert!(picker_replies(&fake).is_empty());
    ui.update(|_, tx| tx.focus("reload", true));
    ui.frame(0.0);

    ui.resolve_file_dialog_files(Some(vec!["/tmp/withdrawn.txt".into()]))
        .unwrap();
    ui.frame(0.0);
    ui.frame(1.0);
    assert!(picker_replies(&fake).is_empty());
    assert_eq!(ui.presented_focus_key(), Some("reload"));
}

#[test]
fn concurrent_file_dialog_cancels_picker_and_announces_failure() {
    let (mut ui, fake, tab) = file_picker_window(false);
    ui.update(|_, tx| {
        tx.open_file(
            elaris_ui::FileDialogOptions::default(),
            |_: &mut AppState, _, _| {},
        );
    });
    ui.frame(0.0);
    assert!(ui.file_dialog().is_some());
    assert!(!ui.file_dialog_multiple());

    poll_file_picker(
        &mut ui,
        tab,
        Some((
            41,
            FormPicker::File {
                accept: Vec::new(),
                multiple: true,
            },
        )),
    );

    assert!(ui.state.form_picker.is_none());
    assert_eq!(picker_replies(&fake), [(tab, 41, None)]);
    assert_eq!(
        ui.state
            .toasts
            .shown
            .last()
            .map(|shown| shown.toast.message.as_str()),
        Some("Could not open the file picker")
    );
    let tree = ui.accessibility_json();
    let announced = tree["children"]
        .as_array()
        .into_iter()
        .flatten()
        .any(|node| {
            node["role"] == "status"
                && node["name"] == "Could not open the file picker"
                && node["states"]
                    .as_array()
                    .is_some_and(|states| states.iter().any(|state| state == "live-polite"))
        });
    assert!(
        announced,
        "expected polite live-region announcement in {tree}"
    );
    assert!(ui.file_dialog().is_some());
    assert!(!ui.file_dialog_multiple());

    // A busy error for an already-withdrawn request must stay silent.
    ui.state.toasts.shown.clear();
    ui.update(|state, tx| {
        let mut polled = crate::browser::Polled::default();
        polled.form_pickers.extend([
            (
                tab,
                Some((
                    42,
                    FormPicker::File {
                        accept: Vec::new(),
                        multiple: true,
                    },
                )),
            ),
            (tab, None),
        ]);
        crate::ui::form_picker::poll(state, &mut polled, tx);
    });
    ui.frame(0.0);
    ui.frame(1.0);
    assert!(ui.state.form_picker.is_none());
    assert!(picker_replies(&fake).is_empty());
    assert!(ui.state.toasts.shown.is_empty());
}
