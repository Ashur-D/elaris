// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use crate::engine::Update;

#[test]
fn replacing_a_focused_sidebar_hands_off_focus_and_keeps_its_updates() {
    let (mut browser, fake) = ready();
    browser.set_viewport_focus(true);
    let source = browser.open_tab("example.com").unwrap();
    browser.poll();
    browser.open_extension_sidebar(source, 1, "First".into());
    let old = browser.extension_sidebar.as_ref().unwrap().page.id();
    browser.focus_extension_sidebar(true);
    browser.poll();
    assert!(sent(&fake).contains(&view(old, ViewCommand::Focus(true))));
    browser.open_extension_sidebar(source, 2, "Next".into());
    let commands = sent(&fake);
    let release = commands
        .iter()
        .position(|c| *c == view(old, ViewCommand::Focus(false)));
    let focus = commands
        .iter()
        .position(|c| *c == view(source, ViewCommand::Focus(true)));
    assert!(matches!((release, focus), (Some(a), Some(b)) if a < b));
    fake.updates
        .send(Update::Tab(
            old,
            crate::engine::TabUpdate::Title("Hidden".into()),
        ))
        .unwrap();
    browser.poll();
    assert_eq!(browser.hidden_sidebars[0].page.title, "Hidden");
    assert!(sent(&fake).is_empty());
}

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

#[test]
fn focused_sidebar_opens_the_first_tab_with_only_the_prepared_navigation() {
    let (mut browser, fake) = ready();
    let source = browser.open_tab("example.com").unwrap();
    browser.open_extension_sidebar(source, 1, "Fixture".into());
    let sidebar = browser.shown_sidebar().unwrap().page.id();
    let space = browser
        .create_space("Work", None, None, browser.active_profile())
        .unwrap();
    browser.focus_space(space);
    browser.focus_extension_sidebar(true);
    assert!(browser.active_tab().is_none());
    assert_eq!(browser.input_page(), Some(sidebar));
    sent(&fake);

    let url = "https://target.example/";
    fake.updates
        .send(Update::NewTab(sidebar, url.into(), 2, false))
        .unwrap();
    browser.poll();
    let target = browser.active_tab().unwrap().id();
    browser.poll();
    let loads: Vec<_> = sent(&fake)
        .into_iter()
        .filter(|cmd| matches!(cmd, Command::View(id, ViewCommand::Load(_) | ViewCommand::LoadPrepared { .. }) if *id == target))
        .collect();
    let prepared = ViewCommand::LoadPrepared {
        source: sidebar,
        request: 2,
    };
    assert_eq!(loads, [view(target, prepared)]);
}

#[test]
fn sidebar_links_follow_the_active_space_and_tab_preference() {
    let (mut browser, fake) = ready();
    let source = browser.open_tab("example.com").unwrap();
    browser.open_extension_sidebar(source, 1, "Fixture".into());
    let sidebar = browser.shown_sidebar().unwrap().page.id();
    let space = browser
        .create_space("Work", None, None, browser.active_profile())
        .unwrap();
    browser.focus_space(space);
    let front = browser.open_tab("work.example").unwrap();
    let url = "https://target.example/";
    for (request, switch) in [(2, false), (3, true)] {
        browser.switch_to_link_tabs = switch;
        fake.updates
            .send(Update::NewTab(sidebar, url.into(), request, false))
            .unwrap();
        let polled = browser.poll();
        let link = browser.tabs().iter().rfind(|tab| tab.url == url).unwrap();
        assert_eq!(link.space(), space);
        assert_eq!(link.profile(), browser.page(sidebar).unwrap().profile());
        assert_eq!(
            browser.active_tab().unwrap().id(),
            if switch { link.id() } else { front }
        );
        assert_eq!(polled.background_tabs.contains(&link.id()), !switch);
        assert!(sent(&fake).contains(&view(
            link.id(),
            ViewCommand::LoadPrepared {
                source: sidebar,
                request
            }
        )));
    }

    browser.set_sidebar_visible(sidebar, false);
    fake.updates
        .send(Update::NewTab(sidebar, url.into(), 4, false))
        .unwrap();
    fake.updates
        .send(Update::MiniLink(sidebar, url.into(), 5))
        .unwrap();
    let count = browser.tabs().len();
    assert!(browser.poll().mini_links.is_empty());
    assert_eq!(browser.tabs().len(), count);
    let commands = sent(&fake);
    for request in [4, 5] {
        assert!(commands.contains(&view(sidebar, ViewCommand::DiscardPrepared(request))));
    }
}

