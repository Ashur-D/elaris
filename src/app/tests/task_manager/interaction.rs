// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use crate::browser::folders::IncomingTab;
use crate::ui::{TASK_MANAGER_SCROLL, TASK_MANAGER_SEARCH};
use elaris_ui::{Env, Key, KeyEvent, Runtime};

const SITE: &str = "task-manager-site:regular:one.example";
const CHILD: &str = "task-manager-process:2";

fn key(key: Key) -> KeyEvent {
    KeyEvent {
        key,
        mods: Default::default(),
    }
}

fn settle(ui: &mut Runtime<AppState>) {
    ui.frame(0.0);
    ui.frame(1.0);
    ui.frame(0.0);
}

fn focus(ui: &mut Runtime<AppState>, name: &str) {
    ui.update(|_, tx| tx.focus(name, true));
    settle(ui);
    assert_eq!(ui.presented_focus_key(), Some(name));
}

fn press(ui: &mut Runtime<AppState>, button: Key) {
    ui.key(key(button));
    settle(ui);
}

fn manager(
    mut state: AppState,
    width: f32,
    processes: Vec<Process>,
) -> (Runtime<AppState>, crate::engine::FakeEngine) {
    let manager = state
        .browser
        .internal_tab(elaris_session::internal::InternalPage::TaskManager)
        .unwrap();
    let (engine, fake) = crate::engine::Engine::fake();
    state.browser.connect(engine);
    let mut ui = Runtime::new(state, crate::ui::view, (width, 640.0), Env::default());
    ui.poll = Some(crate::app::poll);
    ui.set_full_keyboard_access(true);
    ui.frame(0.0);
    fake.updates
        .send(Update::Processes(manager, Ok(processes)))
        .unwrap();
    settle(&mut ui);
    (ui, fake)
}

fn two_sites() -> (Runtime<AppState>, crate::engine::FakeEngine) {
    manager(
        AppState::new(Some("elaris://processes")),
        1280.0,
        vec![
            process(2, "WebContent", "one.example"),
            process(3, "WebContent", "two.example"),
        ],
    )
}

#[test]
fn a_long_tab_name_leaves_room_for_its_hibernation_status() {
    let mut state = AppState::new(Some("elaris://processes"));
    let title = "Project — Time tracking and billing • September overview".repeat(4);
    state
        .browser
        .append_deferred_tabs(vec![IncomingTab::fixture(
            TabSection::Regular,
            "https://one.example/",
            &title,
            "",
        )]);
    let (mut ui, _fake) = manager(state, 1080.0, vec![process(1, "Browser", "")]);
    for width in [1080.0, 840.0, 720.0] {
        ui.set_viewport((width, 640.0), 1.0);
        settle(&mut ui);
        let items = ui.elements();
        let status = items
            .iter()
            .find(|e| e.text.as_deref() == Some("Can hibernate"))
            .unwrap();
        let name = items
            .iter()
            .find(|e| e.text.as_deref() == Some(&title) && e.rect[1] >= status.rect[1] - 20.0)
            .unwrap();
        assert!(
            !status.text_cut && status.visible[2] > 0.0,
            "{width}: {:?}",
            status.rect
        );
        assert!(name.visible[2] >= 48.0, "{width}: {:?}", name.rect);
    }
}

#[test]
fn long_tab_titles_do_not_hide_the_process_name_or_selected_state() {
    let mut page = process(2, "WebContent", "one.example");
    let title = "Project 72 — Time tracking and billing • September overview".repeat(4);
    page.tabs.push(elaris_core::processes::ProcessTab {
        view: 44,
        title: title.clone(),
    });
    let (mut ui, _fake) = manager(
        AppState::new(Some("elaris://processes")),
        1080.0,
        vec![page],
    );
    focus(&mut ui, SITE);
    press(&mut ui, Key::Enter);
    focus(&mut ui, CHILD);
    press(&mut ui, Key::Enter);
    let items = ui.elements();
    let name = items
        .iter()
        .find(|e| e.text.as_deref() == Some("WebContent"))
        .unwrap();
    assert!(!name.text_cut, "{:?}", name.rect);
    let row = items
        .iter()
        .find(|e| e.key.as_deref() == Some(CHILD))
        .unwrap();
    let label = row.label.as_deref().unwrap();
    assert!(
        label.contains("selected") && label.contains(&title),
        "{label}"
    );
}

