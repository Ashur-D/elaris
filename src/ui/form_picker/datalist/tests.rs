// SPDX-License-Identifier: GPL-3.0-only

use elaris::engine_api::Key as PageKey;
use elaris_ui::{Env, Key, KeyEvent, Runtime};

use super::*;
use crate::engine::{Command, Engine, FakeEngine, Update, ViewCommand};
use crate::tab::TabId;

fn window() -> (Runtime<AppState>, FakeEngine, TabId) {
    let mut state = AppState::new(Some("forms.example"));
    let tab = state.browser.active_tab().unwrap().id();
    let (engine, fake) = Engine::fake();
    state.browser.connect(engine);
    let mut window = Runtime::new(
        state,
        crate::ui::view,
        (1080.0, 720.0),
        Env::new(false, 2.0),
    );
    window.on_key = Some(crate::shortcuts::on_key);
    window.set_system_reduced_motion(true);
    window.frame(0.0);
    window.update(|state, tx| tx.focus(viewport::page_focus_key(&state.browser), false));
    window.frame(0.016);
    (window, fake, tab)
}

fn show(window: &mut Runtime<AppState>, fake: &FakeEngine, tab: TabId, request: u64) {
    let picker = serde_json::from_str(
        r#"{
            "kind":"datalist","x":120,"y":160,"minimum_width":400,"height":48,
            "rows":[{"id":37,"value":"LDN","label":"London","highlighted":true}]
        }"#,
    )
    .unwrap();
    fake.updates
        .send(Update::FormPicker(tab, Some((request, picker))))
        .unwrap();
    window.update_if(|state, tx| crate::app::poll(state, request as f64, tx));
    window.frame(0.016);
}

fn replies(fake: &FakeEngine) -> Vec<(u64, Option<Vec<u8>>)> {
    fake.commands
        .try_iter()
        .filter_map(|cmd| match cmd {
            Command::View(
                _,
                ViewCommand::ReplyToPicker {
                    request_id,
                    response,
                },
            ) => Some((request_id, response)),
            _ => None,
        })
        .collect()
}

#[test]
fn refreshed_datalist_uses_the_current_request_and_keeps_page_focus() {
    let (mut window, fake, tab) = window();
    show(&mut window, &fake, tab, 1);
    show(&mut window, &fake, tab, 2);
    assert!(!reply(&mut window.state, tab, 1, None));
    let [left, top] = viewport::page_origin(&window.state);
    assert_eq!(
        window.presented(ANCHOR).unwrap().0,
        [left + 60.0, top + 80.0, 200.0, 24.0]
    );
    let row = window
        .elements()
        .into_iter()
        .find(|el| el.key.as_deref() == Some("page-suggestion-37"))
        .unwrap();
    assert_eq!(row.label.as_deref(), Some("LDN, London"));
    assert!(row.item_selected);
    let [x, y, w, h] = row.rect;
    window.pointer_down(x + w / 2.0, y + h / 2.0);
    window.pointer_up(x + w / 2.0, y + h / 2.0);
    window.frame(0.016);
    assert_eq!(replies(&fake), [(2, Some(b"37".to_vec()))]);
    assert!(window.state.form_picker.is_none());
    window.update(|state, tx| {
        assert_eq!(tx.focused(), Some(viewport::page_focus_key(&state.browser)));
    });
}

#[test]
fn datalist_keys_reach_the_page_and_page_dismissal_needs_no_reply() {
    let (mut window, fake, tab) = window();
    show(&mut window, &fake, tab, 1);
    for key in [
        Key::Text("l".into()),
        Key::Down,
        Key::Up,
        Key::Enter,
        Key::Escape,
    ] {
        window.key(KeyEvent {
            key,
            mods: Default::default(),
        });
        window.frame(0.016);
    }
    fake.updates.send(Update::FormPicker(tab, None)).unwrap();
    window.update_if(|state, tx| crate::app::poll(state, 2.0, tx));
    assert!(window.state.form_picker.is_none());
    let keys: Vec<_> = fake
        .commands
        .try_iter()
        .filter_map(|cmd| match cmd {
            Command::View(_, ViewCommand::Key(event)) if event.pressed => Some(event.key),
            Command::View(_, ViewCommand::ReplyToPicker { .. }) => {
                panic!("unexpected picker reply")
            }
            _ => None,
        })
        .collect();
    assert_eq!(
        keys,
        [
            PageKey::Character('l'),
            PageKey::Down,
            PageKey::Up,
            PageKey::Return,
            PageKey::Escape
        ]
    );
}

#[test]
fn outside_press_and_lost_window_focus_cancel_datalist() {
    let (mut window, fake, tab) = window();
    show(&mut window, &fake, tab, 1);
    window.pointer_down(780.0, 460.0);
    window.pointer_up(780.0, 460.0);
    window.frame(0.016);
    assert_eq!(replies(&fake), [(1, None)]);
    show(&mut window, &fake, tab, 2);
    assert!(window.state.form_picker.is_some());
    window.state.browser.set_window_focus(false);
    window.update_if(|state, tx| crate::app::poll(state, 3.0, tx));
    assert!(window.state.form_picker.is_none());
    assert_eq!(replies(&fake), [(2, None)]);
}
