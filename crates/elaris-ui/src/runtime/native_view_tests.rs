use crate::{Cx, El, NativeButton, Runtime, el, text};
#[cfg(feature = "native-swiftui")]
use crate::SwiftButton;

#[derive(Default)]
struct State {
    mounted: bool,
    presses: u32,
    disabled: bool,
}

fn view(state: &State, cx: &mut Cx<State>) -> El {
    let native = state.mounted.then(|| {
        let mut button = cx.native_view(
            "native",
            NativeButton::new(if state.presses == 0 { "Increment" } else { "Again" })
                .fallback(text("Increment")),
        ).on_press(|state: &mut State| state.presses += 1);
        button = button.disabled(state.disabled);
        button
    });
    crate::row().w_full().h_full().child(el().grow(1.0)).children(native)
}

#[test]
fn native_view_keeps_keyed_node_and_dispatches_press_to_runtime_state() {
    let mut rt = Runtime::new(State { mounted: true, presses: 0, disabled: false }, view, (240.0, 120.0), crate::Env::default());
    rt.frame(0.0);
    let first = rt.tree.nodes.iter().find(|node| node.key.as_deref() == Some("native")).unwrap().id;
    let rect = rt.core().native_view_rect("native").unwrap();
    assert!(rect[2] > 0.0 && rect[3] > 0.0, "intrinsic fallback content gives the control a layout size");

    assert!(rt.core_mut().queue_native_press("native"));
    rt.frame(0.01);
    assert_eq!(rt.state.presses, 1);
    assert_eq!(rt.core().native_views()[0].label, "Again", "native properties follow the state rebuild");
    let after = rt.tree.nodes.iter().find(|node| node.key.as_deref() == Some("native")).unwrap().id;
    assert_eq!(first, after, "a state rerender reuses the keyed element identity");
}

#[test]
fn removing_native_view_releases_its_declaration_and_callback_target() {
    let mut rt = Runtime::new(State { mounted: true, presses: 0, disabled: false }, view, (240.0, 120.0), crate::Env::default());
    rt.frame(0.0);
    rt.update(|state, _| state.mounted = false);
    rt.frame(0.01);

    assert!(rt.core().native_views().is_empty());
    assert!(rt.core().native_view_node("native").is_none());
    assert!(!rt.core_mut().queue_native_press("native"), "a removed native key cannot dispatch stale actions");
}

#[test]
fn native_view_lifecycle_returns_to_baseline_after_one_thousand_cycles() {
    let mut rt = Runtime::new(State::default(), view, (240.0, 120.0), crate::Env::default());

    for iteration in 0..1_000 {
        rt.update(|state, _| state.mounted = true);
        rt.frame(iteration as f64 * 0.02);
        assert_eq!(rt.core().native_views().len(), 1);
        assert!(rt.core_mut().queue_native_press("native"));

        rt.update(|state, _| state.mounted = false);
        rt.frame(iteration as f64 * 0.02 + 0.01);
        assert!(rt.core().native_views().is_empty());
        assert!(rt.core().native_view_node("native").is_none());
        assert!(!rt.core_mut().queue_native_press("native"));
    }
}

#[test]
fn native_view_geometry_tracks_responsive_layout_commits() {
    let mut rt = Runtime::new(State { mounted: true, presses: 0, disabled: false }, view, (240.0, 120.0), crate::Env::default());
    rt.frame(0.0);
    let initial = rt.core().native_view_rect("native").unwrap();
    rt.set_viewport((360.0, 180.0), 2.0);
    rt.frame(0.01);
    let resized = rt.core().native_view_rect("native").unwrap();

    assert!(initial[2] > 0.0 && initial[3] > 0.0);
    assert!(resized[2] > 0.0 && resized[3] > 0.0);
    assert_ne!(initial, resized, "committed position follows the resized Elaris layout");
}

#[test]
fn native_view_fallback_remains_accessible_when_no_native_host_is_available() {
    let mut rt = Runtime::new(State { mounted: true, presses: 0, disabled: false }, view, (240.0, 120.0), crate::Env::default());
    rt.frame(0.0);

    assert!(rt.accessibility_tree().nodes.iter().any(|(_, node)| node.author_id() == Some("native")));
}