#[test]
fn collapsing_or_filtering_away_a_process_disarms_end_process() {
    for filter in [false, true] {
        let (mut ui, fake) = two_sites();
        focus(&mut ui, SITE);
        press(&mut ui, Key::Enter);
        focus(&mut ui, CHILD);
        press(&mut ui, Key::Enter);
        assert_eq!(ui.state.task_manager.selected, Some(2));
        if filter {
            focus(&mut ui, TASK_MANAGER_SEARCH);
            press(&mut ui, Key::Text("two".into()));
        } else {
            focus(&mut ui, SITE);
            press(&mut ui, Key::Enter);
        }
        assert!(ui.presented(CHILD).is_none());
        ui.update(|state, _| state.end_selected_process());
        assert!(
            !fake
                .commands
                .try_iter()
                .any(|command| matches!(command, Command::EndProcess(..)))
        );
        assert_eq!(ui.state.task_manager.selected, None);
    }
}

#[test]
fn search_results_can_be_collapsed_without_changing_the_unfiltered_tree() {
    let (mut ui, _fake) = two_sites();
    focus(&mut ui, TASK_MANAGER_SEARCH);
    press(&mut ui, Key::Text("one".into()));
    assert!(ui.presented(CHILD).is_some());
    focus(&mut ui, SITE);
    press(&mut ui, Key::Enter);
    assert!(ui.presented(CHILD).is_none());
    press(&mut ui, Key::Enter);
    assert!(ui.presented(CHILD).is_some());
    ui.update(AppState::clear_task_manager_search);
    settle(&mut ui);
    assert!(ui.presented(CHILD).is_none());
}

#[test]
fn holding_a_key_does_not_toggle_or_end_another_process() {
    let (mut ui, fake) = two_sites();
    focus(&mut ui, SITE);
    press(&mut ui, Key::Enter);
    ui.repeat_key(key(Key::Enter));
    settle(&mut ui);
    assert!(ui.presented(CHILD).is_some());
    focus(&mut ui, CHILD);
    press(&mut ui, Key::Text(" ".into()));
    ui.repeat_key(key(Key::Text(" ".into())));
    settle(&mut ui);
    assert_eq!(ui.state.task_manager.selected, Some(2));
    ui.repeat_key(key(Key::Delete));
    settle(&mut ui);
    assert_eq!(ui.state.task_manager.selected, Some(2));
    assert!(
        !fake
            .commands
            .try_iter()
            .any(|command| matches!(command, Command::EndProcess(..)))
    );
    press(&mut ui, Key::Delete);
    assert!(
        fake.commands
            .try_iter()
            .any(|command| matches!(command, Command::EndProcess(_, 2, 102)))
    );
}

#[test]
fn a_visible_manager_keeps_receiving_results_after_the_other_pane_takes_focus() {
    let mut state = AppState::new(Some("elaris://processes"));
    let manager_id = state.browser.active_tab().unwrap().id();
    let other = state.browser.open_tab("elaris://history").unwrap();
    state.activate(manager_id);
    state.place_split_tab(other, 1);
    state.activate(other);
    assert!(state.browser.visible_tabs().contains(&Some(manager_id)));
    assert_eq!(state.browser.active_tab().unwrap().id(), other);
    let (ui, fake) = manager(state, 1280.0, vec![process(2, "WebContent", "one.example")]);
    assert!(ui.presented(TASK_MANAGER_SEARCH).is_some());
    assert!(
        fake.commands
            .try_iter()
            .any(|command| command == Command::Processes(manager_id))
    );
    assert!(ui.presented(SITE).is_some());
}

