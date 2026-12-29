// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use crate::engine::{Engine, FakeEngine, TabUpdate, Update};
use elaris_ui::{Env, Runtime};

const DARK: [u8; 3] = [33; 3];
const WHITE: [u8; 3] = [255; 3];
const URL: &str = "https://video.example/";

fn window() -> (Runtime<AppState>, FakeEngine, TabId) {
    let mut state = AppState::new(Some(URL));
    state.settings.webpage_themes = true;
    let id = state.browser.active_tab().unwrap().id();
    let (engine, fake) = Engine::fake();
    state.browser.connect(engine);
    let mut ui = Runtime::new(state, crate::ui::view, (960.0, 640.0), Env::new(false, 1.0));
    ui.poll = Some(crate::app::poll);
    send(&fake, id, TabUpdate::NavigationCommitted(URL.into()));
    send(&fake, id, TabUpdate::ThemeColor(Some(DARK)));
    ui.frame(0.016);
    ui.frame(2.0);
    assert!(ui.state.color_mix().unwrap().dark(false));
    (ui, fake, id)
}

fn send(fake: &FakeEngine, id: TabId, update: TabUpdate) {
    fake.updates.send(Update::Tab(id, update)).unwrap();
}

fn tint(ui: &Runtime<AppState>) -> elaris_ui::Color {
    let layer = ui
        .elements()
        .into_iter()
        .find(|element| element.key.as_deref() == Some("window-tint"))
        .unwrap();
    layer.fill.alpha(layer.fill.a * layer.opacity)
}

fn label(ui: &Runtime<AppState>) -> elaris_ui::Color {
    ui.elements()
        .into_iter()
        .find(|element| element.text.as_deref() == Some("New Tab"))
        .unwrap()
        .text_color
        .unwrap()
}

#[test]
fn reload_keeps_the_sidebar_dark_through_an_early_white_theme_and_late_paint() {
    let (mut ui, fake, id) = window();
    let dark = ui.state.color_mix();
    for event in [
        TabUpdate::Loading(true),
        TabUpdate::NavigationCommitted(URL.into()),
        TabUpdate::ThemeColor(None),
        TabUpdate::ThemeColor(Some(WHITE)),
        TabUpdate::BackgroundColor(Some(WHITE)),
        TabUpdate::Loading(false),
    ] {
        send(&fake, id, event);
        ui.frame(0.016);
        assert_eq!(ui.state.color_mix(), dark);
    }
    ui.frame(1.0);
    assert_eq!(ui.state.color_mix(), dark);
    send(&fake, id, TabUpdate::ThemeColor(Some(DARK)));
    send(&fake, id, TabUpdate::BackgroundColor(Some([15; 3])));
    ui.frame(0.016);
    ui.frame(2.0);
    assert_eq!(ui.state.color_mix(), dark);
}

#[test]
fn a_slow_navigation_can_finish_before_the_first_real_paint() {
    let (mut ui, fake, id) = window();
    let dark = ui.state.color_mix();
    send(&fake, id, TabUpdate::Loading(true));
    send(&fake, id, TabUpdate::NavigationCommitted(URL.into()));
    ui.frame(0.016);
    ui.frame(2.0);
    send(&fake, id, TabUpdate::ThemeColor(Some(WHITE)));
    send(&fake, id, TabUpdate::Loading(false));
    ui.frame(0.016);
    ui.frame(1.0);
    assert_eq!(ui.state.color_mix(), dark);
    send(&fake, id, TabUpdate::ThemeColor(Some(DARK)));
    ui.frame(0.016);
    ui.frame(2.0);
    assert_eq!(ui.state.color_mix(), dark);
}

#[test]
fn a_real_white_page_settles_even_without_more_paints() {
    let (mut ui, fake, id) = window();
    send(&fake, id, TabUpdate::Loading(true));
    send(&fake, id, TabUpdate::NavigationCommitted(URL.into()));
    send(&fake, id, TabUpdate::BackgroundColor(Some(WHITE)));
    send(&fake, id, TabUpdate::Loading(false));
    ui.frame(0.016);
    assert!(ui.state.color_mix().unwrap().dark(false));
    assert!(ui.wake_deadline().is_some_and(|due| due < 4.0));
    ui.frame(2.0);
    assert!(!ui.state.color_mix().unwrap().dark(true));
    settle(&mut ui);
    assert!(!ui.frame(0.016));
}

#[test]
fn slow_loads_do_not_flash_or_hold_the_old_colour_indefinitely() {
    let (mut ui, fake, id) = window();
    let dark = tint(&ui);
    send(&fake, id, TabUpdate::Loading(true));
    send(&fake, id, TabUpdate::NavigationCommitted(URL.into()));
    send(&fake, id, TabUpdate::BackgroundColor(Some([249, 250, 251])));
    ui.frame(0.016);
    ui.frame(2.0);
    assert_eq!(tint(&ui), dark);
    ui.frame(2.5);
    assert!(!ui.state.color_mix().unwrap().dark(true));
    send(&fake, id, TabUpdate::Loading(false));
    send(&fake, id, TabUpdate::BackgroundColor(None));
    ui.frame(0.2);
    assert_eq!(ui.state.color_mix(), None);
}

