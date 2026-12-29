// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use crate::app::ContentBlockingDialog;
use crate::engine::{Command, Engine, FakeEngine, TabUpdate, Update};
use elaris_ui::{Env, Runtime};

const PAGE: &str = "https://news.example:8443/story";
const PATH: &str =
    r#"{"path":[{"nth":1,"tag":"img","id":"ad"},{"nth":1,"tag":"body"},{"nth":1,"tag":"html"}]}"#;

fn proposal(rules: &[&str]) -> Proposal {
    Proposal {
        choices: rules
            .iter()
            .map(|rule| Choice {
                rule: (*rule).into(),
                similar: None,
            })
            .collect(),
        unlock: Vec::new(),
    }
}

fn page() -> (AppState, FakeEngine, TabId) {
    let mut state = AppState::new(Some(PAGE));
    let (engine, fake) = Engine::fake();
    state.browser.connect(engine);
    let id = state.browser.active_tab().unwrap().id();
    let tab = state.browser.tab_mut(id).unwrap();
    tab.engine.pending_load = None;
    tab.update(TabUpdate::NavigationCommitted(PAGE.into()));
    tab.update(TabUpdate::Loading(false));
    (state, fake, id)
}

#[test]
fn a_page_click_is_consumed_and_only_proposes_the_site_rule() {
    let (mut state, fake, id) = page();
    state.settings.content_blocking.custom_filters = "! keep".into();
    let mut ui = Runtime::new(state, crate::ui::view, (960., 640.), Env::default());
    ui.frame(0.);
    ui.update(AppState::start_shields_picker);
    ui.frame(1.);
    let (x, y) = ui.find(crate::ui::VIEWPORT).unwrap();
    assert!(ui.presented("shields-picker-hint").is_some());
    ui.pointer_move(x, y);
    ui.pointer_down(x, y);
    ui.pointer_up(x, y);
    ui.frame(2.);
    let mut requests = Vec::new();
    for command in fake.commands.try_iter() {
        match command {
            Command::View(tab, ViewCommand::PickElement { request_id, .. }) => {
                assert_eq!(tab, id);
                requests.push(request_id);
            }
            Command::View(_, ViewCommand::Mouse(event)) => {
                use elaris::engine_api::MouseKind;
                assert!(!matches!(event.kind, MouseKind::Down | MouseKind::Up));
            }
            _ => {}
        }
    }
    assert_eq!(requests.len(), 1);
    fake.updates
        .send(Update::PickedElement(id, requests[0], PATH.into()))
        .unwrap();
    ui.update(|state, tx| {
        let polled = state.browser.poll();
        assert!(state.poll_shields_picker(&polled, tx));
    });
    assert_eq!(
        ui.state.content_blocking_dialog,
        Some(ContentBlockingDialog::CustomRules)
    );
    let draft = &ui.state.custom_content_blocker_filters.text;
    assert_eq!(draft, "! keep\nnews.example###ad");
    elaris_core::settings::validate_content_blocker_rules(draft).unwrap();
    assert_eq!(ui.state.settings.content_blocking.custom_filters, "! keep");
    assert!(!ui.state.custom_filter_validation.is_pending());
}

#[test]
fn escape_and_navigation_discard_late_results() {
    let (state, _fake, id) = page();
    let mut ui = Runtime::new(state, crate::ui::view, (960., 640.), Env::default());
    ui.frame(0.);
    ui.update(AppState::start_shields_picker);
    ui.frame(1.);
    assert!(ui.state.picking_element(id));
    ui.key(KeyEvent {
        key: Key::Escape,
        mods: Default::default(),
    });
    ui.frame(2.);
    assert!(!ui.state.picking_element(id));

    ui.update(|state, tx| {
        state.start_shields_picker(tx);
        state.pick_shields_element(id, [20., 30.]);
        let request = state.shields_picker.as_ref().unwrap().request.unwrap();
        let mut polled = Polled::default();
        polled.picked_elements.push((id, request, PATH.into()));
        state.cancel_shields_picker();
        state.start_shields_picker(tx);
        state.pick_shields_element(id, [20., 30.]);
        assert!(!state.poll_shields_picker(&polled, tx));
        polled
            .committed
            .push((id, ProfileId::DEFAULT, PAGE.into(), String::new()));
        assert!(state.poll_shields_picker(&polled, tx));
        assert!(!state.picking_element(id));
        assert!(state.content_blocking_dialog.is_none());
    });
}

