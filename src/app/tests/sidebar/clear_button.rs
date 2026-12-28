// SPDX-License-Identifier: GPL-3.0-only

//! Clear, at the end of the divider above regular tabs, shows while the pointer is on the sidebar
//! or the keyboard is on the button, and the divider's line fills its place otherwise.

use super::*;
use crate::tab::TabSection;
use elaris_ui::{Env, Key, KeyEvent, Runtime, TouchPhase};

const SIZE: (f32, f32) = (960.0, 640.0);
const PAGE: [f32; 2] = [480.0, 400.0];

/// A window on `side` with a regular tab, and another tab in `section`.
fn window(side: SidebarSide, section: TabSection, collapsed: bool) -> (Runtime<AppState>, TabId) {
    let mut state = AppState::new(Some("one.example"));
    let first = state.browser.active_tab().unwrap().id();
    let regular = state.browser.open_tab("two.example").unwrap();
    state.browser.move_tab_to(first, section, 0).unwrap();
    state.settings.sidebar_side = side;
    state.sidebar.collapsed = collapsed;
    let mut window = Runtime::new(state, crate::ui::view, SIZE, Env::new(false, 1.0));
    window.set_full_keyboard_access(true);
    run(&mut window);
    (window, regular)
}

fn run(window: &mut Runtime<AppState>) {
    for _ in 0..60 {
        window.frame(1.0 / 60.0);
    }
}

fn point(window: &mut Runtime<AppState>, [x, y]: [f32; 2]) {
    window.pointer_move(x, y);
    run(window);
}

/// An empty stretch of the sidebar on `side`.
fn on_sidebar(side: SidebarSide) -> [f32; 2] {
    match side {
        SidebarSide::Left => [90.0, 450.0],
        SidebarSide::Right => [SIZE.0 - 90.0, 450.0],
    }
}

fn opacity(window: &Runtime<AppState>, key: &str) -> f32 {
    let elements = window.elements();
    let mut found = elements.iter().filter(|el| el.key.as_deref() == Some(key));
    let element = found.next().unwrap_or_else(|| panic!("no {key}"));
    assert!(found.next().is_none(), "two {key}");
    element.opacity
}

/// Clear shows and the line makes room for it, or the line fills its place.
#[track_caller]
fn assert_shown(window: &Runtime<AppState>, shown: bool) {
    let (button, line) = if shown { (1.0, 0.0) } else { (0.0, 1.0) };
    assert_eq!(opacity(window, "clear-tabs"), button, "Clear's opacity");
    assert_eq!(opacity(window, "clear-tabs-line"), line, "line's opacity");
}

fn key(window: &mut Runtime<AppState>, key: Key) {
    window.key(KeyEvent {
        key,
        mods: Mods::default(),
    });
    window.frame(1.0 / 60.0);
}

#[test]
fn clear_shows_only_while_the_pointer_is_on_the_docked_sidebar_and_moves_no_row() {
    for side in [SidebarSide::Left, SidebarSide::Right] {
        // One divider sits under the favourites, one under the pins, one above bare tabs.
        for section in [
            TabSection::Favourite,
            TabSection::Pinned,
            TabSection::Regular,
        ] {
            let (mut window, regular) = window(side, section, false);
            let row = format!("tab-{}", regular.raw());
            point(&mut window, PAGE);
            assert_shown(&window, false);
            let resting = element_rect(&window, &row);
            assert!(resting.is_some());

            window.pointer_move(on_sidebar(side)[0], on_sidebar(side)[1]);
            for _ in 0..30 {
                window.frame(1.0 / 60.0);
                assert_eq!(element_rect(&window, &row), resting);
            }
            assert_shown(&window, true);

            point(&mut window, PAGE);
            assert_shown(&window, false);
        }
    }
}

#[test]
fn the_line_reaches_the_end_of_the_divider_while_clear_is_hidden() {
    let (window, _) = window(SidebarSide::Left, TabSection::Favourite, false);
    let [clear_x, _, clear_w, _] = element_rect(&window, "clear-tabs").unwrap();
    let [line_x, _, line_w, _] = element_rect(&window, "clear-tabs-line").unwrap();
    assert!((line_x + line_w - (clear_x + clear_w)).abs() < 0.01);
    assert!((clear_x - line_x - crate::ui::theme::ROW_GAP).abs() < 0.01);
}

