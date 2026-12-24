// SPDX-License-Identifier: GPL-3.0-only

use super::*;

#[test]
fn dragging_the_second_divider_resizes_only_the_last_two_panes() {
    use elaris_ui::{Env, Runtime};

    let mut state = AppState::new(Some("one.example"));
    let one = state.browser.active_tab().unwrap().id();
    let two = state.browser.open_tab("two.example").unwrap();
    let three = state.browser.open_tab("three.example").unwrap();
    state.set_split_view_limit(3);
    state.browser.place_split(one, 0);
    state.browser.place_split(two, 1);
    state.browser.place_split(three, 2);
    assert!(
        state
            .browser
            .move_pane(2, 1, crate::browser::split::PaneDrop::After)
    );
    let mut runtime = Runtime::new(state, crate::ui::view, (960.0, 640.0), Env::new(false, 1.0));
    runtime.frame(0.0);
    runtime.frame(1.0 / 60.0);
    let widths = |runtime: &Runtime<AppState>| {
        [one, two, three].map(|id| {
            runtime
                .elements()
                .into_iter()
                .find(|element| element.key.as_deref() == Some(&format!("web-pane-{}", id.raw())))
                .unwrap()
                .rect[2]
        })
    };
    let before = widths(&runtime);
    let [x, y, w, h] = runtime
        .elements()
        .into_iter()
        .find(|element| element.key.as_deref() == Some("split-grid-divider-1"))
        .unwrap()
        .rect;
    let [x, y] = [x + w / 2.0, y + h / 2.0];
    let revision = runtime.state.browser.session_revision();
    runtime.pointer_down(x, y);
    runtime.pointer_move(x + 60.0, y);
    runtime.frame(2.0 / 60.0);
    runtime.pointer_up(x + 60.0, y);
    runtime.frame(3.0 / 60.0);
    let after = widths(&runtime);
    assert_eq!(before[0], after[0]);
    assert!((after[1] - before[1] - 60.0).abs() <= 1.0);
    assert!((before[2] - after[2] - 60.0).abs() <= 1.0);
    assert_ne!(runtime.state.browser.session_revision(), revision);
}

/// The centre of the divider keyed `key`, where a press grabs it.
fn divider_centre(runtime: &elaris_ui::Runtime<AppState>, key: &str) -> [f32; 2] {
    let [x, y, w, h] = runtime
        .elements()
        .into_iter()
        .find(|element| element.key.as_deref() == Some(key))
        .unwrap()
        .rect;
    [x + w / 2.0, y + h / 2.0]
}

#[test]
fn divider_snaps_to_equal_widths_and_accepts_precise_keyboard_changes() {
    use elaris_ui::{Env, Key, KeyEvent, Runtime};

    let mut state = AppState::new(Some("one.example"));
    let two = state.browser.open_tab("two.example").unwrap();
    state.browser.place_split(two, 1);
    let mut runtime = Runtime::new(state, crate::ui::view, (1280.0, 640.0), Env::default());
    runtime.frame(0.0);
    runtime.frame(0.016);
    let [x, y] = divider_centre(&runtime, "split-divider");
    runtime.pointer_down(x, y);
    runtime.pointer_move(x + 60.0, y);
    runtime.frame(0.016);
    assert!(!runtime.state.browser.split.unwrap().is_even());
    runtime.pointer_move(x + 9.0, y);
    runtime.pointer_up(x + 9.0, y);
    runtime.frame(0.016);
    assert!(runtime.state.browser.split.unwrap().is_even());

    runtime.update(|_, tx| tx.focus("split-divider", true));
    runtime.frame(0.016);
    let width = runtime.state.browser.content_width();
    let split = runtime.state.browser.split.unwrap();
    let middle = split.divider_position(width, 0).unwrap();
    let (min, max) = split.divider_limits(width, 0).unwrap();
    for (key, shift, expected) in [
        (Key::Right, false, middle + 16.0),
        (Key::Left, true, middle + 15.0),
        (Key::Home, false, min),
        (Key::End, false, max),
        (Key::Enter, false, middle),
    ] {
        runtime.key(KeyEvent {
            key,
            mods: Mods {
                shift,
                ..Default::default()
            },
        });
        runtime.frame(0.016);
        let current = runtime
            .state
            .browser
            .split
            .unwrap()
            .divider_position(width, 0)
            .unwrap();
        assert!((current - expected).abs() < 0.01, "{current} vs {expected}");
    }
}

