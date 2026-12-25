// SPDX-License-Identifier: GPL-3.0-only

use super::*;

#[test]
fn split_markers_show_on_a_split_whose_tabs_sit_apart() {
    use elaris_ui::{Env, Runtime};

    let mut state = AppState::new(Some("one.example"));
    let favourite = state.browser.active_tab().unwrap().id();
    let regular = state.browser.open_tab("two.example").unwrap();
    let other = state.browser.open_tab("three.example").unwrap();
    state
        .browser
        .move_tab_to(favourite, TabSection::Favourite, 0)
        .unwrap();
    state.activate(favourite);
    state.place_split_tab(regular, 1);
    let mut runtime = Runtime::new(state, crate::ui::view, (960.0, 640.0), Env::new(false, 1.0));
    runtime.frame(0.0);
    let marker = |id: crate::tab::TabId| format!("split-tab-marker-{}", id.raw());
    let shown = |runtime: &Runtime<AppState>, key: &str| {
        runtime.elements().iter().any(|element| {
            element.key.as_deref().is_some_and(|shown| {
                shown == key
                    || shown
                        .strip_prefix(key)
                        .is_some_and(|id| id.starts_with('-'))
            })
        })
    };
    assert!(!shown(&runtime, "split-tab-group"));
    assert!(shown(&runtime, &marker(favourite)));
    assert!(shown(&runtime, &marker(regular)));
    assert!(!shown(&runtime, &marker(other)));

    runtime.update(|state, _| {
        state
            .browser
            .move_tab_to(favourite, TabSection::Regular, 0)
            .unwrap();
    });
    runtime.frame(1.0);
    assert!(shown(&runtime, "split-tab-group"));
    assert!(!shown(&runtime, &marker(favourite)));
    assert!(!shown(&runtime, &marker(regular)));
}

/// A window whose first `panes` tabs form one split, with one more tab outside it.
fn split_runtime(
    panes: usize,
    all_titles: bool,
) -> (elaris_ui::Runtime<AppState>, Vec<TabId>, TabId) {
    let mut state = AppState::new(Some("pane-0.example"));
    let mut tabs = vec![state.browser.active_tab().unwrap().id()];
    for index in 1..panes {
        tabs.push(
            state
                .browser
                .open_tab(&format!("pane-{index}.example"))
                .unwrap(),
        );
    }
    let other = state.browser.open_tab("other.example").unwrap();
    state.browser.split_view_limit = 4;
    state.settings.split_all_titles = all_titles;
    state.activate(tabs[0]);
    state.place_split_tab(tabs[1], 1);
    for (cell, tab) in tabs.iter().enumerate().skip(2) {
        assert!(state.browser.add_split_pane(false));
        state.browser.place_split(*tab, cell);
    }
    state.activate(tabs[0]);
    let mut runtime = elaris_ui::Runtime::new(
        state,
        crate::ui::view,
        (960.0, 640.0),
        elaris_ui::Env::new(false, 1.0),
    );
    settle(&mut runtime);
    (runtime, tabs, other)
}

/// Whether the pane row for `id` shows its title, not just its icon.
fn titled(runtime: &elaris_ui::Runtime<AppState>, id: TabId) -> bool {
    let label = runtime.state.browser.tab(id).unwrap().label().to_owned();
    let [x, y, w, h] = element_rect(runtime, &format!("tab-{}", id.raw())).unwrap();
    runtime.elements().iter().any(|element| {
        let [ex, ey, ..] = element.rect;
        element.text.as_deref() == Some(label.as_str())
            && element.opacity > 0.5
            && ex >= x
            && ex < x + w
            && ey >= y
            && ey < y + h
    })
}

