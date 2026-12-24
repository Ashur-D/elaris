// SPDX-License-Identifier: GPL-3.0-only

use super::*;

#[test]
fn activating_an_internal_tab_does_not_snap_sidebar_animations() {
    use elaris_ui::{Env, Runtime};

    let mut state = AppState::new(Some("one.example"));
    let web = state.browser.active_tab().unwrap().id();
    let internal = state.browser.open_tab("elaris://settings").unwrap();
    let mut runtime = Runtime::new(state, crate::ui::view, (960.0, 640.0), Env::new(false, 1.0));
    runtime.frame(0.0);

    let tab_key = format!("tab-{}", internal.raw());
    let row = runtime
        .elements()
        .into_iter()
        .find(|element| element.key.as_deref() == Some(&tab_key))
        .expect("internal tab is shown in the sidebar")
        .rect;
    let point = (row[0] + row[2] / 2.0, row[1] + row[3] / 2.0);
    runtime.pointer_move(point.0, point.1);
    runtime.frame(0.0);
    let old_close_key = format!("close-{}", web.raw());
    let old_close = runtime
        .elements()
        .into_iter()
        .find(|element| element.key.as_deref() == Some(&old_close_key))
        .expect("the active web tab's close button is visible");
    assert_eq!(old_close.opacity, 1.0);

    runtime.pointer_down(point.0, point.1);
    runtime.pointer_up(point.0, point.1);
    runtime.frame(1.0 / 60.0);

    assert_eq!(
        runtime.state.browser.active_tab().map(Tab::id),
        Some(internal)
    );
    let close = runtime
        .elements()
        .into_iter()
        .find(|element| element.key.as_deref() == Some(&old_close_key))
        .expect("the previous active tab's close button remains in the sidebar");
    assert!(
        close.opacity > 0.0 && close.opacity < 1.0,
        "the previous tab's close button should fade out after the internal tab is activated, got {}",
        close.opacity
    );
}

#[test]
fn opening_an_internal_page_from_an_app_update_animates_its_sidebar_row() {
    use elaris_ui::{App, AppSpec, Env};

    let mut runtime = App::new(AppSpec::new(
        "Elaris test",
        (960.0, 640.0),
        || AppState::new(Some("one.example")),
        crate::ui::view,
    ))
    .headless_runtime((960.0, 640.0), Env::new(false, 1.0));
    runtime.frame(0.0);

    runtime.update(crate::app::open_settings);
    runtime.frame(1.0 / 60.0);

    let internal = runtime.state.browser.active_tab().unwrap();
    assert!(internal.is_internal());
    let row = runtime
        .elements()
        .into_iter()
        .find(|element| element.key.as_deref() == Some(&format!("tab-{}", internal.id().raw())))
        .expect("the new internal tab appears in the sidebar");
    assert!(
        row.in_growing_row,
        "the new internal tab should still be entering after one frame"
    );
}

#[test]
fn sidebar_player_controls_only_the_background_tab() {
    use crate::engine::{Command, Engine, TabUpdate, ViewCommand};
    use elaris::engine_api::{Playback, PlaybackAction};
    use elaris_ui::{Env, Runtime};

    let mut state = AppState::new(Some("radio.example"));
    let (engine, fake) = Engine::fake();
    state.browser.connect(engine);
    let source = state.browser.active_tab().unwrap().id();
    let track = Playback {
        title: "A very long title for a small sidebar".into(),
        playing: true,
        previous: true,
        next: true,
        elapsed: Some(10.0),
        duration: Some(120.0),
        ..Default::default()
    };
    state
        .browser
        .tab_mut(source)
        .unwrap()
        .update(TabUpdate::Playback(Some(track)));
    assert!(state.browser.background_player().is_none());
    let active = state.browser.open_tab("notes.example").unwrap();
    state.activate(active);
    state.sidebar.width = crate::ui::theme::SIDEBAR_MIN_WIDTH;
    let mut runtime = Runtime::new(state, crate::ui::view, (960.0, 640.0), Env::new(false, 1.0));
    settle(&mut runtime);
    let [_, y, _, h] = element_rect(&runtime, "sidebar-player").unwrap();
    assert!(y + h <= element_rect(&runtime, "sidebar-bottom-controls").unwrap()[1]);
    for (key, action) in [
        ("player-pause", PlaybackAction::Pause),
        ("player-next", PlaybackAction::Next),
        ("player-previous", PlaybackAction::Previous),
        (
            &format!("player-seek-{}", source.raw()),
            PlaybackAction::Seek(60.0),
        ),
    ] {
        click(&mut runtime, key);
        assert!(
            fake.commands
                .try_iter()
                .any(|command| command == Command::View(source, ViewCommand::Playback(action)))
        );
        assert_eq!(runtime.state.browser.active_tab().unwrap().id(), active);
    }
    runtime.update(|state, _| {
        state
            .browser
            .tab_mut(source)
            .unwrap()
            .update(TabUpdate::Playback(Some(Playback::default())));
    });
    settle(&mut runtime);
    assert!(element_rect(&runtime, "player-next").is_none());
    assert!(element_rect(&runtime, &format!("player-seek-{}", source.raw())).is_none());
    click(&mut runtime, "player-play");
    assert!(fake.commands.try_iter().any(
        |command| command == Command::View(source, ViewCommand::Playback(PlaybackAction::Play))
    ));
    click(&mut runtime, "player-source");
    assert_eq!(runtime.state.browser.active_tab().unwrap().id(), source);
    assert!(element_rect(&runtime, "sidebar-player").is_none());
}

