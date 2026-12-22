// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use crate::omnibox;
use elaris_ui::Mods;

#[test]
fn cmd_shift_t_reopens_the_last_closed_tab() {
    let mut state = AppState::new(Some("example.com"));
    let original = state.browser.active_tab().unwrap().id();
    state.close(original);
    assert!(state.omnibox.open);

    let event = KeyEvent {
        key: Key::Command('t'),
        mods: Mods {
            cmd: true,
            shift: true,
            ..Mods::default()
        },
    };
    assert!(crate::shortcuts::on_key(
        &mut state,
        &event,
        &mut Tx::default()
    ));

    let reopened = state.browser.active_tab().unwrap();
    assert_ne!(reopened.id(), original);
    assert_eq!(reopened.url, "https://example.com");
    assert!(!state.omnibox.open);
    assert!(state.recently_closed().is_empty());
}
#[test]
fn closing_a_favourite_keeps_it_and_moves_to_a_neighbour() {
    let mut state = AppState::new(Some("favourite.example"));
    let favourite = state.browser.active_tab().unwrap().id();
    state
        .browser
        .move_tab_to(favourite, TabSection::Favourite, 0)
        .unwrap();
    let regular = state.browser.open_tab("regular.example").unwrap();
    state.activate(favourite);

    state.close(favourite);
    assert!(state.browser.tab(favourite).is_some());
    assert_eq!(state.browser.active_tab().map(Tab::id), Some(regular));
    assert!(state.recently_closed().is_empty());

    // As the only tab, it is kept and the window shows the blank page.
    state.close(regular);
    state.close(favourite);
    assert!(state.browser.tab(favourite).is_some());
    assert_eq!(state.browser.active_tab().map(Tab::id), None);
    assert!(!state.omnibox.open);
}
#[test]
fn close_others_keeps_favourites() {
    let mut state = AppState::new(Some("favourite.example"));
    let favourite = state.browser.active_tab().unwrap().id();
    state
        .browser
        .move_tab_to(favourite, TabSection::Favourite, 0)
        .unwrap();
    let kept = state.browser.open_tab("kept.example").unwrap();
    let closed = state.browser.open_tab("closed.example").unwrap();
    state.activate(kept);

    state.close_others(kept);
    assert!(state.browser.tab(favourite).is_some());
    assert!(state.browser.tab(closed).is_none());
    assert_eq!(state.recently_closed().len(), 1);
}
#[test]
fn clear_regular_tabs_keeps_favourites_open() {
    let mut state = AppState::new(Some("favourite.example"));
    let favourite = state.browser.active_tab().unwrap().id();
    state
        .browser
        .move_tab_to(favourite, TabSection::Favourite, 0)
        .unwrap();
    state.browser.open_tab("one.example").unwrap();
    state.browser.open_tab("two.example").unwrap();

    state.clear_regular_tabs();
    let remaining: Vec<_> = state.browser.tabs().iter().map(Tab::id).collect();
    assert_eq!(remaining, [favourite]);
    assert_eq!(state.recently_closed().len(), 2);
}
#[test]
fn omnibox_routes_internal_pages_and_keeps_ordinary_web_navigation() {
    let mut state = AppState::new(Some("example.com"));
    let tab = state.browser.active_tab().unwrap().id();
    state.open_omnibox(omnibox::Mode::Current);
    state
        .omnibox
        .input
        .replace_text("elaris://settings".to_owned());
    state.submit_omnibox();
    assert_eq!(state.browser.active_tab().unwrap().id(), tab);
    assert!(state.browser.active_tab().unwrap().is_internal());
    assert_eq!(active_url(&state), "elaris://settings");

    state.open_omnibox(omnibox::Mode::Current);
    state.omnibox.input.replace_text("example.org".to_owned());
    state.submit_omnibox();
    assert!(!state.browser.active_tab().unwrap().is_internal());
    assert_eq!(active_url(&state), "https://example.org");
}
#[test]
fn closing_the_last_tab_returns_to_the_empty_omnibox() {
    let mut state = AppState::new(Some("example.com"));
    let only = state.browser.active_tab().unwrap().id();
    state.close(only);
    assert!(state.browser.tabs().is_empty());
    assert!(state.omnibox.open);
    assert!(state.omnibox.input.text.is_empty());
}

