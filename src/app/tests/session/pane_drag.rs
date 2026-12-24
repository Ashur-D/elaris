// SPDX-License-Identifier: GPL-3.0-only

use super::*;

#[test]
fn dragging_a_pane_by_its_grip_rearranges_the_split_and_escape_cancels() {
    use crate::browser::split::Split;
    use elaris_ui::{Env, Key, KeyEvent, Runtime};

    let mut state = AppState::new(Some("one.example"));
    let one = state.browser.active_tab().unwrap().id();
    let two = state.browser.open_tab("two.example").unwrap();
    let three = state.browser.open_tab("three.example").unwrap();
    let four = state.browser.open_tab("four.example").unwrap();
    state.set_split_view_limit(4);
    state.browser.split = Split::of(&[one, two, three, four], 0.5);
    state.browser.activate_tab(one);
    let mut runtime = Runtime::new(
        state,
        crate::ui::view,
        (1040.0, 640.0),
        Env::new(false, 1.0),
    );
    runtime.frame(0.0);
    let pane = |runtime: &Runtime<AppState>, id: crate::tab::TabId| {
        runtime
            .elements()
            .into_iter()
            .find(|element| element.key.as_deref() == Some(&format!("web-pane-{}", id.raw())))
            .unwrap()
            .rect
    };
    let split = |runtime: &Runtime<AppState>| runtime.state.browser.split.unwrap();
    assert_eq!(split(&runtime).row_ranges(), [0..2, 2..4]);

    // A press beside the grip still reaches the page.
    let [x, y, _, _] = pane(&runtime, two);
    runtime.pointer_move(x + 20.0, y + 15.0);
    runtime.pointer_down(x + 20.0, y + 15.0);
    runtime.pointer_up(x + 20.0, y + 15.0);
    runtime.frame(0.5 / 60.0);
    assert_eq!(
        runtime.state.browser.active_tab().map(|tab| tab.id()),
        Some(two)
    );
    assert_eq!(runtime.state.pane_drag, None);

    // The grip shows once the pointer nears the top of pane three, and drags it beside two.
    let [x, y, w, _] = pane(&runtime, three);
    let grip = [x + w / 2.0, y + 15.0];
    runtime.pointer_move(grip[0], grip[1]);
    runtime.frame(1.0 / 60.0);
    assert_eq!(runtime.state.pane_grip, Some(2));
    runtime.pointer_down(grip[0], grip[1]);
    runtime.frame(2.0 / 60.0);
    let [x, y, w, h] = pane(&runtime, two);
    let edge = [x + w - 8.0, y + h / 2.0];
    runtime.pointer_move(edge[0], edge[1]);
    runtime.frame(3.0 / 60.0);
    assert_eq!(
        runtime.state.pane_drag.and_then(|drag| drag.target),
        Some((1, crate::browser::split::PaneDrop::After))
    );
    runtime.pointer_up(edge[0], edge[1]);
    runtime.frame(4.0 / 60.0);
    assert_eq!(runtime.state.pane_drag, None);
    assert_eq!(split(&runtime).row_ranges(), [0..3, 3..4]);
    assert_eq!(
        runtime.state.browser.visible_tabs(),
        [Some(one), Some(two), Some(three), Some(four)]
    );

    // Escape puts a pane back where it was.
    for step in 5..60 {
        runtime.frame(f64::from(step) / 60.0);
    }
    let [x, y, w, _] = pane(&runtime, four);
    let grip = [x + w / 2.0, y + 15.0];
    runtime.pointer_move(grip[0], grip[1]);
    runtime.frame(1.0);
    runtime.pointer_down(grip[0], grip[1]);
    runtime.frame(1.0 + 1.0 / 60.0);
    let [x, y, w, h] = pane(&runtime, one);
    let middle = [x + w / 2.0, y + h / 2.0];
    runtime.pointer_move(middle[0], middle[1]);
    runtime.frame(1.0 + 2.0 / 60.0);
    assert_eq!(
        runtime.state.pane_drag.and_then(|drag| drag.target),
        Some((0, crate::browser::split::PaneDrop::Swap))
    );
    let swap = format!(
        "Swap with {}",
        runtime.state.browser.tab(one).unwrap().label()
    );
    assert!(
        runtime
            .elements()
            .iter()
            .any(|element| element.text.as_deref() == Some(swap.as_str()))
    );
    runtime.key(KeyEvent {
        key: Key::Escape,
        mods: Mods::default(),
    });
    runtime.pointer_up(middle[0], middle[1]);
    runtime.frame(1.0 + 3.0 / 60.0);
    assert_eq!(runtime.state.pane_drag, None);
    assert_eq!(split(&runtime).row_ranges(), [0..3, 3..4]);
    assert_eq!(
        runtime.state.browser.visible_tabs(),
        [Some(one), Some(two), Some(three), Some(four)]
    );
}