#[test]
fn generated_native_button_fallback_has_button_semantics() {
    let view = |_: &(), cx: &mut Cx<()>| {
        cx.native_view("fallback-button", NativeButton::new("Fallback"))
            .on_press(|_: &mut ()| {})
    };
    let mut rt = Runtime::new((), view, (180.0, 48.0), crate::Env::default());
    rt.frame(0.0);
    let node = rt.accessibility_tree().nodes.into_iter()
        .find(|(_, node)| node.author_id() == Some("fallback-button"))
        .map(|(_, node)| node)
        .expect("fallback button remains in the accessibility tree");
    assert_eq!(node.role(), crate::accesskit::Role::Button);
}

#[cfg(target_os = "macos")]
#[test]
fn native_fallback_leaves_accessibility_tree_when_native_host_is_ready() {
    let mut rt = Runtime::new(State { mounted: true, presses: 0, disabled: false }, view, (240.0, 120.0), crate::Env::default());
    rt.frame(0.0);
    let hosted = rt.core().native_view_subtree("native");
    rt.core_mut().repaint_hosted_native_views(hosted);
    assert!(rt.accessibility_tree().nodes.iter().all(|(_, node)| node.author_id() != Some("native")));
}

#[test]
fn disabled_native_button_cannot_queue_a_press() {
    let mut rt = Runtime::new(State { mounted: true, presses: 0, disabled: true }, view, (240.0, 120.0), crate::Env::default());
    rt.frame(0.0);
    assert!(!rt.core_mut().queue_native_press("native"));
    rt.frame(0.01);
    assert_eq!(rt.state.presses, 0);
    assert!(!rt.core().native_view_enabled("native"));
}

#[test]
fn native_button_width_and_height_overrides_set_layout_geometry() {
    let view = |_: &State, cx: &mut Cx<State>| {
        crate::row().w_full().h_full()
            .child(cx.native_view("native", NativeButton::new("Sized").width(170.0).height(44.0)))
            .child(crate::el().grow(1.0))
    };
    let mut rt = Runtime::new(State::default(), view, (240.0, 120.0), crate::Env::default());
    rt.frame(0.0);
    let rect = rt.core().native_view_rect("native").unwrap();
    assert_eq!(rect[2..], [170.0, 44.0]);
}

#[test]
fn native_button_declares_symbol_style_tooltip_accessibility_and_selected_state() {
    let view = |_: &State, cx: &mut Cx<State>| {
        cx.native_view("reload", NativeButton::symbol("arrow.clockwise")
            .style(crate::NativeStyle::Glass)
            .tooltip("Reload")
            .accessibility_label("Reload page")
            .selected(true)
            .control_size(crate::NativeControlSize::Small))
    };
    let mut rt = Runtime::new(State::default(), view, (240.0, 100.0), crate::Env::default());
    rt.frame(0.0);
    let declaration = &rt.core().native_views()[0];
    assert_eq!(declaration.symbol.as_deref(), Some("arrow.clockwise"));
    assert_eq!(declaration.tooltip.as_deref(), Some("Reload"));
    assert_eq!(declaration.accessibility_label.as_deref(), Some("Reload page"));
    assert_eq!(declaration.style, crate::NativeStyle::Glass);
    assert_eq!(declaration.size, crate::NativeControlSize::Small);
    assert!(declaration.selected);
}

#[derive(Default)]
struct ValueState { switch: bool, slider: f64, selected: usize, disabled: bool, mounted: bool, events: u32 }