#[test]
fn bulk_close_waits_for_every_page_and_cancels_without_removing_tabs() {
    use crate::engine::{Command, Engine, TabUpdate, Update};

    let mut state = AppState::new(Some("first.example"));
    let first = state.browser.active_tab().unwrap().id();
    let second = state.browser.open_tab("second.example").unwrap();
    let kept = state.browser.open_tab("kept.example").unwrap();
    let (engine, fake) = Engine::fake();
    state.browser.connect(engine);
    for id in [first, second] {
        state.browser.tab_mut(id).unwrap().engine.pending_load = None;
    }

    let decide = |state: &mut AppState, tab, approved| {
        assert!(
            fake.commands
                .try_iter()
                .any(|command| matches!(command, Command::PreflightClose(id) if id == tab))
        );
        fake.updates
            .send(Update::CloseDecision(tab, approved))
            .unwrap();
        let polled = state.browser.poll();
        state.poll_tab_close(&polled, &mut Tx::default());
    };

    state.close_others(kept);
    decide(&mut state, first, true);
    assert_eq!(state.browser.tabs().len(), 3);
    decide(&mut state, second, false);
    assert_eq!(state.browser.tabs().len(), 3);
    assert!(state.recently_closed().is_empty());

    state.close_others(kept);
    decide(&mut state, first, true);
    fake.updates
        .send(Update::Tab(
            first,
            TabUpdate::NavigationCommitted("https://replacement.example".into()),
        ))
        .unwrap();
    let polled = state.browser.poll();
    state.poll_tab_close(&polled, &mut Tx::default());
    decide(&mut state, second, true);
    assert_eq!(state.browser.tabs().len(), 3);
    assert!(state.recently_closed().is_empty());

    state.close_others(kept);
    decide(&mut state, first, true);
    assert_eq!(state.browser.tabs().len(), 3);
    decide(&mut state, second, true);
    assert_eq!(state.browser.tabs().len(), 1);
    assert_eq!(state.browser.active_tab().unwrap().id(), kept);
    assert_eq!(state.recently_closed().len(), 2);
}

#[test]
fn split_selection_excludes_tabs_moved_to_another_space() {
    let mut state = AppState::new(Some("one.example"));
    let first = state.browser.active_tab().unwrap().id();
    let second = state.browser.open_tab("two.example").unwrap();
    let work = state.browser.create_space("Work", None, None).unwrap();
    state.tab_selection = vec![first, second];
    assert_eq!(state.splittable_selection(), Some(vec![first, second]));

    assert!(state.browser.move_tab_to_space(second, work));
    assert_eq!(state.splittable_selection(), None);
    state.split_selected_tabs();
    assert!(state.browser.displayed_split().is_none());
    assert_eq!(state.browser.active_tab().map(Tab::id), Some(first));
}

#[test]
fn ctrl_clicked_tabs_split_from_the_context_menu() {
    use elaris_ui::PhysicalInput;

    let mut state = AppState::new(Some("one.example"));
    let first = state.browser.active_tab().unwrap().id();
    let second = state.browser.open_tab("two.example").unwrap();
    let third = state.browser.open_tab("three.example").unwrap();
    let mut runtime = elaris_ui::Runtime::new(
        state,
        crate::ui::view,
        (1040.0, 640.0),
        elaris_ui::Env::new(false, 1.0),
    );
    runtime.frame(0.0);
    let center = |runtime: &elaris_ui::Runtime<AppState>,
                  pick: &dyn Fn(&elaris_ui::ElementInfo) -> bool| {
        let [x, y, w, h] = runtime.elements().into_iter().find(pick).unwrap().rect;
        [x + w / 2.0, y + h / 2.0]
    };
    let row = |tab: TabId| {
        let key = format!("tab-{}", tab.raw());
        move |node: &elaris_ui::ElementInfo| node.key.as_deref() == Some(key.as_str())
    };

    runtime.physical_input(PhysicalInput::Modifiers(Mods {
        cmd: true,
        ctrl: !cfg!(target_os = "macos"),
        logo: cfg!(target_os = "macos"),
        ..Mods::default()
    }));
    runtime.frame(0.0);
    let [x, y] = center(&runtime, &row(third));
    runtime.pointer_down(x, y);
    runtime.pointer_up(x, y);
    runtime.frame(0.0);
    runtime.physical_input(PhysicalInput::Modifiers(Mods::default()));
    runtime.frame(0.0);
    assert_eq!(runtime.state.browser.active_tab().map(Tab::id), Some(first));
    assert_eq!(
        runtime.state.splittable_selection(),
        Some(vec![first, third])
    );

    runtime.secondary_down(x, y);
    runtime.secondary_up(x, y);
    for frame in 1..30 {
        runtime.frame(frame as f64 * 0.016);
    }
    let [x, y] = center(&runtime, &|node| {
        node.label.as_deref() == Some("Split Tabs")
    });
    runtime.pointer_move(x, y);
    runtime.frame(0.5);
    runtime.pointer_down(x, y);
    runtime.pointer_up(x, y);
    runtime.frame(0.52);
    assert_eq!(
        runtime.state.browser.visible_tabs(),
        [Some(first), Some(third)]
    );
    assert!(runtime.state.tab_selection.is_empty());
    assert!(runtime.state.browser.tab(second).is_some());
}