#[test]
fn a_dragged_pane_never_shows_the_tab_that_slides_into_its_place() {
    use crate::browser::split::Split;
    use elaris_ui::{Env, Runtime};

    let mut state = AppState::new(Some("one.example"));
    let one = state.browser.active_tab().unwrap().id();
    let two = state.browser.open_tab("two.example").unwrap();
    let three = state.browser.open_tab("three.example").unwrap();
    state.set_split_view_limit(3);
    state.browser.split = Split::of(&[one, two, three], 0.5);
    state.browser.activate_tab(two);
    let mut runtime = Runtime::new(
        state,
        crate::ui::view,
        (1040.0, 640.0),
        Env::new(false, 1.0),
    );
    runtime.frame(0.0);
    let [x, y, w, h] = runtime
        .elements()
        .into_iter()
        .find(|element| element.key.as_deref() == Some(&format!("web-pane-{}", two.raw())))
        .unwrap()
        .rect;
    let grip = [x + w / 2.0, y + 15.0];
    runtime.pointer_move(grip[0], grip[1]);
    runtime.frame(1.0 / 60.0);
    runtime.pointer_down(grip[0], grip[1]);
    runtime.frame(2.0 / 60.0);
    runtime.pointer_move(grip[0] + 20.0, y + h / 2.0);
    runtime.frame(3.0 / 60.0);
    assert!(runtime.state.pane_drag.is_some());

    // Closing the pane before it shifts two into its slot and three into two's.
    runtime.state.browser.close_tab(one);
    runtime.invalidate();
    let label = runtime.state.browser.tab(three).unwrap().label().to_owned();
    for frame in 4..8 {
        runtime.frame(f64::from(frame) / 60.0);
        let card = runtime
            .elements()
            .into_iter()
            .find(|element| element.key.as_deref() == Some("pane-drag-card"));
        let shows_three = card.is_some_and(|card| {
            runtime.elements().into_iter().any(|element| {
                element.path.starts_with(&card.path) && element.text.as_deref() == Some(&label)
            })
        });
        assert!(!shows_three, "the card shows three in frame {frame}");
        assert!(
            runtime.elements().iter().all(
                |element| element.exiting || element.key.as_deref() != Some("pane-drag-source")
            ),
            "the preview dims three's pane in frame {frame}"
        );
    }
}

#[test]
fn stacked_split_rows_fill_the_split_height() {
    use crate::browser::split::Split;
    use elaris_ui::{Env, Runtime};

    let mut state = AppState::new(Some("one.example"));
    let one = state.browser.active_tab().unwrap().id();
    let two = state.browser.open_tab("two.example").unwrap();
    let three = state.browser.open_tab("three.example").unwrap();
    state.set_split_view_limit(3);
    let mut split = Split::of(&[one, two, three], 0.5).unwrap();
    split.rows = Some(std::array::from_fn(|index| index as u8));
    state.browser.split = Some(split);
    state.browser.activate_tab(one);
    let mut runtime = Runtime::new(
        state,
        crate::ui::view,
        (1040.0, 640.0),
        Env::new(false, 1.0),
    );
    // Some heights give whole-pixel rows whose shares of the total sum to just under one.
    for height in 200..260 {
        runtime.set_viewport((1040.0, height as f32), 1.0);
        for _ in 0..4 {
            runtime.frame(0.0);
        }
        let split = runtime.state.browser.split.unwrap();
        let elements = runtime.elements();
        let (drawn, expected) = (0..3).fold((0.0, 0.0), |(drawn, expected), row| {
            let key = format!("split-grid-row-{row}");
            let rect = elements
                .iter()
                .find(|element| element.key.as_deref() == Some(&key))
                .unwrap()
                .rect;
            (
                drawn + rect[3],
                expected + split.pane_rect(runtime.state.split_rect, row)[3],
            )
        });
        assert!(
            (drawn - expected).abs() < 0.5,
            "the rows fill {drawn} of {expected} points in a {height} window"
        );
    }
}

