// SPDX-License-Identifier: GPL-3.0-only

use super::*;

#[test]
fn a_floating_sidebar_reveals_and_runs_its_address_buttons() {
    // A hidden toolbar floats the address with the sidebar; a kept one holds it in the toolbar.
    for kept_toolbar in [false, true] {
        for side in [SidebarSide::Left, SidebarSide::Right] {
            for button in ["bookmark-star", "copy-link", "site-controls"] {
                let mut state = AppState::new(Some("https://one.example/"));
                state.settings.sidebar_side = side;
                state.settings.collapsed_toolbar = kept_toolbar;
                state.settings.reduce_motion = true;
                state.sidebar.collapsed = true;
                assert_eq!(state.toolbar_address_bar(), kept_toolbar);
                assert_eq!(state.toolbar_hidden(), !kept_toolbar);
                let mut runtime = peeking_runtime(state);
                let case = format!("{button} kept_toolbar={kept_toolbar} {side:?}");
                assert!(element_rect(&runtime, "sidebar-peek").is_some(), "{case}");
                for key in ["bookmark-star", "copy-link", "site-controls"] {
                    assert!(element_rect(&runtime, key).is_some(), "{key}: {case}");
                }

                press_center(&mut runtime, button);
                let state = &runtime.state;
                match button {
                    "bookmark-star" => assert!(state.bookmarks.editor.is_some(), "{case}"),
                    "copy-link" => assert_eq!(
                        state
                            .toasts
                            .shown
                            .last()
                            .map(|shown| shown.toast.message.as_str()),
                        Some("Copied address"),
                        "{case}"
                    ),
                    _ => assert!(state.site_permissions_open, "{case}"),
                }
                assert!(element_rect(&runtime, button).is_some(), "{case}");
            }
        }
    }
}

#[test]
fn a_floating_sidebar_hides_its_address_buttons_once_the_pointer_leaves() {
    let mut state = AppState::new(Some("https://one.example/"));
    state.settings.collapsed_toolbar = false;
    state.settings.reduce_motion = true;
    state.sidebar.collapsed = true;
    let mut runtime = peeking_runtime(state);
    assert!(element_rect(&runtime, "copy-link").is_some());

    // Still floating during its keep delay, but no longer under the pointer.
    runtime.pointer_move(800.0, 320.0);
    runtime.frame(0.05);
    assert!(element_rect(&runtime, "sidebar-peek").is_some());
    assert!(element_rect(&runtime, "copy-link").is_none());
}

#[test]
fn a_bookmark_editor_keeps_its_floating_sidebar_anchor_past_the_hide_delay() {
    let mut state = AppState::new(Some("https://one.example/"));
    state.settings.collapsed_toolbar = false;
    state.settings.reduce_motion = true;
    state.sidebar.collapsed = true;
    let mut runtime = peeking_runtime(state);
    press_center(&mut runtime, "bookmark-star");
    assert!(runtime.state.bookmarks.editor.is_some());
    runtime.pointer_move(800.0, 320.0);
    settle_peek(&mut runtime, 0.05);
    settle_peek(&mut runtime, 1.0);
    assert!(element_rect(&runtime, "sidebar-peek").is_some());
    assert!(element_rect(&runtime, "bookmark-star").is_some());
}

#[test]
fn site_controls_keep_a_floating_sidebars_buttons_for_their_popover() {
    let mut state = AppState::new(Some("https://one.example/"));
    state.settings.collapsed_toolbar = false;
    state.settings.reduce_motion = true;
    state.sidebar.collapsed = true;
    let mut runtime = peeking_runtime(state);
    press_center(&mut runtime, "site-controls");
    assert!(runtime.state.site_permissions_open);

    runtime.pointer_move(800.0, 320.0);
    settle_peek(&mut runtime, 1.0);
    assert!(element_rect(&runtime, "sidebar-peek").is_some());
    assert!(element_rect(&runtime, "site-controls").is_some());
}

#[test]
fn zoom_hud_in_a_collapsed_sidebar_window_does_not_hold_the_sidebar_open() {
    let mut state = AppState::new(Some("https://example.org"));
    state.sidebar.collapsed = true;
    state.settings.collapsed_toolbar = false;
    let id = state.browser.active_tab().unwrap().id();
    state.zoom_menu = Some((id, crate::ui::ZoomAnchor::Hud));
    let mut runtime = peeking_runtime(state);
    assert!(element_rect(&runtime, "zoom-hud").is_some());
    runtime.pointer_move(800.0, 320.0);
    settle_peek(&mut runtime, 0.0);
    settle_peek(&mut runtime, 0.5);
    assert!(element_rect(&runtime, "sidebar-peek").is_none());
    assert!(element_rect(&runtime, "page-zoom-in").is_some());
}
