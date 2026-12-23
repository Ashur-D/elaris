// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use crate::engine::Update;

#[test]
fn sidebar_keeps_its_view_when_resized_and_across_tabs() {
    let (mut browser, fake) = ready();
    let source = browser.open_tab("https://example.com").unwrap();
    browser.poll();
    fake.updates
        .send(Update::ExtensionSidebarOpen(source, 9, "Fixture".into()))
        .unwrap();
    browser.poll();
    let id = browser.extension_sidebar.as_ref().unwrap().page.id();
    assert!(
        sent(&fake).iter().any(
            |c| matches!(c, Command::AdoptExtensionSidebar {request: 9, tab, ..} if *tab == id)
        )
    );
    assert!(browser.tab(id).is_none());
    browser.focus_extension_sidebar(true);
    assert_eq!(browser.input_page(), Some(id));
    browser.resize_extension_sidebar(360.0);
    browser.layout_extension_sidebar(id, [640.0, 40.0, 360.0, 540.0]);
    assert!(sent(&fake).contains(&view(id, resize(360, 540, 1.0))));
    let next = browser.open_tab("https://example.org").unwrap();
    browser.activate_tab(next);
    browser.close_tab(source);
    assert_eq!(browser.input_page(), Some(next));
    assert_eq!(browser.extension_sidebar.as_ref().unwrap().page.id(), id);
    fake.updates
        .send(Update::ExtensionSidebarVisibility(id, false))
        .unwrap();
    browser.poll();
    assert!(!browser.extension_sidebar.as_ref().unwrap().visible);
    fake.updates
        .send(Update::ExtensionSidebarClosed(id))
        .unwrap();
    browser.poll();
    assert!(browser.extension_sidebar.is_none());
    assert!(sent(&fake).contains(&Command::Close(id)));
}
