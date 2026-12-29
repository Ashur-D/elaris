use crate::{Cx, Env, NativeButton, Runtime, el};

#[cfg(target_os = "macos")]
#[test]
fn liquid_glass_capture_keeps_covered_controls_below_the_overlay() {
    let mut rt = Runtime::new((), |_, cx| {
        cx.glass_style(crate::GlassStyle::Liquid);
        let control = cx.native_view("switch", crate::NativeSwitch::new(true)).size(44.0, 20.0);
        cx.native_glass("panel", 12, el().size(160.0, 80.0).center().child(control)
            .child(el().absolute(0.0, 0.0).size(160.0, 80.0).fill(crate::Color::BLACK.alpha(0.3))))
    }, (200.0, 100.0), Env::new(false, 2.0));
    rt.frame(0.0);
    let core = rt.core_mut();
    let mut layout = super::NativeLayout::default();
    layout.update(core);
    let slot = &layout.slots[0];
    assert!(slot.covered);
    let ids = core.native_view_subtree("switch");
    core.paint.native_snapshots.insert(slot.node, crate::Pixels::from_rgba(1, 1, vec![255; 4]));
    core.repaint_hosted_native_views(ids);
    let capture = core.prepare_subtree_capture("panel").unwrap();
    let image = capture.instances.iter().position(|i| i.params[1] == crate::render::KIND_IMAGE).unwrap();
    assert_eq!(capture.instances[image].rect[2..], [88.0, 40.0]);
    assert!(capture.instances[image + 1..].iter().any(|i| i.params[1] == crate::render::KIND_RECT));
    assert!(!core.queue_native_value("switch", crate::NativeValue::Boolean(false)));
}

#[cfg(target_os = "macos")]
#[test]
fn covered_control_composites_native_pixels_below_the_overlay_without_accepting_input() {
    let mut rt = Runtime::new(false, |open, cx| {
        let fallback = el().size(90.0, 32.0).fill(crate::Color::WHITE);
        let button = cx.native_view("button", NativeButton::new("Run").fallback(fallback))
            .on_press(|_: &mut bool| {});
        el().w_full().h_full().instant_changes().child(button).children(open.then(|| {
            el().absolute(0.0, 0.0).w_full().h_full().fill(crate::Color::BLACK.alpha(0.25))
                .on_press(|open: &mut bool| *open = false)
        }))
    }, (120.0, 40.0), Env::default());
    rt.frame(0.0);
    let ids = rt.core().native_view_subtree("button");
    rt.core_mut().repaint_hosted_native_views(ids.clone());
    rt.update(|open, _| *open = true);
    rt.frame(0.0);
    let mut layout = super::NativeLayout::default();
    let core = rt.core_mut();
    layout.update(core);
    let slot = &layout.slots[0];
    assert!(slot.covered && slot.presentation.is_none());
    core.paint.native_snapshots.insert(slot.node, crate::Pixels::from_rgba(1, 1, vec![255; 4]));
    core.paint.native_snapshots_dirty = true;
    core.repaint_hosted_native_views(ids.clone());
    assert_eq!(core.instances.len(), 2);
    assert_eq!(core.instances[0].params[1], crate::render::KIND_IMAGE);
    assert_eq!(core.instances[1].params[1], crate::render::KIND_RECT);
    assert!(!core.queue_native_press("button"));
    rt.pointer_down(12.0, 12.0);
    rt.pointer_up(12.0, 12.0);
    rt.frame(0.0);
    assert!(!rt.state);
    let core = rt.core_mut();
    layout.update(core);
    assert!(layout.slots[0].presentation.is_some());
    core.paint.native_snapshots.clear();
    core.paint.native_snapshots_dirty = true;
    core.repaint_hosted_native_views(ids);
    assert!(core.instances.is_empty());
}

#[test]
fn disabled_native_views_block_nested_fallback_handlers() {
    let mut rt = Runtime::new(
        (false, 0usize),
        |s, cx| {
            let inner = el().size(60.0, 24.0).on_press(|s: &mut (bool, usize)| s.1 += 1);
            cx.native_view("button", NativeButton::new("Run").fallback(el().child(inner)).enabled(s.0))
        },
        (120.0, 40.0),
        Env::default(),
    );
    for enabled in [false, true, false] {
        rt.update(move |s, _| s.0 = enabled);
        rt.frame(0.0);
        let before = rt.state.1;
        rt.pointer_down(12.0, 12.0);
        rt.pointer_up(12.0, 12.0);
        rt.frame(0.0);
        assert_eq!(rt.state.1, before + usize::from(enabled));
    }
}