#[test]
fn keyboard_focus_follows_the_page_a_swap_moves() {
    use crate::browser::split::Split;
    use elaris_ui::{Env, Runtime};

    let mut state = AppState::new(Some("one.example"));
    let one = state.browser.active_tab().unwrap().id();
    let two = state.browser.open_tab("two.example").unwrap();
    state.browser.split = Split::of(&[one, two], 0.5);
    state.browser.activate_tab(one);
    let mut runtime = Runtime::new(
        state,
        crate::ui::view,
        (1040.0, 640.0),
        Env::new(false, 1.0),
    );
    runtime.frame(0.0);
    let pane = |runtime: &Runtime<AppState>, id: TabId| {
        runtime
            .elements()
            .into_iter()
            .find(|element| element.key.as_deref() == Some(&format!("web-pane-{}", id.raw())))
            .unwrap()
            .rect
    };
    let focused = |runtime: &Runtime<AppState>| {
        runtime
            .elements()
            .into_iter()
            .find(|element| element.focused)
            .and_then(|element| element.key)
    };

    let [x, y, w, _] = pane(&runtime, one);
    runtime.pointer_move(x + 20.0, y + 15.0);
    runtime.pointer_down(x + 20.0, y + 15.0);
    runtime.pointer_up(x + 20.0, y + 15.0);
    runtime.frame(1.0 / 60.0);
    assert_eq!(
        focused(&runtime).as_deref(),
        Some(crate::ui::viewport::focus_key(&runtime.state.browser))
    );
    let grip = [x + w / 2.0, y + 15.0];
    runtime.pointer_move(grip[0], grip[1]);
    runtime.frame(2.0 / 60.0);
    runtime.pointer_down(grip[0], grip[1]);
    runtime.frame(3.0 / 60.0);
    let [x, y, w, h] = pane(&runtime, two);
    let middle = [x + w / 2.0, y + h / 2.0];
    runtime.pointer_move(middle[0], middle[1]);
    runtime.frame(4.0 / 60.0);
    assert_eq!(
        runtime.state.pane_drag.and_then(|drag| drag.target),
        Some((1, crate::browser::split::PaneDrop::Swap))
    );
    runtime.pointer_up(middle[0], middle[1]);
    runtime.frame(5.0 / 60.0);
    assert_eq!(runtime.state.browser.visible_tabs(), [Some(two), Some(one)]);
    assert_eq!(runtime.state.browser.active_tab().unwrap().id(), one);
    assert_eq!(
        focused(&runtime).as_deref(),
        Some(crate::ui::viewport::focus_key(&runtime.state.browser))
    );
}

