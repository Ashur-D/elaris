// SPDX-License-Identifier: GPL-3.0-only

use elaris_ui::{Env, Mods, Runtime};

use super::*;
use crate::ui::{horizontal_tabs, theme};
use elaris_core::settings::{PageStyle, PinnedClose, TabLayout};

fn runtime(state: AppState, width: f32) -> Runtime<AppState> {
    let mut runtime = Runtime::new(state, crate::ui::view, (width, 640.0), Env::new(false, 1.0));
    runtime.poll = Some(crate::app::poll);
    runtime.frame(0.0);
    runtime.frame(1.0);
    runtime
}

#[cfg(elaris_ui = "linux")]
#[test]
fn horizontal_controls_follow_the_window_frame() {
    let mut state = AppState::new(Some("one.example"));
    state.set_tab_layout(TabLayout::Horizontal);
    let window = runtime(state, 1200.0);
    let custom = crate::app::LinuxDecorations::current() == crate::app::LinuxDecorations::Elaris;
    for key in ["maximize-window", "close-window"] {
        assert_eq!(window.presented(key).is_some(), custom, "{key}");
    }
    assert_eq!(
        window.presented("minimize-window").is_some(),
        custom && !cfg!(target_os = "macos")
    );
}

#[test]
fn settings_remains_scrollable_inside_a_multi_pane_grid() {
    let mut state = AppState::new(Some("elaris://settings"));
    let settings = state.browser.active_tab().unwrap().id();
    let tabs = [
        state.browser.open_tab("one.example").unwrap(),
        state.browser.open_tab("two.example").unwrap(),
        state.browser.open_tab("three.example").unwrap(),
    ];
    state.browser.split_view_limit = 4;
    state.browser.place_split(settings, 0);
    state.browser.place_split(tabs[0], 1);
    assert_eq!(state.browser.visible_tabs().len(), 2);
    state.browser.activate_tab(settings);

    let mut runtime = runtime(state, 1000.0);
    assert!(runtime.presented("add-split-pane").is_some());
    let [x, y, width, height] = rect(&runtime, "add-split-pane");
    runtime.pointer_down(x + width / 2.0, y + height / 2.0);
    runtime.pointer_up(x + width / 2.0, y + height / 2.0);
    runtime.frame(0.01);
    assert_eq!(runtime.state.browser.visible_tabs().len(), 3);
    assert!(runtime.find("add-split-pane").is_none());
    runtime.update(|state, _| state.browser.place_split(tabs[1], 2));
    runtime.frame(0.01);
    let [x, y, width, height] = rect(&runtime, "add-split-pane");
    runtime.pointer_down(x + width / 2.0, y + height / 2.0);
    runtime.pointer_up(x + width / 2.0, y + height / 2.0);
    runtime.frame(0.01);
    assert_eq!(runtime.state.browser.visible_tabs().len(), 4);
    runtime.update(|state, _| state.browser.place_split(tabs[2], 3));
    runtime.frame(0.01);
    let settings_scroll = rect(&runtime, "settings-scroll");
    assert!(rect(&runtime, "split-grid-row-1")[3] > 0.0);
    for tab in [settings, tabs[0], tabs[1], tabs[2]] {
        assert!(rect(&runtime, &format!("web-pane-{}", tab.raw()))[3] > 0.0);
    }
    assert!(
        settings_scroll[3] > 0.0,
        "settings scroll region has no height: {settings_scroll:?}; viewport={:?}, grid={:?}, row={:?}, pane={:?}, page={:?}",
        rect(&runtime, "viewport-container"),
        rect(&runtime, "split-grid"),
        rect(&runtime, "split-grid-row-0"),
        rect(&runtime, &format!("web-pane-{}", settings.raw())),
        rect(&runtime, "page-layout"),
    );
}

fn rect(runtime: &Runtime<AppState>, key: &str) -> [f32; 4] {
    runtime
        .elements()
        .into_iter()
        .find(|element| element.key.as_deref() == Some(key))
        .unwrap_or_else(|| panic!("missing {key}"))
        .rect
}

#[test]
fn horizontal_page_origin_matches_edge_to_edge_viewport_inset() {
    let mut state = AppState::new(Some("one.example"));
    state.settings.page_style = PageStyle::EdgeToEdge;
    state.set_tab_layout(TabLayout::Horizontal);
    let window = runtime(state, 960.0);
    let page = rect(&window, "page-layout");

    assert_eq!(window.state.page_inset(), 0.0);
    assert_eq!(page[0], 0.0);
    assert_eq!(crate::ui::viewport::page_origin(&window.state)[0], page[0]);
}

fn center([x, y, width, height]: [f32; 4]) -> [f32; 2] {
    [x + width / 2.0, y + height / 2.0]
}

fn start_drag(runtime: &mut Runtime<AppState>, id: TabId) -> [f32; 2] {
    let rect = rect(runtime, &horizontal_tabs::key(id));
    let x = rect[0] + theme::ROW_PADDING + 2.0;
    let y = center(rect)[1];
    runtime.pointer_move(x, y);
    runtime.pointer_down(x, y);
    assert_eq!(runtime.take_titlebar_action(), None);
    runtime.frame(0.0);
    [x, y]
}

fn release(runtime: &mut Runtime<AppState>, [x, y]: [f32; 2]) {
    runtime.pointer_up(x, y);
    settle(runtime);
}

fn settle(runtime: &mut Runtime<AppState>) {
    for _ in 0..35 {
        runtime.frame(1.0 / 60.0);
    }
}

#[test]
fn layout_switch_preserves_split_tabs_and_window_state() {
    let mut state = AppState::new(Some("one.example"));
    let first = state.browser.active_tab().unwrap().id();
    let second = state.browser.open_tab("two.example").unwrap();
    state.place_split_tab(second, 1);
    let split = state.browser.visible_tabs();
    let mut other = runtime(AppState::new(Some("other.example")), 800.0);
    let mut window = runtime(state, 960.0);
    assert!(rect(&window, "page-layout")[0] > 0.0);

    window.update(|state, _| state.set_tab_layout(TabLayout::Horizontal));
    window.frame(1.0);
    assert_eq!(window.state.browser.visible_tabs(), split);
    assert!(window.state.browser.tab(first).is_some());
    let page = rect(&window, "page-layout");
    let inset = theme::HORIZONTAL_VIEWPORT_INSET;
    assert_eq!(
        page,
        [
            inset,
            theme::HORIZONTAL_CHROME_HEIGHT + theme::HORIZONTAL_VIEWPORT_TOP_INSET,
            960.0 - 2.0 * inset,
            640.0 - theme::HORIZONTAL_CHROME_HEIGHT - theme::HORIZONTAL_VIEWPORT_TOP_INSET - inset
        ]
    );
    window.frame(0.0);
    let right_pane = rect(&window, &format!("web-pane-{}", second.raw()));
    assert_eq!(
        crate::ui::viewport::page_origin(&window.state),
        [right_pane[0], right_pane[1]]
    );
    let anchor = rect(&window, "site-controls");
    let nav = rect(&window, "horizontal-navigation");
    let tab = rect(&window, &crate::ui::split_tabs::group_key(first));
    let bar = rect(&window, "horizontal-address-bar");
    assert!((0.0..=4.0).contains(&(bar[1] - (tab[1] + tab[3]))));
    assert!(anchor[1] > nav[1] && anchor[1] + anchor[3] < page[1]);
    let vertical_page = rect(&other, "page-layout");
    assert!(vertical_page[0] > 0.0);
    other.update(|state, tx| {
        state.apply_config_load(
            elaris_core::config::parse(
                "[appearance]\ntab_layout = 'horizontal'\ncompact_tabs = true",
            )
            .unwrap(),
            tx,
        );
    });
    other.frame(1.0);
    assert!(!other.state.horizontal_tabs());
    assert!(!other.state.settings.compact_tabs);
    assert_eq!(rect(&other, "page-layout"), vertical_page);
    assert!(active_url(&other.state).contains("other.example"));

    window.update(|state, _| state.set_tab_layout(TabLayout::Vertical));
    window.frame(1.0);
    assert_eq!(window.state.browser.visible_tabs(), split);
    assert!(rect(&window, "page-layout")[0] > 0.0);
}