#[test]
fn window_resize_asks_for_a_frame_that_sends_the_page_its_size() {
    let mut runtime = elaris_ui::Runtime::new(
        AppState::new(Some("example.com")),
        crate::ui::view,
        (1000.0, 640.0),
        elaris_ui::Env::new(false, 1.0),
    );
    runtime.poll = Some(crate::app::poll);
    for _ in 0..60 {
        runtime.frame(1.0 / 60.0);
    }
    let rest = runtime.wake_deadline().unwrap_or(f64::INFINITY);

    runtime.set_viewport((1200.0, 800.0), 1.0);
    // Rune lays out at the new size on the frame after it learns of it.
    runtime.frame(1.0 / 60.0);
    runtime.frame(1.0 / 60.0);
    assert!(runtime.wake_deadline().is_some_and(|at| at < rest));
}

#[test]
fn window_closes_when_a_page_never_answers_its_unload_check() {
    use crate::engine::Engine;

    let mut state = AppState::new(Some("hung.example"));
    let hung = state.browser.active_tab().unwrap().id();
    let (engine, _fake) = Engine::fake();
    state.browser.connect(engine);
    state.browser.tab_mut(hung).unwrap().engine.pending_load = None;

    assert!(!state.close_requested(&mut Tx::default()));
    let polled = state.browser.poll();
    state.poll_tab_close(&polled, &mut Tx::default());
    assert!(!state.closing_tabs.is_empty(), "a fresh check still waits");

    state.closing_tabs[0].asked -= std::time::Duration::from_secs(10);
    let polled = state.browser.poll();
    let mut tx = Tx::default();
    state.poll_tab_close(&polled, &mut tx);
    assert!(state.closing_tabs.is_empty());
    assert!(!state.browser.tab(hung).unwrap().awaiting_close);

    // A later close request is not swallowed by the earlier check.
    assert!(!state.close_requested(&mut Tx::default()));
    assert!(!state.closing_tabs.is_empty());
}

/// Elaris's own close button and the system's close share one check, so "Ask before quitting"
/// holds the last window either way and never holds one of several.
#[cfg(target_os = "linux")]
#[test]
fn closing_the_last_window_waits_for_the_quit_dialog() {
    let mut state = AppState::new(Some("example.com"));
    state.settings.confirm_quit = true;
    assert!(
        !state.holds_close_for_quit_dialog(2),
        "one of several windows closes without asking"
    );
    assert!(!state.quit_confirmation);

    state.settings.confirm_quit = false;
    assert!(
        !state.holds_close_for_quit_dialog(1),
        "with the setting off the last window closes without asking"
    );

    state.settings.confirm_quit = true;
    assert!(state.holds_close_for_quit_dialog(1));
    assert!(
        state.quit_confirmation,
        "the last window opens the quit dialog"
    );
    assert!(
        state.closing_tabs.is_empty(),
        "no page is asked to unload before the user answers"
    );

    // A second click while the dialog is open still waits for it.
    assert!(state.holds_close_for_quit_dialog(1));
    state.confirm_window_close(&mut Tx::default());
    assert!(!state.quit_confirmation, "confirming closes the dialog");
}