#[test]
fn narrow_split_keeps_process_labels_metrics_and_actions_inside_the_pane() {
    let mut state = AppState::new(Some("elaris://processes"));
    let id = state.browser.active_tab().unwrap().id();
    let tab = state.browser.open_tab("https://one.example/").unwrap();
    state.browser.rename_tab(tab, "Example title");
    let other = state.browser.open_tab("elaris://history").unwrap();
    state.activate(id);
    state.place_split_tab(other, 1);
    let mut page = process(2, "WebContent", "one.example");
    page.tabs.push(elaris_core::processes::ProcessTab {
        view: tab.raw(),
        title: "Example title".into(),
    });
    page.cpu = 115.5;
    page.memory = 1018 * 1024 * 1024;
    let (mut ui, fake) = manager(state, 640.0, vec![page]);
    focus(&mut ui, SITE);
    press(&mut ui, Key::Enter);
    focus(&mut ui, CHILD);
    press(&mut ui, Key::Enter);
    let sleep = format!("task-manager-hibernate:{}", tab.raw());
    for width in [640.0, 1200.0, 640.0] {
        ui.set_viewport((width, 860.0), 1.0);
        settle(&mut ui);
        let [left, top, w, h] = ui.presented(crate::ui::VIEWPORT).unwrap().0;
        let inside = |name: &str, rect: [f32; 4]| {
            let [x, y, rw, rh] = rect;
            assert!(
                x >= left - 0.5
                    && y >= top - 0.5
                    && x + rw <= left + w + 0.5
                    && y + rh <= top + h + 0.5
                    && rw > 0.0
                    && rh > 0.0,
                "{name}: {rect:?} must fit in {left},{top} {w}×{h}"
            );
        };
        for key in [TASK_MANAGER_SEARCH, "task-manager-end", &sleep, SITE, CHILD] {
            inside(key, ui.presented(key).unwrap().0);
        }
        let elements = ui.elements();
        let [_, y, _, row_h] = ui
            .presented(&format!("task-manager-tab:{}", tab.raw()))
            .unwrap()
            .0;
        let rect = |label: &str| {
            let e = elements
                .iter()
                .find(|e| {
                    e.text.as_deref() == Some(label)
                        && !e.exiting
                        && e.rect[1] >= y
                        && e.rect[1] < y + row_h
                })
                .unwrap_or_else(|| panic!("missing {label}"));
            inside(label, e.rect);
            e.rect
        };
        let title = rect("Example title");
        let cpu = rect("115.5%");
        let memory = rect("1018.0 MB");
        assert!(title[2] >= 50.0 && title[0] + title[2] <= ui.presented(&sleep).unwrap().0[0]);
        assert!(cpu[0] + cpu[2] <= memory[0] && cpu[2] >= 46.0 && memory[2] >= 64.0);
    }
    let [x, y, w, h] = ui.presented("task-manager-end").unwrap().0;
    ui.pointer_down(x + w / 2.0, y + h / 2.0);
    ui.pointer_up(x + w / 2.0, y + h / 2.0);
    settle(&mut ui);
    assert!(
        fake.commands
            .try_iter()
            .any(|c| c == Command::EndProcess(id, 2, 102))
    );
}

fn visible_focus(ui: &Runtime<AppState>, key: &str) {
    assert_eq!(ui.presented_focus_key(), Some(key));
    let [_, y, _, h] = ui.presented(key).unwrap().0;
    let [_, top, _, height] = ui.presented(TASK_MANAGER_SCROLL).unwrap().0;
    assert!(
        y >= top - 1.0 && y + h <= top + height + 1.0,
        "{key} at {y}+{h} outside {top}+{height}"
    );
}

fn site_list(count: u64) -> Vec<Process> {
    (1..=count)
        .map(|id| process(id, "WebContent", &format!("site-{id}.example")))
        .collect()
}

#[test]
fn a_refresh_does_not_undo_wheel_scrolling_away_from_keyboard_focus() {
    let state = AppState::new(Some("elaris://processes"));
    let tab = state.browser.active_tab().unwrap().id();
    let (mut ui, fake) = manager(state, 1280.0, site_list(250));
    let first = "task-manager-site:regular:site-1.example";
    let reading = "task-manager-site:regular:site-12.example";
    focus(&mut ui, first);
    let [x, y, w, h] = ui.presented(TASK_MANAGER_SCROLL).unwrap().0;
    ui.wheel(x + w / 2.0, y + h / 2.0, -430.0);
    settle(&mut ui);
    let before = ui.presented(reading).unwrap().0[1];
    assert!(before >= y && before < y + h);
    assert!(ui.presented(first).is_none_or(|(rect, _)| rect[1] < y));
    fake.updates
        .send(Update::Processes(tab, Ok(site_list(250))))
        .unwrap();
    settle(&mut ui);
    let after = ui.presented(reading).unwrap().0[1];
    assert!((before - after).abs() < 1.0, "reading {before} -> {after}");
}