#[test]
fn pointer_reorders_tabs_and_moves_them_between_sections_and_split() {
    let mut state = AppState::new(Some("one.example"));
    let first = state.browser.active_tab().unwrap().id();
    let second = state.browser.open_tab("two.example").unwrap();
    let third = state.browser.open_tab("three.example").unwrap();
    let fourth = state.browser.open_tab("four.example").unwrap();
    // Tab widths follow their labels, so titled alike they come out alike.
    for id in [second, third, fourth] {
        let tab = state.browser.tab_mut(id).unwrap();
        tab.update(crate::engine::TabUpdate::Title("Same width".into()));
    }
    state
        .browser
        .move_tab_to(first, TabSection::Favourite, 0)
        .unwrap();
    state.set_tab_layout(TabLayout::Horizontal);
    let mut window = runtime(state, 960.0);

    let favourite = rect(&window, &horizontal_tabs::key(first));
    let second_rect = rect(&window, &horizontal_tabs::key(second));
    let regular = rect(&window, &horizontal_tabs::key(third));
    assert!(favourite[0] < second_rect[0] && second_rect[0] < regular[0]);
    assert_eq!(favourite[2], theme::HORIZONTAL_COMPACT_TAB);
    assert_eq!(second_rect[2], regular[2]);
    let start = start_drag(&mut window, third);
    let fourth_rect = rect(&window, &horizontal_tabs::key(fourth));
    let end = [fourth_rect[0] + fourth_rect[2] * 0.75, start[1]];
    window.pointer_move(end[0], end[1]);
    window.frame(1.0 / 60.0);
    assert!(
        window.state.tab_drag.is_dragging(),
        "start {start:?}, end {end:?}, tab {regular:?}, strip {:?}",
        rect(&window, horizontal_tabs::SCROLL)
    );
    let live = rect(&window, "tab-drag-visual");
    assert!((live[0] - (regular[0] + end[0] - start[0])).abs() < 0.1);
    release(&mut window, end);
    assert_eq!(
        window
            .state
            .browser
            .tabs()
            .iter()
            .map(Tab::id)
            .collect::<Vec<_>>(),
        [first, second, fourth, third]
    );

    start_drag(&mut window, fourth);
    let end = center(favourite);
    window.pointer_move(end[0], end[1]);
    window.frame(1.0 / 60.0);
    release(&mut window, end);
    assert_eq!(
        window.state.browser.tab(fourth).unwrap().section(),
        TabSection::Favourite
    );

    start_drag(&mut window, third);
    let end = [820.0, 310.0];
    window.pointer_move(end[0], end[1]);
    window.frame(1.0 / 60.0);
    assert!(window.state.split_preview.is_some());
    window.pointer_up(end[0], end[1]);
    window.frame(1.0 / 60.0);
    assert!(window.state.tab_drag.visual().is_none());
    settle(&mut window);
    assert!(window.state.browser.split.is_some());
    let panes = window.state.browser.visible_tabs();
    assert_eq!(panes[1], Some(third));

    start_drag(&mut window, third);
    let left = [120.0, 310.0];
    window.pointer_move(left[0], left[1]);
    window.frame(1.0 / 60.0);
    release(&mut window, left);
    assert_eq!(window.state.browser.visible_tabs(), [panes[1], panes[0]]);

    start_drag(&mut window, second);
    window.pointer_move(end[0], end[1]);
    window.frame(1.0 / 60.0);
    release(&mut window, end);
    assert_eq!(
        window.state.browser.visible_tabs(),
        [Some(third), Some(second)]
    );
}

#[test]
fn overflow_keeps_hidden_tabs_selectable_without_scrolling() {
    let mut state = AppState::new(Some("one.example"));
    let first = state.browser.active_tab().unwrap().id();
    let mut last = first;
    for index in 0..14 {
        last = state
            .browser
            .open_tab(&format!("tab-{index}.example"))
            .unwrap();
    }
    state.set_tab_layout(TabLayout::Horizontal);
    let mut window = runtime(state, 640.0);
    let scroll = rect(&window, horizontal_tabs::SCROLL);
    let new_tab = rect(&window, "new-tab");
    assert!(new_tab[0] >= scroll[0] + scroll[2]);
    assert!(rect(&window, &horizontal_tabs::key(last))[0] > new_tab[0]);
    assert_eq!(
        rect(&window, &horizontal_tabs::key(first))[2],
        theme::HORIZONTAL_TAB_MIN
    );
    assert_eq!(window.state.tab_drag.scroll_live().get(), [0.0, 0.0]);

    window.update(|state, tx| {
        crate::shortcuts::dispatch(state, crate::shortcuts::Shortcut::SelectLastTab, tx);
    });
    for _ in 0..35 {
        window.frame(1.0 / 60.0);
    }
    let selected = rect(&window, &horizontal_tabs::key(last));
    assert_eq!(window.state.browser.active_tab().map(Tab::id), Some(last));
    assert!(selected[0] < scroll[0] || selected[0] + selected[2] > scroll[0] + scroll[2] + 0.5);
    window.update(|state, tx| {
        assert!(crate::shortcuts::on_key(
            state,
            &elaris_ui::KeyEvent {
                key: elaris_ui::Key::Command('l'),
                mods: Mods {
                    cmd: true,
                    ..Mods::default()
                },
            },
            tx,
        ));
    });
    window.frame(0.0);
    assert!(window.state.omnibox.open);
    assert_eq!(window.state.omnibox.input.text, active_url(&window.state));
}

#[test]
fn overflow_menu_lists_clipped_tabs_and_reveals_the_selection() {
    let mut state = AppState::new(Some("one.example"));
    state.set_tab_layout(TabLayout::Horizontal);
    let mut window = runtime(state, 640.0);
    assert!(window.presented("tab-overflow").is_none());

    window.update(|state, _| {
        for index in 0..8 {
            state
                .browser
                .open_tab(&format!("overflow-{index}.example"))
                .unwrap();
        }
    });
    settle(&mut window);
    let strip = rect(&window, horizontal_tabs::SCROLL);
    let first_clipped = window
        .state
        .browser
        .tabs()
        .iter()
        .find(|tab| {
            let bounds = rect(&window, &horizontal_tabs::key(tab.id()));
            bounds[0] + bounds[2] > strip[0] + strip[2] + 0.5
        })
        .unwrap()
        .id();

    let [x, y] = center(rect(&window, "tab-overflow"));
    window.pointer_down(x, y);
    window.pointer_up(x, y);
    settle(&mut window);
    let [x, y] = center(rect(&window, "tab-overflow-item0"));
    window.pointer_down(x, y);
    window.pointer_up(x, y);
    settle(&mut window);

    assert_eq!(
        window.state.browser.active_tab().map(Tab::id),
        Some(first_clipped)
    );
    assert!(window.presented("tab-overflow-menu").is_none());
    let selected = rect(&window, &horizontal_tabs::key(first_clipped));
    assert!(selected[0] < strip[0] || selected[0] + selected[2] > strip[0] + strip[2] + 0.5);

    window.set_viewport((1800.0, 640.0), 1.0);
    settle(&mut window);
    assert!(window.presented("tab-overflow").is_none());
}