#[test]
fn clear_shows_on_the_floating_sidebar_until_the_pointer_leaves_it() {
    for side in [SidebarSide::Left, SidebarSide::Right] {
        let (mut window, _) = window(side, TabSection::Favourite, true);
        let edge = if side == SidebarSide::Right {
            SIZE.0 - 1.0
        } else {
            1.0
        };
        point(&mut window, [edge, 450.0]);
        point(&mut window, on_sidebar(side));
        assert!(element_rect(&window, "sidebar-peek").is_some());
        assert_shown(&window, true);

        // The panel stays a moment after the pointer leaves; Clear does not.
        point(&mut window, PAGE);
        assert!(element_rect(&window, "sidebar-peek").is_some());
        assert_shown(&window, false);
    }
}

#[test]
fn keyboard_and_screen_reader_users_reach_the_hidden_clear_button() {
    let (mut window, regular) = window(SidebarSide::Left, TabSection::Favourite, false);
    point(&mut window, PAGE);
    assert_shown(&window, false);
    assert!(
        window
            .accessibility_json()
            .to_string()
            .contains("Clear tabs")
    );

    let focused = |window: &Runtime<AppState>| {
        window
            .elements()
            .into_iter()
            .any(|el| el.focused && el.key.as_deref() == Some("clear-tabs"))
    };
    for _ in 0..30 {
        key(&mut window, Key::Tab);
        if focused(&window) {
            break;
        }
        // Focus elsewhere in the sidebar leaves it hidden.
        assert_eq!(opacity(&window, "clear-tabs"), 0.0);
    }
    assert!(focused(&window), "Tab reaches Clear");
    run(&mut window);
    assert_shown(&window, true);

    // Neither a passing pointer nor one that leaves takes it from under the keyboard.
    point(&mut window, on_sidebar(SidebarSide::Left));
    point(&mut window, PAGE);
    assert!(focused(&window));
    assert_shown(&window, true);

    // Nor does a press that keeps focus where it is.
    window.secondary_down(PAGE[0], PAGE[1]);
    window.secondary_up(PAGE[0], PAGE[1]);
    run(&mut window);
    assert_eq!(opacity(&window, "clear-tabs") == 1.0, focused(&window));

    window.update(|_, tx| tx.focus("clear-tabs", true));
    run(&mut window);
    key(&mut window, Key::Enter);
    assert!(window.state.browser.tab(regular).is_none());
}

#[test]
fn clear_stays_while_pressed_and_hides_after_a_click_once_the_pointer_leaves() {
    let (mut window, regular) = window(SidebarSide::Left, TabSection::Favourite, false);
    // The tab on screen survives a clear, which keeps the divider's button.
    let kept = window.state.browser.open_tab("three.example").unwrap();
    window.update(|state, _| state.activate(kept));
    run(&mut window);
    let [x, y, w, h] = element_rect(&window, "clear-tabs").unwrap();
    let (x, y) = (x + w / 2.0, y + h / 2.0);
    point(&mut window, [x, y]);
    window.pointer_down(x, y);
    run(&mut window);
    assert_shown(&window, true);
    // Held and dragged off the button, over the rows below.
    point(&mut window, [x - 60.0, y + 60.0]);
    assert_shown(&window, true);
    point(&mut window, [x, y]);
    window.pointer_up(x, y);
    run(&mut window);
    assert!(window.state.browser.tab(regular).is_none());

    // The click leaves no focus behind that would keep it showing.
    point(&mut window, PAGE);
    assert_shown(&window, false);
}

