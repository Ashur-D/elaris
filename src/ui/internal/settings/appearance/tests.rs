// SPDX-License-Identifier: GPL-3.0-only

use elaris_ui::{Env, Key, KeyEvent, Mods, Runtime};

use crate::app::AppState;

fn appearance(width: f32, dark: bool) -> Runtime<AppState> {
    let state = AppState::new_in(
        &crate::profiles::ProfileShared::detached(),
        Some("elaris://settings/appearance"),
    );
    let mut ui = Runtime::new(state, crate::ui::view, (width, 1200.0), Env::new(dark, 1.0));
    ui.set_system_reduced_motion(true);
    for _ in 0..5 {
        ui.frame(0.016);
    }
    ui
}

fn rect(ui: &Runtime<AppState>, key: &str) -> [f32; 4] {
    ui.elements()
        .into_iter()
        .find(|element| element.key.as_deref() == Some(key) && !element.exiting)
        .unwrap_or_else(|| panic!("missing {key}"))
        .rect
}

fn click(ui: &mut Runtime<AppState>, key: &str) {
    let [x, y, w, h] = rect(ui, key);
    let (x, y) = (x + w / 2.0, y + h / 2.0);
    ui.pointer_move(x, y);
    ui.pointer_down(x, y);
    ui.pointer_up(x, y);
    ui.frame(0.016);
    ui.frame(0.016);
}

fn press(ui: &mut Runtime<AppState>, key: Key) {
    ui.key(KeyEvent {
        key,
        mods: Mods::default(),
    });
    ui.frame(0.016);
}

#[test]
fn material_slider_endpoints_preserve_the_inverse_tint() {
    let mut ui = appearance(1280.0, false);
    ui.set_window_backdrop_supported(elaris_ui::WindowBackdrop::Blur, true);
    ui.update(|state, _| state.settings.glass_enabled = true);
    ui.frame(0.016);
    click(&mut ui, "transparency-slider");
    press(&mut ui, Key::End);
    assert_eq!(ui.state.settings.tint_opacity, 0);
    press(&mut ui, Key::Home);
    assert_eq!(ui.state.settings.tint_opacity, 100);
}

#[cfg(elaris_ui = "linux")]
#[test]
fn glass_controls_and_search_follow_compositor_support_without_losing_settings() {
    use super::super::{CATEGORIES, search::search};

    let mut ui = appearance(1280.0, false);
    ui.update(|state, _| {
        state.settings.glass_enabled = true;
        state.settings.tint_opacity = 35;
        state.settings.grain_enabled = true;
    });
    for supported in [false, true, false, true] {
        ui.set_window_backdrop_supported(elaris_ui::WindowBackdrop::Blur, supported);
        ui.frame(0.016);
        ui.frame(0.016);
        for (query, key) in [
            ("blur", "setting-glass"),
            ("transparency", "setting-glass-transparency"),
        ] {
            assert_eq!(ui.find(key).is_some(), supported, "{key}");
            let hits = search(query, &ui.state, CATEGORIES);
            assert_eq!(
                hits.iter().any(|hit| hit.target == key),
                supported,
                "{query}"
            );
        }
        assert!(ui.find("grain-slider").is_some());
        assert!(ui.state.settings.glass_enabled);
        assert_eq!(ui.state.settings.tint_opacity, 35);
    }
    ui.update(|state, _| state.settings.glass_enabled = false);
    ui.frame(0.016);
    assert!(ui.find("setting-glass").is_some());
    assert!(ui.find("transparency-slider").is_none());
}

#[test]
fn appearance_keeps_accent_and_glass_without_window_colours_or_themes() {
    for width in [720., 1280.] {
        let mut ui = appearance(width, false);
        ui.set_window_backdrop_supported(elaris_ui::WindowBackdrop::Blur, true);
        ui.frame(0.016);
        assert!(ui.find("setting-glass").is_some());
        assert!(ui.find("setting-accent-colour").is_some());
        if width > 1000. {
            click(&mut ui, "accent-colour-pink");
            assert_eq!(
                ui.state.settings.accent_color,
                elaris_core::appearance::AccentColor::Pink
            );
        }
        for key in [
            "setting-theme",
            "setting-theme-file",
            "setting-window-colour",
            "customize-square",
        ] {
            assert!(ui.find(key).is_none(), "{key}");
        }
    }
}