#[test]
fn tabs_compress_before_overflow_and_the_strip_does_not_scroll() {
    let mut state = AppState::new(Some("one.example"));
    for index in 0..5 {
        state
            .browser
            .open_tab(&format!(
                "a-long-title-for-tab-{index}-that-needs-room.example"
            ))
            .unwrap();
    }
    state.set_tab_layout(TabLayout::Horizontal);
    let window = runtime(state, 960.0);
    let widths: Vec<_> = window
        .state
        .browser
        .tabs()
        .iter()
        .map(|tab| rect(&window, &horizontal_tabs::key(tab.id()))[2])
        .collect();
    assert!(
        widths
            .iter()
            .all(|width| *width > theme::HORIZONTAL_TAB_MIN)
    );
    assert!(
        widths
            .iter()
            .any(|width| *width < theme::HORIZONTAL_TAB_MAX)
    );
    assert!(window.presented("tab-overflow").is_none());
    assert_eq!(window.state.tab_drag.scroll_live().get(), [0.0, 0.0]);
}

#[test]
fn url_bar_edits_in_place_and_anchors_results_below_the_toolbar() {
    let mut state = AppState::new(Some("one.example"));
    let id = state.browser.active_tab().unwrap().id();
    state.set_tab_layout(TabLayout::Horizontal);
    let mut window = runtime(state, 960.0);
    let bar = rect(&window, "horizontal-address-bar");
    let launcher = rect(&window, "omnibox-launcher");
    let site = rect(&window, "site-controls");
    assert!(site[0] + site[2] <= launcher[0]);
    let [x, y] = center(launcher);
    window.pointer_move(x, y);
    window.pointer_down(x, y);
    window.frame(0.05);
    let pressed_launcher = rect(&window, "omnibox-launcher");
    assert_eq!(
        pressed_launcher, launcher,
        "the toolbar field must not sink"
    );
    assert_eq!(rect(&window, "horizontal-address-bar"), bar);
    window.pointer_up(x, y);
    window.frame(1.0 / 60.0);
    assert!(window.state.omnibox.open);
    assert_eq!(window.state.omnibox.input.text, "https://one.example");
    window.update(|_, tx| assert_eq!(tx.focused(), Some("omnibox-input")));

    window.key(elaris_ui::KeyEvent {
        key: elaris_ui::Key::Text("example.org".into()),
        mods: Mods::default(),
    });
    window.frame(1.0 / 60.0);
    settle(&mut window);
    assert_eq!(window.state.omnibox.input.text, "example.org");
    let results = rect(&window, "address-suggestions");
    assert_eq!([results[0], results[2]], [bar[0], bar[2]]);
    // The suggestions hang flush from the borderless field.
    assert_eq!(results[1], bar[1] + bar[3]);
    let first_result = rect(&window, "omnibox-result-0");
    assert_eq!(first_result[0] - results[0], first_result[1] - results[1]);
    assert!(window.presented("omnibox-panel").is_none());

    assert!(window.presented("site-controls").is_none());
    assert!(window.presented("search-engine-button").is_none());
    let editor = rect(&window, "omnibox-input");
    assert_eq!(editor[0], bar[0] + theme::HORIZONTAL_EDIT_PADDING);
    assert_eq!(window.state.omnibox.input.text, "example.org");
    window.update(|_, tx| assert_eq!(tx.focused(), Some("omnibox-input")));

    window.key(elaris_ui::KeyEvent {
        key: elaris_ui::Key::Enter,
        mods: Mods::default(),
    });
    window.frame(1.0 / 60.0);
    assert!(!window.state.omnibox.open);
    assert_eq!(window.state.browser.active_tab().unwrap().id(), id);
    assert_eq!(active_url(&window.state), "https://example.org");
    assert!(window.presented("site-controls").is_some());
}

#[test]
fn horizontal_drag_area_keeps_primary_drag_and_secondary_tab_menu() {
    let mut state = AppState::new(Some("one.example"));
    state.browser.open_tab("two.example").unwrap();
    state.set_tab_layout(TabLayout::Horizontal);
    let ids: Vec<TabId> = state.browser.tabs().iter().map(Tab::id).collect();
    let mut window = runtime(state, 1280.0);
    let strip = rect(&window, horizontal_tabs::SCROLL);
    let first = rect(&window, &horizontal_tabs::key(ids[0]));
    let second = rect(&window, &horizontal_tabs::key(ids[1]));
    let drag_window = |window: &mut Runtime<AppState>, [x, y]: [f32; 2]| {
        window.pointer_down(x, y);
        let release_x = if cfg!(target_os = "linux") {
            // Rune waits for motion on Linux so a click does not start a native drag.
            assert_eq!(window.take_titlebar_action(), None);
            window.pointer_move(x + 4.0, y);
            assert_eq!(window.take_titlebar_action(), None);
            window.pointer_move(x + 12.0, y);
            x + 12.0
        } else {
            x
        };
        let action = window.take_titlebar_action();
        assert_eq!(action, Some(elaris_ui::TitlebarAction::Drag));
        window.pointer_up(release_x, y);
    };
    // The gap between two tabs is empty strip, so it drags the window.
    let gap = [(first[0] + first[2] + second[0]) / 2.0, center(strip)[1]];
    drag_window(&mut window, gap);
    window.frame(0.0);

    // A tab keeps its press, so it selects the tab rather than dragging.
    let on_tab = center(first);
    window.pointer_down(on_tab[0], on_tab[1]);
    assert_eq!(window.take_titlebar_action(), None);
    window.pointer_up(on_tab[0], on_tab[1]);
    window.frame(0.0);

    let new_tab = rect(&window, "new-tab");
    assert!((new_tab[0] - (strip[0] + strip[2]) - theme::NAV_GAP).abs() < 0.5);
    let drag_area = rect(&window, "horizontal-window-drag");
    assert!(drag_area[2] > strip[2]);
    let [x, y] = center(drag_area);
    drag_window(&mut window, [x, y]);
    window.frame(0.0);

    window.secondary_down(x, y);
    window.secondary_up(x, y);
    window.frame(0.0);
    assert!(matches!(window.state.context_menu(), Some((None, _))));
    assert_eq!(window.take_titlebar_action(), None);

    window.update(|state, _| state.dismiss_context_menu());
    settle(&mut window);
    let strip = rect(&window, "horizontal-tab-strip");
    let empty_space = [strip[0] + strip[2] - 2.0, center(strip)[1]];
    window.secondary_down(empty_space[0], empty_space[1]);
    window.secondary_up(empty_space[0], empty_space[1]);
    window.frame(0.0);
    assert!(matches!(window.state.context_menu(), Some((None, _))));
}