#[test]
fn a_tab_click_without_drag_still_selects_the_tab() {
    use elaris_ui::{Env, Runtime};

    let mut state = AppState::new(Some("one.example"));
    let first = state.browser.active_tab().unwrap().id();
    let second = state.browser.open_tab("two.example").unwrap();
    let mut runtime = Runtime::new(state, crate::ui::view, (960.0, 640.0), Env::new(false, 1.0));
    runtime.frame(0.0);

    let row = runtime
        .elements()
        .into_iter()
        .find(|element| element.key.as_deref() == Some(&format!("tab-{}", second.raw())))
        .unwrap()
        .rect;
    let (x, y) = (row[0] + 24.0, row[1] + row[3] / 2.0);
    runtime.pointer_move(x, y);
    runtime.pointer_down(x, y);
    runtime.frame(0.0);
    runtime.pointer_up(x, y);
    runtime.frame(1.0 / 60.0);

    assert_eq!(
        runtime.state.browser.active_tab().map(Tab::id),
        Some(second)
    );
    assert_eq!(
        runtime
            .state
            .browser
            .tabs()
            .iter()
            .map(Tab::id)
            .collect::<Vec<_>>(),
        [first, second],
        "clicking leaves tab order unchanged"
    );
    assert!(!runtime.state.tab_drag.is_dragging());
}

#[test]
fn new_tab_at_top_lands_below_the_button_and_pushes_tabs_down() {
    use elaris_ui::{Env, Key, KeyEvent, Mods, Runtime};

    let mut state = AppState::new(Some("one.example"));
    state.settings.new_tab_position = elaris_core::settings::NewTabPosition::Top;
    let first = state.browser.active_tab().unwrap().id();
    state.browser.open_tab("two.example").unwrap();
    let mut runtime = Runtime::new(state, crate::ui::view, (960.0, 640.0), Env::new(false, 1.0));
    for _ in 0..30 {
        runtime.frame(1.0 / 60.0);
    }
    let rect = |runtime: &Runtime<AppState>, key: &str| {
        runtime
            .elements()
            .into_iter()
            .find(|element| element.key.as_deref() == Some(key))
            .unwrap()
            .rect
    };
    let first_row = format!("tab-{}", first.raw());
    let button = rect(&runtime, "new-tab");
    let start_y = rect(&runtime, &first_row)[1];
    assert!(
        start_y >= button[1] + button[3],
        "tabs start below the button"
    );

    runtime.update(crate::app::new_tab);
    runtime.frame(0.0);
    runtime.key(KeyEvent {
        key: Key::Text("three.example".into()),
        mods: Mods::default(),
    });
    runtime.frame(0.0);
    runtime.key(KeyEvent {
        key: Key::Enter,
        mods: Mods::default(),
    });
    runtime.frame(1.0 / 60.0);

    let new_tab = runtime.state.browser.active_tab().unwrap().id();
    assert_eq!(
        runtime
            .state
            .browser
            .section_tabs(TabSection::Regular)
            .next()
            .map(Tab::id),
        Some(new_tab),
        "the new tab leads the regular list"
    );
    let moving_y = rect(&runtime, &first_row)[1];
    assert!(
        moving_y > start_y,
        "existing tabs start moving down on the first frame: {start_y} -> {moving_y}"
    );

    for _ in 0..60 {
        runtime.frame(1.0 / 60.0);
    }
    let button = rect(&runtime, "new-tab");
    let new_row = rect(&runtime, &format!("tab-{}", new_tab.raw()));
    assert!(
        (new_row[1] - (button[1] + button[3] + crate::ui::theme::TAB_GAP)).abs() < 0.5,
        "the new tab sits directly below the button: {new_row:?} vs {button:?}"
    );
    assert!(
        rect(&runtime, &first_row)[1] > moving_y,
        "the existing tab settles below the new one"
    );
}