#[cfg(target_os = "linux")]
#[test]
fn quit_dialog_confirms_with_enter_and_cancels_after_shift_tab() {
    use crate::engine::{Command, Engine, FakeEngine, ViewCommand};
    use elaris_ui::{Env, Runtime};

    fn dialog_runtime() -> (Runtime<AppState>, FakeEngine) {
        let mut state = AppState::new(Some("example.com"));
        let (engine, fake) = Engine::fake();
        state.browser.connect(engine);
        let ids: Vec<_> = state
            .browser
            .tabs()
            .iter()
            .map(crate::tab::Tab::id)
            .collect();
        for id in ids {
            state.browser.tab_mut(id).unwrap().engine.pending_load = None;
        }
        let mut runtime = Runtime::new(
            state,
            crate::ui::view,
            (1280.0, 800.0),
            Env::new(false, 1.0),
        );
        runtime.frame(0.0);
        runtime.update(|state, tx| {
            tx.focus(crate::ui::viewport::focus_key(&state.browser), false);
        });
        runtime.frame(1.0 / 60.0);
        // `close_requested` opens the dialog only with a registered window, so simulate its
        // outcome: the page holds focus when the confirmation appears.
        runtime.update(|state, _| {
            state.quit_confirmation = true;
        });
        runtime.frame(2.0 / 60.0);
        assert!(runtime.state.quit_confirmation);
        fake.commands.try_iter().for_each(drop);
        (runtime, fake)
    }

    fn no_enter_reached_page(fake: &FakeEngine) {
        assert!(
            !fake.commands.try_iter().any(|command| matches!(&command,
                Command::View(_, ViewCommand::Key(key))
                    if key.key == elaris::engine_api::Key::Return
            )),
            "Enter never reaches the page while the quit dialog is open"
        );
    }

    // Enter on the focused Quit button confirms the quit instead of reaching the page.
    let (mut runtime, fake) = dialog_runtime();
    runtime.key(KeyEvent {
        key: Key::Enter,
        mods: Mods::default(),
    });
    runtime.frame(3.0 / 60.0);
    assert!(
        !runtime.state.quit_confirmation,
        "Enter confirms the quit dialog"
    );
    assert!(
        !runtime.state.closing_tabs.is_empty(),
        "confirming starts the window close"
    );
    no_enter_reached_page(&fake);

    // Shift+Tab moves back to Cancel, where Enter cancels instead of confirming.
    let (mut runtime, fake) = dialog_runtime();
    runtime.key(KeyEvent {
        key: Key::Tab,
        mods: Mods {
            shift: true,
            ..Mods::default()
        },
    });
    runtime.frame(3.0 / 60.0);
    runtime.key(KeyEvent {
        key: Key::Enter,
        mods: Mods::default(),
    });
    runtime.frame(4.0 / 60.0);
    assert!(
        !runtime.state.quit_confirmation,
        "Shift+Tab then Enter dismisses the quit dialog"
    );
    assert!(
        runtime.state.closing_tabs.is_empty(),
        "cancelling never starts the window close"
    );
    no_enter_reached_page(&fake);
}

#[test]
fn tab_menu_mutes_and_unmutes_the_tab() {
    let state = AppState::new(Some("example.com"));
    let tab = state.browser.active_tab().unwrap().id();
    let mut runtime = elaris_ui::Runtime::new(
        state,
        crate::ui::view,
        (1280.0, 800.0),
        elaris_ui::Env::new(false, 1.0),
    );
    runtime.poll = Some(crate::app::poll);
    runtime.frame(0.0);
    for (label, muted) in [("Mute Tab", true), ("Unmute Tab", false)] {
        runtime
            .state
            .open_context_menu(Some(tab), elaris_ui::PointerPress { x: 120.0, y: 160.0 });
        for _ in 0..35 {
            runtime.frame(1.0 / 60.0);
        }
        let [x, y, width, height] = runtime
            .elements()
            .into_iter()
            .find(|element| element.label.as_deref() == Some(label) && !element.exiting)
            .unwrap_or_else(|| panic!("the tab menu offers {label}"))
            .rect;
        runtime.pointer_down(x + width / 2.0, y + height / 2.0);
        runtime.pointer_up(x + width / 2.0, y + height / 2.0);
        runtime.frame(1.0 / 60.0);
        assert_eq!(runtime.state.browser.tab(tab).unwrap().muted, muted);
    }
}

#[test]
fn a_dragged_group_lands_in_order_where_it_was_dropped() {
    let mut state = AppState::new(Some("a.example"));
    let a = state.browser.active_tab().unwrap().id();
    let [b, c, d, e] = ["b.example", "c.example", "d.example", "e.example"]
        .map(|address| state.browser.open_tab(address).unwrap());
    let order = |state: &AppState| {
        state
            .browser
            .section_tabs(TabSection::Regular)
            .map(Tab::id)
            .collect::<Vec<_>>()
    };
    // The index counts the tabs that stay: after E, then between C and D.
    state
        .commit_tab_move_group(&[a, b], TabSection::Regular, 3, None, None)
        .unwrap();
    assert_eq!(order(&state), [c, d, e, a, b]);
    state
        .commit_tab_move_group(&[a, b], TabSection::Regular, 1, None, None)
        .unwrap();
    assert_eq!(order(&state), [c, a, b, d, e]);
}