#[test]
fn each_split_title_setting_folds_the_sidebar_row() {
    let titles = |runtime: &elaris_ui::Runtime<AppState>, tabs: &[TabId]| {
        tabs.iter()
            .map(|id| titled(runtime, *id))
            .collect::<Vec<_>>()
    };
    let (mut runtime, tabs, other) = split_runtime(2, false);
    assert_eq!(titles(&runtime, &tabs), [true, false]);
    // A folded pane keeps its icon where the row's padding puts it.
    let folded = element_rect(&runtime, &format!("tab-{}", tabs[1].raw())).unwrap();
    assert_eq!(folded[2], crate::ui::theme::SPLIT_FOLDED_PANE);
    runtime.update(|state, _| state.activate(other));
    settle(&mut runtime);
    // Off screen it keeps the focused pane's title, so the row never sits empty.
    assert_eq!(titles(&runtime, &tabs), [true, false]);

    // With every title it folds only by width in the sidebar, on screen or off.
    let (mut runtime, tabs, other) = split_runtime(2, true);
    assert_eq!(titles(&runtime, &tabs), [true, true]);
    runtime.update(|state, _| state.activate(other));
    settle(&mut runtime);
    assert_eq!(titles(&runtime, &tabs), [true, true]);
    let (mut runtime, tabs, other) = split_runtime(3, true);
    assert_eq!(titles(&runtime, &tabs), [true, false, false]);
    runtime.update(|state, _| state.activate(other));
    settle(&mut runtime);
    assert_eq!(titles(&runtime, &tabs), [true, false, false]);
}

#[test]
fn three_and_four_pane_splits_draw_every_pane_in_one_row() {
    for panes in [3, 4] {
        let (runtime, tabs, _) = split_runtime(panes, true);
        let group = element_rect(&runtime, &crate::ui::split_tabs::group_key(tabs[0])).unwrap();
        let mut left = group[0];
        for id in &tabs {
            let [x, y, w, h] = element_rect(&runtime, &format!("tab-{}", id.raw())).unwrap();
            assert!(x >= left && w > 0.0, "pane {id:?} of {panes} out of order");
            assert!(y >= group[1] && y + h <= group[1] + group[3]);
            left = x + w;
        }
        assert!(left <= group[0] + group[2]);
    }
}

#[test]
fn clicking_a_split_segment_shows_that_pane() {
    let (mut runtime, tabs, other) = split_runtime(3, false);
    runtime.update(|state, _| state.activate(other));
    settle(&mut runtime);
    click(&mut runtime, &format!("tab-{}", tabs[2].raw()));
    assert_eq!(runtime.state.browser.active_tab().unwrap().id(), tabs[2]);
}

#[test]
fn a_favourite_split_is_one_tile_whose_icons_show_each_pane() {
    let (mut runtime, tabs, other) = split_runtime(3, true);
    runtime.update(|state, _| {
        for id in &tabs {
            state
                .browser
                .move_tab_to(*id, TabSection::Favourite, 0)
                .unwrap();
        }
        state.activate(other);
    });
    settle(&mut runtime);
    let tile = element_rect(&runtime, &crate::ui::split_tabs::group_key(tabs[0]))
        .expect("the split shows as one tile");
    for id in &tabs {
        let [x, y, w, h] = element_rect(&runtime, &format!("favourite-{}", id.raw())).unwrap();
        assert!(
            x >= tile[0] && x + w <= tile[0] + tile[2],
            "pane {id:?} sits in the tile"
        );
        assert!(y >= tile[1] && y + h <= tile[1] + tile[3]);
    }
    click(&mut runtime, &format!("favourite-{}", tabs[2].raw()));
    assert_eq!(runtime.state.browser.active_tab().unwrap().id(), tabs[2]);
}