#[test]
fn uncommitted_pages_cannot_arm_the_picker() {
    let (mut state, _fake, id) = page();
    let tab = state.browser.tab_mut(id).unwrap();
    tab.update(TabUpdate::Navigation("https://other.example".into()));
    assert!(!state.can_start_shields_picker());
    state
        .browser
        .tab_mut(id)
        .unwrap()
        .update(TabUpdate::NavigationCommitted("file:///home".into()));
    assert!(!state.can_start_shields_picker());
}

#[test]
fn review_changes_scope_and_restores_only_the_selected_site_rule() {
    check_review("! note\r\nother.example###promotion\n||track.example^\nnews.example##.banner\n");
}

#[test]
fn picker_preserves_skipped_legacy_rules_when_blocking_and_restoring() {
    check_review("sd\nnews.example##.banner\n");
}

fn check_review(keep: &str) {
    let root = tempfile::tempdir().unwrap();
    let paths = crate::storage::Paths::for_profile_root(root.path());
    let storage = crate::storage::Storage::open(paths).unwrap();
    storage
        .replace_filters(String::new(), keep.into())
        .unwrap()
        .recv()
        .unwrap()
        .unwrap();
    let (mut state, fake, id) = page();
    state.storage = Some(std::sync::Arc::new(storage));
    state.settings.content_blocking.custom_filters = keep.into();
    state.shared.publish_settings(&state.settings);
    let mut ui = Runtime::new(state, crate::ui::view, (960., 640.), Env::default());
    ui.frame(0.);
    ui.update(|state, tx| {
        state.start_shields_picker(tx);
        state.pick_shields_element(id, [20., 30.]);
        let request = state.shields_picker.as_ref().unwrap().request.unwrap();
        let mut polled = Polled::default();
        let path = r#"{"path":[{"tag":"img","nth":2,"siblings":[[0,3]]},{"tag":"div","id":"promotion","nth":1},{"tag":"body","nth":1},{"tag":"html","nth":1}]}"#;
        polled.picked_elements.push((id, request, path.into()));
        assert!(state.poll_shields_picker(&polled, tx));
        assert!(state.custom_content_blocker_filters.text.ends_with("news.example###promotion > img:nth-of-type(2)"));
        state.select_element(1);
        assert_eq!(state.browser.active_tab().unwrap().id(), id);
    });
    let confirm = |ui: &mut Runtime<AppState>| {
        ui.frame(0.1);
        ui.frame(0.1);
        let (x, y) = ui.find("shields-picker-confirm").unwrap();
        ui.pointer_move(x, y);
        ui.pointer_down(x, y);
        ui.pointer_up(x, y);
        ui.frame(0.1);
        for _ in 0..100 {
            ui.update(|state, tx| {
                state.poll_content_blocker_results(&Polled::default(), tx);
                for command in fake.commands.try_iter() {
                    if let Command::View(tab, ViewCommand::RecheckElement { request_id, depth }) = command {
                        assert_eq!((tab, depth), (id, 1));
                        let mut polled = Polled::default();
                        let path = r#"{"path":[{"tag":"div","id":"promotion","nth":1},{"tag":"body","nth":1},{"tag":"html","nth":1}]}"#;
                        polled.picked_elements.push((id, request_id, path.into()));
                        state.poll_shields_picker(&polled, tx);
                    }
                }
            });
            if ui.state.element_review().is_none() && ui.state.filter_save.is_none() {
                return;
            }
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        panic!(
            "review not confirmed: {:?}",
            ui.state.content_blocking_error
        );
    };
    confirm(&mut ui);
    assert_eq!(
        ui.state.settings.content_blocking.custom_filters,
        format!("{keep}news.example###promotion")
    );
    ui.update(|state, tx| {
        assert!(state.dismiss_element_picker(tx));
        state.apply_shields(crate::shields::Action::Restore, tx);
        assert_eq!(state.element_review().unwrap().choices.len(), 2);
        state.select_element(1);
        state.cancel_shields_picker();
        state.apply_shields(crate::shields::Action::Restore, tx);
    });
    confirm(&mut ui);
    assert_eq!(ui.state.settings.content_blocking.custom_filters, keep);
}

#[test]
fn stale_highlights_and_changed_targets_cannot_confirm_a_pick() {
    let (mut state, _fake, id) = page();
    let mut tx = elaris_ui::Tx::default();
    state.start_shields_picker(&mut tx);
    state.preview_element(id, Some([2., 3.]));
    let preview = state.shields_picker.as_ref().unwrap().preview;
    let mut replies = Polled::default();
    replies.element_overlays.push((
        id,
        preview,
        r#"[{"x":1,"y":1,"width":60,"height":40}]"#.into(),
    ));
    assert!(state.poll_shields_picker(&replies, &mut tx));
    state.browser.tab_mut(id).unwrap().engine.viewport = Some((200, 100, 2.0));
    let bounds = |state: &AppState| state.element_bounds(state.browser.tab(id).unwrap());
    assert_eq!(bounds(&state), [[1., 1., 60., 40.]]);
    state.preview_element(id, Some([90., 15.]));
    assert!(bounds(&state).is_empty());
    state.preview_element(id, None);
    state.preview_element(id, Some([4., 5.]));
    assert!(!state.poll_shields_picker(&replies, &mut tx));
    assert!(state.shields_picker.as_ref().unwrap().bounds.is_empty());

    state.pick_shields_element(id, [4., 5.]);
    let request = state.shields_picker.as_ref().unwrap().request.unwrap();
    replies.picked_elements.push((id, request, PATH.into()));
    assert!(state.poll_shields_picker(&replies, &mut tx));
    state.recheck_element();
    let recheck = state.shields_picker.as_ref().unwrap().request.unwrap();
    assert!(!state.poll_shields_picker(&replies, &mut tx));
    replies
        .picked_elements
        .push((id, recheck, PATH.replace("ad", "other")));
    assert!(state.poll_shields_picker(&replies, &mut tx));
    assert!(state.picking_element(id) && state.element_review().is_none());
    assert!(state.settings.content_blocking.custom_filters.is_empty());
}

#[test]
fn rejected_write_does_not_publish_the_rule_or_offer_undo() {
    let root = tempfile::tempdir().unwrap();
    let paths = crate::storage::Paths::for_profile_root(root.path());
    let config = paths.config_file.clone();
    let (mut state, _fake, id) = page();
    state.storage = Some(std::sync::Arc::new(
        crate::storage::Storage::open(paths).unwrap(),
    ));
    let mut tx = elaris_ui::Tx::default();
    state.start_shields_picker(&mut tx);
    state.review_elements(proposal(&["news.example###ad"]), false);
    let edited = "[content_blocking]\ncustom_filters = 'news.example###ad'\n";
    std::fs::write(&config, edited).unwrap();
    state.commit_custom_content_blocker_rules(
        state.custom_content_blocker_filters.text.clone(),
        &mut tx,
    );
    assert!(state.picking_element(id) && state.element_review().is_none());
    assert!(state.settings.content_blocking.custom_filters.is_empty());
    state.storage.as_ref().unwrap().flush_on_close().unwrap();
    state.poll_content_blocker_results(&Polled::default(), &mut tx);
    assert!(state.filter_save.is_none());
    assert!(state.settings.content_blocking.custom_filters.is_empty());
    let notice = &state.toasts.shown.last().unwrap().toast;
    assert!(notice.message.contains("Couldn’t save"));
    assert!(notice.action.is_none());
    assert_eq!(std::fs::read_to_string(config).unwrap(), edited);
}

#[test]
fn shortcut_respects_site_policy_and_docked_tools() {
    let (mut state, _fake, id) = page();
    let mut tx = elaris_ui::Tx::default();
    let toggle = |state: &mut AppState, tx: &mut elaris_ui::Tx| {
        crate::shortcuts::dispatch(state, crate::shortcuts::Shortcut::ZapElement, tx);
    };
    state.settings.content_blocking.enabled = false;
    toggle(&mut state, &mut tx);
    assert!(state.shields_picker.is_none());
    state.settings.content_blocking.enabled = true;
    state.browser.toggle_devtools(id, false);
    toggle(&mut state, &mut tx);
    assert!(state.shields_picker.is_none());
    state.browser.toggle_devtools(id, false);
    toggle(&mut state, &mut tx);
    assert!(state.picking_element(id));
    toggle(&mut state, &mut tx);
    assert!(state.shields_picker.is_none());
}

#[test]
fn review_keys_change_depth_and_escape_discards_confirmation() {
    let (state, fake, id) = page();
    let mut ui = Runtime::new(state, crate::ui::view, (960., 640.), Env::default());
    ui.on_key = Some(crate::shortcuts::on_key);
    ui.frame(0.);
    ui.update(|state, tx| {
        tx.focus(crate::ui::viewport::page_focus_key(&state.browser), false);
    });
    ui.frame(0.1);
    ui.key(KeyEvent {
        key: Key::Command('x'),
        mods: elaris_ui::Mods {
            cmd: true,
            shift: true,
            ..Default::default()
        },
    });
    ui.frame(0.1);
    assert!(ui.state.picking_element(id));
    ui.update(|state, _| {
        state.review_elements(
            proposal(&["news.example###ad", "news.example###banner"]),
            false,
        );
    });
    ui.frame(0.1);
    for (key, index) in [(Key::Up, 1), (Key::Up, 1), (Key::Down, 0)] {
        ui.key(key.into());
        ui.frame(0.1);
        assert_eq!(ui.state.element_review().unwrap().index, index);
    }
    ui.key(Key::Enter.into());
    ui.frame(0.1);
    let validation = &ui.state.custom_filter_validation;
    assert!(validation.is_pending() || validation.take().is_some());
    ui.key(Key::Escape.into());
    ui.frame(0.1);
    ui.update(|state, tx| {
        state.poll_content_blocker_results(&Polled::default(), tx);
    });
    assert!(!ui.state.picking_element(id));
    assert!(ui.state.settings.content_blocking.custom_filters.is_empty());
    assert!(!fake.commands.try_iter().any(|command| {
        matches!(
            command,
            Command::View(_, ViewCommand::Key(_) | ViewCommand::RecheckElement { .. })
        )
    }));
}

#[test]
fn review_controls_activate_with_enter_and_space_without_saving() {
    for key in [Key::Text(" ".into()), Key::Enter] {
        let (state, _fake, id) = page();
        let mut ui = Runtime::new(state, crate::ui::view, (960., 640.), Env::default());
        ui.frame(0.);
        ui.update(|state, tx| {
            state.start_shields_picker(tx);
            state.review_elements(
                proposal(&["news.example###ad", "news.example###banner"]),
                false,
            );
        });
        ui.frame(0.1);
        for (control, index) in [
            ("shields-picker-next", Some(1)),
            ("shields-picker-previous", Some(0)),
            ("shields-picker-close", None),
        ] {
            ui.update(|_, tx| tx.focus(control, true));
            ui.frame(0.1);
            ui.key(key.clone().into());
            ui.frame(0.1);
            assert_eq!(
                ui.state.element_review().map(|r| r.index),
                index,
                "{control} {key:?}"
            );
            assert!(!ui.state.element_pending());
            assert!(ui.state.custom_filter_validation.take().is_none());
        }
        assert!(!ui.state.picking_element(id));
    }
}

#[test]
fn keyboard_undo_is_limited_to_the_visible_notice_and_yields_to_typing() {
    let root = tempfile::tempdir().unwrap();
    let paths = crate::storage::Paths::for_profile_root(root.path());
    let config = paths.config_file.clone();
    let (mut state, _fake, _id) = page();
    state.storage = Some(std::sync::Arc::new(
        crate::storage::Storage::open(paths).unwrap(),
    ));
    let mut ui = Runtime::new(state, crate::ui::view, (960., 640.), Env::default());
    ui.frame(0.);
    let save = |ui: &mut Runtime<AppState>| {
        ui.update(|state, tx| {
            state.start_shields_picker(tx);
            state.review_elements(proposal(&["news.example###ad"]), false);
            let filters = state.custom_content_blocker_filters.text.clone();
            state.commit_custom_content_blocker_rules(filters, tx);
        });
        ui.frame(0.1);
        ui.update(|state, tx| {
            state.storage.as_ref().unwrap().flush_on_close().unwrap();
            state.poll_content_blocker_results(&Polled::default(), tx);
        });
        ui.frame(0.1);
        assert!(ui.state.filter_undo.is_some());
    };
    let undo = || KeyEvent {
        key: Key::Command('z'),
        mods: elaris_ui::Mods {
            cmd: true,
            ..Default::default()
        },
    };
    save(&mut ui);
    ui.repeat_key(undo());
    ui.frame(0.1);
    assert!(ui.state.filter_undo.is_some());
    assert!(ui.state.filter_save.is_none());
    ui.key(undo());
    ui.frame(0.1);
    ui.update(|state, tx| {
        state.storage.as_ref().unwrap().flush_on_close().unwrap();
        state.poll_content_blocker_results(&Polled::default(), tx);
    });
    assert!(ui.state.settings.content_blocking.custom_filters.is_empty());
    assert!(
        !std::fs::read_to_string(&config)
            .unwrap()
            .contains("news.example###ad")
    );

    save(&mut ui);
    ui.update(|state, tx| assert!(state.dismiss_element_picker(tx)));
    ui.frame(0.1);
    ui.key(Key::Text("a".into()).into());
    ui.key(undo());
    ui.frame(0.1);
    assert!(ui.state.filter_undo.is_none());
    assert!(ui.state.filter_save.is_none());
    assert_eq!(
        ui.state.settings.content_blocking.custom_filters,
        "news.example###ad"
    );
}

#[test]
fn a_cookie_wall_can_hide_its_like_and_unlock_scrolling_and_restore_removes_both() {
    let (mut state, fake, id) = page();
    state.settings.content_blocking.custom_filters = "! keep".into();
    let mut ui = Runtime::new(state, crate::ui::view, (960., 640.), Env::default());
    ui.frame(0.);
    ui.update(|state, tx| {
        state.start_shields_picker(tx);
        state.pick_shields_element(id, [20., 30.]);
        let request = state.shields_picker.as_ref().unwrap().request.unwrap();
        let mut polled = Polled::default();
        let path = r#"{"path":[
            {"tag":"div","nth":2,"id":"wall","classes":["consent"],"peers":[[1,3]],"siblings":[[1,3]]},
            {"tag":"body","nth":1},{"tag":"html","nth":1}],"locked":{"body":false}}"#;
        polled.picked_elements.push((id, request, path.into()));
        assert!(state.poll_shields_picker(&polled, tx));
    });
    let click = |ui: &mut Runtime<AppState>, key: &str| {
        ui.frame(0.1);
        ui.frame(0.1);
        let (x, y) = ui.find(key).unwrap();
        ui.pointer_move(x, y);
        ui.pointer_down(x, y);
        ui.pointer_up(x, y);
        ui.frame(0.1);
    };
    let draft = |ui: &Runtime<AppState>| ui.state.custom_content_blocker_filters.text.clone();
    assert_eq!(draft(&ui), "! keep\nnews.example###wall");
    click(&mut ui, "shields-picker-similar");
    assert_eq!(draft(&ui), "! keep\nnews.example##div.consent");
    click(&mut ui, "shields-picker-unlock");
    let unlock = "news.example##body:style(overflow: visible !important)";
    let note = "! Scrolling unlocked with news.example##div.consent";
    let hidden = format!("! keep\nnews.example##div.consent\n{note}\n{unlock}");
    assert_eq!(draft(&ui), hidden);
    drop(fake);

    ui.update(|state, tx| {
        state.cancel_shields_picker();
        // The same rule written elsewhere is not part of the pick.
        state.settings.content_blocking.custom_filters = format!("{unlock}\n{hidden}\n! end");
        state.apply_shields(crate::shields::Action::Restore, tx);
        assert_eq!(state.element_review().unwrap().choices.len(), 1);
        assert_eq!(
            state.custom_content_blocker_filters.text,
            format!("{unlock}\n! keep\n! end")
        );
    });
}

