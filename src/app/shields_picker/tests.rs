// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use crate::app::ContentBlockingDialog;
use crate::engine::{Command, Engine, FakeEngine, TabUpdate, Update};
use elaris_core::context::ProfileId;
use elaris_ui::{Env, Key, KeyEvent, Runtime};

const PAGE: &str = "https://news.example:8443/story";
const PATH: &str =
    r#"[{"index":1,"tag":"IMG","id":"ad"},{"index":2,"tag":"BODY"},{"index":1,"tag":"HTML"}]"#;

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
fn private_or_uncommitted_pages_cannot_arm_the_picker() {
    let (mut state, _fake, id) = page();
    state.browser.private = true;
    assert!(!state.can_start_shields_picker());
    state.browser.private = false;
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
    storage.replace_filters(String::new(), keep.into()).unwrap().recv().unwrap().unwrap();
    let (mut state, fake, id) = page();
    state.storage = Some(std::sync::Arc::new(storage));
    state.settings.content_blocking.custom_filters = keep.into();
    let mut ui = Runtime::new(state, crate::ui::view, (960., 640.), Env::default());
    ui.frame(0.);
    ui.update(|state, tx| {
        state.start_shields_picker(tx);
        state.pick_shields_element(id, [20., 30.]);
        let request = state.shields_picker.as_ref().unwrap().request.unwrap();
        let mut polled = Polled::default();
        let path = r#"[{"tag":"IMG","index":2},{"tag":"DIV","id":"promotion","index":1},{"tag":"BODY","index":2},{"tag":"HTML","index":1}]"#;
        polled.picked_elements.push((id, request, path.into()));
        assert!(state.poll_shields_picker(&polled, tx));
        assert!(state.custom_content_blocker_filters.text.ends_with("news.example###promotion > img:nth-child(2)"));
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
                        let path = r#"[{"tag":"DIV","id":"promotion","index":1},{"tag":"BODY","index":2},{"tag":"HTML","index":1}]"#;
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
        r#"{"x":1,"y":1,"width":60,"height":40}"#.into(),
    ));
    assert!(state.poll_shields_picker(&replies, &mut tx));
    assert!(state.shields_picker.as_ref().unwrap().bounds.is_some());
    state.preview_element(id, None);
    state.preview_element(id, Some([4., 5.]));
    assert!(!state.poll_shields_picker(&replies, &mut tx));
    assert!(state.shields_picker.as_ref().unwrap().bounds.is_none());

    state.pick_shields_element(id, [4., 5.]);
    let request = state.shields_picker.as_ref().unwrap().request.unwrap();
    replies.picked_elements.push((id, request, PATH.into()));
    assert!(state.poll_shields_picker(&replies, &mut tx));
    state.recheck_element();
    let recheck = state.shields_picker.as_ref().unwrap().request.unwrap();
    assert!(!state.poll_shields_picker(&replies, &mut tx));
    replies.picked_elements.push((id, recheck, PATH.replace("ad", "other")));
    assert!(state.poll_shields_picker(&replies, &mut tx));
    assert!(!state.picking_element(id));
    assert!(state.settings.content_blocking.custom_filters.is_empty());
}

#[test]
fn rejected_write_does_not_publish_the_rule_or_offer_undo() {
    let root = tempfile::tempdir().unwrap();
    let paths = crate::storage::Paths::for_profile_root(root.path());
    let config = paths.config_file.clone();
    let (mut state, _fake, id) = page();
    state.storage = Some(std::sync::Arc::new(crate::storage::Storage::open(paths).unwrap()));
    let mut tx = elaris_ui::Tx::default();
    state.start_shields_picker(&mut tx);
    state.review_elements(vec!["news.example###ad".into()], false);
    let edited = "[content_blocking]\ncustom_filters = 'news.example###ad'\n";
    std::fs::write(&config, edited).unwrap();
    state.commit_custom_content_blocker_rules(state.custom_content_blocker_filters.text.clone(), &mut tx);
    assert!(!state.picking_element(id));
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
