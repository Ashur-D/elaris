// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use crate::ui::theme;
use elaris_ui::{Env, Key, KeyEvent, Runtime};

/// A window with `count` pinned tabs in the grid and a regular tab on screen.
fn grid(count: usize) -> (AppState, Vec<TabId>, TabId) {
    let mut state = AppState::new(Some("regular.example"));
    let regular = state.browser.active_tab().unwrap().id();
    let pins = (0..count)
        .map(|index| {
            let id = state
                .browser
                .open_tab(&format!("pin-{index}.example"))
                .unwrap();
            state
                .browser
                .move_tab_to(id, TabSection::Pinned, index)
                .unwrap();
            id
        })
        .collect();
    state.browser.activate_tab(regular);
    state.settings.pinned_tabs_grid = true;
    (state, pins, regular)
}

fn window(state: AppState) -> Runtime<AppState> {
    let mut window = Runtime::new(state, crate::ui::view, (960.0, 640.0), Env::new(false, 1.0));
    settle(&mut window);
    window
}

fn key(id: TabId) -> String {
    format!("tab-{}", id.raw())
}

fn tile(window: &Runtime<AppState>, id: TabId) -> [f32; 4] {
    window.presented(&key(id)).unwrap().0
}

fn middle([x, y, w, h]: [f32; 4]) -> [f32; 2] {
    [x + w / 2.0, y + h / 2.0]
}

fn drag(window: &mut Runtime<AppState>, from: [f32; 2], to: [f32; 2]) {
    window.pointer_move(from[0], from[1]);
    window.pointer_down(from[0], from[1]);
    window.frame(0.0);
    for step in 1..=8 {
        let at = |axis: usize| from[axis] + (to[axis] - from[axis]) * step as f32 / 8.0;
        window.pointer_move(at(0), at(1));
        window.frame(1.0 / 60.0);
        assert!(
            window.state.tab_drag.is_dragging(),
            "the drag goes on at step {step}"
        );
    }
    window.frame(0.5);
    window.pointer_up(to[0], to[1]);
    for _ in 0..60 {
        window.frame(1.0 / 60.0);
    }
    assert!(window.state.tab_drag.visual().is_none(), "the card landed");
}

fn pinned(window: &Runtime<AppState>) -> Vec<TabId> {
    window
        .state
        .browser
        .section_tabs(TabSection::Pinned)
        .map(Tab::id)
        .collect()
}

#[test]
fn pinned_tabs_fill_rows_of_equal_icon_tiles_only_while_the_setting_is_on() {
    let (mut state, pins, regular) = grid(6);
    state.settings.pinned_tabs_grid = false;
    let mut window = window(state);
    let row = tile(&window, pins[0]);
    assert_eq!(row[2], tile(&window, regular)[2], "a list by default");
    assert!(tile(&window, pins[1])[1] > row[1]);

    window.update(|state, _| state.set_pinned_tabs_grid(true));
    settle(&mut window);
    let tiles: Vec<_> = pins.iter().map(|id| tile(&window, *id)).collect();
    for (index, rect) in tiles.iter().enumerate() {
        let (above, left) = (tiles[index % 4], tiles[index / 4 * 4]);
        assert!((rect[0] - above[0]).abs() < 0.1, "{tiles:?}");
        assert!((rect[1] - left[1]).abs() < 0.1, "{tiles:?}");
        assert!((rect[2] - tiles[0][2]).abs() < 0.1, "{tiles:?}");
        assert_eq!(rect[3], theme::ROW_HEIGHT);
    }
    assert!((tiles[3][0] + tiles[3][2] - row[0] - row[2]).abs() < 0.1);
    assert_eq!(tile(&window, regular)[2], row[2], "regular tabs keep rows");

    click(&mut window, &key(pins[5]));
    assert_eq!(
        window.state.browser.active_tab().map(Tab::id),
        Some(pins[5])
    );
}

#[test]
fn folders_and_splits_keep_a_full_row_and_a_folders_tabs_are_tiles() {
    let (mut state, pins, regular) = grid(6);
    let folder = state
        .browser
        .create_folder(&[pins[2], pins[3]], "Work")
        .unwrap();
    state.browser.activate_tab(pins[4]);
    state.place_split_tab(pins[5], 1);
    let window = window(state);
    let full = tile(&window, regular)[2];
    let header = window
        .presented(&format!("folder-{}", folder.raw()))
        .unwrap()
        .0;
    assert_eq!(header[2], full);
    let [first, second] = [pins[2], pins[3]].map(|id| tile(&window, id));
    assert!(first[1] > header[1] && first[0] > header[0]);
    assert_eq!(first[1], second[1]);
    assert!(second[0] > first[0]);
    let split = crate::ui::split_tabs::group_key(pins[4]);
    assert_eq!(window.presented(&split).unwrap().0[2], full);
}