#[test]
fn restoring_an_element_keeps_scroll_rules_the_user_wrote_after_it() {
    let (mut state, _fake, _) = page();
    let mut tx = elaris_ui::Tx::default();
    let mut restored = |filters: &str| {
        state.settings.content_blocking.custom_filters = filters.into();
        state.apply_shields(crate::shields::Action::Restore, &mut tx);
        let draft = state.custom_content_blocker_filters.text.clone();
        state.cancel_shields_picker();
        draft
    };
    let body = "news.example##body:style(overflow: visible !important";
    let note = "! Scrolling unlocked with news.example###ad";
    for own in [format!("{body})"), format!("{body}; color: red)")] {
        assert_eq!(
            restored(&format!("news.example###ad\n{own}\n")),
            format!("{own}\n")
        );
        let filters = format!("news.example###ad\n{note}\n{body})\n{own}\n");
        assert_eq!(restored(&filters), format!("{own}\n"));
    }
    let edited = format!("{body}; color: red)\n");
    let filters = format!("news.example###ad\n{note}\n{edited}");
    assert_eq!(restored(&filters), edited);
}

#[test]
fn the_picker_keeps_hiding_elements_until_escape_and_undoes_the_last() {
    let root = tempfile::tempdir().unwrap();
    let paths = crate::storage::Paths::for_profile_root(root.path());
    let (mut state, _fake, id) = page();
    state.storage = Some(std::sync::Arc::new(
        crate::storage::Storage::open(paths).unwrap(),
    ));
    let mut ui = Runtime::new(state, crate::ui::view, (960., 640.), Env::default());
    ui.frame(0.);
    ui.update(AppState::start_shields_picker);
    let settle = |ui: &mut Runtime<AppState>| {
        ui.update(|state, tx| {
            state.storage.as_ref().unwrap().flush_on_close().unwrap();
            state.poll_content_blocker_results(&Polled::default(), tx);
        });
        ui.frame(0.1);
    };
    for element in ["ad", "promo"] {
        ui.update(|state, tx| {
            state.pick_shields_element(id, [20., 30.]);
            let request = state.shields_picker.as_ref().unwrap().request.unwrap();
            let mut polled = Polled::default();
            polled
                .picked_elements
                .push((id, request, PATH.replace("ad", element)));
            assert!(state.poll_shields_picker(&polled, tx));
            let filters = state.custom_content_blocker_filters.text.clone();
            state.commit_custom_content_blocker_rules(filters, tx);
            state.pick_shields_element(id, [20., 30.]);
            assert!(
                !state.shields_picker.as_ref().unwrap().request.is_some(),
                "still saving"
            );
        });
        settle(&mut ui);
        assert!(ui.state.picking_element(id) && ui.state.element_review().is_none());
        assert_eq!(
            ui.state.picker_hint(),
            ("Click another element to hide", "Escape when done")
        );
    }
    let saved = |ui: &Runtime<AppState>| ui.state.settings.content_blocking.custom_filters.clone();
    assert_eq!(saved(&ui), "news.example###ad\nnews.example###promo");
    ui.key(KeyEvent {
        key: Key::Command('z'),
        mods: elaris_ui::Mods {
            cmd: true,
            ..Default::default()
        },
    });
    ui.frame(0.1);
    settle(&mut ui);
    assert_eq!(saved(&ui), "news.example###ad");
    assert!(ui.state.picking_element(id));
    ui.key(Key::Escape.into());
    ui.frame(0.1);
    assert!(ui.state.shields_picker.is_none());
}

