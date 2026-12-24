// SPDX-License-Identifier: GPL-3.0-only

use super::*;
#[test]
fn reduced_transparency_replaces_the_glass_window_without_changing_the_preference() {
    use elaris_core::appearance::GlassStyle;
    use elaris_ui::{Env, Runtime, WindowBackdrop};

    for style in GlassStyle::ALL {
        let mut state = AppState::new(Some("elaris://downloads"));
        state.settings.glass_enabled = true;
        state.settings.glass_style = style;
        state.settings.tint_opacity = 20;
        let mut ui = Runtime::new(state, crate::ui::view, (900.0, 700.0), Env::default());
        ui.set_window_backdrop_supported(WindowBackdrop::Blur, true);
        for reduced in [false, true, false] {
            ui.set_system_reduced_transparency(reduced);
            ui.frame(0.016);
            if !reduced {
                ui.frame(1.0);
            }
            let elements = ui.elements();
            let floor = elements
                .iter()
                .find(|e| e.key.as_deref() == Some("window-solid"))
                .unwrap();
            assert_eq!(floor.opacity, if reduced { 1.0 } else { 0.0 });
            if reduced {
                assert!(
                    ui.system_materials().is_empty(),
                    "{style:?}: {:?}",
                    ui.system_materials()
                );
                assert!(elements.iter().all(|e| e.backdrop_blur == 0.0));
            }
            assert!(ui.state.settings.glass_enabled);
            assert_eq!(ui.state.settings.glass_style, style);
        }
    }
}

#[test]
#[cfg(elaris_ui = "macos")]
fn glass_has_an_opaque_theme_backing_when_native_materials_are_unavailable() {
    use elaris_core::appearance::GlassStyle;
    use elaris_ui::{Env, Runtime};

    for dark in [false, true] {
        let mut state = AppState::new(Some("elaris://settings/appearance"));
        state.settings.glass_enabled = true;
        state.settings.glass_style = GlassStyle::Liquid;
        state.settings.tint_opacity = 20;
        let mut ui = Runtime::new(state, crate::ui::view, (960.0, 640.0), Env::new(dark, 1.0));
        ui.frame(0.0);
        ui.frame(1.0);
        let expected = crate::ui::theme::for_settings(&ui.state.settings, dark).window;
        assert!(expected.a < 1.0);
        let layers = ui.elements();
        let fill = |name: &str| {
            layers
                .iter()
                .find(|e| e.key.as_deref() == Some(name))
                .unwrap()
                .fill
        };
        assert_eq!(fill("window"), expected.alpha(1.0));
        assert_eq!(fill("window-frost"), expected.alpha(1.0));
        assert_eq!(fill("window-tint"), expected);
        assert!(ui.system_materials().len() >= 2);
    }
}

#[test]
fn toggling_glass_never_leaves_the_window_without_a_backing() {
    let mut state = AppState::new(Some("home.example"));
    state.settings.glass_enabled = true;
    let mut ui = elaris_ui::Runtime::new(
        state,
        crate::ui::view,
        (900.0, 700.0),
        elaris_ui::Env::new(true, 1.0),
    );
    // This exercises the glass transition on a compositor that supports blur.
    ui.set_window_backdrop_supported(elaris_ui::WindowBackdrop::Blur, true);
    let floor = |ui: &elaris_ui::Runtime<AppState>| {
        ui.elements()
            .into_iter()
            .find(|element| element.key.as_deref() == Some("window-solid"))
            .expect("the backing layer is always mounted")
            .opacity
    };
    for _ in 0..30 {
        ui.frame(0.016);
    }
    assert_eq!(
        floor(&ui),
        0.0,
        "glass shows the desktop through the window"
    );
    // Off: the material goes in this frame, so the backing must already be whole in it.
    ui.update(|state, tx| {
        state.set_glass_enabled(false);
        tx.animated();
    });
    ui.frame(0.016);
    assert!(floor(&ui) > 0.99, "{}", floor(&ui));
    // On: the backing leaves gradually, behind the arriving glass.
    ui.update(|state, tx| {
        state.set_glass_enabled(true);
        tx.animated();
    });
    ui.frame(0.016);
    let first = floor(&ui);
    assert!(first > 0.3 && first < 1.0, "{first}");
    for _ in 0..60 {
        ui.frame(0.016);
    }
    assert_eq!(floor(&ui), 0.0);
}