#[test]
fn browser_layout_opens_as_a_side_submenu_on_hover() {
    let mut state = AppState::new(Some("one.example"));
    let tab = state.browser.active_tab().unwrap().id();
    state.set_tab_layout(TabLayout::Horizontal);
    let mut window = runtime(state, 1280.0);

    for (index, target) in [horizontal_tabs::key(tab), "horizontal-window-drag".into()]
        .into_iter()
        .enumerate()
    {
        let [x, y] = center(rect(&window, &target));
        window.secondary_down(x, y);
        window.secondary_up(x, y);
        settle(&mut window);

        let rows = |window: &Runtime<AppState>| {
            window
                .elements()
                .into_iter()
                .filter(|item| !item.exiting)
                .collect::<Vec<_>>()
        };
        let layout_row = rows(&window)
            .into_iter()
            .find(|item| item.label.as_deref() == Some("Browser Layout"))
            .and_then(|item| item.key)
            .unwrap();
        assert!(!rows(&window).iter().any(|item| {
            elaris_core::settings::LAYOUT_PRESETS
                .iter()
                .any(|preset| item.label.as_deref() == Some(preset.label))
        }));

        let parent = rect(&window, &layout_row);
        let [x, y] = center(parent);
        window.pointer_move(x, y);
        settle(&mut window);
        for preset in &elaris_core::settings::LAYOUT_PRESETS {
            assert_eq!(
                preset.tab_layout == TabLayout::Vertical,
                rows(&window)
                    .iter()
                    .any(|item| item.label.as_deref() == Some(preset.label))
            );
        }
        let item = rows(&window)
            .into_iter()
            .find(|item| item.label.as_deref() == Some("Compact toolbar"))
            .unwrap();
        let [x, y] = center(item.rect);
        assert!(x < parent[0] || x > parent[0] + parent[2]);
        window.pointer_move(x, y);
        settle(&mut window);
        assert!(window.state.open_menu_submenu.is_some());

        if index == 1 {
            window.pointer_down(x, y);
            window.pointer_up(x, y);
            settle(&mut window);
            let compact_toolbar = elaris_core::settings::LAYOUT_PRESETS
                .iter()
                .find(|preset| preset.label == "Compact toolbar")
                .unwrap();
            assert_eq!(window.state.layout_preset(), Some(compact_toolbar.id));
            assert!(window.state.context_menu().is_none());
        } else {
            window.update(|state, _| state.dismiss_context_menu());
        }
        settle(&mut window);
        assert!(window.state.open_menu_submenu.is_none());
    }
}

#[test]
fn pinned_tabs_can_show_as_full_tabs_while_favourites_stay_icons() {
    let mut state = AppState::new(Some("https://home.example/"));
    let favourite = state.browser.active_tab().unwrap().id();
    let pinned = state.browser.open_tab("https://pinned.example/").unwrap();
    let regular = state.browser.open_tab("https://regular.example/").unwrap();
    state
        .browser
        .move_tab_to(favourite, TabSection::Favourite, 0)
        .unwrap();
    state
        .browser
        .move_tab_to(pinned, TabSection::Pinned, 0)
        .unwrap();
    state.browser.tab_mut(pinned).unwrap().url = "https://pinned.example/deep".into();
    state.set_tab_layout(TabLayout::Horizontal);
    let mut window = runtime(state, 960.0);
    let has = |runtime: &Runtime<AppState>, key: String| {
        runtime
            .elements()
            .iter()
            .any(|element| element.key.as_deref() == Some(key.as_str()))
    };
    let width = |runtime: &Runtime<AppState>, id| rect(runtime, &horizontal_tabs::key(id))[2];
    assert_eq!(width(&window, favourite), theme::HORIZONTAL_COMPACT_TAB);
    assert_eq!(width(&window, pinned), theme::HORIZONTAL_AWAY_TAB);
    assert!(has(&window, format!("pinned-back-{}", pinned.raw())));
    assert!(
        !has(&window, format!("close-{}", pinned.raw())),
        "an away icon tab has room for its back arrow alone"
    );
    assert!(has(&window, "horizontal-divider-pinned".into()));

    window.update(|state, _| state.set_horizontal_full_pinned_tabs(true));
    settle(&mut window);
    assert_eq!(width(&window, favourite), theme::HORIZONTAL_COMPACT_TAB);
    assert!(width(&window, pinned) >= theme::HORIZONTAL_TAB_MIN);
    let [pinned_x, ..] = rect(&window, &horizontal_tabs::key(pinned));
    assert!(pinned_x < rect(&window, &horizontal_tabs::key(regular))[0]);
    assert!(has(&window, format!("pinned-back-{}", pinned.raw())));
    assert!(
        has(&window, format!("close-{}", pinned.raw())),
        "a full pinned tab away from its page keeps its unload button"
    );
    let back = rect(&window, &format!("pinned-back-{}", pinned.raw()));
    assert!(back[0] < rect(&window, &format!("close-{}", pinned.raw()))[0]);
}

#[test]
fn right_clicking_reload_opens_its_three_action_menu() {
    let mut window = runtime(AppState::new(Some("example.com")), 960.0);
    let tab = window.state.browser.active_tab().unwrap().id();
    let [x, y, width, height] = rect(&window, "reload");
    let [x, y] = center([x, y, width, height]);

    window.secondary_down(x, y);
    window.secondary_up(x, y);
    window.frame(0.01);

    assert_eq!(window.state.reload_menu.map(|(id, _)| id), Some(tab));
    for index in 0..3 {
        assert!(
            window
                .presented(&format!("reload-menu-item{index}"))
                .is_some(),
            "missing reload menu item {index}"
        );
    }
}

#[test]
fn title_aware_widths_wait_for_loading_and_dragging_to_finish() {
    let mut state = AppState::new(Some("one.example"));
    let short = state.browser.active_tab().unwrap().id();
    let long = state.browser.open_tab("two.example").unwrap();
    for (id, title) in [(short, "Mail"), (long, "A considerably longer title")] {
        let tab = state.browser.tab_mut(id).unwrap();
        tab.title = title.into();
        tab.loading = false;
    }
    state.set_tab_layout(TabLayout::Horizontal);
    let mut window = runtime(state, 960.0);
    let width = |runtime: &Runtime<AppState>, id| rect(runtime, &horizontal_tabs::key(id))[2];
    let initial = width(&window, short);
    assert!(initial < width(&window, long));

    window.update(|state, _| {
        let tab = state.browser.tab_mut(short).unwrap();
        tab.loading = true;
        tab.title = "A longer title during navigation".into();
    });
    settle(&mut window);
    assert_eq!(width(&window, short), initial);

    let [x, y] = start_drag(&mut window, long);
    window.pointer_move(x + 10.0, y);
    window.frame(1.0 / 60.0);
    assert!(window.state.tab_drag.is_dragging());
    window.update(|state, _| state.browser.tab_mut(short).unwrap().loading = false);
    settle(&mut window);
    assert_eq!(width(&window, short), initial);
    release(&mut window, [x + 10.0, y]);
    assert!(width(&window, short) > initial);
}

#[test]
fn split_markers_follow_the_displayed_pair() {
    let mut state = AppState::new(Some("one.example"));
    let first = state.browser.active_tab().unwrap().id();
    let second = state.browser.open_tab("two.example").unwrap();
    let third = state.browser.open_tab("three.example").unwrap();
    state.place_split_tab(second, 1);
    state.set_tab_layout(TabLayout::Horizontal);
    let mut window = runtime(state, 960.0);
    let marker = |id: TabId| format!("split-tab-marker-{}", id.raw());
    let group = crate::ui::split_tabs::group_key(first);
    assert!(window.presented(&group).is_some());
    assert!(window.presented(&marker(first)).is_none());
    assert!(window.presented("focused-pane-border").is_none());

    window.update(|state, _| {
        state
            .browser
            .move_tab_to(second, TabSection::Pinned, 0)
            .unwrap();
    });
    settle(&mut window);
    assert!(window.presented(&group).is_none());
    assert!(window.presented(&marker(first)).is_some());
    assert!(window.presented(&marker(second)).is_some());
    assert!(window.presented(&marker(third)).is_none());

    window.update(|state, _| state.activate(third));
    settle(&mut window);
    assert!(window.presented(&marker(first)).is_none());
    assert!(window.presented(&marker(second)).is_none());
}

