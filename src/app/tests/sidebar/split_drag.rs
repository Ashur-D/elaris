// SPDX-License-Identifier: GPL-3.0-only

use super::*;

/// Drags the split pair by its first tab onto the pinned section, or onto its drop spot.
fn drag_split_pair_to_pinned(with_pinned: bool) -> Vec<Option<TabSection>> {
    use elaris_ui::{Env, Runtime};

    let mut state = AppState::new(Some("one.example"));
    let first = state.browser.active_tab().unwrap().id();
    let second = state.browser.open_tab("two.example").unwrap();
    let pinned = state.browser.open_tab("pinned.example").unwrap();
    if with_pinned {
        state
            .browser
            .move_tab_to(pinned, TabSection::Pinned, 0)
            .unwrap();
    }
    state.activate(first);
    state.place_split_tab(second, 1);
    let mut runtime = Runtime::new(state, crate::ui::view, (960.0, 640.0), Env::new(false, 1.0));
    runtime.frame(0.0);
    assert!(element_rect(&runtime, &format!("split-tab-group-{}", first.raw())).is_some());

    let [x, y, w, h] = element_rect(&runtime, &format!("tab-{}", first.raw())).unwrap();
    let [x, y] = [x + w / 2.0, y + h / 2.0];
    runtime.pointer_move(x, y);
    runtime.pointer_down(x, y);
    runtime.frame(0.0);
    runtime.pointer_move(x + 30.0, y);
    for frame in 1..60 {
        runtime.frame(f64::from(frame) / 60.0);
    }
    let target = if with_pinned {
        format!("tab-{}", pinned.raw())
    } else {
        "pinned-drop-placeholder".to_owned()
    };
    let [tx, ty, tw, th] = element_rect(&runtime, &target).unwrap();
    let [x, y] = [tx + tw / 2.0, ty + th / 2.0];
    runtime.pointer_move(x, y);
    for frame in 60..90 {
        runtime.frame(f64::from(frame) / 60.0);
    }
    runtime.pointer_up(x, y);
    for frame in 90..160 {
        runtime.frame(f64::from(frame) / 60.0);
    }
    [first, second]
        .iter()
        .map(|id| runtime.state.browser.tab(*id).map(Tab::section))
        .collect()
}

#[test]
fn dragging_a_split_pair_onto_pinned_tabs_pins_both() {
    assert_eq!(
        drag_split_pair_to_pinned(true),
        vec![Some(TabSection::Pinned); 2]
    );
}

#[test]
fn dragging_a_split_pair_onto_the_pin_spot_pins_both() {
    assert_eq!(
        drag_split_pair_to_pinned(false),
        vec![Some(TabSection::Pinned); 2]
    );
}

#[test]
fn a_split_that_breaks_up_mid_drag_drops_nothing() {
    use elaris_ui::{Env, Runtime};

    let mut state = AppState::new(Some("one.example"));
    state.browser.split_view_limit = 3;
    let first = state.browser.active_tab().unwrap().id();
    let second = state.browser.open_tab("two.example").unwrap();
    let third = state.browser.open_tab("three.example").unwrap();
    state.activate(first);
    state.place_split_tab(second, 1);
    assert!(state.browser.add_split_pane(false));
    state.place_split_tab(third, 2);
    let mut runtime = Runtime::new(state, crate::ui::view, (960.0, 640.0), Env::new(false, 1.0));
    runtime.frame(0.0);

    let [x, y, w, h] = element_rect(&runtime, &format!("tab-{}", first.raw())).unwrap();
    let [x, y] = [x + w / 2.0, y + h / 2.0];
    runtime.pointer_move(x, y);
    runtime.pointer_down(x, y);
    runtime.frame(0.0);
    runtime.pointer_move(x + 30.0, y);
    for frame in 1..60 {
        runtime.frame(f64::from(frame) / 60.0);
    }
    let [tx, ty, tw, th] = element_rect(&runtime, "pinned-drop-placeholder").unwrap();
    let [x, y] = [tx + tw / 2.0, ty + th / 2.0];
    runtime.pointer_move(x, y);
    for frame in 60..90 {
        runtime.frame(f64::from(frame) / 60.0);
    }
    // A config reload lowers the pane limit while the card is held: the third tab leaves.
    runtime.state.browser.set_split_view_limit(2);
    runtime.pointer_up(x, y);
    for frame in 90..160 {
        runtime.frame(f64::from(frame) / 60.0);
    }
    for id in [first, second, third] {
        assert_eq!(
            runtime.state.browser.tab(id).map(Tab::section),
            Some(TabSection::Regular)
        );
    }
}

