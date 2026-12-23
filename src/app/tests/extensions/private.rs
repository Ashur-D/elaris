// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use crate::engine::{Engine, ViewCommand};
use crate::site_controls::{SiteControlEvent, SiteControlPresentation};
use elaris::ladybird::ExtensionCommand;

#[test]
fn private_access_defaults_off_and_tracks_the_engine_reply_for_each_extension() {
    let mut page = Page::open();
    let mut entries: ExtensionList = serde_json::from_str(
        r#"{"extensions":[
            {"id":"a","name":"A","version":"1","enabled":true,"loaded":true},
            {"id":"b","name":"B","version":"1","enabled":true,"loaded":true,
             "private_browsing_refused":true}
        ]}"#,
    )
    .unwrap();
    assert!(!entries.extensions[0].private_browsing_allowed);
    assert_eq!(page.sent(), [ExtensionManagement::List]);
    page.runtime.update(|state, _| {
        state.toggle_extension_permissions("a");
        state.toggle_extension_permissions("b");
    });
    for allowed in [true, false] {
        page.answer(Ok(entries.clone()));
        for _ in 0..20 {
            page.frame();
        }
        assert!(
            page.runtime
                .find("page-switch-0-extension-private-b")
                .is_none()
        );
        let (x, y) = page
            .runtime
            .find("page-switch-0-extension-private-a")
            .unwrap();
        page.runtime.pointer_move(x, y);
        page.runtime.pointer_down(x, y);
        page.runtime.pointer_up(x, y);
        page.frame();
        assert_eq!(
            page.sent(),
            [ExtensionManagement::SetPrivateBrowsingAllowed(
                "a".into(),
                allowed
            )]
        );
        let shown = page.runtime.state.extensions_page.list.as_ref().unwrap();
        assert_eq!(shown[0].private_browsing_allowed, !allowed);
        entries.extensions[0].private_browsing_allowed = allowed;
    }
}

#[test]
fn private_window_can_use_an_extension_popup_but_not_remove_the_extension() {
    let mut state = AppState::new(Some("https://example.org/"));
    state.browser.private = true;
    let tab = state.browser.active_tab().unwrap().id();
    let (engine, fake) = Engine::fake();
    let private = engine.in_mode(true);
    state.browser.connect(private.clone());
    let tab_state = state.browser.tab_mut(tab).unwrap();
    tab_state.extensions = Some(Vec::new());
    assert!(
        SiteControlPresentation::from_state(&state)
            .extensions
            .is_none()
    );
    state.browser.tab_mut(tab).unwrap().extensions = Some(vec![button(7, "a")]);
    let site = SiteControlPresentation::from_state(&state);
    let mut tx = elaris_ui::Tx::default();
    state.apply_site_control(SiteControlEvent::RemoveExtension(7), &site, &mut tx);
    state.apply_site_control(SiteControlEvent::OpenExtension(7), &site, &mut tx);
    private.send(Command::View(
        tab,
        ViewCommand::Extension(ExtensionCommand::Remove(7)),
    ));
    let sent: Vec<_> = fake
        .commands
        .try_iter()
        .filter_map(|command| match command {
            Command::View(_, ViewCommand::Extension(action)) => Some(action),
            _ => None,
        })
        .collect();
    assert_eq!(sent, [ExtensionCommand::Click(7)]);
    fake.updates
        .send(Update::ExtensionPopup(tab, 1, "Example".into()))
        .unwrap();
    state.browser.poll();
    assert!(state.browser.extension_popup().is_some());
    assert!(fake.commands.try_iter().any(|command| matches!(
        command, Command::AdoptPopup { source, request: 1, .. } if source == tab
    )));
}