#[test]
fn an_engine_restart_while_a_page_decides_on_leaving_keeps_the_tab() {
    use crate::engine::{Command, Engine};

    let mut state = AppState::new(Some("first.example"));
    let tab = state.browser.open_tab("second.example").unwrap();
    let (engine, fake) = Engine::fake();
    state.browser.connect(engine.clone());
    state.browser.tab_mut(tab).unwrap().engine.pending_load = None;
    state.close(tab);
    assert!(
        fake.commands
            .try_iter()
            .any(|command| command == Command::PreflightClose(tab))
    );

    // The restart ends the page that was asked, so nothing will answer and nothing is showing.
    engine.fake_restart();
    let polled = state.browser.poll();
    state.poll_tab_close(&polled, &mut Tx::default());
    assert!(!state.browser.tab(tab).unwrap().awaiting_close);
    assert!(state.closing_tabs.is_empty());
}

/// Picks `label` from the context menu of tab `tab`'s sidebar row.
fn pick_tab_submenu_item(
    runtime: &mut elaris_ui::Runtime<AppState>,
    tab: TabId,
    submenu: &str,
    label: &str,
) {
    let center = |runtime: &elaris_ui::Runtime<AppState>,
                  pick: &dyn Fn(&elaris_ui::ElementInfo) -> bool| {
        let [x, y, w, h] = runtime
            .elements()
            .into_iter()
            .find(|node| !node.exiting && pick(node))
            .unwrap()
            .rect;
        [x + w / 2.0, y + h / 2.0]
    };
    let key = format!("tab-{}", tab.raw());
    let [x, y] = center(runtime, &|node| node.key.as_deref() == Some(key.as_str()));
    runtime.secondary_down(x, y);
    runtime.secondary_up(x, y);
    for frame in 1..30 {
        runtime.frame(frame as f64 * 0.016);
    }
    let [sx, sy] = center(runtime, &|node| node.label.as_deref() == Some(submenu));
    runtime.pointer_move(sx, sy);
    for frame in 1..30 {
        runtime.frame(frame as f64 * 0.016);
    }
    let [x, y] = center(runtime, &|node| node.label.as_deref() == Some(label));
    runtime.pointer_move(x, y);
    runtime.frame(0.5);
    runtime.pointer_down(x, y);
    runtime.pointer_up(x, y);
    runtime.frame(0.52);
}

#[test]
fn split_left_and_right_add_a_pane_below_the_limit() {
    let mut state = AppState::new(Some("one.example"));
    state.browser.split_view_limit = 4;
    let first = state.browser.active_tab().unwrap().id();
    let second = state.browser.open_tab("two.example").unwrap();
    let third = state.browser.open_tab("three.example").unwrap();
    let fourth = state.browser.open_tab("four.example").unwrap();
    state.activate(first);
    state.place_split_tab(second, 1);
    let mut runtime = elaris_ui::Runtime::new(
        state,
        crate::ui::view,
        (1040.0, 640.0),
        elaris_ui::Env::new(false, 1.0),
    );
    runtime.frame(0.0);

    pick_tab_submenu_item(&mut runtime, third, "Split View", "Split Right");
    assert_eq!(
        runtime.state.browser.visible_tabs(),
        [Some(first), Some(second), Some(third)]
    );
    pick_tab_submenu_item(&mut runtime, fourth, "Split View", "Split Left");
    assert_eq!(
        runtime.state.browser.visible_tabs(),
        [Some(fourth), Some(first), Some(second), Some(third)]
    );
}

#[test]
fn split_left_and_right_replace_an_edge_only_at_the_limit() {
    let mut state = AppState::new(Some("one.example"));
    state.browser.split_view_limit = 3;
    let first = state.browser.active_tab().unwrap().id();
    let second = state.browser.open_tab("two.example").unwrap();
    let third = state.browser.open_tab("three.example").unwrap();
    let fourth = state.browser.open_tab("four.example").unwrap();
    state.activate(first);
    state.place_split_tab(second, 1);
    state.split_tab_to_edge(third, false);
    assert_eq!(
        state.browser.visible_tabs(),
        [Some(first), Some(second), Some(third)]
    );

    // A tab already in the split moves to that edge without growing it.
    state.split_tab_to_edge(third, true);
    assert_eq!(
        state.browser.visible_tabs(),
        [Some(third), Some(first), Some(second)]
    );

    state.split_tab_to_edge(fourth, false);
    assert_eq!(
        state.browser.visible_tabs(),
        [Some(third), Some(first), Some(fourth)]
    );
    assert!(state.browser.tab(second).is_some());
}