#[test]
fn a_split_pair_that_loses_a_tab_mid_drag_drops_nothing() {
    use elaris_ui::{Env, Runtime};

    let mut state = AppState::new(Some("one.example"));
    let first = state.browser.active_tab().unwrap().id();
    let second = state.browser.open_tab("two.example").unwrap();
    state.activate(first);
    state.place_split_tab(second, 1);
    let mut runtime = Runtime::new(state, crate::ui::view, (960.0, 640.0), Env::new(false, 1.0));
    runtime.frame(0.0);

    let [x, y, w, h] = element_rect(&runtime, &format!("tab-{}", first.raw())).unwrap();
    let [x, y] = [x + w / 2.0, y + h / 2.0];
    runtime.pointer_move(x, y);
    runtime.pointer_down(x, y);
    runtime.frame(0.0);
    runtime.pointer_move(x + 30.0, y);
    for frame in 1..60 {
        runtime.frame(f64::from(frame) / 60.0);
    }
    let [tx, ty, tw, th] = element_rect(&runtime, "pinned-drop-placeholder").unwrap();
    let [x, y] = [tx + tw / 2.0, ty + th / 2.0];
    runtime.pointer_move(x, y);
    for frame in 60..90 {
        runtime.frame(f64::from(frame) / 60.0);
    }
    // The split ends while the card is held, so the held row draws again as a lone tab.
    runtime.state.browser.remove_from_split(second);
    for frame in 90..100 {
        runtime.frame(f64::from(frame) / 60.0);
    }
    runtime.pointer_up(x, y);
    for frame in 100..170 {
        runtime.frame(f64::from(frame) / 60.0);
    }
    for id in [first, second] {
        assert_eq!(
            runtime.state.browser.tab(id).map(Tab::section),
            Some(TabSection::Regular)
        );
    }
}

/// Presses one tab of an A | B split (0 is A, 1 is B), drags the pair by (60, 40) and returns
/// the runtime with the pointer still held, plus both tab ids and where the press began.
fn hold_split_pair_drag(pressed: usize) -> (elaris_ui::Runtime<AppState>, [TabId; 2], [f32; 2]) {
    use elaris_ui::{Env, Runtime};

    let mut state = AppState::new(Some("one.example"));
    let first = state.browser.active_tab().unwrap().id();
    let second = state.browser.open_tab("two.example").unwrap();
    state.browser.open_tab("three.example").unwrap();
    state.activate(first);
    state.place_split_tab(second, 1);
    let mut runtime = Runtime::new(state, crate::ui::view, (960.0, 640.0), Env::new(false, 1.0));
    runtime.frame(0.0);
    let press = [first, second][pressed];
    let [x, y, w, h] = element_rect(&runtime, &format!("tab-{}", press.raw())).unwrap();
    let [x, y] = [x + w / 2.0, y + h / 2.0];
    runtime.pointer_move(x, y);
    runtime.pointer_down(x, y);
    runtime.frame(0.0);
    runtime.pointer_move(x + 30.0, y);
    runtime.frame(0.016);
    runtime.pointer_move(x + 60.0, y + 40.0);
    runtime.frame(0.032);
    (runtime, [first, second], [x, y])
}

#[test]
fn a_dragged_split_pair_sticks_to_the_pointer() {
    let (mut runtime, _, _) = hold_split_pair_drag(0);
    let held = element_rect(&runtime, "tab-drag-visual").unwrap();
    runtime.frame(0.5);
    assert_eq!(element_rect(&runtime, "tab-drag-visual"), Some(held));
}