fn value_view(state: &ValueState, cx: &mut Cx<ValueState>) -> El {
    if !state.mounted { return crate::row(); }
    crate::row().children([
        cx.native_view("value-switch", crate::NativeSwitch::new(state.switch).enabled(!state.disabled)).disabled(state.disabled)
            .on_native_value_change(|s: &mut ValueState, value| { if let crate::NativeValue::Boolean(v) = value { s.switch = v; } s.events += 1; }),
        cx.native_view("value-slider", crate::NativeSlider::new(state.slider).range(0.0..=10.0)).disabled(state.disabled)
            .on_native_value_change(|s: &mut ValueState, value| { if let crate::NativeValue::Number(v) = value { s.slider = v; } s.events += 1; }),
        cx.native_view("value-segments", crate::NativeSegmentedControl::new(["One", "Two", "Three"], state.selected)).disabled(state.disabled)
            .on_native_value_change(|s: &mut ValueState, value| { if let crate::NativeValue::Selection(v) = value { s.selected = v; } s.events += 1; }),
    ])
}

#[test]
fn native_boolean_numeric_and_segment_events_update_shared_rust_state() {
    let mut rt = Runtime::new(ValueState { mounted: true, ..ValueState::default() }, value_view, (360.0, 80.0), crate::Env::default());
    rt.frame(0.0);
    assert!(rt.core_mut().queue_native_value("value-switch", crate::NativeValue::Boolean(true)));
    assert!(rt.core_mut().queue_native_value("value-slider", crate::NativeValue::Number(4.5)));
    assert!(rt.core_mut().queue_native_value("value-segments", crate::NativeValue::Selection(2)));
    rt.frame(0.02);
    assert!(rt.state.switch);
    assert_eq!(rt.state.slider, 4.5);
    assert_eq!(rt.state.selected, 2);
    assert_eq!(rt.state.events, 3);
}

#[test]
fn switch_accent_updates_independently_of_value_and_off_track() {
    let view = |&(on, accent): &(bool, crate::Color), cx: &mut Cx<_>| {
        cx.native_view("toggle", crate::NativeSwitch::new(on)
            .accent(accent).off_track(crate::Color::BLACK))
    };
    let mut rt = Runtime::new((false, crate::Color::WHITE), view, (100.0, 40.0), crate::Env::new(false, 1.0));
    rt.frame(0.0);
    let switch = &rt.core().native_views()[0];
    assert_eq!(switch.switch_accent, Some(crate::Color::WHITE));
    assert_eq!(switch.tint, Some(crate::Color::BLACK));
    rt.update(|s, _| s.0 = true);
    rt.frame(0.016);
    assert_eq!(rt.core().native_views()[0].tint, None);
    rt.update(|s, _| s.1 = crate::Color::BLACK);
    rt.frame(0.016);
    assert_eq!(rt.core().native_views()[0].switch_accent, Some(crate::Color::BLACK));
}

#[test]
fn switch_host_tracks_the_presented_row_inside_a_retina_clip() {
    let view = |&(shift, fade, zoom, on): &(f32, f32, f32, bool), cx: &mut Cx<_>| {
        let switch = cx.native_view("toggle", crate::NativeSwitch::new(on)
            .off_track(crate::Color::BLACK)
            .width(44.0).height(20.0));
        let root = if cx.system_reduced_motion() { el().instant_changes() } else { el() };
        root.size(320.0, 200.0).child(el().absolute(120.0, 80.0).size(140.0, 80.0).clip_rounded(8.0)
            .child(el().absolute(20.0, 20.0).size(44.0, 20.0).offset(shift, 0.0)
                .opacity(fade).scale(zoom).child(switch)))
    };
    for scale in [1.0, 2.0] {
        let mut rt = Runtime::new((12.0, 0.5, 1.25, false), view, (320.0, 200.0), crate::Env::new(false, scale));
        rt.frame(0.0);
        assert_eq!(rt.core().native_views()[0].tint, Some(crate::Color::BLACK));
        let (rect, opacity) = rt.core().native_view_presentation("toggle").unwrap();
        assert_eq!((rect, opacity), rt.presented("toggle").unwrap());
        assert_eq!(opacity, 0.5);
        assert_eq!(rect[2..], [55.0, 25.0]);
        assert_eq!(rect[0] + rect[2] / 2.0, 174.0);
        rt.update(|s, _| s.1 = 0.9);
        rt.frame(0.016);
        let moving = rt.core().native_view_presentation("toggle").unwrap();
        assert_eq!(Some(moving), rt.presented("toggle"));
        assert!(moving.1 > 0.5 && moving.1 < 0.9);
        rt.set_system_reduced_motion(true);
        rt.update(|s, _| *s = (0.0, 1.0, 1.0, true));
        rt.frame(0.016);
        assert_eq!(rt.core().native_views()[0].tint, None);
        assert_eq!(rt.core().native_view_presentation("toggle"), Some(([140.0, 100.0, 44.0, 20.0], 1.0)));
        rt.update(|s, _| s.0 = 90.0);
        rt.frame(0.016);
        assert!(!rt.core().native_view_visible("toggle"));
    }
}