#[test]
fn switching_away_and_back_during_a_reload_keeps_each_tabs_own_tint() {
    let (mut ui, fake, id) = window();
    let dark = ui.state.color_mix();
    let other = ui.state.browser.open_tab("https://other.example/").unwrap();
    ui.state.browser.activate_tab(id);
    send(&fake, other, TabUpdate::ThemeColor(Some([240, 170, 20])));
    send(&fake, id, TabUpdate::NavigationCommitted(URL.into()));
    send(&fake, id, TabUpdate::ThemeColor(Some(WHITE)));
    ui.frame(0.016);
    ui.update(move |state, _| state.browser.activate_tab(other));
    ui.frame(0.25);
    assert!(!ui.state.color_mix().unwrap().dark(false));
    ui.update(move |state, _| state.browser.activate_tab(id));
    ui.frame(0.25);
    assert_eq!(ui.state.color_mix(), dark);
    send(&fake, id, TabUpdate::ThemeColor(Some(DARK)));
    ui.frame(2.0);
    assert_eq!(ui.state.color_mix(), dark);
}

#[test]
fn a_different_document_and_a_failed_load_do_not_inherit_the_old_colour() {
    let (mut ui, fake, id) = window();
    send(
        &fake,
        id,
        TabUpdate::NavigationCommitted("https://other.example/".into()),
    );
    ui.frame(0.016);
    assert_eq!(ui.state.color_mix(), None);
    send(&fake, id, TabUpdate::ThemeColor(Some(DARK)));
    ui.frame(0.2);
    assert!(ui.state.color_mix().is_some());
    send(&fake, id, TabUpdate::LoadError("Offline".into()));
    ui.frame(0.016);
    assert_eq!(ui.state.color_mix(), None);
}

#[test]
fn irrelevant_colours_do_not_rebuild_the_window() {
    let (mut ui, fake, id) = window();
    let other = ui.state.browser.open_tab("https://other.example/").unwrap();
    ui.state.browser.activate_tab(id);
    for _ in 0..90 {
        ui.frame(0.016);
    }
    let before = ui.stats.rebuilds;
    for n in 0..60 {
        send(&fake, id, TabUpdate::BackgroundColor(Some([n, 0, 255])));
        send(&fake, other, TabUpdate::ThemeColor(Some([0, n, 255])));
        ui.frame(0.016);
    }
    assert_eq!(ui.stats.rebuilds, before);
    send(&fake, id, TabUpdate::ThemeColor(None));
    ui.frame(0.016);
    ui.frame(0.25);
    let fallback = ui.state.color_mix().unwrap();
    assert!(fallback.colors[0].saturation > 90);
    ui.update(move |state, tx| {
        state.browser.activate_tab(other);
        tx.instant();
    });
    ui.frame(0.016);
    assert_ne!(ui.state.color_mix(), Some(fallback));
    ui.update(|state, tx| {
        state.set_webpage_themes(false);
        tx.instant();
    });
    ui.frame(0.016);
    ui.frame(1.0);
    let before = ui.stats.rebuilds;
    send(&fake, other, TabUpdate::ThemeColor(Some(DARK)));
    ui.frame(0.016);
    assert_eq!(ui.stats.rebuilds, before);
}

#[test]
fn equivalent_colours_skip_rebuilds_and_enabling_uses_the_latest_document_colour() {
    let (mut ui, fake, id) = window();
    settle(&mut ui);
    let before = ui.stats.rebuilds;
    for value in 10..65 {
        send(&fake, id, TabUpdate::ThemeColor(Some([value; 3])));
        ui.frame(0.016);
    }
    ui.frame(0.2);
    assert_eq!(ui.stats.rebuilds, before);
    ui.update(|state, _| state.set_webpage_themes(false));
    send(&fake, id, TabUpdate::ThemeColor(Some([0, 255, 0])));
    settle(&mut ui);
    assert_eq!(ui.state.color_mix(), None);
    ui.update(|state, _| state.set_webpage_themes(true));
    settle(&mut ui);
    assert_eq!(ui.state.color_mix().unwrap().colors[0].hue, 120);
}