#[test]
fn a_split_pair_stays_hidden_while_its_card_lands() {
    let (mut runtime, [first, second], [x, y]) = hold_split_pair_drag(0);
    runtime.pointer_move(x, y);
    runtime.frame(0.05);
    runtime.pointer_up(x, y);
    runtime.frame(0.07);
    assert!(element_rect(&runtime, "tab-drag-visual").is_some());
    let opacity = |key: String| {
        runtime
            .elements()
            .into_iter()
            .find(|element| element.key.as_deref() == Some(key.as_str()) && !element.exiting)
            .map(|element| element.opacity)
    };
    assert_eq!(
        opacity(format!("split-tab-group-{}", first.raw())),
        Some(0.0)
    );
    assert_eq!(opacity(format!("tab-{}", second.raw())), Some(0.0));
}

#[test]
fn a_split_pair_lands_on_its_whole_row() {
    let (mut runtime, [first, _], [x, y]) = hold_split_pair_drag(0);
    runtime.pointer_move(x, y);
    runtime.frame(0.05);
    runtime.pointer_up(x, y);
    let mut widths = Vec::new();
    for frame in 0..40 {
        runtime.frame(0.07 + f64::from(frame) / 60.0);
        widths.extend(element_rect(&runtime, "tab-drag-visual").map(|rect| rect[2]));
    }
    let row = element_rect(&runtime, &format!("split-tab-group-{}", first.raw())).unwrap();
    assert!(!widths.is_empty());
    assert!(
        widths.iter().all(|width| (width - row[2]).abs() < 0.5),
        "the card keeps the row's width {} while it lands: {widths:?}",
        row[2]
    );
}

#[test]
fn a_dragged_split_pair_keeps_its_order() {
    for pressed in [0, 1] {
        let (runtime, [first, second], _) = hold_split_pair_drag(pressed);
        let layer = runtime
            .elements()
            .into_iter()
            .find(|element| element.key.as_deref() == Some("tab-drag-visual"))
            .unwrap()
            .path;
        let mut labels: Vec<_> = runtime
            .elements()
            .into_iter()
            .filter(|element| element.path.starts_with(&layer) && element.text.is_some())
            .map(|element| (element.rect[0], element.text.unwrap()))
            .collect();
        labels.sort_by(|a, b| a.0.total_cmp(&b.0));
        let label = |id: TabId| runtime.state.browser.tab(id).unwrap().label().to_owned();
        assert_eq!(
            labels.into_iter().map(|(_, text)| text).collect::<Vec<_>>(),
            vec![label(first), label(second)],
            "pressing tab {pressed} keeps A | B"
        );
    }
}

/// The floating sidebar closes while the docked one draws the tab list again, and a dragged pair's
/// card must not be drawn by both: the UI would rename the second copy `#dupN`.
#[test]
fn dragging_a_split_pair_out_of_the_floating_sidebar_draws_one_card() {
    let mut state = AppState::new(Some("one.example"));
    let first = state.browser.active_tab().unwrap().id();
    let second = state.browser.open_tab("two.example").unwrap();
    state.browser.open_tab("three.example").unwrap();
    state.activate(first);
    state.place_split_tab(second, 1);
    state.sidebar.collapsed = true;
    let mut runtime = peeking_runtime(state);
    let [x, y, w, h] = element_rect(&runtime, &format!("tab-{}", first.raw())).unwrap();
    let [x, y] = [x + w / 2.0, y + h / 2.0];
    runtime.pointer_move(x, y);
    runtime.pointer_down(x, y);
    runtime.frame(0.0);
    let layers = |runtime: &elaris_ui::Runtime<AppState>| -> Vec<_> {
        runtime
            .elements()
            .into_iter()
            .filter_map(|element| element.key)
            .filter(|key| key.starts_with("tab-drag-layer-"))
            .collect()
    };
    let steps = |runtime: &mut elaris_ui::Runtime<AppState>, frames: usize| {
        for _ in 0..frames {
            runtime.frame(1.0 / 60.0);
            runtime.update_if(|state, tx| crate::ui::settle_sidebar_peek(state, tx.clock(), tx));
            let layers = layers(runtime);
            assert!(layers.len() <= 1, "{layers:?}");
        }
    };
    runtime.pointer_move(x + 30.0, y + 60.0);
    steps(&mut runtime, 30);
    runtime.pointer_move(700.0, 320.0);
    steps(&mut runtime, 30);
    let held = layers(&runtime);
    assert_eq!(held.len(), 1, "the held pair draws its card: {held:?}");
    runtime.pointer_up(700.0, 320.0);
    runtime.frame(1.0 / 60.0);
    assert!(
        layers(&runtime).is_empty(),
        "the card must leave the page on release"
    );
    assert_eq!(
        runtime.state.browser.visible_tabs(),
        [Some(first), Some(second)]
    );
    assert!(runtime.state.browser.parked_splits.is_empty());
    steps(&mut runtime, 90);
}

