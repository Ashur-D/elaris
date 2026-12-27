// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use crate::engine::{Command as Request, Engine, Update, ViewCommand};
use elaris::engine_api::devtools::Event;
use elaris_ui::{Env, Runtime};

fn click(ui: &mut Runtime<AppState>, key: &str) {
    let ([x, y, w, h], _) = ui.presented(key).unwrap_or_else(|| panic!("missing {key}"));
    let (x, y) = (x + w / 2.0, y + h / 2.0);
    ui.pointer_move(x, y);
    ui.pointer_down(x, y);
    ui.pointer_up(x, y);
    ui.frame(0.016);
}

fn tree() -> Event {
    serde_json::from_str(
        r##"{"kind":"tree","nodes":[
        {"id":1,"name":"#document","type":"document"},
        {"id":2,"parent":1,"name":"HTML","type":"element"},
        {"id":3,"parent":2,"name":"HEAD","type":"element"},
        {"id":4,"parent":3,"name":"META","type":"element"},
        {"id":5,"parent":2,"name":"BODY","type":"element"},
        {"id":6,"parent":5,"name":"MAIN","type":"element","attributes":{"style":"color: blue"}},
        {"id":7,"parent":6,"name":"#text","type":"text","text":"Hello"}
    ]}"##,
    )
    .unwrap()
}

#[test]
fn picking_reveals_hidden_nodes_and_navigation_drops_old_replies() {
    let mut state = State::open();
    state.receive(1, Event::Reset);
    assert_eq!(state.receive(1, tree()), Some(Command::Inspect { node: 5 }));
    assert_eq!(state.tree.visible.len(), 5);
    state.tree.toggle(5);
    assert_eq!(state.tree.visible.len(), 4);
    state.receive(1, Event::Picked { node: 6 });
    assert_eq!(state.tree.visible.len(), 6);
    assert_eq!(state.value.text, "color: blue");
    state.value.replace_text("color: red");
    state.receive(1, tree());
    assert_eq!(state.value.text, "color: red");
    state.receive(2, Event::Reset);
    state.receive(1, tree());
    assert!(state.tree.visible.is_empty());
    assert!(state.value.text.is_empty());
    assert_eq!(state.apply(), None);
}

#[test]
fn mutations_keep_the_caret_and_do_not_overwrite_a_new_style_draft() {
    let mut state = State::open();
    state.receive(1, Event::Reset);
    state.receive(1, tree());
    state.select(6);
    state.value.set_selection(7, 11);
    state.receive(1, tree());
    assert_eq!(state.value.selected(), "blue");
    state.override_style("padding", "12px");
    assert_eq!(state.value.selected(), "12px");
    assert_eq!(state.value.text, "color: blue; padding: 12px;");
    state.apply().unwrap();
    state.value.replace_text("padding: 4px");
    state.receive(1, Event::Edited);
    state.receive(1, tree());
    assert_eq!(state.value.text, "padding: 4px");
}

#[test]
fn running_a_snippet_evaluates_it_in_the_inspected_document_and_opens_console() {
    let mut state = AppState::new(Some("example.com"));
    let (engine, fake) = Engine::fake();
    state.browser.connect(engine);
    let id = state.browser.active_tab().unwrap().id();
    state.browser.toggle_devtools(id, false);
    tools(&mut state, id).receive(9, Event::Reset);
    switch(&mut state, id, 2);
    let t = tools(&mut state, id);
    t.scratch = true;
    t.snippet.replace_text("document.title");
    let mut ui = Runtime::new(state, crate::ui::view, (1200.0, 800.0), Env::new(true, 1.0));
    ui.set_system_reduced_motion(true);
    ui.frame(0.0);
    click(&mut ui, "devtools-run");
    assert!(ui.presented("devtools-prompt").is_some());
    assert!(fake.commands.try_iter().any(|request| matches!(
        request,
        Request::View(tab, ViewCommand::DevTools(9, Command::Evaluate { text }))
        if tab == id && text == "document.title"
    )));
}