#[cfg(target_os = "macos")]
#[test]
fn appkit_exclusively_owns_input_until_the_fallback_is_visible_again() {
    let mut rt = Runtime::new(
        0usize,
        |_, cx| {
            let button = cx
                .native_view("button", NativeButton::new("Run"))
                .size(90.0, 32.0)
                .cursor(crate::Cursor::Pointer)
                .on_press(|s: &mut usize| *s += 1);
            el().child(button).on_press(|s: &mut usize| *s += 100)
        },
        (120.0, 40.0),
        Env::default(),
    );
    rt.frame(0.0);
    let ids = rt.core().native_view_subtree("button");
    rt.core_mut().repaint_hosted_native_views(ids);
    assert!(rt.core().tab_order().is_empty());
    assert!(rt.core().cursor_target(12.0, 12.0).is_none());
    rt.pointer_down(12.0, 12.0);
    rt.pointer_up(12.0, 12.0);
    rt.frame(0.0);
    assert_eq!(rt.state, 0);
    assert!(rt.core_mut().queue_native_press("button"));
    rt.frame(0.0);
    assert_eq!(rt.state, 1);
    rt.core_mut().repaint_hosted_native_views(Vec::new());
    assert_eq!(rt.core().tab_order().len(), 1);
    assert!(rt.core().cursor_target(12.0, 12.0).is_some());
    rt.pointer_down(12.0, 12.0);
    rt.pointer_up(12.0, 12.0);
    rt.frame(0.0);
    assert_eq!(rt.state, 2);
}

#[cfg(target_os = "macos")]
#[test]
fn hosted_controls_leave_scrolling_to_the_parent_and_menus_to_appkit() {
    type Events = Vec<&'static str>;
    let view = |_: &Events, cx: &mut Cx<Events>| {
        let fallback = el()
            .on_press(|s: &mut Events| s.push("press"))
            .on_secondary_press(|s: &mut Events, _, _| s.push("menu"))
            .on_wheel(|s: &mut Events, _, _| {
                s.push("wheel");
                true
            });
        let slot = cx.native_view("button", NativeButton::new("Run").fallback(fallback)).size(90.0, 32.0);
        el().child(slot).on_wheel(|s: &mut Events, _, _| {
            s.push("parent");
            true
        })
    };
    for (hosted, takeover) in [(false, false), (true, false), (false, true)] {
        let mut rt = Runtime::new(Events::new(), view, (120.0, 40.0), Env::default());
        rt.frame(0.0);
        let mount = |rt: &mut Runtime<Events>| {
            let ids = rt.core().native_view_subtree("button");
            rt.core_mut().repaint_hosted_native_views(ids);
        };
        if hosted {
            mount(&mut rt);
        }
        rt.pointer_down(12.0, 12.0);
        rt.pointer_up(12.0, 12.0);
        rt.secondary_down(12.0, 12.0);
        rt.secondary_up(12.0, 12.0);
        rt.wheel_event(crate::WheelEvent::new(0.0, -10.0).at(12.0, 12.0));
        if takeover {
            mount(&mut rt);
        }
        rt.frame(0.0);
        if hosted || takeover {
            assert_eq!(rt.state, ["parent"], "hosted={hosted}, takeover={takeover}");
        } else {
            assert_eq!(rt.state, ["press", "menu", "wheel"]);
        }
    }
}

#[cfg(target_os = "macos")]
#[test]
fn hover_tracks_the_row_but_not_its_hidden_fallback() {
    type State = (bool, bool);
    let view = |_: &State, cx: &mut Cx<State>| {
        let fallback = el()
            .child(el().key("detail").size(40.0, 24.0))
            .on_press(|_: &mut State| {})
            .on_hover_change(|s: &mut State, inside, _| s.0 = inside);
        let button = cx.native_view("button", NativeButton::new("Run").fallback(fallback)).size(90.0, 32.0);
        el().key("row").size(120.0, 40.0).child(button).on_hover_change(|s: &mut State, inside, _| s.1 = inside)
    };
    let mut rt = Runtime::new((false, false), view, (120.0, 40.0), Env::default());
    rt.frame(0.0);
    let ids = rt.core().native_view_subtree("button");
    rt.core_mut().repaint_hosted_native_views(ids.clone());
    rt.pointer_move(12.0, 12.0);
    rt.frame(0.0);
    rt.update(|_, tx| {
        assert!(tx.is_hovered("row"));
        assert!(!tx.is_hovered("detail"));
    });
    assert_eq!(rt.state, (false, true));
    rt.core_mut().repaint_hosted_native_views(Vec::new());
    rt.frame(0.0);
    rt.update(|_, tx| assert!(tx.is_hovered("detail")));
    assert_eq!(rt.state, (true, true));
    rt.pointer_down(12.0, 12.0);
    rt.core_mut().repaint_hosted_native_views(ids);
    rt.frame(0.0);
    assert_eq!(rt.state, (false, true));
    rt.pointer_up(12.0, 12.0);
    rt.pointer_move(106.0, 36.0);
    rt.frame(0.0);
    assert_eq!(rt.state, (false, true));
}