#[test]
fn split_left_from_outside_a_hidden_split_opens_the_picker() {
    let mut state = AppState::new(Some("a.example"));
    let a = state.browser.active_tab().unwrap().id();
    let [b, c] = ["b.example", "c.example"].map(|address| state.browser.open_tab(address).unwrap());
    state.activate(a);
    state.place_split_tab(b, 1);
    state.activate(c);

    assert!(state.split_to_side(c, true));
    assert!(state.browser.splits().any(|split| split.tabs().eq([a, b])));
}

/// Tabs A, B, C and D with A, B and C split on screen, three panes allowed.
fn three_pane_split() -> (AppState, [TabId; 4]) {
    let mut state = AppState::new(Some("a.example"));
    state.browser.split_view_limit = 3;
    let a = state.browser.active_tab().unwrap().id();
    let [b, c, d] = ["b.example", "c.example", "d.example"]
        .map(|address| state.browser.open_tab(address).unwrap());
    state.activate(a);
    state.place_split_tab(b, 1);
    state.split_tab_to_edge(c, false);
    assert_eq!(state.browser.visible_tabs(), [Some(a), Some(b), Some(c)]);
    (state, [a, b, c, d])
}

#[test]
fn closing_or_removing_a_middle_pane_keeps_the_split() {
    let (mut state, [a, b, c, _]) = three_pane_split();
    state.close(b);
    assert_eq!(state.browser.visible_tabs(), [Some(a), Some(c)]);

    let (state, [a, b, c, _]) = three_pane_split();
    let mut runtime = elaris_ui::Runtime::new(
        state,
        crate::ui::view,
        (1040.0, 640.0),
        elaris_ui::Env::new(false, 1.0),
    );
    runtime.frame(0.0);
    pick_tab_submenu_item(&mut runtime, b, "Split View", "Remove Pane");
    assert_eq!(runtime.state.browser.visible_tabs(), [Some(a), Some(c)]);
    assert!(runtime.state.browser.tab(b).is_some());
}

#[test]
fn closing_a_background_split_member_keeps_the_active_tab() {
    let mut state = AppState::new(Some("a.example"));
    let a = state.browser.active_tab().unwrap().id();
    let b = state.browser.open_tab("b.example").unwrap();
    let c = state.browser.open_tab("c.example").unwrap();
    state.activate(a);
    state.place_split_tab(b, 1);
    state.activate(c);
    state.close(a);
    assert_eq!(state.browser.active_tab().map(Tab::id), Some(c));
}