#[test]
fn switching_panels_does_not_wait_for_the_engine_or_mount_entire_buffers() {
    use elaris::engine_api::devtools::{Message, Source};

    let mut state = AppState::new(Some("example.com"));
    let (engine, _fake) = Engine::fake();
    state.browser.connect(engine);
    let id = state.browser.active_tab().unwrap().id();
    state.browser.toggle_devtools(id, false);
    let t = tools(&mut state, id);
    t.receive(9, Event::Reset);
    for i in 0..500 {
        t.push(Message {
            message: format!("Message {i}"),
            ..Message::default()
        });
    }
    t.receive(
        9,
        Event::Sources {
            sources: vec![Source {
                document: 1,
                script: 2,
                url: "https://example.com/main.js".into(),
                line: 1,
                inline: false,
            }],
        },
    );
    let code = "let x = '水';\n".repeat(100_000) + &"水".repeat(250_000);
    t.receive(
        9,
        Event::Source {
            document: 1,
            script: 2,
            text: code.into(),
        },
    );
    assert_eq!(t.code.row(100_000).0, 100_001);
    assert_eq!(t.code.row(100_001).0, 0);
    assert!(t.code.row(100_001).1.len() <= 256);
    let mut ui = Runtime::new(state, crate::ui::view, (1200.0, 800.0), Env::new(true, 1.0));
    ui.frame(0.0);
    ui.update(|s, _| switch(s, id, 2));
    ui.frame(0.016);
    assert!(ui.presented("code-0").is_some());
    assert!(ui.presented("code-50016").is_none());
    ui.update(|s, _| switch(s, id, 1));
    ui.frame(0.032);
    assert!(ui.presented("devtools-prompt").is_some());
    assert!(ui.presented("devtools-code").is_none());
    assert!(ui.presented("log-250").is_none());
}

#[test]
fn tabs_stay_centered_when_the_refresh_action_hides() {
    let mut state = AppState::new(Some("example.com"));
    let (engine, _fake) = Engine::fake();
    state.browser.connect(engine);
    let id = state.browser.active_tab().unwrap().id();
    state.browser.toggle_devtools(id, false);
    let mut ui = Runtime::new(state, crate::ui::view, (1200.0, 800.0), Env::new(true, 1.0));
    ui.set_system_reduced_motion(true);
    for panel in [0, 1, 2] {
        ui.update(|s, _| switch(s, id, panel));
        for _ in 0..5 {
            ui.frame(0.016);
        }
        let center = |key: &str| {
            let [x, _, width, _] = ui.presented(key).unwrap().0;
            x + width / 2.0
        };
        let middle = (center("devtools-pick") + center("devtools-close")) / 2.0;
        assert!((center("devtools-tabs") - middle).abs() < 1.0);
    }
}

#[test]
fn dock_applies_edits_to_the_inspected_tab_and_releases_the_picker() {
    let mut state = AppState::new(Some("example.com"));
    let (engine, fake) = Engine::fake();
    state.browser.connect(engine);
    let id = state.browser.active_tab().unwrap().id();
    let mut ui = Runtime::new(state, crate::ui::view, (1200.0, 800.0), Env::new(true, 1.0));
    ui.set_system_reduced_motion(true);
    ui.frame(0.0);
    let width = ui.presented("viewport-container").unwrap().0[2];
    ui.update(|s, tx| crate::shortcuts::dispatch(s, elaris_commands::Shortcut::ToggleDevTools, tx));
    for event in [Event::Reset, tree(), Event::Picked { node: 6 }] {
        fake.updates
            .send(Update::DevTools(id, 9, Box::new(event)))
            .unwrap();
    }
    ui.update(|s, _| {
        s.browser.poll();
    });
    for _ in 0..5 {
        ui.frame(0.016);
    }
    assert!(ui.presented("viewport-container").unwrap().0[2] < width);
    assert!(ui.presented("dom-6").is_some());
    click(&mut ui, "devtools-value");
    ui.key(elaris_ui::KeyEvent {
        key: elaris_ui::Key::Text(";".into()),
        mods: Default::default(),
    });
    click(&mut ui, "devtools-apply");
    assert!(fake.commands.try_iter().any(|request| matches!(request,
        Request::View(tab, ViewCommand::DevTools(9, Command::Attribute { node: 6, name, text }))
        if tab == id && name == "style" && text.contains(';')
    )));
    click(&mut ui, "devtools-pick");
    assert!(tools(&mut ui.state, id).picking);
    let key = viewport::page_focus_key(&ui.state.browser);
    click(&mut ui, key);
    assert!(fake.commands.try_iter().any(|request| matches!(
        request,
        Request::View(_, ViewCommand::DevTools(9, Command::Pick { .. }))
    )));
    click(&mut ui, "devtools-close");
    assert!(ui.state.browser.devtools_mut(id).is_none());
    assert!(fake.commands.try_iter().any(|request| matches!(
        request,
        Request::View(_, ViewCommand::DevTools(_, Command::Close))
    )));
}
