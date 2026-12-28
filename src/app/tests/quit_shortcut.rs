// SPDX-License-Identifier: GPL-3.0-only

use super::page_undo::{primary, send, window};
use super::*;
use crate::engine::{Command, Update};
use elaris_ui::{PhysicalKeyCode, Runtime};

fn quit_key(runtime: &mut Runtime<AppState>, pressed: bool, repeat: bool) {
    send(
        runtime,
        PhysicalKeyCode::KeyQ,
        Key::Command('q'),
        primary(false),
        pressed,
        repeat,
    );
}

#[test]
fn quit_shortcut_requires_two_presses_before_unloading_pages() {
    let (mut runtime, fake) = window();
    runtime.set_on_key_capture(Some(crate::shortcuts::capture));
    runtime.state.settings.confirm_quit = true;
    let tab = runtime.state.browser.active_tab().unwrap().id();
    let page = runtime.state.browser.tab_mut(tab).unwrap();
    page.engine.pending_load = None;

    quit_key(&mut runtime, true, false);
    let message = if cfg!(target_os = "macos") {
        "Cmd+Q again to close"
    } else {
        "Ctrl+Q again to close"
    };
    assert!(runtime.presented("toasts").is_some());
    let prompt = runtime.state.toasts.shown.last().unwrap();
    assert_eq!(prompt.toast.message, message);
    let id = prompt.id;
    quit_key(&mut runtime, true, true);
    quit_key(&mut runtime, false, false);
    assert_eq!(runtime.state.toasts.shown.last().unwrap().id, id);
    assert!(!runtime.state.quit_confirmation);
    assert!(runtime.state.closing_tabs.is_empty());
    assert!(
        !fake
            .commands
            .try_iter()
            .any(|c| matches!(c, Command::PreflightClose(_)))
    );

    quit_key(&mut runtime, true, false);
    assert!(!runtime.state.quit_confirmation);
    assert!(runtime.state.toasts.shown.is_empty());
    assert!(
        fake.commands
            .try_iter()
            .any(|c| c == Command::PreflightClose(tab))
    );
    assert!(quit::pending());
    fake.updates
        .send(Update::CloseDecision(tab, false))
        .unwrap();
    let polled = runtime.state.browser.poll();
    runtime.state.poll_tab_close(&polled, &mut Tx::default());
    assert!(!quit::pending());
    quit_key(&mut runtime, false, false);
    quit_key(&mut runtime, true, false);
    assert_eq!(runtime.state.toasts.shown.len(), 1);
}

#[test]
fn quit_shortcut_starts_over_after_timeout_or_dismissal() {
    let (mut runtime, _fake) = window();
    runtime.set_on_key_capture(Some(crate::shortcuts::capture));
    runtime.state.settings.confirm_quit = false;
    quit_key(&mut runtime, true, false);
    quit_key(&mut runtime, false, false);
    let first = runtime.state.toasts.shown.last().unwrap().id;
    runtime.frame(3.0);
    quit_key(&mut runtime, true, false);
    quit_key(&mut runtime, false, false);
    let second = runtime.state.toasts.shown.last().unwrap().id;
    assert_ne!(first, second);
    assert!(runtime.state.toasts.dismiss(second));
    quit_key(&mut runtime, true, false);
    assert_eq!(runtime.state.toasts.shown.len(), 1);
    assert!(runtime.state.closing_tabs.is_empty());
}

#[test]
fn quit_shortcut_leaves_modified_chords_and_recording_alone() {
    let (mut runtime, _fake) = window();
    runtime.set_on_key_capture(Some(crate::shortcuts::capture));
    runtime.key(KeyEvent {
        key: Key::Command('q'),
        mods: primary(true),
    });
    runtime
        .state
        .toggle_recording(crate::shortcuts::Shortcut::NewTab);
    quit_key(&mut runtime, true, false);
    assert!(runtime.state.toasts.shown.is_empty());
    assert!(!quit::pending());
}
