// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use elaris_core::settings::TabLayout;
use elaris_session::spaces::ThemeMode;
use elaris_ui::{Env, Runtime};

fn view(state: &AppState, cx: &mut Cx<AppState>) -> El {
    let theme = theme::for_window(state, cx.system_dark());
    el().w_full()
        .h_full()
        .fill(theme.overlay_panel)
        .child(panel(
            state.customize.unwrap().mixer,
            &theme,
            theme::CUSTOMIZE_PADDING,
            |state: &mut AppState, change, tx| {
                tx.motion(theme::CUSTOMIZE_SPRING);
                state.apply_customize(change);
            },
        ))
}

fn runtime(reduced: bool) -> Runtime<AppState> {
    let mut state = AppState::new(None);
    state.open_customize();
    let mut ui = Runtime::new(
        state,
        view,
        (theme::CUSTOMIZE_WIDTH, theme::CUSTOMIZE_HEIGHT),
        Env::new(false, 2.0),
    );
    ui.set_system_reduced_motion(reduced);
    ui.frame(0.016);
    ui.frame(1.0);
    ui
}

fn click(ui: &mut Runtime<AppState>, key: &str) {
    let (x, y) = ui.find(key).unwrap_or_else(|| panic!("missing {key}"));
    ui.pointer_move(x, y);
    ui.pointer_down(x, y);
    ui.pointer_up(x, y);
    ui.frame(0.016);
}

fn open_mixer(ui: &mut Runtime<AppState>) {
    assert!(ui.find("customize-button").is_none());
    ui.update(|state, tx| {
        crate::shortcuts::dispatch(state, crate::shortcuts::Shortcut::CustomizeAppearance, tx);
    });
    ui.frame(0.016);
    ui.frame(0.016);
    assert!(ui.state.customize.is_some());
}

#[test]
fn mixer_opens_centred_beside_either_sidebar() {
    use elaris_core::settings::SidebarSide;
    for side in [SidebarSide::Left, SidebarSide::Right] {
        let mut state = AppState::new(Some("elaris://newtab"));
        state.set_tab_layout(TabLayout::Vertical);
        state.set_sidebar_side(side);
        let mut ui = Runtime::new(state, crate::ui::view, (1100., 720.), Env::default());
        ui.set_system_reduced_motion(true);
        ui.frame(0.016);
        ui.frame(0.016);
        open_mixer(&mut ui);
        for (width, height) in [(1100., 720.), (1280., 900.)] {
            ui.set_viewport((width, height), 1.0);
            ui.frame(0.016);
            ui.frame(0.016);
            #[cfg(elaris_ui = "macos")]
            let ([x, y, w, h], gap) = (ui.presented("customize-anchor").unwrap().0, 0.);
            #[cfg(not(elaris_ui = "macos"))]
            let ([x, y, w, h], gap) = (
                ui.presented("customize-menu").unwrap().0,
                1. + theme::CUSTOMIZE_ANCHOR_GAP,
            );
            assert_eq!(y + h / 2., height / 2.);
            if side == SidebarSide::Left {
                assert_eq!(super::side(&ui.state), Side::Right);
                assert_eq!(x, ui.state.sidebar.width + gap);
            } else {
                assert_eq!(super::side(&ui.state), Side::Left);
                assert_eq!(x + w, width - ui.state.sidebar.width - gap);
            }
        }
    }
}