#[test]
fn a_split_row_over_the_page_lights_the_whole_page() {
    use crate::ui::viewport::DropPreview;
    use elaris_ui::{Env, Runtime};

    let mut state = AppState::new(Some("a.example"));
    let a = state.browser.active_tab().unwrap().id();
    let b = state.browser.open_tab("b.example").unwrap();
    let c = state.browser.open_tab("c.example").unwrap();
    state.activate(a);
    state.place_split_tab(b, 1);
    state.activate(c);
    let mut runtime = Runtime::new(state, crate::ui::view, (960.0, 640.0), Env::new(false, 1.0));
    runtime.frame(0.0);
    let [x, y, w, h] = element_rect(&runtime, &format!("tab-{}", a.raw())).unwrap();
    let [x, y] = [x + w / 2.0, y + h / 2.0];
    runtime.pointer_move(x, y);
    runtime.pointer_down(x, y);
    runtime.frame(0.0);
    runtime.pointer_move(x + 30.0, y);
    runtime.frame(0.016);
    // The right half, where a single tab would light only the right pane.
    runtime.pointer_move(800.0, 320.0);
    runtime.frame(0.032);
    assert_eq!(runtime.state.split_preview, Some(DropPreview::Page));
    let page = element_rect(&runtime, "page-layout").unwrap();
    let preview = element_rect(&runtime, "page-drop-preview").unwrap();
    assert_eq!(preview, page);
    assert!(element_rect(&runtime, "empty-web-pane-1").is_none());
}

#[test]
fn dropping_a_split_row_on_the_page_shows_that_split() {
    use elaris_ui::{Env, Runtime};

    let mut state = AppState::new(Some("a.example"));
    let a = state.browser.active_tab().unwrap().id();
    let b = state.browser.open_tab("b.example").unwrap();
    let c = state.browser.open_tab("c.example").unwrap();
    let d = state.browser.open_tab("d.example").unwrap();
    state.activate(a);
    state.place_split_tab(b, 1);
    state.activate(c);
    state.place_split_tab(d, 1);
    let mut runtime = Runtime::new(state, crate::ui::view, (960.0, 640.0), Env::new(false, 1.0));
    runtime.frame(0.0);
    let [x, y, w, h] = element_rect(&runtime, &format!("tab-{}", a.raw())).unwrap();
    let [x, y] = [x + w / 2.0, y + h / 2.0];
    runtime.pointer_move(x, y);
    runtime.pointer_down(x, y);
    runtime.frame(0.0);
    runtime.pointer_move(x + 30.0, y);
    runtime.frame(0.016);
    let page = [700.0, 320.0];
    runtime.pointer_move(page[0], page[1]);
    runtime.frame(0.032);
    runtime.pointer_up(page[0], page[1]);
    // Inspect the release frame: advancing until motion settles would miss the ghost card.
    runtime.frame(0.048);
    assert!(element_rect(&runtime, "tab-drag-visual").is_none());
    let browser = &runtime.state.browser;
    let tabs = |split: &crate::browser::split::Split| split.tabs().collect::<Vec<_>>();
    assert_eq!(browser.split.as_ref().map(tabs), Some(vec![a, b]));
    assert_eq!(
        browser.parked_splits.iter().map(tabs).collect::<Vec<_>>(),
        [vec![c, d]]
    );
    assert_eq!(browser.active_tab().unwrap().id(), a);
}