#[test]
fn private_windows_hide_elements_only_until_they_close() {
    let (mut state, _fake, id) = page();
    state.browser.private = true;
    state.settings.content_blocking.custom_filters = "news.example###saved".into();
    let mut tx = elaris_ui::Tx::default();
    let rules = |state: &AppState, private| {
        let config = &state.settings.content_blocking;
        let policy = state.shared.shields.policy(config, private);
        policy.filters().unwrap().to_str().unwrap().to_owned()
    };
    let hide = |state: &mut AppState, tx: &mut elaris_ui::Tx| {
        state.start_shields_picker(tx);
        state.review_elements(proposal(&["news.example###ad"]), false);
        let draft = state.custom_content_blocker_filters.text.clone();
        state.commit_custom_content_blocker_rules(draft, tx);
        assert!(state.picking_element(id) && state.element_review().is_none());
        assert!(rules(state, true).ends_with("news.example###ad\n"));
        state.dismiss_element_picker(tx);
    };

    hide(&mut state, &mut tx);
    assert!(state.filter_save.is_none());
    assert_eq!(rules(&state, false), "");
    assert_eq!(
        state.settings.content_blocking.custom_filters,
        "news.example###saved"
    );
    let undo = state.toasts.shown.last().unwrap().id;
    crate::toast::Toasts::run_action(&mut state, undo, &mut tx);
    assert_eq!(rules(&state, true), "");

    hide(&mut state, &mut tx);
    assert!(state.site_shields().unwrap().hidden);
    state.apply_shields(crate::shields::Action::Restore, &mut tx);
    let review = state.element_review().unwrap();
    assert!(review.choices.len() == 1 && review.rule() == "news.example###ad");
    let draft = state.custom_content_blocker_filters.text.clone();
    state.commit_custom_content_blocker_rules(draft, &mut tx);
    assert_eq!(rules(&state, true), "");
    assert!(!state.site_shields().unwrap().hidden);

    hide(&mut state, &mut tx);
    state.shared.shields.clear_private();
    assert_eq!(rules(&state, true), "");
}