#[test]
fn customize_appearance_opens_without_a_toolbar_button_in_both_layouts() {
    for layout in [TabLayout::Vertical, TabLayout::Horizontal] {
        let mut state = AppState::new(Some("elaris://newtab"));
        state.set_tab_layout(layout);
        let mut ui = Runtime::new(state, crate::ui::view, (1100., 720.), Env::default());
        ui.set_system_reduced_motion(true);
        ui.frame(0.016);
        ui.frame(0.016);
        open_mixer(&mut ui);
        if layout == TabLayout::Horizontal {
            let bar = crate::ui::horizontal_tabs::chrome_height(&ui.state);
            assert_eq!(side(&ui.state), Side::Bottom);
            #[cfg(elaris_ui = "macos")]
            assert_eq!(
                ui.presented("customize-anchor").unwrap().0,
                [0., 0., 1100., bar]
            );
            #[cfg(not(elaris_ui = "macos"))]
            {
                let [x, y, w, _] = ui.presented("customize-menu").unwrap().0;
                assert_eq!(x + w / 2., 550.);
                assert_eq!(y, bar + theme::CUSTOMIZE_ANCHOR_GAP);
            }
        }
        #[cfg(not(elaris_ui = "macos"))]
        {
            let [x, y, w, h] = ui.presented("customize-menu").unwrap().0;
            assert!(x + w <= 1100. && y + h <= 720.);
            click(&mut ui, "customize-shuffle");
            assert!(ui.state.space_theme().is_some());
            ui.key(elaris_ui::KeyEvent {
                key: elaris_ui::Key::Escape,
                mods: Default::default(),
            });
            ui.frame(0.016);
            assert!(ui.state.customize.is_none());
            assert_eq!(ui.state.space_theme(), None);
            open_mixer(&mut ui);
            click(&mut ui, "customize-shuffle");
            let roll = ui.state.space_theme().unwrap();
            ui.pointer_move(520., 660.);
            ui.pointer_down(520., 660.);
            ui.pointer_up(520., 660.);
            ui.frame(0.016);
            assert!(ui.state.customize.is_none());
            assert_eq!(ui.state.space_theme(), Some(roll));
        }
    }
}

#[test]
fn right_sidebar_and_compact_tabs_keep_the_mixer_reachable() {
    for layout in [TabLayout::Vertical, TabLayout::Horizontal] {
        let mut state = AppState::new(Some("elaris://newtab"));
        state.set_tab_layout(layout);
        if layout == TabLayout::Vertical {
            state.set_sidebar_side(elaris_core::settings::SidebarSide::Right);
        } else {
            state.set_compact_tabs(true);
        }
        let mut ui = Runtime::new(
            state,
            crate::ui::view,
            theme::WINDOW_MIN_SIZE,
            Env::default(),
        );
        ui.set_system_reduced_motion(true);
        for _ in 0..3 {
            ui.frame(0.016);
        }
        open_mixer(&mut ui);
        #[cfg(not(elaris_ui = "macos"))]
        {
            let [x, y, w, h] = ui.presented("customize-menu").unwrap().0;
            assert!(
                x >= 0.0 && x + w <= theme::WINDOW_MIN_SIZE.0 && y + h <= theme::WINDOW_MIN_SIZE.1
            );
            ui.wheel(x + w / 2., y + h / 2., -1000.);
            ui.frame(0.016);
            ui.frame(1.0);
            click(&mut ui, "customize-intensity");
            assert_eq!(ui.state.space_theme().unwrap().intensity, 50);
        }
    }
}

#[test]
fn colour_count_modes_dice_and_cancel() {
    let mut ui = runtime(true);
    click(&mut ui, "customize-preset-0");
    assert_eq!(ui.state.space_theme().unwrap().count, 1);
    click(&mut ui, "customize-plus");
    let pair = ui.state.space_theme().unwrap();
    assert_eq!(pair.count, 2);
    click(&mut ui, "customize-plus");
    assert_eq!(ui.state.space_theme().unwrap().colors[2], pair.colors[1]);
    click(&mut ui, "customize-minus");
    assert_eq!(
        ui.state.space_theme().unwrap().colors[..2],
        pair.colors[..2]
    );
    click(&mut ui, "customize-Dark");
    assert!(theme::for_window(&ui.state, false).dark);
    click(&mut ui, "customize-Light");
    assert!(!theme::for_window(&ui.state, true).dark);
    click(&mut ui, "customize-System");
    click(&mut ui, "customize-shuffle");
    let roll = ui.state.space_theme().unwrap();
    assert_eq!(roll.mode, ThemeMode::Auto);
    assert_ne!(roll.colors[0], pair.colors[0]);
    ui.state.apply_customize(Change::Close);
    ui.state.open_customize();
    ui.state.apply_customize(Change::Reset);
    assert_eq!(ui.state.space_theme(), None);
    ui.state.apply_customize(Change::Cancel);
    assert_eq!(ui.state.space_theme(), Some(roll));
}