#[test]
#[cfg(target_os = "macos")]
fn a_moving_host_rechecks_the_window_before_delivering_an_action() {
    let view = |&x: &f32, cx: &mut Cx<f32>| {
        let button = cx
            .native_view("moving", NativeButton::new("Run"))
            .absolute(x, 10.0)
            .size(64.0, 24.0)
            .on_press(|x: &mut f32| *x = -100.0);
        el().w_full().h_full().instant_changes().child(button)
    };
    let mut rt = Runtime::new(10.0, view, (120.0, 60.0), Env::default());
    rt.frame(0.0);
    let ids = rt.core().native_view_subtree("moving");
    rt.core_mut().repaint_hosted_native_views(ids);
    assert!(rt.core_mut().queue_native_press("moving"));
    rt.frame(0.0);
    assert_eq!(rt.state, -100.0);
    assert!(!rt.core_mut().queue_native_press("moving"));
}

#[test]
#[cfg(target_os = "macos")]
fn a_queued_press_does_not_transfer_to_an_unhosted_fallback() {
    let view = |_: &usize, cx: &mut Cx<usize>| {
        cx.native_view("run", NativeButton::new("Run")).size(90.0, 32.0).on_press(|s: &mut usize| *s += 1)
    };
    let mut rt = Runtime::new(0, view, (120.0, 60.0), Env::default());
    rt.frame(0.0);
    let ids = rt.core().native_view_subtree("run");
    rt.core_mut().repaint_hosted_native_views(ids);
    assert!(rt.core_mut().queue_native_press("run"));
    rt.core_mut().repaint_hosted_native_views(Vec::new());
    rt.frame(0.0);
    assert_eq!(rt.state, 0);
}

#[test]
#[cfg(target_os = "macos")]
fn releasing_window_hosts_restores_the_fallback_on_the_next_frame() {
    let mut rt = Runtime::new(
        0usize,
        |_, cx| cx.native_view("save", NativeButton::new("Save")).size(90.0, 32.0).on_press(|s: &mut usize| *s += 1),
        (120.0, 60.0),
        Env::default(),
    );
    rt.frame(0.0);
    let ids = rt.core().native_view_subtree("save");
    rt.core_mut().repaint_hosted_native_views(ids);
    assert!(rt.core().tab_order().is_empty());
    assert!(rt.core_mut().queue_native_press("save"));
    rt.core_mut().clear_hosted_views();
    rt.frame(0.0);
    assert_eq!(rt.state, 0);
    assert_eq!(rt.core().tab_order().len(), 1);
    rt.pointer_down(12.0, 12.0);
    rt.pointer_up(12.0, 12.0);
    rt.frame(0.0);
    assert_eq!(rt.state, 1);
}

#[test]
#[cfg(all(target_os = "macos", feature = "native-swiftui"))]
fn a_passive_fallback_still_reserves_the_native_components_hit_area() {
    let view = |_: &usize, cx: &mut Cx<usize>| {
        let slot = cx
            .native_view("slot", crate::SwiftView::custom("Card", "", el()))
            .size(60.0, 30.0)
            .on_native_message(|s: &mut usize, _| *s += 1);
        el().w_full().h_full().child(slot).on_press(|s: &mut usize| *s += 10)
    };
    let mut rt = Runtime::new(0, view, (120.0, 60.0), Env::default());
    rt.frame(0.0);
    let ids = rt.core().native_view_subtree("slot");
    rt.core_mut().repaint_hosted_native_views(ids);
    rt.pointer_down(12.0, 12.0);
    rt.pointer_up(12.0, 12.0);
    assert!(rt.core_mut().queue_native_message("slot", String::new()));
    rt.frame(0.0);
    assert_eq!(rt.state, 1);
    rt.pointer_down(100.0, 12.0);
    rt.pointer_up(100.0, 12.0);
    rt.frame(0.0);
    assert_eq!(rt.state, 11);
}