#[test]
fn new_tab_button_can_be_hidden_from_the_vertical_sidebar() {
    use elaris_ui::{Env, Runtime};

    let mut state = AppState::new(Some("one.example"));
    state.settings.new_tab_position = elaris_core::settings::NewTabPosition::None;
    let mut runtime = Runtime::new(state, crate::ui::view, (960.0, 640.0), Env::new(false, 1.0));
    for _ in 0..30 {
        runtime.frame(1.0 / 60.0);
    }

    let elements = runtime.elements();
    assert!(
        elements
            .iter()
            .all(|element| element.key.as_deref() != Some("new-tab")),
        "the new-tab button is hidden"
    );
    assert!(
        elements.iter().any(|element| element
            .key
            .as_deref()
            .is_some_and(|key| key.starts_with("tab-"))),
        "the tab remains visible"
    );
}

#[test]
fn middle_clicking_a_tab_opened_from_the_sidebar_new_tab_button_closes_it() {
    use elaris_ui::{Env, Key, KeyEvent, PointerButton, Runtime};

    let state = AppState::new(Some("one.example"));
    let mut window = Runtime::new(state, crate::ui::view, (960.0, 640.0), Env::new(false, 1.0));
    settle(&mut window);
    click(&mut window, "new-tab");
    assert_eq!(window.state.browser.tabs().len(), 1);
    assert!(element_rect(&window, "omnibox-panel").is_some());

    window.key(KeyEvent {
        key: Key::Text("two.example".into()),
        mods: Mods::default(),
    });
    settle(&mut window);
    window.key(KeyEvent {
        key: Key::Enter,
        mods: Mods::default(),
    });
    settle(&mut window);
    let opened = window.state.browser.active_tab().unwrap().id();
    assert_eq!(window.state.browser.tabs().len(), 2);
    assert!(element_rect(&window, "omnibox-panel").is_none());

    click(&mut window, "new-tab");
    assert_eq!(window.state.browser.tabs().len(), 2);
    assert!(element_rect(&window, "omnibox-panel").is_some());

    let [x, y, w, h] = element_rect(&window, &format!("tab-{}", opened.raw())).unwrap();
    let (x, y) = (x + w / 2.0, y + h / 2.0);
    window.pointer_move(x, y);
    window.button_down(x, y, PointerButton::Middle);
    window.button_up(x, y, PointerButton::Middle);
    settle(&mut window);
    assert!(window.state.browser.tab(opened).is_none());
}

#[test]
fn clicking_another_tab_while_the_omnibox_is_open_switches_to_it_and_closes_the_omnibox() {
    use elaris_ui::{Env, Runtime};

    let mut state = AppState::new(Some("one.example"));
    let first = state.browser.active_tab().unwrap().id();
    let second = state.browser.open_tab("two.example").unwrap();
    let mut window = Runtime::new(state, crate::ui::view, (960.0, 640.0), Env::new(false, 1.0));
    settle(&mut window);
    click(&mut window, "new-tab");
    assert_eq!(window.state.browser.tabs().len(), 2);
    assert_eq!(window.state.browser.active_tab().unwrap().id(), first);
    assert!(element_rect(&window, "omnibox-panel").is_some());

    click(&mut window, &format!("tab-{}", second.raw()));
    assert_eq!(window.state.browser.active_tab().unwrap().id(), second);
    assert!(element_rect(&window, "omnibox-panel").is_none());
}