#[test]
fn the_tab_menu_acts_on_the_clicked_tabs_own_split() {
    let mut state = AppState::new(Some("a.example"));
    let a = state.browser.active_tab().unwrap().id();
    let b = state.browser.open_tab("b.example").unwrap();
    let c = state.browser.open_tab("c.example").unwrap();
    state.activate(a);
    state.place_split_tab(b, 1);
    state.activate(c);
    let mut runtime = elaris_ui::Runtime::new(
        state,
        crate::ui::view,
        (1040.0, 640.0),
        elaris_ui::Env::new(false, 1.0),
    );
    runtime.frame(0.0);

    pick_tab_submenu_item(&mut runtime, a, "Split View", "Swap Panes");
    assert_eq!(runtime.state.browser.split_members(a), [b, a]);
    assert_eq!(runtime.state.browser.active_tab().map(Tab::id), Some(c));

    let open_split_submenu =
        |runtime: &mut elaris_ui::Runtime<AppState>, tab: TabId| -> Vec<String> {
            let key = format!("tab-{}", tab.raw());
            let [x, y, w, h] = runtime
                .elements()
                .into_iter()
                .find(|node| !node.exiting && node.key.as_deref() == Some(key.as_str()))
                .unwrap()
                .rect;
            runtime.secondary_down(x + w / 2.0, y + h / 2.0);
            runtime.secondary_up(x + w / 2.0, y + h / 2.0);
            for frame in 1..30 {
                runtime.frame(frame as f64 * 0.016);
            }
            let [sx, sy, sw, sh] = runtime
                .elements()
                .into_iter()
                .find(|node| !node.exiting && node.label.as_deref() == Some("Split View"))
                .expect("Split View submenu in tab context menu")
                .rect;
            runtime.pointer_move(sx + sw / 2.0, sy + sh / 2.0);
            for frame in 1..30 {
                runtime.frame(frame as f64 * 0.016);
            }
            runtime
                .elements()
                .into_iter()
                .filter(|node| !node.exiting)
                .filter_map(|node| node.label)
                .collect()
        };

    // A tab outside a split opens Split View with only the creation actions.
    let unsplit_labels = open_split_submenu(&mut runtime, c);
    assert!(unsplit_labels.iter().any(|label| label == "Close Tab"));
    for item in ["Split Left", "Split Right"] {
        assert!(
            unsplit_labels.iter().any(|label| label == item),
            "Split View submenu should show {item}"
        );
    }
    for item in ["Swap Panes", "Remove Pane", "Exit Split View"] {
        assert!(!unsplit_labels.iter().any(|label| label == item), "{item}");
    }
    runtime.update(|state, _| state.dismiss_context_menu());
    for frame in 1..15 {
        runtime.frame(frame as f64 * 0.016);
    }

    // A tab inside a split exposes the split-management actions inside Split View.
    let split_labels = open_split_submenu(&mut runtime, a);
    for item in [
        "Split Left",
        "Split Right",
        "Swap Panes",
        "Remove Pane",
        "Exit Split View",
    ] {
        assert!(
            split_labels.iter().any(|label| label == item),
            "Split View submenu for split tab should show {item}"
        );
    }
}

/// Opens what belongs to the page on screen: site controls, its menus and an address error.
fn open_page_ui(state: &mut AppState) {
    let tab = state.browser.active_tab().unwrap().id();
    let point = elaris_ui::PointerPress { x: 100.0, y: 100.0 };
    state.site_permissions_open = true;
    state.navigation_menu = Some((tab, point));
    state.reload_menu = Some((tab, point));
    state.zoom_menu = Some((tab, crate::ui::ZoomAnchor::AddressBar));
    state.translate_menu = Some(tab);
    state.address_error = Some("Not an address".to_owned());
}

fn page_ui_open(state: &AppState) -> [bool; 6] {
    [
        state.site_permissions_open,
        state.navigation_menu.is_some(),
        state.reload_menu.is_some(),
        state.zoom_menu.is_some(),
        state.translate_menu.is_some(),
        state.address_error.is_some(),
    ]
}

/// Every way another page comes on screen closes what the last one left open, including those that
/// never go through `activate`.
#[test]
fn a_change_of_page_closes_what_the_last_one_left_open() {
    type Change = fn(&mut AppState, &mut Tx);
    let changes: [(&str, Change); 4] = [
        ("a tab opened in front", |state, _| {
            state.open_tab_in_front("https://front.example/").unwrap();
        }),
        ("the browser closing the tab", |state, _| {
            let tab = state.browser.active_tab().unwrap().id();
            state.browser.close_tab(tab);
        }),
        ("the tab moving to another space", |state, tx| {
            let tab = state.browser.active_tab().unwrap().id();
            let other = state.browser.spaces().all().last().unwrap().id;
            state.move_tab_to_space(tab, other, tx);
        }),
        ("the space being deleted", |state, tx| {
            let space = state.browser.active_space();
            state.open_space_editor(Some(space), tx);
            state.delete_space_confirmed(tx);
        }),
    ];
    for (case, change) in changes {
        let mut state = AppState::new(Some("elaris://history"));
        let first = state.browser.active_space();
        state.browser.create_space("Work", None, None).unwrap();
        state.browser.open_tab("elaris://history").unwrap();
        state.browser.focus_space(first);
        state.browser.open_tab("elaris://bookmarks").unwrap();
        let mut window = elaris_ui::Runtime::new(
            state,
            crate::ui::view,
            (1080.0, 720.0),
            elaris_ui::Env::default(),
        );
        window.poll = Some(crate::app::poll);
        window.frame(0.016);
        window.update(|state, _| open_page_ui(state));
        window.frame(0.016);
        assert_eq!(page_ui_open(&window.state), [true; 6], "{case}: open");
        let before = window.state.browser.active_tab().unwrap().id();

        window.update(change);
        window.frame(0.016);

        let after = window.state.browser.active_tab().map(Tab::id);
        assert_ne!(after, Some(before), "{case}: another page");
        assert_eq!(page_ui_open(&window.state), [false; 6], "{case}: closed");
    }
}