#[test]
fn hiding_similar_elements_outlines_them_all_and_reports_how_many() {
    let (mut state, fake, id) = page();
    state.browser.private = true;
    state.browser.tab_mut(id).unwrap().engine.viewport = Some((400, 300, 1.0));
    let mut tx = elaris_ui::Tx::default();
    state.start_shields_picker(&mut tx);
    let mut picked = proposal(&["news.example###ad"]);
    picked.choices[0].similar = Some(selector::Similar {
        rule: "news.example##div.promo".into(),
        classes: 0b10,
        count: 3,
    });
    state.review_elements(picked, false);
    let outlined = |state: &mut AppState| {
        let request = fake
            .commands
            .try_iter()
            .filter_map(|command| match command {
                Command::View(
                    _,
                    ViewCommand::PreviewElement {
                        request_id,
                        depth: Some(0),
                        classes,
                        ..
                    },
                ) => Some((request_id, classes)),
                _ => None,
            })
            .last();
        assert_eq!(
            request.map(|(id, _)| id),
            Some(state.shields_picker.as_ref().unwrap().preview)
        );
        request.unwrap().1
    };
    assert_eq!(outlined(&mut state), 0);
    state.toggle_similar_elements();
    assert_eq!(outlined(&mut state), 0b10);

    // The second match has no box, and the third is below the visible page.
    let mut replies = Polled::default();
    replies.element_overlays.push((
        id,
        state.shields_picker.as_ref().unwrap().preview,
        r#"[{"x":10,"y":20,"width":60,"height":40},{},{"x":10,"y":900,"width":60,"height":40},
            {"x":380,"y":20,"width":60,"height":40}]"#
            .into(),
    ));
    let mut poll = |state: &mut AppState| state.poll_shields_picker(&replies, &mut tx);
    assert!(poll(&mut state));
    assert_eq!(
        state.element_bounds(state.browser.tab(id).unwrap()),
        [[10., 20., 60., 40.], [380., 20., 20., 40.]]
    );

    let draft = state.custom_content_blocker_filters.text.clone();
    state.commit_custom_content_blocker_rules(draft, &mut tx);
    assert_eq!(
        state.toasts.shown.last().unwrap().toast.message,
        "3 elements hidden"
    );
}