#[test]
fn dragging_across_the_field_keeps_the_original_stop_and_wave_and_noise_are_independent() {
    let mut ui = runtime(true);
    let (x, y) = ui.find("customize-color-0").unwrap();
    let (cx, cy) = ui.find("customize-field").unwrap();
    ui.pointer_move(x, y);
    ui.pointer_down(x, y);
    ui.frame(0.016);
    assert_eq!(ui.state.customize.unwrap().mixer.dragging, Some(0));
    ui.pointer_move(cx + 80., cy - 55.);
    ui.frame(0.016);
    ui.pointer_move(cx + 130., cy);
    ui.pointer_up(cx + 130., cy);
    ui.frame(0.016);
    let mix = ui.state.space_theme().unwrap();
    assert_eq!(ui.state.customize.unwrap().mixer.dragging, None);
    assert_eq!(mix.colors[0].hue, 64);
    assert_eq!(mix.colors[0].saturation, 100);
    assert_eq!(mix.colors[1..], SpaceTheme::default().colors[1..]);
    click(&mut ui, "customize-intensity");
    assert_eq!(
        ui.state.space_theme(),
        Some(SpaceTheme {
            intensity: 50,
            ..mix
        })
    );
    let (x, y) = ui.find("customize-noise").unwrap();
    ui.pointer_move(x + 18., y);
    ui.pointer_down(x + 18., y);
    ui.pointer_up(x + 18., y);
    ui.frame(0.016);
    assert_eq!(
        ui.state.space_theme(),
        Some(SpaceTheme {
            intensity: 50,
            noise: 83,
            ..mix
        })
    );
}

#[test]
fn turning_only_the_dial_preserves_the_profile_background() {
    let mut ui = runtime(true);
    let original = theme::for_window(&ui.state, false).digest();
    let (x, y) = ui.find("customize-noise").unwrap();
    ui.pointer_move(x, y - 18.);
    ui.pointer_down(x, y - 18.);
    ui.pointer_up(x, y - 18.);
    ui.frame(0.016);
    assert_eq!(ui.state.space_theme().unwrap().noise, 50);
    assert_eq!(theme::for_window(&ui.state, false).digest(), original);
    click(&mut ui, "customize-preset-3");
    assert_ne!(theme::for_window(&ui.state, false).digest(), original);
    assert_eq!(ui.state.space_theme().unwrap().noise, 50);
}

#[test]
fn presets_spring_unless_motion_is_reduced() {
    for reduced in [false, true] {
        let mut ui = runtime(reduced);
        let x = |ui: &Runtime<AppState>| ui.presented("customize-color-0").unwrap().0[0];
        let from = x(&ui);
        click(&mut ui, "customize-preset-2");
        ui.frame(0.032);
        let during = x(&ui);
        ui.frame(1.0);
        let to = x(&ui);
        assert!(to - from > 100.);
        assert_eq!(during == to, reduced);
    }
}

#[test]
fn keyboard_adjusts_colour_and_each_slider_independently() {
    use elaris_ui::{Key, KeyEvent};
    let mut ui = runtime(true);
    let mut adjust = |control: &str, key| {
        ui.update(|_, tx| tx.focus(control, true));
        ui.frame(0.016);
        ui.key(KeyEvent {
            key,
            mods: Default::default(),
        });
        ui.frame(0.016);
    };
    adjust("customize-color-0", Key::Right);
    adjust("customize-color-0", Key::Down);
    adjust("customize-noise", Key::Right);
    adjust("customize-intensity", Key::Left);
    let mut expected = SpaceTheme::default();
    expected.colors[0].hue += 1;
    expected.colors[0].saturation -= 1;
    expected.noise += 1;
    expected.intensity -= 1;
    assert_eq!(ui.state.space_theme(), Some(expected));
}