#[test]
fn a_small_native_switch_keeps_its_fallback_frame_and_accessible_label() {
    let view = |_: &(), cx: &mut Cx<()>| {
        crate::row().items_start().child(cx.native_view("toggle", crate::NativeSwitch::new(true)
            .control_size(crate::NativeControlSize::Small)
            .accessibility_label("Quit confirmation")
            .fallback(crate::el().size(44.0, 20.0))))
    };
    let mut rt = Runtime::new((), view, (180.0, 48.0), crate::Env::default());
    rt.frame(0.0);
    let control = &rt.core().native_views()[0];
    assert_eq!(control.size, crate::NativeControlSize::Small);
    assert_eq!(control.value, Some(crate::NativeValue::Boolean(true)));
    assert_eq!(control.accessibility_label.as_deref(), Some("Quit confirmation"));
    assert_eq!(rt.core().native_view_rect("toggle").unwrap()[2..], [44.0, 20.0]);
}

#[test]
fn an_anchored_menu_keeps_only_overlapping_switches_in_the_fallback_layer() {
    let view = |open: &bool, cx: &mut Cx<bool>| {
        el().w_full().h_full()
            .child(el().key("font").absolute(20.0, 10.0).size(120.0, 24.0))
            .child(cx.native_view("dark", crate::NativeSwitch::new(false)).absolute(130.0, 50.0).size(44.0, 20.0)
                .on_native_value_change(|_: &mut bool, _| {}))
            .child(cx.native_view("other", crate::NativeSwitch::new(false)).absolute(200.0, 50.0).size(44.0, 20.0))
            .children(open.then(|| el().key("menu").size(120.0, 80.0)
                .anchored_fit("font", crate::Side::Bottom, crate::Align::Start, 4.0)))
    };
    let mut rt = Runtime::new(false, view, (360.0, 180.0), crate::Env::default());
    rt.frame(0.0);
    assert!(rt.core().native_view_visible("dark"));
    rt.update(|open, _| *open = true);
    rt.frame(0.02);
    assert!(!rt.core().native_view_visible("dark"));
    assert!(!rt.core_mut().queue_native_value("dark", crate::NativeValue::Boolean(true)));
    assert!(rt.core().native_view_visible("other"));
    rt.update(|open, _| *open = false);
    rt.frame(0.02);
    assert!(!rt.core().native_view_visible("dark"), "the menu still covers the switch during its exit");
    for _ in 0..120 { rt.frame(1.0 / 120.0); }
    assert!(rt.core().native_view_visible("dark"));
}