#[test]
fn scrolling_measures_the_hovered_element_again_without_restarting_the_picker() {
    let (state, fake, _) = page();
    let mut ui = Runtime::new(state, crate::ui::view, (960., 640.), Env::default());
    ui.frame(0.);
    ui.update(AppState::start_shields_picker);
    ui.frame(1.);
    let (x, y) = ui.find(crate::ui::VIEWPORT).unwrap();
    ui.pointer_move(x, y);
    ui.frame(2.);
    let shown = ui.state.shields_picker.as_ref().unwrap().preview;
    assert_ne!(shown, 0);
    fake.commands.try_iter().for_each(drop);
    ui.wheel_xy(x, y, 0., -40.);
    ui.frame(3.);
    let previews: Vec<_> = fake
        .commands
        .try_iter()
        .filter_map(|command| match command {
            Command::View(
                _,
                ViewCommand::PreviewElement {
                    request_id, point, ..
                },
            ) => Some((request_id, point.is_some())),
            _ => None,
        })
        .collect();
    let now = ui.state.shields_picker.as_ref().unwrap().preview;
    assert_ne!(now, shown);
    assert!(!previews.is_empty() && previews.iter().all(|preview| *preview == (now, true)));
}

#[test]
fn a_changed_number_of_similar_elements_is_confirmed_again() {
    let (mut state, _fake, id) = page();
    state.browser.private = true;
    let mut tx = elaris_ui::Tx::default();
    let path = |count: u32| {
        format!(
            r#"{{"path":[{{"tag":"div","nth":1,"classes":["promo"],"peers":[[1,{count}]],"siblings":[[1,1]]}},
            {{"tag":"body","nth":1}},{{"tag":"html","nth":1}}]}}"#
        )
    };
    let reply = |state: &mut AppState, tx: &mut elaris_ui::Tx, count| {
        let request = state.shields_picker.as_ref().unwrap().request.unwrap();
        let mut polled = Polled::default();
        polled.picked_elements.push((id, request, path(count)));
        assert!(state.poll_shields_picker(&polled, tx));
    };
    state.start_shields_picker(&mut tx);
    state.pick_shields_element(id, [20., 30.]);
    reply(&mut state, &mut tx, 3);
    state.toggle_similar_elements();
    assert_eq!(state.element_review().unwrap().hides(), 3);

    state.recheck_element();
    reply(&mut state, &mut tx, 40);
    assert_eq!(state.shared.shields.private_filters(), "");
    assert_eq!(state.element_review().unwrap().hides(), 40);
    assert!(!state.element_pending());

    state.recheck_element();
    reply(&mut state, &mut tx, 40);
    assert!(state.element_review().is_none());
    assert_eq!(
        state.shared.shields.private_filters(),
        "news.example##div.promo"
    );
}

#[test]
fn the_engine_forgets_private_filters_with_the_last_private_window() {
    // Other tests have private windows open in the default profile.
    let root = tempfile::tempdir().unwrap();
    let paths = elaris_core::paths::Paths::for_profile_root(root.path());
    let host = crate::profiles::host(paths).unwrap();
    let mut state = AppState::build_inner(None, false, host.registry().create("Work").unwrap());
    state.browser.private = true;
    let (engine, fake) = Engine::fake();
    state.browser.connect(engine.owned_by(state.engine_owner()));
    let mut tx = elaris_ui::Tx::default();
    state
        .shared
        .shields
        .replace_private_filters("", "news.example###ad")
        .unwrap();
    state.send_shields_policy();
    let policies = || {
        fake.commands
            .try_iter()
            .filter_map(|command| match command {
                Command::Shields(_, policy) => {
                    Some(policy.filters().unwrap().to_str().unwrap().to_owned())
                }
                _ => None,
            })
            .collect::<Vec<_>>()
    };
    assert!(policies().last().unwrap().contains("news.example###ad"));
    crate::app::window_closed(&mut state, &mut tx);
    assert_eq!(policies(), [""]);
}