#[test]
fn clear_shows_for_touch_but_not_for_the_tap_that_finds_it_hidden() {
    // A quick tap, and one held long enough for Clear to come up under the finger.
    for held in [0, 6] {
        let (mut window, regular) = window(SidebarSide::Left, TabSection::Favourite, false);
        assert_shown(&window, false);
        let [x, y, w, h] = element_rect(&window, "clear-tabs").unwrap();
        let (x, y) = (x + w / 2.0, y + h / 2.0);
        let tap = |window: &mut Runtime<AppState>, at: f64| {
            window.touch(1, TouchPhase::Started, x, y, at);
            for _ in 0..held {
                window.frame(1.0 / 60.0);
            }
            window.touch(1, TouchPhase::Ended, x, y, at + 0.1);
            run(window);
        };
        tap(&mut window, 0.0);
        assert!(window.state.browser.tab(regular).is_some());
        assert_shown(&window, true);

        tap(&mut window, 5.0);
        assert!(window.state.browser.tab(regular).is_none());
    }
}

#[test]
fn a_mouse_after_touch_hides_clear_until_it_hovers() {
    let (mut window, _) = window(SidebarSide::Left, TabSection::Favourite, false);
    window.touch(1, TouchPhase::Started, PAGE[0], PAGE[1], 0.0);
    window.touch(1, TouchPhase::Ended, PAGE[0], PAGE[1], 0.05);
    run(&mut window);
    assert_shown(&window, true);
    point(&mut window, [PAGE[0] + 20.0, PAGE[1]]);
    assert_shown(&window, false);
}

#[test]
fn reduced_motion_swaps_clear_and_the_line_at_once() {
    let (mut window, _) = window(SidebarSide::Left, TabSection::Favourite, false);
    window.update(|state, _| state.settings.reduce_motion = true);
    run(&mut window);
    for (at, shown) in [(on_sidebar(SidebarSide::Left), true), (PAGE, false)] {
        window.pointer_move(at[0], at[1]);
        window.frame(1.0 / 60.0);
        window.frame(1.0 / 60.0);
        assert_shown(&window, shown);
    }
}

/// The address field's buttons set what counts as being on the sidebar.
#[test]
fn clear_shows_wherever_the_address_buttons_do() {
    let (mut window, _) = window(SidebarSide::Left, TabSection::Favourite, false);
    for y in (4..SIZE.1 as usize).step_by(12) {
        for x in [60.0, 150.0, 240.0] {
            point(&mut window, [x, y as f32]);
            let shown = element_rect(&window, "omnibox-buttons").is_some();
            assert_eq!(opacity(&window, "clear-tabs") == 1.0, shown, "at {x}, {y}");
        }
    }
}

#[test]
fn dragging_a_tab_keeps_clear_showing_over_the_sidebar() {
    let (mut window, regular) = window(SidebarSide::Left, TabSection::Favourite, false);
    let [x, y, _, h] = element_rect(&window, &format!("tab-{}", regular.raw())).unwrap();
    let (x, y) = (x + 24.0, y + h / 2.0);
    point(&mut window, [x, y]);
    window.pointer_down(x, y);
    window.frame(0.0);
    point(&mut window, [x + 10.0, y + 60.0]);
    assert!(window.state.tab_drag.is_dragging());
    assert_shown(&window, true);
    window.pointer_up(x + 10.0, y + 60.0);
    run(&mut window);
    assert_shown(&window, true);
}

#[test]
fn a_space_swiped_in_shows_clear_as_the_list_it_becomes_will() {
    let mut state = AppState::new(Some("one.example"));
    let work = state
        .browser
        .create_space("Work", None, None, elaris_core::context::ProfileId::DEFAULT)
        .unwrap();
    let home = state.browser.active_space();
    state.browser.focus_space(work);
    state.browser.open_tab("two.example").unwrap();
    state.browser.focus_space(home);
    state.spaces_ui.set_position_for_capture(0.45);
    let mut window = Runtime::new(state, crate::ui::view, SIZE, Env::new(false, 1.0));
    run(&mut window);
    for (at, shown) in [(on_sidebar(SidebarSide::Left), 1.0), (PAGE, 0.0)] {
        point(&mut window, at);
        let elements = window.elements();
        let clear: Vec<_> = elements
            .iter()
            .filter(|el| el.key.as_deref() == Some("clear-tabs"))
            .collect();
        assert_eq!(clear.len(), 2, "the space on screen and the one coming in");
        assert!(clear.iter().all(|el| el.opacity == shown));
    }
}