#[cfg(elaris_ui = "macos")]
#[test]
fn traffic_light_placeholders_follow_the_native_titlebar_position() {
    let mut window = runtime(AppState::new(Some("one.example")), 960.0);
    window.set_titlebar_inset(
        theme::traffic_lights_origin().0 + theme::TrafficLights::current().width(),
    );
    settle(&mut window);
    for (layout, height) in [
        (TabLayout::Vertical, theme::HEADER_HEIGHT),
        (TabLayout::Horizontal, theme::HORIZONTAL_STRIP_HEIGHT),
        (TabLayout::Vertical, theme::HEADER_HEIGHT),
    ] {
        window.update(|state, _| state.set_tab_layout(layout));
        settle(&mut window);
        let (_, native_y) = theme::native_titlebar(height, 0.0)
            .traffic_lights_origin()
            .unwrap();
        assert_eq!(rect(&window, "window-controls")[1], native_y);
    }

    let mut empty = AppState::new(None);
    empty.set_tab_layout(TabLayout::Horizontal);
    empty.settings.open_tab_on_startup = false;
    let mut empty = runtime(empty, 960.0);
    empty.set_titlebar_inset(
        theme::traffic_lights_origin().0 + theme::TrafficLights::current().width(),
    );
    settle(&mut empty);
    let controls = rect(&empty, "window-controls");
    let address = rect(&empty, "horizontal-address-bar");
    assert!(address[0] >= controls[0] + controls[2] + theme::NAV_GAP);
}

#[test]
fn hovering_an_icon_tab_grows_it_to_show_close_when_closing_really_closes() {
    let mut state = AppState::new(Some("https://pinned.example/"));
    let pinned = state.browser.active_tab().unwrap().id();
    state.browser.open_tab("https://regular.example/").unwrap();
    state
        .browser
        .move_tab_to(pinned, TabSection::Pinned, 0)
        .unwrap();
    state.set_tab_layout(TabLayout::Horizontal);
    let mut window = runtime(state, 960.0);
    let key = horizontal_tabs::key(pinned);
    let close = format!("close-{}", pinned.raw());
    let has = |runtime: &Runtime<AppState>, key: &str| {
        runtime
            .elements()
            .iter()
            .any(|element| element.key.as_deref() == Some(key))
    };
    let [x, y] = center(rect(&window, &key));
    window.pointer_move(x, y);
    settle(&mut window);
    assert_eq!(rect(&window, &key)[2], theme::HORIZONTAL_COMPACT_TAB);
    assert!(!has(&window, &close), "closing it does not close it here");

    window.pointer_move(500.0, 280.0);
    settle(&mut window);
    window.update(|state, _| state.settings.pinned_close = PinnedClose::Close);
    window.pointer_move(x, y);
    window.frame(1.0 / 60.0);
    let growing = rect(&window, &key)[2];
    assert!(
        growing > theme::HORIZONTAL_COMPACT_TAB && growing < theme::HORIZONTAL_CLOSE_TAB,
        "the tab grows smoothly, not at once: {growing}"
    );
    settle(&mut window);
    assert_eq!(rect(&window, &key)[2], theme::HORIZONTAL_CLOSE_TAB);
    assert!(has(&window, &close));
    let [x, y] = center(rect(&window, &close));
    window.pointer_move(x, y);
    settle(&mut window);
    assert!(
        has(&window, &close),
        "the button stays while the pointer is on it"
    );

    window.pointer_move(500.0, 280.0);
    settle(&mut window);
    assert_eq!(rect(&window, &key)[2], theme::HORIZONTAL_COMPACT_TAB);
    assert!(!has(&window, &close));
}

#[test]
fn tab_hover_paints_on_its_surface_without_a_shared_overlay() {
    let mut state = AppState::new(Some("one.example"));
    let first = state.browser.active_tab().unwrap().id();
    let second = state.browser.open_tab("two.example").unwrap();
    state.set_tab_layout(TabLayout::Horizontal);
    let mut window = runtime(state, 960.0);
    let start = center(rect(&window, &horizontal_tabs::key(first)));
    let end = center(rect(&window, &horizontal_tabs::key(second)));

    window.pointer_move(start[0], start[1]);
    settle(&mut window);
    assert!(window.presented("horizontal-tabs-hover").is_none());
    window.pointer_move(end[0], end[1]);
    window.frame(1.0 / 60.0);
    assert!(window.presented("horizontal-tabs-hover").is_none());
    assert!(crate::ui::components::hover_highlight::hovered(
        &window.state,
        &horizontal_tabs::key(second)
    ));
    settle(&mut window);
    assert!(window.presented("horizontal-tabs-hover").is_none());
}

#[test]
fn toolbar_controls_paint_hover_without_a_shared_background() {
    let mut state = AppState::new(Some("one.example"));
    state.set_tab_layout(TabLayout::Horizontal);
    let mut window = runtime(state, 960.0);
    let key = "controls-hover-horizontal-navigation";

    let [x, y] = center(rect(&window, "back"));
    window.pointer_move(x, y);
    window.frame(0.0);
    assert!(window.presented(key).is_none());

    let [x, y] = center(rect(&window, "downloads-button"));
    window.pointer_move(x, y);
    settle(&mut window);
    assert!(window.presented(key).is_none());
    assert!(window.presented("downloads-button").is_some());
    window.pointer_move(500.0, 280.0);
    settle(&mut window);
    assert!(window.presented(key).is_none());
}

#[test]
fn omnibox_hover_uses_row_background_without_a_sliding_overlay() {
    let mut state = AppState::new(Some("one.example"));
    state.browser.open_tab("two.example").unwrap();
    state.set_tab_layout(TabLayout::Horizontal);
    let mut window = runtime(state, 960.0);
    window.update(|state, _| {
        state.open_omnibox(crate::omnibox::Mode::New);
        state.omnibox.input.replace_text("new");
    });
    settle(&mut window);
    let [x, y] = center(rect(&window, "omnibox-result-0"));
    window.pointer_move(x, y);
    settle(&mut window);
    let second = rect(&window, "omnibox-result-1");
    let [x, y] = center(second);
    window.pointer_move(x, y);
    window.frame(1.0 / 60.0);
    settle(&mut window);
    assert!(window.presented("omnibox-result-highlight").is_none());
    assert_eq!(window.state.omnibox.selected, 1);
}

#[test]
fn context_menu_hover_paints_on_rows_without_a_sliding_overlay() {
    let mut state = AppState::new(Some("one.example"));
    let tab = state.browser.active_tab().unwrap().id();
    state.set_tab_layout(TabLayout::Horizontal);
    let mut window = runtime(state, 960.0);
    let [x, y] = center(rect(&window, &horizontal_tabs::key(tab)));
    window.secondary_down(x, y);
    window.secondary_up(x, y);
    settle(&mut window);
    let first = rect(&window, "sidebar-context-menu-item0");
    let second = rect(&window, "sidebar-context-menu-item1");
    let [x, y] = center(first);
    window.pointer_move(x, y);
    settle(&mut window);
    assert!(window.presented("sidebar-context-menu-highlight").is_none());
    assert_eq!(
        window.state.context_menu_highlight.as_deref(),
        Some("sidebar-context-menu-item0")
    );

    let [x, y] = center(second);
    window.pointer_move(x, y);
    window.frame(1.0 / 60.0);
    window.frame(1.0 / 60.0);
    window.frame(1.0 / 60.0);
    settle(&mut window);
    assert!(window.presented("sidebar-context-menu-highlight").is_none());
    assert_eq!(
        window.state.context_menu_highlight.as_deref(),
        Some("sidebar-context-menu-item1")
    );

    window.key(elaris_ui::KeyEvent {
        key: elaris_ui::Key::Up,
        mods: Mods::default(),
    });
    settle(&mut window);
    assert_eq!(
        window.state.context_menu_highlight.as_deref(),
        Some("sidebar-context-menu-item0")
    );
}