#[test]
fn refreshing_keeps_keyboard_focus_and_selection_on_the_same_child_not_the_slot() {
    let state = AppState::new(Some("elaris://processes"));
    let tab = state.browser.active_tab().unwrap().id();
    let (mut ui, fake) = manager(state, 1280.0, site_list(250));
    focus(&mut ui, "task-manager-site:regular:site-1.example");
    press(&mut ui, Key::Enter);
    press(&mut ui, Key::Down);
    press(&mut ui, Key::Enter);
    let child = "task-manager-process:1";
    visible_focus(&ui, child);
    assert_eq!(ui.state.task_manager.selected, Some(1));
    let mut sites = site_list(250);
    sites.reverse();
    fake.updates
        .send(Update::Processes(tab, Ok(sites)))
        .unwrap();
    settle(&mut ui);
    visible_focus(&ui, child);
    assert_eq!(ui.state.task_manager.selected, Some(1));
    let mut sites = site_list(250);
    sites.remove(0);
    fake.updates
        .send(Update::Processes(tab, Ok(sites)))
        .unwrap();
    settle(&mut ui);
    assert!(ui.presented(child).is_none());
    assert_eq!(ui.state.task_manager.selected, None);
    ui.update(|state, _| state.end_selected_process());
    assert!(
        !fake
            .commands
            .try_iter()
            .any(|command| matches!(command, Command::EndProcess(..)))
    );
}

#[test]
fn leaving_the_manager_releases_its_snapshot_and_ignores_late_replies() {
    let (mut ui, fake) = two_sites();
    let tab = ui.state.browser.active_tab().unwrap().id();
    assert!(ui.state.task_manager.overview.is_some());
    ui.update(|state, _| {
        let other = state.browser.open_tab("elaris://bookmarks").unwrap();
        state.activate(other);
    });
    settle(&mut ui);
    fake.updates
        .send(Update::Processes(tab, Ok(site_list(250))))
        .unwrap();
    settle(&mut ui);
    assert!(ui.state.task_manager.overview.is_none());
}

#[test]
fn large_sections_window_their_rows_and_allow_navigation_across_boundaries() {
    for width in [1280.0, 660.0] {
        let mut state = AppState::new(Some("elaris://processes"));
        state.browser.append_deferred_tabs(
            (1..=250)
                .map(|i| {
                    IncomingTab::fixture(
                        TabSection::Regular,
                        &format!("https://site-{i}.example/"),
                        &format!("Tab {i}"),
                        "",
                    )
                })
                .collect(),
        );
        let first = format!(
            "task-manager-hibernate:{}",
            state.browser.tabs()[1].id().raw()
        );
        let last = format!(
            "task-manager-hibernate:{}",
            state.browser.tabs().last().unwrap().id().raw()
        );
        let (mut ui, _fake) = manager(state, width, site_list(250));
        let mounted = ui
            .elements()
            .iter()
            .filter(|e| {
                e.key.as_ref().is_some_and(|key| {
                    key.starts_with("task-manager-tab:") || key.starts_with("task-manager-site:")
                })
            })
            .count();
        assert!(mounted > 0 && mounted < 80, "mounted {mounted} rows");
        focus(&mut ui, &first);
        press(&mut ui, Key::End);
        visible_focus(&ui, "task-manager-site:regular:site-250.example");
        press(&mut ui, Key::Enter);
        press(&mut ui, Key::Down);
        visible_focus(&ui, "task-manager-process:250");
        press(&mut ui, Key::Home);
        visible_focus(&ui, &first);
        focus(&mut ui, TASK_MANAGER_SEARCH);
        press(&mut ui, Key::Text("site-250".into()));
        assert!(ui.presented(&last).is_some());
        focus(&mut ui, &last);
        press(&mut ui, Key::Down);
        visible_focus(&ui, "task-manager-site:regular:site-250.example");
        press(&mut ui, Key::Up);
        visible_focus(&ui, &last);
    }
}