#[test]
fn sweeping_unsplit_rows_and_favourites_rebuilds_nothing_before_the_preview() {
    let mut state = AppState::new(Some("tab-0.example"));
    let mut tabs = vec![state.browser.active_tab().unwrap().id()];
    for index in 1..24 {
        let url = format!("tab-{index}.example");
        tabs.push(state.browser.open_tab(&url).unwrap());
    }
    let favourites = tabs.split_off(20);
    for id in &favourites {
        state
            .browser
            .move_tab_to(*id, TabSection::Favourite, 0)
            .unwrap();
    }
    let mut runtime = elaris_ui::Runtime::new(
        state,
        crate::ui::view,
        (960.0, 1400.0),
        elaris_ui::Env::new(false, 1.0),
    );
    runtime.poll = Some(crate::app::poll);
    // Debug builds re-run the view after some live-only events, which would count as rebuilds.
    runtime.check_live_only(false);
    settle(&mut runtime);
    let keys: Vec<_> = tabs
        .iter()
        .map(|id| format!("tab-{}", id.raw()))
        .chain(
            favourites
                .iter()
                .map(|id| format!("favourite-{}", id.raw())),
        )
        .collect();
    let hover = |runtime: &mut elaris_ui::Runtime<AppState>, key: &str| {
        let [x, y, w, h] = element_rect(runtime, key).unwrap_or_else(|| panic!("no {key}"));
        runtime.pointer_move(x + w / 2.0, y + h / 2.0);
        runtime.frame(0.005);
    };
    // Entering the sidebar rebuilds and reveals its buttons, so start settled on the active row,
    // which has no preview.
    hover(&mut runtime, &keys[0]);
    settle(&mut runtime);

    let before = runtime.stats.commits;
    for key in &keys[1..] {
        hover(&mut runtime, key);
    }
    assert_eq!(runtime.stats.commits, before);

    runtime.frame(0.41);
    assert!(element_rect(&runtime, "tab-preview").is_some());
}

#[test]
fn split_panes_still_light_as_the_pointer_crosses_them() {
    let (mut runtime, tabs, other) = split_runtime(3, false);
    runtime.check_live_only(false);
    let hover = |runtime: &mut elaris_ui::Runtime<AppState>, id: TabId| {
        let [x, y, w, h] = element_rect(runtime, &format!("tab-{}", id.raw())).unwrap();
        runtime.pointer_move(x + w / 2.0, y + h / 2.0);
        settle(runtime);
    };
    let badge = |runtime: &elaris_ui::Runtime<AppState>, id: TabId| {
        let key = format!("close-{}", id.raw());
        let elements = runtime.elements();
        let found = elements
            .iter()
            .find(|element| element.key.as_deref() == Some(key.as_str()));
        found.unwrap().scale
    };
    // The hairline between the two folded panes, which hides beside a hovered one. It has no key,
    // unlike the folded title that ends up without width at the same spot.
    let separator = |runtime: &elaris_ui::Runtime<AppState>| {
        let [x, y, _, h] = element_rect(runtime, &format!("tab-{}", tabs[2].raw())).unwrap();
        let elements = runtime.elements();
        let found = elements.iter().find(|element| {
            let [ex, ey, ew, _] = element.rect;
            element.key.is_none()
                && ew <= 1.5
                && (ex - (x - 1.5)).abs() <= 1.0
                && ey > y
                && ey < y + h
        });
        found.unwrap().opacity
    };
    // A split off screen is parked in the same row, and lights the same way.
    for shown in [true, false] {
        if !shown {
            runtime.update(|state, _| state.activate(other));
        }
        hover(&mut runtime, other);
        assert!(separator(&runtime) > 0.99);

        let mut before = runtime.stats.commits;
        hover(&mut runtime, tabs[1]);
        assert_eq!(runtime.stats.commits, before + 1);
        assert!(badge(&runtime, tabs[1]) > 0.99);
        assert!(separator(&runtime) < 0.01);

        before = runtime.stats.commits;
        hover(&mut runtime, tabs[2]);
        assert_eq!(runtime.stats.commits, before + 1);
        assert!(badge(&runtime, tabs[1]) < 1.0);
        assert!(badge(&runtime, tabs[2]) > 0.99);
        assert!(separator(&runtime) < 0.01);

        before = runtime.stats.commits;
        hover(&mut runtime, other);
        assert_eq!(runtime.stats.commits, before + 1);
        assert!(badge(&runtime, tabs[2]) < 1.0);
        assert!(separator(&runtime) > 0.99);
    }
}