#[test]
fn closing_a_background_tab_keeps_the_page_ui_of_the_active_one() {
    let mut state = AppState::new(Some("active.example"));
    let active = state.browser.active_tab().unwrap().id();
    let idle = state.browser.open_tab("idle.example").unwrap();
    state.activate(active);
    open_page_ui(&mut state);

    state.close_now(idle);
    assert!(state.browser.tab(idle).is_none());
    assert!(!state.sync_page_ui());
    assert_eq!(page_ui_open(&state), [true; 6]);

    let other = state.browser.open_tab("other.example").unwrap();
    state.close_now(active);
    assert!(state.sync_page_ui());
    assert_eq!(state.browser.active_tab().unwrap().id(), other);
    assert_eq!(page_ui_open(&state), [false; 6]);
}

/// The pane menu asks for the next Escape, so it goes with its pane or its split.
#[test]
fn a_pane_menu_closes_with_its_split() {
    for close_menu_pane in [true, false] {
        let mut state = AppState::new(Some("a.example"));
        let a = state.browser.active_tab().unwrap().id();
        let b = state.browser.open_tab("b.example").unwrap();
        state.activate(a);
        state.place_split_tab(b, 1);
        state.activate(a);
        assert!(state.browser.displayed_split().is_some());
        state.pane_menu = Some(a);
        assert!(!state.sync_page_ui());
        assert_eq!(state.pane_menu, Some(a), "stays with its split");

        state.close_now(if close_menu_pane { a } else { b });
        state.sync_page_ui();
        assert_eq!(state.pane_menu, None, "closed its own: {close_menu_pane}");
    }
}

/// In a split of three, the split outlives the closed pane, and the active page does not change.
#[test]
fn a_pane_menu_closes_with_its_pane_while_the_split_stays() {
    let mut state = AppState::new(Some("a.example"));
    let a = state.browser.active_tab().unwrap().id();
    let b = state.browser.open_tab("b.example").unwrap();
    let c = state.browser.open_tab("c.example").unwrap();
    state.set_split_view_limit(3);
    state.browser.split = crate::browser::split::Split::of(&[a, b, c], 0.5);
    state.activate(a);
    state.sync_page_ui();
    state.pane_menu = Some(c);
    assert!(!state.sync_page_ui());
    assert_eq!(state.pane_menu, Some(c), "stays with its pane");

    state.close_now(c);
    assert!(state.sync_page_ui());
    assert_eq!(state.browser.visible_tabs(), [Some(a), Some(b)]);
    assert_eq!(state.browser.active_tab().unwrap().id(), a);
    assert_eq!(state.pane_menu, None);
}

/// Back from a tab a link opened closes it and shows the page with the link. History, beside the
/// closed tab, is active in between and has no Find.
#[test]
fn going_back_to_a_links_page_keeps_find_open_past_history() {
    let mut state = AppState::new(Some("source.example"));
    let source = state.browser.active_tab().unwrap().id();
    state.browser.open_tab("elaris://history").unwrap();
    let link = state.browser.open_tab("link.example").unwrap();
    state.browser.tab_mut(link).unwrap().link_source = Some(source);
    state.activate(link);
    state.open_find(&mut Tx::default());
    assert!(state.find_open);

    state.browser.go_back(link);
    assert!(state.return_to_link_source());

    assert!(state.browser.tab(link).is_none());
    assert_eq!(state.browser.active_tab().unwrap().id(), source);
    assert!(state.find_open);
    assert_eq!(state.find_tab, Some(source));
}

#[test]
fn an_address_error_shows_until_another_page_does() {
    // A start page that cannot open leaves the restored tabs and its error for the first sync.
    let mut state = AppState::new(Some("example.com"));
    state.address_error = Some("Not an address".to_owned());
    assert!(!state.sync_page_ui());
    assert!(state.address_error.is_some());

    // With no page on screen, an error goes once one opens.
    let tab = state.browser.active_tab().unwrap().id();
    state.browser.close_tab(tab);
    state.sync_page_ui();
    assert!(state.browser.active_tab().is_none());
    state.address_error = Some("Not an address".to_owned());
    assert!(!state.sync_page_ui());
    assert!(state.address_error.is_some());
    state.open_tab_in_front("https://front.example/").unwrap();
    assert!(state.sync_page_ui());
    assert!(state.address_error.is_none());
}