#[test]
fn dropping_tabs_into_the_next_tile_adds_panes_until_the_limit() {
    let mut state = AppState::new(Some("one.example"));
    state.set_tab_layout(TabLayout::Horizontal);
    state.set_split_view_limit(4);
    let first = state.browser.active_tab().unwrap().id();
    let tabs = [
        "two.example",
        "three.example",
        "four.example",
        "five.example",
    ]
    .map(|url| state.browser.open_tab(url).unwrap());
    state.browser.activate_tab(first);
    state.place_split_tab(tabs[0], 1);
    let mut window = runtime(state, 1000.0);

    for (index, tab) in tabs[1..3].iter().copied().enumerate() {
        start_drag(&mut window, tab);
        let [x, y, width, height] = rect(&window, "page-layout");
        let end = [x + width * 0.75, y + height * 0.9];
        window.pointer_move(end[0], end[1]);
        window.frame(1.0 / 60.0);
        assert_eq!(
            window.state.split_preview,
            Some(crate::ui::viewport::DropPreview::Side(index + 2))
        );
        assert!(window.presented("split-add-preview").is_some());
        release(&mut window, end);
        assert_eq!(window.state.browser.visible_tabs().len(), index + 3);
        assert_eq!(window.state.browser.visible_tabs()[0], Some(first));
        assert_eq!(window.state.browser.visible_tabs()[index + 2], Some(tab));
        let pane_width = rect(&window, &format!("web-pane-{}", tab.raw()))[2];
        let layout_width = rect(&window, "page-layout")[2];
        let expected = if index == 0 {
            layout_width
        } else {
            (layout_width - crate::browser::split::DIVIDER) / 2.0
        };
        assert!((pane_width - expected).abs() <= 1.0);
        assert!(
            (window
                .state
                .browser
                .pane_width(window.state.browser.focused_side())
                - expected)
                .abs()
                <= 1.0
        );
    }

    let [x, y, width, height] = rect(&window, "page-layout");
    let target = crate::ui::viewport::drop_preview(
        &window.state,
        tabs[3],
        false,
        [x + width * 0.4, y + height - 20.0],
    );
    assert!(matches!(target, Some(crate::ui::viewport::DropPreview::Side(side)) if side < 4));
    let divider = center(rect(&window, "split-grid-divider-0"));
    let first_key = format!("web-pane-{}", first.raw());
    let before = rect(&window, &first_key)[2];
    window.pointer_down(divider[0], divider[1]);
    window.pointer_move(divider[0] + 80.0, divider[1]);
    window.frame(1.0 / 60.0);
    release(&mut window, [divider[0] + 80.0, divider[1]]);
    let after = rect(&window, &first_key)[2];
    assert!((after - before - 80.0).abs() <= 1.0);
}

#[test]
fn escape_cancels_only_the_extra_split_picker() {
    let mut state = AppState::new(Some("one.example"));
    let first = state.browser.active_tab().unwrap().id();
    let second = state.browser.open_tab("two.example").unwrap();
    state.set_split_view_limit(4);
    state.browser.activate_tab(first);
    state.place_split_tab(second, 1);
    assert!(state.browser.add_split_pane(false));
    let mut window = runtime(state, 1000.0);
    window.update(|state, tx| {
        assert!(crate::shortcuts::on_key(
            state,
            &elaris_ui::KeyEvent {
                key: elaris_ui::Key::Escape,
                mods: Mods::default(),
            },
            tx
        ));
    });
    assert_eq!(
        window.state.browser.visible_tabs(),
        [Some(first), Some(second)]
    );
    assert_eq!(window.state.browser.active_tab().unwrap().id(), second);
}

#[test]
fn sidebar_moves_to_the_right_edge_and_back() {
    use elaris_core::settings::SidebarSide;

    let mut window = runtime(AppState::new(Some("one.example")), 960.0);
    window.update(|state, _| state.set_sidebar_side(SidebarSide::Right));
    settle(&mut window);
    let sidebar = rect(&window, "sidebar");
    let page = rect(&window, "viewport-container");
    let near = |a: f32, b: f32| (a - b).abs() < 0.5;
    assert!(near(sidebar[0] + sidebar[2], 960.0));
    assert!(near(page[0], 0.0));
    assert!(page[0] + page[2] <= sidebar[0] + 0.5);
    assert!(near(
        rect(&window, "sidebar-resize")[0] + theme::RESIZE_HANDLE / 2.0,
        sidebar[0]
    ));

    window.update(|state, _| state.set_sidebar_side(SidebarSide::Left));
    settle(&mut window);
    assert!(near(rect(&window, "sidebar")[0], 0.0));
}

#[test]
fn compact_tabs_fold_the_toolbar_into_the_tab_strip() {
    let mut state = AppState::new(Some("https://example.com/"));
    state.set_tab_layout(TabLayout::Horizontal);
    state.set_compact_tabs(true);
    let runtime = runtime(state, 1000.0);
    assert!(runtime.presented("horizontal-navigation").is_none());
    let strip = rect(&runtime, "horizontal-tab-strip");
    let address = rect(&runtime, "horizontal-address-bar");
    assert!(address[1] >= strip[1] && address[1] + address[3] <= strip[1] + strip[3]);
    // The address bar leads at its full width, and the tabs follow it.
    assert_eq!(address[2], theme::COMPACT_ADDRESS_WIDTH);
    assert!(address[0] + address[2] <= rect(&runtime, "horizontal-tab-sections")[0]);
    // The webview begins directly below the compact strip: one row leaves no gap.
    assert_eq!(
        crate::ui::viewport::page_origin(&runtime.state)[1],
        theme::HORIZONTAL_STRIP_HEIGHT
    );
}