#[test]
fn a_pinned_toast_covers_only_the_switch_it_overlaps() {
    let view = |open: &bool, cx: &mut Cx<bool>| {
        let switch = |cx: &mut Cx<bool>, key, y| {
            cx.native_view(key, crate::NativeSwitch::new(false)
                .fallback(el().size(44.0, 20.0).child(el().size(40.0, 16.0).fill(crate::Color::WHITE))))
                .absolute(240.0, y)
                .on_native_value_change(|_: &mut bool, _| {})
        };
        el().w_full().h_full()
            .child(switch(cx, "upper", 60.0))
            .child(switch(cx, "lower", 124.0))
            .children(open.then(|| el().key("toasts").w(200.0).h(38.0)
                .pin(None, None, Some(16.0), Some(16.0))
                .child(el().key("toast").w_full().h_full().fill(crate::Color::BLACK)
                    .child(text("Custom filters saved")))))
    };
    let mut rt = Runtime::new(false, view, (320.0, 180.0), crate::Env::new(true, 2.0));
    rt.frame(0.0);
    assert!(rt.core().native_view_visible("lower"));
    rt.update(|open, _| *open = true);
    for _ in 0..60 { rt.frame(1.0 / 60.0); }
    assert!(!rt.core().native_view_visible("lower"));
    assert!(!rt.core_mut().queue_native_value("lower", crate::NativeValue::Boolean(true)));
    assert!(rt.core().native_view_visible("upper"));
    rt.update(|open, _| *open = false);
    rt.frame(0.016);
    assert!(!rt.core().native_view_visible("lower"));
    for _ in 0..60 { rt.frame(1.0 / 60.0); }
    assert!(rt.core().native_view_visible("lower"));
}

#[cfg(target_os = "macos")]
#[test]
fn native_host_changes_replace_fallback_pixels_in_the_same_frame() {
    let view = |_: &(), cx: &mut Cx<()>| {
        cx.native_view("toggle", crate::NativeSwitch::new(true)
            .fallback(el().size(44.0, 20.0).fill(crate::Color::WHITE)))
    };
    let mut rt = Runtime::new((), view, (100.0, 40.0), crate::Env::default());
    rt.frame(0.0);
    let core = rt.core_mut();
    assert_eq!(core.instances.len(), 1);
    core.repaint_hosted_native_views(core.native_view_subtree("toggle"));
    assert!(core.instances.is_empty());
    core.repaint_hosted_native_views(Vec::new());
    assert_eq!(core.instances.len(), 1);
}

#[test]
fn native_coverage_follows_paint_order_clips_and_input() {
    let view = |&front: &bool, cx: &mut Cx<bool>| {
        el().w_full().h_full()
            .child(el().absolute(20.0, 20.0).size(44.0, 20.0).fill(crate::Color::BLACK)
                .paint_order(if front { 1 } else { -1 }))
            .child(cx.native_view("toggle", crate::NativeSwitch::new(false))
                .absolute(20.0, 20.0).size(44.0, 20.0))
            .child(el().absolute(0.0, 0.0).w_full().h_full()
                .child(el().absolute(0.0, 0.0).size(20.0, 40.0).clip_soft(0.0)
                    .child(el().absolute(10.0, 20.0).size(44.0, 20.0).fill(crate::Color::WHITE))))
            .child(el().absolute(20.0, 20.0).size(44.0, 20.0).opacity(0.0).fill(crate::Color::WHITE))
            .child(cx.native_view("second", crate::NativeSwitch::new(false))
                .absolute(80.0, 20.0).size(44.0, 20.0))
            .child(el().absolute(100.0, 20.0).size(40.0, 20.0).on_press(|_: &mut bool| {}))
    };
    let mut rt = Runtime::new(false, view, (160.0, 80.0), crate::Env::new(false, 2.0));
    rt.frame(0.0);
    assert!(rt.core().native_view_visible("toggle"));
    assert!(!rt.core().native_view_visible("second"));
    rt.update(|front, _| *front = true);
    rt.frame(0.016);
    assert!(!rt.core().native_view_visible("toggle"));
}

#[test]
fn a_modal_keeps_background_switches_in_the_fallback_layer() {
    let view = |state: &ValueState, cx: &mut Cx<ValueState>| {
        crate::col().child(value_view(state, cx)).children(state.switch.then(|| {
            crate::row().key("dialog").modal(false, |s: &mut ValueState| s.switch = false)
        }))
    };
    let mut rt = Runtime::new(ValueState { mounted: true, ..ValueState::default() }, view, (360.0, 120.0), crate::Env::default());
    rt.frame(0.0);
    assert!(rt.core_mut().queue_native_value("value-switch", crate::NativeValue::Boolean(true)));
    rt.frame(0.02);
    assert!(!rt.core().native_view_visible("value-switch"));
    assert!(!rt.core_mut().queue_native_value("value-switch", crate::NativeValue::Boolean(false)));
    rt.update(|s, _| s.switch = false);
    rt.frame(0.02);
    assert!(rt.core().native_view_visible("value-switch"));
}