#[cfg(all(target_os = "macos", feature = "native-swiftui"))]
#[test]
fn a_hosted_editor_releases_the_fallbacks_keyboard_and_ime() {
    use crate::{Key, KeyEvent, SwiftView, TextEdit, TextStyle, text_input};

    let view = |s: &TextEdit, cx: &mut Cx<TextEdit>| {
        let field = text_input(s, TextStyle::new(14.0, 400.0)).label("Name").on_edit(|s: &mut TextEdit| s);
        cx.native_view("field", SwiftView::text_field("Name", &s.text).fallback(field)).size(120.0, 30.0)
    };
    let mut rt = Runtime::new(TextEdit::new(""), view, (140.0, 40.0), Env::default());
    rt.frame(0.0);
    rt.update(|s, _| s.focused = true);
    rt.frame(0.0);
    assert!(rt.state.focused && rt.ime_area.is_some());
    let ids = rt.core().native_view_subtree("field");
    rt.core_mut().repaint_hosted_native_views(ids);
    let type_x = || KeyEvent { key: Key::Text("x".into()), mods: Default::default() };
    rt.key(type_x());
    rt.frame(0.0);
    assert_eq!(rt.state.text, "");
    assert!(!rt.state.focused && rt.ime_area.is_none());
    rt.update(|s, _| s.focused = true);
    rt.key(type_x());
    rt.frame(0.0);
    assert_eq!(rt.state.text, "");
    rt.core_mut().repaint_hosted_native_views(Vec::new());
    rt.update(|s, _| s.focused = true);
    rt.key(type_x());
    rt.frame(0.0);
    assert_eq!(rt.state.text, "x");
}

#[cfg(target_os = "macos")]
#[test]
fn a_hosted_fallback_cannot_claim_window_shortcuts() {
    use crate::{Key, KeyEvent};

    let view = |_: &usize, cx: &mut Cx<usize>| {
        let child = el()
            .size(80.0, 26.0)
            .default_button()
            .on_press(|s: &mut usize| *s += 1)
            .on_escape(|s: &mut usize, _| *s += 100)
            .on_key_up(|s: &mut usize, _, _| {
                *s += 1000;
                true
            })
            .key_layer(|s: &mut usize, key, _| {
                if key.key != Key::Function(1) {
                    return false;
                }
                *s += 10;
                true
            });
        cx.native_view("host", NativeButton::new("Run").fallback(el().label("Run").child(child))).size(90.0, 32.0)
    };
    let mut rt = Runtime::new(0usize, view, (120.0, 40.0), Env::default());
    rt.frame(0.0);
    for hosted in [true, false] {
        let ids = if hosted { rt.core().native_view_subtree("host") } else { Vec::new() };
        rt.core_mut().repaint_hosted_native_views(ids);
        for key in [Key::Enter, Key::Function(1), Key::Escape] {
            rt.key(KeyEvent { key, mods: Default::default() });
            rt.frame(0.0);
        }
        rt.key_up(KeyEvent { key: Key::Escape, mods: Default::default() });
        rt.frame(0.0);
        assert_eq!(rt.state, if hosted { 0 } else { 1111 });
    }
}

#[test]
fn the_window_clips_native_hosts_even_without_an_explicit_rune_clip() {
    let view = |zoom: &f32, cx: &mut Cx<f32>| {
        cx.zoom(*zoom);
        el().w_full().h_full().children([
            cx.native_view("inside", NativeButton::new("Run")).absolute(72.0, 44.0).size(24.0, 20.0),
            cx.native_view("outside", NativeButton::new("Run")).absolute(12.0, 80.0).size(24.0, 20.0),
            cx.native_view("left", NativeButton::new("Run")).absolute(-4.0, 4.0).size(24.0, 20.0),
        ])
    };
    for scale in [1.0, 1.25, 1.5, 2.0] {
        for zoom in [1.0, 1.25, 1.5] {
            let mut rt = Runtime::new(zoom, view, (120.0, 80.0), Env::new(false, scale));
            rt.frame(0.0);
            let rt = rt.core();
            assert_eq!(rt.native_view_visible("inside"), zoom <= 1.25, "scale {scale}, zoom {zoom}");
            assert!(!rt.native_view_visible("outside"));
            assert!(!rt.native_view_visible("left"));
        }
    }
}