#[test]
fn a_pane_drop_lands_only_on_the_split_and_layout_it_was_aimed_at() {
    use crate::browser::split::Split;
    use elaris_ui::{Env, Runtime};

    let start = |runtime: &mut Runtime<AppState>, from: TabId, onto: TabId, fraction: f32| {
        let rect = |runtime: &Runtime<AppState>, id: TabId| {
            runtime
                .elements()
                .into_iter()
                .find(|element| element.key.as_deref() == Some(&format!("web-pane-{}", id.raw())))
                .unwrap()
                .rect
        };
        let [x, y, w, _] = rect(runtime, from);
        let grip = [x + w / 2.0, y + 15.0];
        runtime.pointer_move(grip[0], grip[1]);
        runtime.frame(1.0 / 60.0);
        runtime.pointer_down(grip[0], grip[1]);
        runtime.frame(2.0 / 60.0);
        let [x, y, w, h] = rect(runtime, onto);
        let point = [x + w * fraction, y + h / 2.0];
        runtime.pointer_move(point[0], point[1]);
        runtime.frame(3.0 / 60.0);
        point
    };

    // Another split comes on screen mid-drag: the drop must not rearrange it.
    let mut state = AppState::new(Some("one.example"));
    let one = state.browser.active_tab().unwrap().id();
    let two = state.browser.open_tab("two.example").unwrap();
    let three = state.browser.open_tab("three.example").unwrap();
    let four = state.browser.open_tab("four.example").unwrap();
    state.browser.split = Split::of(&[three, four], 0.5);
    state.browser.activate_tab(three);
    state.browser.park_split();
    state.browser.split = Split::of(&[one, two], 0.5);
    state.browser.activate_tab(one);
    let mut runtime = Runtime::new(
        state,
        crate::ui::view,
        (1040.0, 640.0),
        Env::new(false, 1.0),
    );
    runtime.frame(0.0);
    let point = start(&mut runtime, one, two, 0.5);
    assert_eq!(
        runtime.state.pane_drag.and_then(|drag| drag.target),
        Some((1, crate::browser::split::PaneDrop::Swap))
    );
    runtime.state.browser.activate_tab(three);
    runtime.frame(4.0 / 60.0);
    runtime.pointer_up(point[0], point[1]);
    runtime.frame(5.0 / 60.0);
    assert_eq!(runtime.state.pane_drag, None);
    assert_eq!(
        runtime.state.browser.visible_tabs(),
        [Some(three), Some(four)]
    );

    // The window shrinks mid-drag, so the pointer no longer means the drop the preview showed.
    let mut state = AppState::new(Some("one.example"));
    let one = state.browser.active_tab().unwrap().id();
    let two = state.browser.open_tab("two.example").unwrap();
    state.browser.split = Split::of(&[one, two], 0.5);
    state.browser.activate_tab(one);
    let mut runtime = Runtime::new(
        state,
        crate::ui::view,
        (1040.0, 640.0),
        Env::new(false, 1.0),
    );
    runtime.frame(0.0);
    let point = start(&mut runtime, two, one, 0.2);
    assert_eq!(
        runtime.state.pane_drag.and_then(|drag| drag.target),
        Some((0, crate::browser::split::PaneDrop::Before))
    );
    runtime.set_viewport((760.0, 640.0), 1.0);
    runtime.frame(4.0 / 60.0);
    runtime.pointer_up(point[0], point[1]);
    runtime.frame(5.0 / 60.0);
    assert_eq!(runtime.state.pane_drag, None);
    assert_eq!(runtime.state.browser.visible_tabs(), [Some(one), Some(two)]);

    // The target pane closes mid-drag and the next tab slides into its slot under the pointer.
    let mut state = AppState::new(Some("one.example"));
    let one = state.browser.active_tab().unwrap().id();
    let two = state.browser.open_tab("two.example").unwrap();
    let three = state.browser.open_tab("three.example").unwrap();
    let four = state.browser.open_tab("four.example").unwrap();
    state.set_split_view_limit(4);
    state.browser.split = Split::of(&[one, two, three, four], 0.5);
    state.browser.activate_tab(one);
    let mut runtime = Runtime::new(
        state,
        crate::ui::view,
        (1040.0, 640.0),
        Env::new(false, 1.0),
    );
    runtime.frame(0.0);
    let point = start(&mut runtime, one, two, 0.5);
    assert_eq!(
        runtime.state.pane_drag.and_then(|drag| drag.target),
        Some((1, crate::browser::split::PaneDrop::Swap))
    );
    runtime.state.browser.close_tab(two);
    runtime.frame(4.0 / 60.0);
    runtime.pointer_up(point[0], point[1]);
    runtime.frame(5.0 / 60.0);
    assert_eq!(runtime.state.pane_drag, None);
    assert_eq!(
        runtime.state.browser.visible_tabs(),
        [Some(one), Some(three), Some(four)]
    );
}

#[test]
fn a_pane_drop_is_dropped_when_the_split_shrinks_before_release() {
    use crate::browser::split::Split;
    use elaris_ui::{Env, Runtime};

    let mut state = AppState::new(Some("one.example"));
    let one = state.browser.active_tab().unwrap().id();
    let two = state.browser.open_tab("two.example").unwrap();
    let three = state.browser.open_tab("three.example").unwrap();
    state.set_split_view_limit(3);
    state.browser.split = Split::of(&[one, two, three], 0.5);
    state.browser.activate_tab(one);
    let mut runtime = Runtime::new(
        state,
        crate::ui::view,
        (1040.0, 640.0),
        Env::new(false, 1.0),
    );
    runtime.frame(0.0);
    let rect = |runtime: &Runtime<AppState>, id: TabId| {
        runtime
            .elements()
            .into_iter()
            .find(|element| element.key.as_deref() == Some(&format!("web-pane-{}", id.raw())))
            .unwrap()
            .rect
    };
    let [x, y, w, _] = rect(&runtime, three);
    let grip = [x + w / 2.0, y + 15.0];
    runtime.pointer_move(grip[0], grip[1]);
    runtime.frame(1.0 / 60.0);
    runtime.pointer_down(grip[0], grip[1]);
    runtime.frame(2.0 / 60.0);
    let [x, y, w, h] = rect(&runtime, one);
    let point = [x + w / 2.0, y + h / 2.0];
    runtime.pointer_move(point[0], point[1]);
    runtime.frame(3.0 / 60.0);
    assert_eq!(
        runtime.state.pane_drag.and_then(|drag| drag.target),
        Some((0, crate::browser::split::PaneDrop::Swap))
    );

    // A config reload trims the split, and the release runs before the view rebuilds.
    runtime.state.set_split_view_limit(2);
    runtime.pointer_up(point[0], point[1]);
    runtime.frame(4.0 / 60.0);
    assert_eq!(runtime.state.pane_drag, None);
    assert_eq!(runtime.state.browser.visible_tabs(), [Some(one), Some(two)]);
}