#[test]
fn a_sidebar_link_opens_in_a_window_only_while_the_sidebar_shows() {
    let (mut browser, fake) = ready();
    let source = browser.open_tab("https://example.com").unwrap();
    browser.poll();
    browser.open_extension_sidebar(source, 1, "Fixture".into());
    let id = browser.extension_sidebar.as_ref().unwrap().page.id();
    let mut click = |url: &str| {
        fake.updates
            .send(Update::WindowLink(id, url.into(), 3))
            .unwrap();
        browser.poll().window_links
    };
    let url = "https://target.example/";
    assert_eq!(click(url), [(id, url.to_owned(), 3)]);
    assert!(click("javascript:void(0)").is_empty());
    fake.updates
        .send(Update::ExtensionSidebarVisibility(id, false))
        .unwrap();
    assert!(click(url).is_empty());
}

/// Peek covers a tab, so a sidebar's links open as if no click previewed them.
#[test]
fn a_preview_click_in_a_sidebar_still_opens_the_link() {
    use elaris::engine_api::{LinkClick, MouseKind};
    use elaris_core::settings::PeekClick;
    use elaris_ui::{Mods, PointerButton};

    let (mut browser, fake) = ready();
    let source = browser.open_tab("https://example.com").unwrap();
    browser.poll();
    browser.open_extension_sidebar(source, 1, "Fixture".into());
    let id = browser.extension_sidebar.as_ref().unwrap().page.id();
    let shift = Mods {
        shift: true,
        ..Mods::default()
    };
    let alt = Mods {
        alt: true,
        ..Mods::default()
    };
    for choice in [PeekClick::Shift, PeekClick::Alt, PeekClick::Off] {
        browser.peek_click = choice;
        for (mods, expected) in [(shift, LinkClick::Window), (alt, LinkClick::Engine)] {
            sent(&fake);
            for kind in [MouseKind::Down, MouseKind::Up] {
                browser.drag_page(id, kind, [5.0, 5.0], PointerButton::Primary, mods, 1);
            }
            let release = sent(&fake)
                .into_iter()
                .rev()
                .find_map(|command| match command {
                    Command::View(tab, ViewCommand::Mouse(event)) if tab == id => Some(event),
                    _ => None,
                });
            assert_eq!(release.unwrap().link_click, expected, "{choice:?} {mods:?}");
        }
    }
}

#[test]
fn replaced_sidebar_discards_pending_links_until_its_view_closes() {
    let (mut browser, fake) = ready();
    let source = browser.open_tab("example.com").unwrap();
    browser.open_extension_sidebar(source, 1, "First".into());
    let old = browser.shown_sidebar().unwrap().page.id();
    browser.open_extension_sidebar(source, 2, "Next".into());
    browser.poll();
    sent(&fake);

    let url = "https://target.example/";
    for update in [
        Update::WindowLink(old, url.into(), 3),
        Update::NewTab(old, url.into(), 4, true),
        Update::MiniLink(old, url.into(), 5),
        Update::Peek(old, url.into(), 6),
    ] {
        fake.updates.send(update).unwrap();
    }
    let polled = browser.poll();
    assert!(polled.window_links.is_empty() && polled.mini_links.is_empty());
    assert!(browser.peek.is_none());
    assert_eq!(browser.tabs().len(), 1);
    let commands = sent(&fake);
    for request in 3..=6 {
        assert!(commands.contains(&view(old, ViewCommand::DiscardPrepared(request))));
    }

    fake.updates
        .send(Update::ExtensionSidebarClosed(old))
        .unwrap();
    browser.poll();
    assert!(sent(&fake).contains(&Command::Close(old)));
    assert!(browser.hidden_sidebars.is_empty());
}