#[test]
#[cfg(feature = "native-swiftui")]
fn swift_views_keep_their_visible_slice_at_scroll_edges() {
    let view = |&offset: &f32, cx: &mut Cx<f32>| {
        let button = cx
            .native_view("swift", crate::SwiftView::button("Next"))
            .absolute(-12.0, offset)
            .size(100.0, 32.0)
            .on_press(|s: &mut f32| *s = -40.0);
        el().w_full().h_full().child(el().absolute(10.0, 10.0).size(80.0, 40.0).clip_soft(0.0).child(button))
    };
    for scale in [1.0_f32, 1.25, 1.5, 2.0] {
        let edge = (10.0 * scale).round();
        let origin = edge / scale;
        let top_slice = (34.0 * scale - edge) / scale;
        let bottom_slice = ((50.0 * scale).round() - 29.0 * scale) / scale;
        for (offset, visible) in
            [(-8.0, [origin, origin, 80.0, top_slice]), (19.0, [origin, 29.0, 80.0, bottom_slice])]
        {
            let mut rt = Runtime::new(offset, view, (180.0, 120.0), Env::new(false, scale));
            rt.frame(0.0);
            assert_eq!(rt.core().native_view_presentation("swift"), Some((visible, 1.0)), "{offset} at {scale}x");
            assert!(rt.core_mut().queue_native_press("swift"));
            rt.frame(0.0);
            assert_eq!(rt.state, -40.0);
            rt.frame(1.0);
            assert!(!rt.core_mut().queue_native_press("swift"));
        }
    }
}

#[test]
fn native_controls_defer_to_rune_for_effects_the_host_cannot_reproduce() {
    let view = |mode: &u8, cx: &mut Cx<u8>| {
        let child = cx.native_view("control", NativeButton::new("Run")).size(40.0, 20.0);
        let box_ = el().size(120.0, 90.0);
        match mode {
            0 => box_.clip_rounded(32.0).center(),
            1 => box_.clip_rounded(32.0),
            2 => box_.clip_fade(12.0, 0.0, 0.0, 0.0),
            3 => box_.blur(3.0),
            4 => box_.brightness(0.5),
            5 => box_.rotate(0.1).center(),
            6 => box_.unpainted(true),
            7 => box_.cutout_circle([10.0, 10.0], 4.0, 8.0),
            _ => box_.clip_rounded(12.0).center().opacity(0.7),
        }
        .child(child)
    };
    for scale in [1.0, 1.25, 1.5, 2.0] {
        for mode in 0..=8 {
            let mut rt = Runtime::new(mode, view, (180.0, 120.0), Env::new(false, scale));
            rt.frame(0.0);
            assert_eq!(rt.core().native_view_visible("control"), matches!(mode, 0 | 8), "mode {mode}, scale {scale}");
        }
    }
}

#[cfg(target_os = "macos")]
#[test]
fn batch_matches_individual_visibility_across_bands_and_raised_layers() {
    let view = |offset: &f32, cx: &mut Cx<f32>| {
        let mut root = el().w_full().h_full();
        for i in 0..20 {
            let child = cx
                .native_view(format!("item-{i}"), NativeButton::new("Run"))
                .absolute(16.0, 2.0 + i as f32 * 29.0)
                .size(104.0, 26.0);
            root = root.child(child);
        }
        root.child(el().absolute(54.0, *offset).size(104.0, 98.0).fill(crate::Color::WHITE).raise())
    };
    let mut layout = super::NativeLayout::default();
    for offset in [16.0, 64.0, 117.5, 315.0, 400.0] {
        let mut rt = Runtime::new(offset, view, (250.0, 430.0), Env::new(false, 1.5));
        rt.frame(0.0);
        let rt = rt.core();
        layout.update(rt);
        assert_eq!(layout.slots.len(), 20);
        let mut visible = 0;
        for slot in &layout.slots {
            let key = &rt.native_views()[slot.declaration].key;
            assert_eq!(slot.presentation, rt.native_view_presentation(key), "{key}, cover at {offset}");
            visible += usize::from(slot.presentation.is_some());
        }
        assert!((9..=15).contains(&visible), "visible: {visible}");
    }
}