#[test]
fn escape_during_a_divider_drag_puts_the_split_back() {
    use elaris_ui::{Env, Key, KeyEvent, Runtime};

    let mut state = AppState::new(Some("one.example"));
    let two = state.browser.open_tab("two.example").unwrap();
    state.browser.place_split(two, 0);
    state.browser.set_viewport([1008.0, 600.0]);
    state.browser.resize_split(0, 625.0);
    let split = state.browser.split;
    let saved = state.session_snapshot().split;
    assert!(!split.unwrap().is_even());
    let mut runtime = Runtime::new(
        state,
        crate::ui::view,
        (1040.0, 640.0),
        Env::new(false, 1.0),
    );
    runtime.frame(0.0);
    runtime.frame(1.0 / 60.0);
    let [x, y] = divider_centre(&runtime, "split-divider");

    runtime.pointer_down(x, y);
    runtime.pointer_move(x - 120.0, y);
    runtime.frame(2.0 / 60.0);
    assert!(
        runtime.state.browser.split != split,
        "the drag moves the divider"
    );
    runtime.key(KeyEvent {
        key: Key::Escape,
        mods: Mods::default(),
    });
    runtime.frame(3.0 / 60.0);
    assert!(runtime.state.browser.split == split, "Escape puts it back");
    runtime.pointer_up(x - 120.0, y);
    runtime.frame(4.0 / 60.0);
    assert!(
        runtime.state.browser.split == split,
        "the release after Escape doesn't move it again"
    );
    assert_eq!(runtime.state.session_snapshot().split, saved);
}

#[test]
fn a_cancelled_divider_drag_keeps_three_even_panes_even() {
    use elaris_ui::{Env, Runtime};

    let open = |width: f32| {
        let mut state = AppState::new(Some("one.example"));
        let one = state.browser.active_tab().unwrap().id();
        let two = state.browser.open_tab("two.example").unwrap();
        let three = state.browser.open_tab("three.example").unwrap();
        state.set_split_view_limit(3);
        state.browser.place_split(one, 0);
        state.browser.place_split(two, 1);
        state.browser.place_split(three, 2);
        assert!(
            state
                .browser
                .move_pane(2, 1, crate::browser::split::PaneDrop::After)
        );
        let mut runtime =
            Runtime::new(state, crate::ui::view, (width, 640.0), Env::new(false, 1.0));
        runtime.frame(0.0);
        runtime.frame(1.0 / 60.0);
        runtime
    };
    // Turning the even third into pixels and back misses it by a rounding error at some
    // widths, 810 among them, so the restore must not round-trip through the pointer.
    let sidebar = 960.0 - open(960.0).state.browser.content_width();
    let mut runtime = open(810.0 + sidebar);
    assert_eq!(runtime.state.browser.content_width(), 810.0);
    let split = runtime.state.browser.split.unwrap();
    assert_eq!(split.row_ranges().len(), 1, "one row of three");
    assert!(split.is_even());
    let [x, y] = divider_centre(&runtime, "split-grid-divider-0");

    runtime.pointer_down(x, y);
    runtime.pointer_move(x + 60.0, y);
    runtime.frame(2.0 / 60.0);
    assert!(!runtime.state.browser.split.unwrap().is_even());
    // Losing the pointer to the system (focus loss, a modal) cancels without Escape.
    runtime.cancel_pointer();
    runtime.frame(3.0 / 60.0);
    assert!(
        runtime.state.browser.split.unwrap().is_even(),
        "{:?}",
        &runtime.state.browser.split.unwrap().dividers[..3]
    );
}

#[test]
fn a_pane_closing_mid_divider_drag_keeps_the_saved_split_loadable() {
    use elaris_ui::{Env, Runtime};

    let mut state = AppState::new(Some("one.example"));
    let one = state.browser.active_tab().unwrap().id();
    let two = state.browser.open_tab("two.example").unwrap();
    let three = state.browser.open_tab("three.example").unwrap();
    let four = state.browser.open_tab("four.example").unwrap();
    state.set_split_view_limit(4);
    for (side, id) in [one, two, three, four].into_iter().enumerate() {
        state.browser.place_split(id, side);
    }
    state.browser.activate_tab(one);
    state.browser.set_viewport([1008.0, 600.0]);
    assert_eq!(state.browser.split.unwrap().row_ranges(), [0..2, 2..4]);
    state.browser.resize_split(2, 600.0);
    let mut runtime = Runtime::new(
        state,
        crate::ui::view,
        (1040.0, 640.0),
        Env::new(false, 1.0),
    );
    runtime.frame(0.0);
    runtime.frame(1.0 / 60.0);
    let [x, y] = divider_centre(&runtime, "split-grid-divider-2");

    runtime.pointer_down(x, y);
    runtime.pointer_move(x - 40.0, y);
    runtime.frame(2.0 / 60.0);
    // The last pane closes under the held pointer (a shortcut, or the page calling
    // `window.close()`), so two over two reflows into two over one and the divider unmounts.
    runtime.update(|state, _| state.browser.remove_from_split(four));
    runtime.frame(3.0 / 60.0);
    runtime.pointer_up(x - 40.0, y);
    runtime.frame(4.0 / 60.0);

    let split = runtime.state.browser.split.unwrap();
    assert_eq!(split.row_ranges(), [0..2, 2..3]);
    assert_eq!(split.dividers[2], 0.0, "a row's end holds no share");
    let json = serde_json::to_string(&runtime.state.session_snapshot()).unwrap();
    let session: Session = serde_json::from_str(&json).unwrap();
    let mut restored = AppState::new(None);
    restored.restore_session(&session);
    assert_eq!(
        restored.browser.split.map(|split| split.pane_count),
        Some(3),
        "the split survives a relaunch"
    );
}