#[test]
fn tiles_drag_along_a_row_and_between_rows() {
    let (state, pins, _) = grid(6);
    let mut window = window(state);
    let [a, b, c, d, e, f] = pins[..] else {
        unreachable!()
    };

    let from = middle(tile(&window, a));
    let [x, y, w, h] = tile(&window, c);
    drag(&mut window, from, [x + w * 0.8, y + h / 2.0]);
    assert_eq!(pinned(&window), [b, c, a, d, e, f]);

    let from = middle(tile(&window, b));
    let [x, y, w, h] = tile(&window, e);
    drag(&mut window, from, [x + w * 0.8, y + h / 2.0]);
    assert_eq!(pinned(&window), [c, a, d, e, b, f]);

    let from = middle(tile(&window, f));
    let [x, y, w, h] = tile(&window, c);
    drag(&mut window, from, [x + w * 0.2, y + h / 2.0]);
    assert_eq!(pinned(&window), [f, c, a, d, e, b]);
}

#[test]
fn a_regular_tab_drops_between_tiles_and_a_tile_drops_back_into_the_list() {
    let (state, pins, regular) = grid(2);
    let mut window = window(state);
    let list = middle(tile(&window, regular));
    let [x, y, w, h] = tile(&window, pins[1]);
    drag(&mut window, list, [x + w * 0.2, y + h / 2.0]);
    assert_eq!(pinned(&window), [pins[0], regular, pins[1]]);
    assert!((tile(&window, regular)[2] - w).abs() < 0.1);

    let from = middle(tile(&window, regular));
    drag(&mut window, from, [list[0], list[1] + 60.0]);
    assert_eq!(pinned(&window), pins);
}

#[test]
fn room_beside_a_folders_last_tile_drops_into_the_folder() {
    let (mut state, pins, _) = grid(4);
    let folder = state
        .browser
        .create_folder(&[pins[1], pins[2]], "Work")
        .unwrap();
    let mut window = window(state);
    let from = middle(tile(&window, pins[0]));
    let header = middle(
        window
            .presented(&format!("folder-{}", folder.raw()))
            .unwrap()
            .0,
    );
    window.pointer_move(from[0], from[1]);
    window.pointer_down(from[0], from[1]);
    window.frame(0.0);
    window.pointer_move(header[0], header[1]);
    window.frame(0.5);
    assert!(window.state.tab_drag.is_dragging());

    // Entering the folder removes the source's now-empty grid row. Follow the
    // live last tile after the folder moves up, rather than its former position.
    let beside_last = |window: &Runtime<AppState>| {
        let [x, y, w, h] = tile(window, pins[2]);
        [x + w + 12.0, y + h / 2.0]
    };
    for _ in 0..2 {
        let [x, y] = beside_last(&window);
        window.pointer_move(x, y);
        window.frame(0.5);
        assert!(window.state.tab_drag.is_dragging());
    }
    let [x, y] = beside_last(&window);
    window.pointer_up(x, y);
    for _ in 0..60 {
        window.frame(1.0 / 60.0);
    }
    assert!(window.state.tab_drag.visual().is_none(), "the card landed");
    assert_eq!(
        window.state.browser.tab(pins[0]).unwrap().folder(),
        Some(folder)
    );
    assert_eq!(pinned(&window), [pins[1], pins[2], pins[0], pins[3]]);
}

#[test]
fn arrow_keys_move_through_the_grid_by_column() {
    let (mut state, pins, _) = grid(6);
    state.browser.activate_tab(pins[1]);
    let mut window = window(state);
    window.update(move |_, tx| tx.focus(key(pins[1]), true));
    settle(&mut window);
    let pins = pinned(&window);
    for (arrow, expected) in [
        (Key::Down, 5),
        (Key::Left, 4),
        (Key::Up, 0),
        (Key::Right, 1),
        (Key::Right, 2),
        (Key::Down, 5),
    ] {
        window.key(KeyEvent {
            key: arrow.clone(),
            mods: Mods::default(),
        });
        settle(&mut window);
        assert_eq!(
            window.state.browser.active_tab().map(Tab::id),
            Some(pins[expected]),
            "{arrow:?}"
        );
    }
}

#[test]
fn renaming_a_tile_opens_the_name_card() {
    let (state, pins, _) = grid(2);
    let mut window = window(state);
    let id = pins[0];
    window.update(move |state, tx| state.start_tab_rename(id, tx));
    settle(&mut window);
    assert!(window.presented("tab-name-card").is_some());
}