#[test]
fn dropping_a_split_row_on_an_open_picker_shows_the_whole_split() {
    use elaris_ui::{Env, Runtime};

    let mut state = AppState::new(Some("a.example"));
    let a = state.browser.active_tab().unwrap().id();
    let b = state.browser.open_tab("b.example").unwrap();
    let c = state.browser.open_tab("c.example").unwrap();
    state.activate(b);
    state.place_split_tab(c, 1);
    state.activate(a);
    state.browser.begin_split(a, 0);
    assert_eq!(state.browser.split.unwrap().panes(), [Some(a), None]);
    let mut runtime = Runtime::new(state, crate::ui::view, (960.0, 640.0), Env::new(false, 1.0));
    runtime.frame(0.0);
    let [x, y, w, h] = element_rect(&runtime, &format!("tab-{}", b.raw())).unwrap();
    let [x, y] = [x + w / 2.0, y + h / 2.0];
    runtime.pointer_move(x, y);
    runtime.pointer_down(x, y);
    runtime.frame(0.0);
    runtime.pointer_move(x + 30.0, y);
    runtime.frame(0.016);
    let page = [700.0, 320.0];
    runtime.pointer_move(page[0], page[1]);
    runtime.frame(0.032);
    assert_eq!(
        runtime.state.split_preview,
        Some(crate::ui::viewport::DropPreview::Page)
    );
    runtime.pointer_up(page[0], page[1]);
    for frame in 3..60 {
        runtime.frame(f64::from(frame) / 60.0);
    }
    let browser = &runtime.state.browser;
    assert_eq!(browser.split.unwrap().panes(), [Some(b), Some(c)]);
    assert!(browser.parked_splits.is_empty());
    assert_eq!(browser.active_tab().unwrap().id(), b);
}

#[test]
fn a_tab_dropped_past_the_sidebar_splits_the_page_but_not_the_toolbar_workbench() {
    use elaris_ui::{Env, Runtime};

    for customize in [false, true] {
        let mut state = AppState::new(Some("one.example"));
        let first = state.browser.active_tab().unwrap().id();
        let second = state.browser.open_tab("two.example").unwrap();
        state
            .browser
            .move_tab_to(first, TabSection::Favourite, 0)
            .unwrap();
        state.activate(first);
        let mut runtime =
            Runtime::new(state, crate::ui::view, (960.0, 640.0), Env::new(false, 1.0));
        runtime.frame(0.0);
        if customize {
            runtime.update(|state, tx| state.open_toolbar_customize(tx));
        }
        runtime.frame(1.0);

        let [_, tile_y, _, tile_h] =
            element_rect(&runtime, &format!("favourite-{}", first.raw())).unwrap();
        let [page_x, ..] = runtime.state.split_rect;
        let target = [page_x + 40.0, tile_y + tile_h / 2.0];
        let [x, y, _, h] = element_rect(&runtime, &format!("tab-{}", second.raw())).unwrap();
        runtime.pointer_move(x + 24.0, y + h / 2.0);
        runtime.pointer_down(x + 24.0, y + h / 2.0);
        runtime.frame(1.0 / 60.0);
        runtime.pointer_move(target[0], target[1]);
        runtime.frame(1.0 / 60.0);
        assert_eq!(
            runtime.state.split_preview,
            (!customize).then_some(crate::ui::viewport::DropPreview::Side(0))
        );
        runtime.pointer_up(target[0], target[1]);
        runtime.frame(1.0 / 60.0);

        assert_eq!(runtime.state.toolbar_customize.is_some(), customize);
        assert_eq!(runtime.state.browser.split.is_none(), customize);
        assert_eq!(
            runtime.state.browser.tab(second).unwrap().section(),
            TabSection::Regular
        );
    }
}