#[test]
fn hidden_native_value_control_rejects_events() {
    let view = |_: &ValueState, cx: &mut Cx<ValueState>| {
        cx.native_view("hidden-switch", crate::NativeSwitch::new(false))
            .opacity(0.0)
            .on_native_value_change(|_: &mut ValueState, _: crate::NativeValue| {})
    };
    let mut rt = Runtime::new(ValueState::default(), view, (180.0, 48.0), crate::Env::default());
    rt.frame(0.0);
    assert!(!rt.core_mut().queue_native_value("hidden-switch", crate::NativeValue::Boolean(true)));
}

#[test]
fn native_value_dispatch_coalesces_slider_steps_and_enforces_range_and_type() {
    let mut rt = Runtime::new(ValueState { mounted: true, ..ValueState::default() }, value_view, (360.0, 80.0), crate::Env::default());
    rt.frame(0.0);
    assert!(rt.core_mut().queue_native_value("value-slider", crate::NativeValue::Number(2.0)));
    assert!(rt.core_mut().queue_native_value("value-slider", crate::NativeValue::Number(14.0)));
    assert!(!rt.core_mut().queue_native_value("value-slider", crate::NativeValue::Boolean(true)));
    assert!(!rt.core_mut().queue_native_value("value-segments", crate::NativeValue::Selection(5)));
    rt.frame(0.01);
    assert_eq!(rt.state.slider, 10.0, "the latest continuous value is clamped to the configured range");
    assert_eq!(rt.state.events, 1, "coalesced slider steps dispatch once");
}

#[test]
fn native_values_rebuild_properties_without_replacing_keyed_elements() {
    let mut rt = Runtime::new(ValueState { mounted: true, ..ValueState::default() }, value_view, (360.0, 80.0), crate::Env::default());
    rt.frame(0.0);
    let id = rt.tree.nodes.iter().find(|n| n.key.as_deref() == Some("value-slider")).unwrap().id;
    rt.update(|s, _| { s.slider = 7.0; s.selected = 1; s.switch = true; });
    rt.frame(0.01);
    let next = rt.tree.nodes.iter().find(|n| n.key.as_deref() == Some("value-slider")).unwrap().id;
    assert_eq!(id, next);
    let declarations = rt.core().native_views();
    assert_eq!(declarations[0].value, Some(crate::NativeValue::Boolean(true)));
    assert_eq!(declarations[1].value, Some(crate::NativeValue::Number(7.0)));
    assert_eq!(declarations[2].value, Some(crate::NativeValue::Selection(1)));
}

#[test]
fn disabled_and_removed_native_value_controls_reject_events() {
    let mut rt = Runtime::new(ValueState { mounted: true, disabled: true, ..ValueState::default() }, value_view, (360.0, 80.0), crate::Env::default());
    rt.frame(0.0);
    assert!(!rt.core_mut().queue_native_value("value-switch", crate::NativeValue::Boolean(true)));
    rt.update(|s, _| s.disabled = false);
    rt.frame(0.01);
    assert!(rt.core_mut().queue_native_value("value-switch", crate::NativeValue::Boolean(true)));
    rt.update(|s, _| s.mounted = false);
    rt.frame(0.02);
    assert!(!rt.core_mut().queue_native_value("value-switch", crate::NativeValue::Boolean(false)));
}

#[test]
fn native_slider_configuration_clamps_and_normalizes_values() {
    let slider = crate::NativeSlider::new(15.0).range(0.0..=10.0);
    let control: crate::native_view::NativeControl = slider.into();
    let crate::native_view::Control::Slider { value, min, max, .. } = control.control else { panic!("expected slider") };
    assert_eq!((value, min, max), (10.0, 0.0, 10.0));
}

