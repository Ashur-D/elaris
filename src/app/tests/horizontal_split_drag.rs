// SPDX-License-Identifier: GPL-3.0-only

use elaris_ui::{Env, Runtime};

use super::*;
use crate::ui::{horizontal_tabs, theme};
use elaris_core::settings::TabLayout;

fn runtime(state: AppState) -> Runtime<AppState> {
    let mut runtime = Runtime::new(state, crate::ui::view, (960.0, 640.0), Env::new(false, 1.0));
    runtime.poll = Some(crate::app::poll);
    runtime.frame(0.0);
    runtime.frame(1.0);
    runtime
}

fn rect(runtime: &Runtime<AppState>, key: &str) -> [f32; 4] {
    runtime
        .elements()
        .into_iter()
        .find(|element| element.key.as_deref() == Some(key))
        .unwrap_or_else(|| panic!("missing {key}"))
        .rect
}

/// Drags `id` by its leading edge to `to` and drops it there.
fn drag_to(runtime: &mut Runtime<AppState>, id: TabId, to: [f32; 2]) {
    let tile = rect(runtime, &horizontal_tabs::key(id));
    let start = [tile[0] + theme::ROW_PADDING + 2.0, tile[1] + tile[3] / 2.0];
    runtime.pointer_move(start[0], start[1]);
    runtime.pointer_down(start[0], start[1]);
    runtime.frame(0.0);
    runtime.pointer_move(to[0], to[1]);
    runtime.frame(1.0 / 60.0);
    runtime.pointer_up(to[0], to[1]);
    for _ in 0..60 {
        runtime.frame(1.0 / 60.0);
    }
}

fn center([x, y, width, height]: [f32; 4]) -> [f32; 2] {
    [x + width / 2.0, y + height / 2.0]
}

fn sections(state: &AppState, ids: &[TabId]) -> Vec<TabSection> {
    ids.iter()
        .map(|id| state.browser.tab(*id).unwrap().section())
        .collect()
}

#[test]
fn a_split_pair_dragged_by_one_tab_moves_between_pinned_and_regular_whole() {
    let mut state = AppState::new(Some("https://one.example/"));
    let first = state.browser.active_tab().unwrap().id();
    let second = state.browser.open_tab("https://two.example/").unwrap();
    let third = state.browser.open_tab("https://three.example/").unwrap();
    let pinned = state.browser.open_tab("https://pinned.example/").unwrap();
    state
        .browser
        .move_tab_to(pinned, TabSection::Pinned, 0)
        .unwrap();
    state.place_split_tab(second, 1);
    state.set_tab_layout(TabLayout::Horizontal);
    let mut window = runtime(state);
    let pair = [first, second];

    let slot = center(rect(&window, &horizontal_tabs::key(pinned)));
    drag_to(&mut window, second, slot);
    assert_eq!(sections(&window.state, &pair), [TabSection::Pinned; 2]);
    assert_eq!(
        window.state.browser.tab(third).unwrap().section(),
        TabSection::Regular
    );

    let regular = rect(&window, &horizontal_tabs::key(third));
    drag_to(
        &mut window,
        first,
        [regular[0] + regular[2] * 0.75, center(regular)[1]],
    );
    assert_eq!(sections(&window.state, &pair), [TabSection::Regular; 2]);
}

#[test]
fn a_split_dragged_into_favourites_stays_whole() {
    let mut state = AppState::new(Some("https://one.example/"));
    let first = state.browser.active_tab().unwrap().id();
    let second = state.browser.open_tab("https://two.example/").unwrap();
    state.place_split_tab(second, 1);
    state.set_tab_layout(TabLayout::Horizontal);
    let mut window = runtime(state);

    let spot = center(rect(&window, "horizontal-favourites"));
    drag_to(&mut window, second, spot);
    assert_eq!(
        sections(&window.state, &[first, second]),
        [TabSection::Favourite; 2]
    );
}
