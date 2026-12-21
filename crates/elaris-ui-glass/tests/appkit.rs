#[cfg(not(target_os = "macos"))]
fn main() {}

#[cfg(target_os = "macos")]
fn main() {
    use elaris_ui_glass::{GlassStyle, NoActions, Panel};
    use objc2::MainThreadMarker;
    use objc2_app_kit::{NSGlassEffectView, NSVisualEffectBlendingMode, NSVisualEffectMaterial, NSVisualEffectView};
    use objc2_foundation::{NSPoint, NSRect, NSSize};

    let mtm = MainThreadMarker::new().unwrap();
    let mut panel = Panel::new(mtm, GlassStyle::Frosted, objc2_app_kit::NSView::new(mtm)).unwrap();
    let layer = std::ptr::from_ref(panel.layer());
    let content = std::ptr::from_ref(panel.content());
    for style in [GlassStyle::Frosted, GlassStyle::Liquid, GlassStyle::Frosted] {
        for height in [172.0, 500.0, 32.0, 172.0] {
            let frame = NSRect::new(NSPoint::new(320.0, 90.0), NSSize::new(680.0, height));
            let _guard = NoActions::begin();
            panel.update(mtm, style, frame, 2.0, 20, 1).unwrap();
            assert_eq!(panel.style(), style.resolved());
            assert_eq!(panel.container().frame(), frame);
            assert_eq!(panel.content().frame(), panel.container().bounds());
            let effect = panel.container().subviews().firstObject().unwrap();
            assert_eq!(effect.frame(), panel.container().bounds());
            let radius: f64 = match panel.style() {
                GlassStyle::Frosted => {
                    let blur = effect.downcast_ref::<NSVisualEffectView>().unwrap();
                    assert_eq!(blur.material(), NSVisualEffectMaterial::Popover);
                    assert_eq!(blur.blendingMode(), NSVisualEffectBlendingMode::WithinWindow);
                    let mask = blur.layer().unwrap();
                    assert!(mask.masksToBounds());
                    mask.cornerRadius()
                }
                GlassStyle::Liquid => effect.downcast_ref::<NSGlassEffectView>().unwrap().cornerRadius(),
            };
            assert_eq!(radius, 20.0f64.min(height / 2.0));
            assert_eq!(std::ptr::from_ref(panel.content()), content);
            assert_eq!(std::ptr::from_ref(panel.layer()), layer);
            assert!(std::ptr::eq(&*panel.content().layer().unwrap(), layer.cast()));
            assert!(panel.container().hitTest(frame.origin).is_none());
        }
    }
}