#[test]
fn an_empty_horizontal_window_keeps_only_the_toolbar_until_a_tab_arrives() {
    let mut state = AppState::new(None);
    state.set_tab_layout(TabLayout::Horizontal);
    state.set_open_tab_on_startup(false);
    state.set_horizontal_address_bar_full_width(false);
    let mut window = runtime(state, 1000.0);
    assert!(window.presented("site-controls").is_none());

    assert!(window.presented("horizontal-tab-strip").is_none());
    assert!(window.presented("horizontal-navigation").is_some());
    assert!(window.presented("horizontal-address-bar").is_some());
    assert_eq!(
        rect(&window, "horizontal-address-bar")[2],
        theme::COMPACT_ADDRESS_WIDTH
    );
    let [address_x, address_y, address_width, _] = rect(&window, "horizontal-address-bar");
    assert!((address_x + address_width / 2.0 - 500.0).abs() < 1.0);
    assert_eq!(
        address_y,
        (theme::HORIZONTAL_STRIP_HEIGHT - theme::HORIZONTAL_FIELD_HEIGHT) / 2.0
    );
    assert_eq!(
        rect(&window, "horizontal-navigation")[3],
        theme::HORIZONTAL_STRIP_HEIGHT
    );
    assert_eq!(
        crate::ui::viewport::page_origin(&window.state)[1],
        theme::HORIZONTAL_STRIP_HEIGHT
    );
    assert_eq!(
        rect(&window, "viewport-container")[1],
        theme::HORIZONTAL_STRIP_HEIGHT
    );
    assert!(rect(&window, "horizontal-empty-drag-space")[0] < rect(&window, "new-tab")[0]);
    assert!(
        rect(&window, "horizontal-empty-drag-space")[0]
            + rect(&window, "horizontal-empty-drag-space")[2]
            <= rect(&window, "new-tab")[0],
        "spacer={:?}, new tab={:?}",
        rect(&window, "horizontal-empty-drag-space"),
        rect(&window, "new-tab")
    );
    assert!(rect(&window, "new-tab")[0] < rect(&window, "downloads-button")[0]);
    let empty_chrome = rect(&window, "horizontal-chrome");
    assert!(empty_chrome[3] < theme::HORIZONTAL_CHROME_HEIGHT);

    let mut tab_strip_state = AppState::new_in(&crate::profiles::ProfileShared::detached(), None);
    tab_strip_state.set_tab_layout(TabLayout::Horizontal);
    tab_strip_state.set_open_tab_on_startup(true);
    let tab_strip_window = runtime(tab_strip_state, 1000.0);
    assert!(tab_strip_window.presented("horizontal-tab-strip").is_some());
    assert_eq!(
        crate::ui::viewport::page_origin(&tab_strip_window.state)[1],
        theme::HORIZONTAL_CHROME_HEIGHT + theme::HORIZONTAL_VIEWPORT_TOP_INSET
    );

    window.pointer_down(address_x + address_width / 2.0, address_y + 4.0);
    window.pointer_up(address_x + address_width / 2.0, address_y + 4.0);
    window.frame(0.02);
    assert!(window.state.omnibox.open);
    window.update(|state, _| state.omnibox.close());

    window.update(|state, _| {
        state.browser.open_tab("about:blank").unwrap();
    });
    window.frame(0.01);
    assert!(window.presented("horizontal-tab-strip").is_some());

    let mut full_width = AppState::new(None);
    full_width.set_tab_layout(TabLayout::Horizontal);
    full_width.settings.open_tab_on_startup = false;
    full_width.settings.horizontal_address_bar_full_width = true;
    let full_width = runtime(full_width, 1000.0);
    let address = rect(&full_width, "horizontal-address-bar");
    assert!(address[2] > theme::COMPACT_ADDRESS_WIDTH);
    assert!(address[0] + address[2] < rect(&full_width, "new-tab")[0]);
}

#[test]
fn the_vertical_layout_can_hold_its_address_bar_in_a_toolbar() {
    let mut state = AppState::new(Some("https://example.com/"));
    state.set_address_bar(elaris_core::settings::AddressBarPosition::Toolbar);
    let mut runtime = runtime(state, 1000.0);
    // The only launcher is the toolbar's, past the sidebar.
    let sidebar_width = runtime.state.sidebar.width;
    assert!(rect(&runtime, "omnibox-launcher")[0] >= sidebar_width);
    let address = rect(&runtime, "horizontal-address-bar");
    assert!(address[0] >= sidebar_width);
    assert!(address[1] + address[3] <= theme::HEADER_HEIGHT);

    // Hiding the sidebar keeps the address bar in the toolbar.
    runtime.update(|state, _| state.sidebar.collapsed = true);
    runtime.frame(2.0);
    runtime.frame(3.0);
    assert!(runtime.presented("horizontal-address-bar").is_some());
}

#[test]
fn hiding_the_sidebar_moves_its_address_bar_into_the_toolbar() {
    let mut state = AppState::new(Some("https://example.com/"));
    state.settings.collapsed_toolbar = true;
    let mut runtime = runtime(state, 1000.0);
    // With the sidebar open, its launcher holds the address.
    assert!(runtime.presented("horizontal-address-bar").is_none());
    assert!(rect(&runtime, "omnibox-launcher")[0] < runtime.state.sidebar.width);

    runtime.update(|state, _| state.sidebar.collapsed = true);
    runtime.frame(2.0);
    runtime.frame(3.0);
    let address = rect(&runtime, "horizontal-address-bar");
    assert!(address[1] + address[3] <= theme::HEADER_HEIGHT);
    assert!(runtime.presented("site-controls").is_some());
    assert!(runtime.presented("copy-link").is_some());

    // Showing the sidebar again returns the address bar to it.
    runtime.update(|state, _| state.sidebar.collapsed = false);
    runtime.frame(4.0);
    runtime.frame(5.0);
    assert!(runtime.presented("horizontal-address-bar").is_none());
}

#[test]
fn the_load_bar_grows_from_empty_and_glides_between_milestones() {
    let state = AppState::new(Some("one.example"));
    let id = state.browser.active_tab().unwrap().id();
    let mut window = runtime(state, 960.0);
    window.update(|state, _| state.set_tab_layout(TabLayout::Horizontal));
    window.frame(1.0);
    let key = format!("address-fill-{id:?}");
    let mut widths = Vec::new();
    let mut step = |window: &mut Runtime<AppState>| {
        window.frame(1.0 / 10.0);
        widths.push(window.presented(&key).expect("load bar").0[2]);
    };
    let load = |update| {
        move |state: &mut AppState, _: &mut elaris_ui::Tx| {
            state.browser.tab_mut(id).unwrap().update(update);
        }
    };

    // Page updates arrive during the poll, after it releases any bar drawn empty.
    window.update(load(crate::engine::TabUpdate::Loading(true)));
    window.poll = None;
    step(&mut window);
    window.poll = Some(crate::app::poll);
    for _ in 0..5 {
        step(&mut window);
    }
    window.update(load(crate::engine::TabUpdate::Title("One".into())));
    for _ in 0..5 {
        step(&mut window);
    }

    assert_eq!(widths[0], 0.0);
    assert!(
        widths.windows(2).all(|pair| pair[1] > pair[0]),
        "{widths:?}"
    );
    assert!(
        widths.windows(2).all(|pair| pair[1] - pair[0] < 80.0),
        "{widths:?}"
    );
}

#[test]
fn dragging_one_split_member_into_pinned_moves_the_whole_split() {
    let mut state = AppState::new(Some("https://pinned.example/"));
    let pinned = state.browser.active_tab().unwrap().id();
    let first = state.browser.open_tab("https://one.example/").unwrap();
    let second = state.browser.open_tab("https://two.example/").unwrap();
    state
        .browser
        .move_tab_to(pinned, TabSection::Pinned, 0)
        .unwrap();
    state.browser.activate_tab(first);
    state.place_split_tab(second, 1);
    state.set_tab_layout(TabLayout::Horizontal);
    let mut window = runtime(state, 960.0);
    let section = |window: &Runtime<AppState>, id| window.state.browser.tab(id).unwrap().section();

    start_drag(&mut window, first);
    let end = center(rect(&window, &horizontal_tabs::key(pinned)));
    window.pointer_move(end[0], end[1]);
    window.frame(1.0 / 60.0);
    release(&mut window, end);
    assert_eq!(section(&window, first), TabSection::Pinned);
    assert_eq!(section(&window, second), TabSection::Pinned);

    let regular = window
        .state
        .browser
        .open_tab("https://three.example/")
        .unwrap();
    settle(&mut window);
    start_drag(&mut window, second);
    let end = center(rect(&window, &horizontal_tabs::key(regular)));
    window.pointer_move(end[0], end[1]);
    window.frame(1.0 / 60.0);
    release(&mut window, end);
    assert_eq!(section(&window, first), TabSection::Regular);
    assert_eq!(section(&window, second), TabSection::Regular);
}