#[test]
fn invisible_native_button_keeps_fallback_and_cannot_dispatch() {
    let view = |_: &State, cx: &mut Cx<State>| {
        crate::row().w_full().h_full()
            .child(cx.native_view("native", NativeButton::new("Hidden"))
                .on_press(|state: &mut State| state.presses += 1)
                .opacity(0.0))
    };
    let mut rt = Runtime::new(State::default(), view, (240.0, 120.0), crate::Env::default());
    rt.frame(0.0);
    assert!(!rt.core().native_view_visible("native"));
    assert!(!rt.core_mut().queue_native_press("native"));
    assert!(rt.accessibility_tree().nodes.iter().all(|(_, node)| node.author_id() != Some("native")));
}

#[test]
#[cfg(feature = "native-swiftui")]
fn swiftui_declaration_keeps_keyed_identity_updates_properties_and_dispatches_once() {
    let view = |state: &State, cx: &mut Cx<State>| {
        crate::row().w_full().h_full().child(
            cx.native_view(
                "swift",
                SwiftButton::new(if state.presses == 0 { "Increment" } else { "Counted" })
                    .fallback(text("Accessible fallback")),
            )
            .grow(1.0)
            .on_press(|state: &mut State| state.presses += 1),
        )
    };
    let mut rt = Runtime::new(State::default(), view, (260.0, 100.0), crate::Env::default());
    rt.frame(0.0);
    let original = rt.tree.nodes.iter().find(|node| node.key.as_deref() == Some("swift")).unwrap().id;
    assert_eq!(rt.core().native_views()[0].label, "Increment");
    let intrinsic = rt.core().native_view_rect("swift").unwrap();
    assert!(intrinsic[2] > 0.0 && intrinsic[3] > 0.0, "the Elaris fallback supplies intrinsic layout dimensions");
    rt.set_viewport((360.0, 140.0), 1.0);
    rt.frame(0.005);
    let resized = rt.core().native_view_rect("swift").unwrap();
    assert_ne!(intrinsic, resized, "native geometry follows responsive Elaris layout commits");
    assert!(rt.core_mut().queue_native_press("swift"));
    rt.frame(0.01);
    let reused = rt.tree.nodes.iter().find(|node| node.key.as_deref() == Some("swift")).unwrap().id;
    assert_eq!(original, reused);
    assert_eq!(rt.state.presses, 1);
    assert_eq!(rt.core().native_views()[0].label, "Counted");
}

#[test]
#[cfg(feature = "native-swiftui")]
fn swiftui_fallback_remains_in_the_accessibility_tree_without_a_native_host() {
    let view = |_: &State, cx: &mut Cx<State>| {
        cx.native_view("swift-accessible", SwiftButton::symbol("arrow.clockwise").fallback(text("Reload")))
    };
    let mut rt = Runtime::new(State::default(), view, (240.0, 100.0), crate::Env::default());
    rt.frame(0.0);
    assert!(rt.accessibility_tree().nodes.iter().any(|(_, node)| node.author_id() == Some("swift-accessible")));
}

#[test]
#[cfg(feature = "native-swiftui")]
fn disabled_swiftui_control_and_removed_key_reject_queued_actions() {
    let view = |state: &State, cx: &mut Cx<State>| {
        crate::row().w_full().h_full().children(state.mounted.then(|| cx.native_view("swift", SwiftButton::symbol("arrow.clockwise"))
            .disabled(state.disabled)
            .on_press(|state: &mut State| state.presses += 1)))
    };
    let mut rt = Runtime::new(State { mounted: true, presses: 0, disabled: true }, view, (260.0, 100.0), crate::Env::default());
    rt.frame(0.0);
    assert!(!rt.core_mut().queue_native_press("swift"));
    rt.update(|state, _| state.disabled = false);
    rt.frame(0.01);
    assert!(rt.core_mut().queue_native_press("swift"));
    rt.frame(0.02);
    assert_eq!(rt.state.presses, 1, "an active SwiftUI action dispatches once");
    rt.update(|state, _| state.mounted = false);
    rt.frame(0.03);
    assert!(!rt.core_mut().queue_native_press("swift"));
    assert_eq!(rt.state.presses, 1, "removal invalidates future activations");
}