#[test]
fn a_tab_that_just_left_its_split_is_forgotten_when_the_pointer_leaves() {
    let (mut runtime, tabs, _) = split_runtime(2, false);
    let [x, y, w, h] = element_rect(&runtime, &format!("tab-{}", tabs[1].raw())).unwrap();
    runtime.pointer_move(x + w / 2.0, y + h / 2.0);
    settle(&mut runtime);
    assert!(runtime.state.hover_highlight.is_some());

    // The pointer is over the page by the time the tab has a row of its own.
    runtime.update(|state, _| state.browser.exit_split(None));
    runtime.pointer_move(800.0, 400.0);
    settle(&mut runtime);
    assert!(runtime.state.hover_highlight.is_none());
}

#[test]
fn the_back_badge_on_a_folded_pinned_pane_goes_back() {
    let (mut runtime, tabs, _) = split_runtime(2, false);
    runtime.update(|state, _| {
        for id in &tabs {
            state
                .browser
                .move_tab_to(*id, TabSection::Pinned, 0)
                .unwrap();
        }
        state.browser.tab_mut(tabs[1]).unwrap().url = "https://deep.example/page".to_owned();
    });
    settle(&mut runtime);
    assert!(
        runtime
            .state
            .browser
            .tab(tabs[1])
            .unwrap()
            .left_pinned_page()
    );
    click(&mut runtime, &format!("pinned-back-{}", tabs[1].raw()));
    assert!(
        !runtime
            .state
            .browser
            .tab(tabs[1])
            .unwrap()
            .left_pinned_page()
    );
}

#[test]
fn dragging_a_split_carries_a_card_with_every_pane() {
    let (mut runtime, tabs, _) = split_runtime(3, true);
    let [x, y, _, h] = element_rect(&runtime, &format!("tab-{}", tabs[1].raw())).unwrap();
    let (x, y) = (x + 8.0, y + h / 2.0);
    runtime.pointer_move(x, y);
    runtime.pointer_down(x, y);
    runtime.frame(0.0);
    runtime.pointer_move(x, y + 3.0 * crate::ui::theme::ROW_HEIGHT);
    runtime.frame(1.0 / 60.0);

    assert!(runtime.state.tab_drag.is_dragging());
    let card = element_rect(&runtime, "tab-drag-visual").expect("the split is dragged as a card");
    for index in 0..tabs.len() {
        let pane = element_rect(&runtime, &format!("tab-drag-pane-{index}")).unwrap();
        assert!(pane[0] >= card[0] && pane[0] + pane[2] <= card[0] + card[2] + 0.5);
    }
    assert!(element_rect(&runtime, "tab-drag-pane-3").is_none());
    runtime.pointer_up(x, y + 3.0 * crate::ui::theme::ROW_HEIGHT);
    settle(&mut runtime);
}

#[test]
fn a_split_in_a_folder_folds_by_the_room_its_indented_row_has() {
    use crate::ui::theme;
    let (mut runtime, tabs, _) = split_runtime(2, true);
    runtime.update(|state, _| {
        state.browser.create_folder(&tabs, "Work").unwrap();
    });
    let group = crate::ui::split_tabs::group_key(tabs[0]);
    let mut folded_widths = 0;
    for width in (200..=280).step_by(4) {
        runtime.update(|state, _| state.sidebar.width = width as f32);
        settle(&mut runtime);
        let row = element_rect(&runtime, &group).unwrap();
        let room = (row[2] - 2.0 * theme::SPLIT_INSET - theme::SPLIT_PANE_GAP) / 2.0;
        let folded = !titled(&runtime, tabs[1]);
        assert_eq!(folded, room < theme::SPLIT_FOLD_WIDTH, "sidebar {width}");
        folded_widths += usize::from(folded);
    }
    assert!(folded_widths > 0);
}