#[test]
fn a_hovered_pane_of_a_pinned_split_shows_close_when_closing_really_closes() {
    let mut state = AppState::new(Some("https://one.example/"));
    let first = state.browser.active_tab().unwrap().id();
    let second = state.browser.open_tab("https://two.example/").unwrap();
    state.browser.activate_tab(first);
    state.place_split_tab(second, 1);
    for id in [first, second] {
        state
            .browser
            .move_tab_to(id, TabSection::Pinned, 0)
            .unwrap();
    }
    state.settings.pinned_close = PinnedClose::Close;
    state.set_tab_layout(TabLayout::Horizontal);
    let mut window = runtime(state, 960.0);
    let close = format!("close-{}", first.raw());
    let [x, y] = center(rect(&window, &horizontal_tabs::key(first)));
    window.pointer_move(x, y);
    settle(&mut window);
    let [x, y] = center(rect(&window, &close));
    window.pointer_down(x, y);
    window.pointer_up(x, y);
    settle(&mut window);
    assert!(window.state.browser.tab(first).is_none());
}

#[test]
fn a_resting_two_pane_split_fits_inside_its_background() {
    let mut state = AppState::new(Some("one.example"));
    let first = state.browser.active_tab().unwrap().id();
    let second = state.browser.open_tab("two.example").unwrap();
    let other = state.browser.open_tab("three.example").unwrap();
    state.browser.activate_tab(first);
    state.place_split_tab(second, 1);
    state.browser.activate_tab(other);
    state.settings.split_all_titles = true;
    state.set_tab_layout(TabLayout::Horizontal);
    let mut window = runtime(state, 960.0);
    settle(&mut window);
    let group = rect(&window, &crate::ui::split_tabs::group_key(first));
    let last = rect(&window, &horizontal_tabs::key(second));
    assert!(
        last[0] + last[2] <= group[0] + group[2] + 0.01,
        "pane {last:?} sticks out of {group:?}"
    );
}

fn click(runtime: &mut Runtime<AppState>, key: &str) {
    let [x, y] = center(rect(runtime, key));
    runtime.pointer_move(x, y);
    runtime.pointer_down(x, y);
    runtime.pointer_up(x, y);
    settle(runtime);
}

#[test]
fn clicking_a_pane_of_a_split_in_the_strip_activates_that_pane() {
    let mut state = AppState::new(Some("one.example"));
    let first = state.browser.active_tab().unwrap().id();
    let second = state.browser.open_tab("two.example").unwrap();
    state.browser.activate_tab(first);
    state.place_split_tab(second, 1);
    state.set_tab_layout(TabLayout::Horizontal);
    let mut window = runtime(state, 960.0);
    let active = |window: &Runtime<AppState>| window.state.browser.active_tab().unwrap().id();
    assert_eq!(active(&window), second);

    click(&mut window, &horizontal_tabs::key(first));
    assert_eq!(active(&window), first);

    window.update(|state, _| {
        for id in [first, second] {
            state
                .browser
                .move_tab_to(id, TabSection::Pinned, 0)
                .unwrap();
        }
    });
    settle(&mut window);
    let capsule = rect(&window, &crate::ui::split_tabs::group_key(first));
    assert!(capsule[2] < 2.0 * theme::HORIZONTAL_TAB_MIN, "{capsule:?}");
    click(&mut window, &horizontal_tabs::key(second));
    assert_eq!(active(&window), second);
}

#[test]
fn compact_tabs_keep_only_the_focused_panes_title() {
    let mut state = AppState::new(Some("one.example"));
    let first = state.browser.active_tab().unwrap().id();
    let second = state.browser.open_tab("two.example").unwrap();
    state.browser.activate_tab(first);
    state.place_split_tab(second, 1);
    state.set_tab_layout(TabLayout::Horizontal);
    state.set_compact_tabs(true);
    let mut window = runtime(state, 960.0);
    let width = |window: &Runtime<AppState>, id| rect(window, &horizontal_tabs::key(id))[2];
    assert_eq!(width(&window, first), theme::SPLIT_FOLDED_PANE);
    assert!(width(&window, second) > theme::SPLIT_FOLDED_PANE);

    click(&mut window, &horizontal_tabs::key(first));
    assert_eq!(window.state.browser.active_tab().unwrap().id(), first);
    assert!(width(&window, first) > theme::SPLIT_FOLDED_PANE);
    assert_eq!(width(&window, second), theme::SPLIT_FOLDED_PANE);
}

#[test]
fn split_panes_sit_on_whole_pixels_at_odd_sizes() {
    for count in [2, 3] {
        let mut state = AppState::new(Some("zero.example"));
        let mut tabs = vec![state.browser.active_tab().unwrap().id()];
        state.browser.split_view_limit = 4;
        for side in 1..count {
            let tab = state.browser.open_tab("other.example").unwrap();
            state.place_split_tab(tab, side);
            tabs.push(tab);
        }
        let mut window = Runtime::new(state, crate::ui::view, (961.0, 641.0), Env::new(false, 1.0));
        window.poll = Some(crate::app::poll);
        window.frame(0.0);
        window.update(|state, _| {
            state
                .browser
                .resize_split(0, state.browser.content_width() * 0.37);
        });
        window.frame(1.0);
        let split = window.state.browser.displayed_split().unwrap();
        for (side, tab) in tabs.iter().enumerate() {
            let pane = rect(&window, &format!("web-pane-{}", tab.raw()));
            assert!(pane.iter().all(|edge| edge.fract() == 0.0), "{pane:?}");
            assert_eq!(pane, split.pane_rect(window.state.split_rect, side));
        }
    }
}

#[test]
fn dragging_a_pinned_tab_into_the_regular_tabs_unpins_it() {
    for (full_pinned, other_pinned, favourite, past_end) in [
        (false, true, false, false),
        (false, true, true, false),
        (false, false, true, false),
        (false, false, false, true),
        (false, true, true, true),
        (true, true, true, false),
        (true, true, true, true),
    ] {
        let mut state = AppState::new(Some("https://home.example/"));
        let pinned = state.browser.active_tab().unwrap().id();
        let _second = state.browser.open_tab("https://two.example/").unwrap();
        let third = state.browser.open_tab("https://three.example/").unwrap();
        state
            .browser
            .move_tab_to(pinned, TabSection::Pinned, 0)
            .unwrap();
        if other_pinned {
            let other = state.browser.open_tab("https://other.example/").unwrap();
            state
                .browser
                .move_tab_to(other, TabSection::Pinned, 1)
                .unwrap();
        }
        if favourite {
            let fav = state.browser.open_tab("https://fav.example/").unwrap();
            state
                .browser
                .move_tab_to(fav, TabSection::Favourite, 0)
                .unwrap();
        }
        state.settings.horizontal_full_pinned_tabs = full_pinned;
        state.set_tab_layout(TabLayout::Horizontal);
        let mut window = runtime(state, 960.0);

        start_drag(&mut window, pinned);
        let target = rect(&window, &horizontal_tabs::key(third));
        let end = if past_end {
            [target[0] + target[2] + 40.0, center(target)[1]]
        } else {
            [target[0] + target[2] * 0.75, center(target)[1]]
        };
        window.pointer_move(end[0], end[1]);
        window.frame(1.0 / 60.0);
        release(&mut window, end);

        let section = window.state.browser.tab(pinned).unwrap().section();
        assert_eq!(
            section,
            TabSection::Regular,
            "full {full_pinned}, other pinned {other_pinned}, favourite {favourite}, past end {past_end}"
        );
    }
}