#[test]
fn tint_glides_on_page_changes_and_instant_tab_switches_without_rebuilding_each_frame() {
    let (mut ui, fake, id) = window();
    let other = ui.state.browser.open_tab("https://other.example/").unwrap();
    ui.state.browser.activate_tab(id);
    send(&fake, other, TabUpdate::ThemeColor(Some([229, 206, 50])));
    let initial = tint(&ui);
    send(&fake, id, TabUpdate::ThemeColor(Some([60, 84, 209])));
    ui.frame(0.032);
    let target = crate::ui::theme::for_window(&ui.state, false).window;
    let middle = tint(&ui);
    assert!(initial.b < middle.b && middle.b < target.b);
    let rebuilds = ui.stats.rebuilds;
    for _ in 0..60 {
        ui.frame(0.016);
    }
    assert_eq!(tint(&ui), target);
    assert_eq!(ui.stats.rebuilds, rebuilds);

    ui.update(move |state, tx| {
        state.browser.activate_tab(other);
        tx.instant();
    });
    ui.frame(0.032);
    let yellow = crate::ui::theme::for_window(&ui.state, false).window;
    assert!(target.r < tint(&ui).r && tint(&ui).r < yellow.r);
    assert!(label(&ui).luminance() > tint(&ui).luminance());
    ui.frame(0.016);
    assert!(label(&ui).luminance() > tint(&ui).luminance());
    let before = ui.stats.rebuilds;
    for _ in 0..60 {
        ui.frame(0.016);
    }
    assert_eq!(ui.stats.rebuilds, before + 1);
    assert!(label(&ui).luminance() < tint(&ui).luminance());
    assert_eq!(tint(&ui), yellow);
    ui.set_system_reduced_motion(true);
    ui.update(move |state, _| state.browser.activate_tab(id));
    ui.frame(0.016);
    assert_eq!(tint(&ui), target);
}

#[test]
fn changing_tabs_mid_transition_keeps_the_presented_colour_and_cancels_the_ink_change() {
    let (mut ui, fake, id) = window();
    let dark = tint(&ui);
    let other = ui.state.browser.open_tab("https://other.example/").unwrap();
    send(&fake, other, TabUpdate::ThemeColor(Some(WHITE)));
    ui.update(move |state, tx| {
        state.browser.activate_tab(other);
        tx.instant();
    });
    ui.frame(0.032);
    let middle = tint(&ui);
    assert!(middle.r > dark.r);
    ui.update(move |state, tx| {
        state.browser.activate_tab(id);
        tx.instant();
    });
    ui.frame(0.016);
    assert!(tint(&ui).r > dark.r);
    for _ in 0..60 {
        ui.frame(0.016);
        assert!(label(&ui).luminance() > tint(&ui).luminance());
    }
    assert_eq!(tint(&ui), dark);
    ui.update(move |state, _| state.browser.activate_tab(other));
    ui.frame(0.032);
    ui.set_system_reduced_motion(true);
    ui.frame(0.016);
    assert_eq!(
        tint(&ui),
        crate::ui::theme::for_window(&ui.state, false).window
    );
    assert!(label(&ui).luminance() < tint(&ui).luminance());
}

#[test]
fn rapid_reversals_and_unthemed_tabs_keep_labels_distinct_from_the_sidebar() {
    let (mut ui, fake, dark) = window();
    let light = ui.state.browser.open_tab("https://light.example/").unwrap();
    let bare = ui.state.browser.open_tab("https://bare.example/").unwrap();
    send(&fake, light, TabUpdate::ThemeColor(Some(WHITE)));
    for (tab, frames) in [
        (light, 45),
        (dark, 4),
        (light, 2),
        (dark, 45),
        (bare, 45),
        (dark, 45),
    ] {
        ui.update(move |state, tx| {
            state.browser.activate_tab(tab);
            tx.instant();
        });
        for frame in 0..frames {
            ui.frame(1.0 / 60.0);
            let ink = label(&ui).luminance() + 0.05;
            let background = tint(&ui).luminance() + 0.05;
            let contrast = ink.max(background) / ink.min(background);
            assert!(contrast > 2.0, "{tab:?} frame {frame}: {contrast}");
        }
    }
}

#[test]
fn the_floating_sidebar_follows_the_same_transition() {
    let (mut ui, fake, id) = window();
    ui.update(|state, _| state.sidebar.collapsed = true);
    ui.set_system_reduced_transparency(true);
    settle(&mut ui);
    ui.pointer_move(2.0, 320.0);
    settle(&mut ui);
    let panel = |ui: &Runtime<AppState>| {
        ui.elements()
            .into_iter()
            .find(|e| e.key.as_deref() == Some("sidebar-peek"))
            .unwrap()
            .fill
    };
    let initial = panel(&ui);
    send(&fake, id, TabUpdate::ThemeColor(Some([60, 84, 209])));
    ui.frame(0.032);
    let middle = panel(&ui);
    assert_eq!(middle, tint(&ui));
    settle(&mut ui);
    assert!(initial.b < middle.b && middle.b < panel(&ui).b);
    assert_eq!(panel(&ui), tint(&ui));
}

#[test]
fn an_animated_page_coalesces_updates_and_lands_on_the_latest_colour() {
    let (mut ui, fake, id) = window();
    for _ in 0..60 {
        ui.frame(0.016);
    }
    let before = ui.stats.rebuilds;
    for n in 0..120 {
        send(&fake, id, TabUpdate::ThemeColor(Some([0, n, 255])));
        ui.frame(1.0 / 120.0);
    }
    ui.frame(0.2);
    assert!(ui.stats.rebuilds - before <= 12);
    assert_eq!(ui.state.color_mix().unwrap().colors[0].hue, 212);
}
