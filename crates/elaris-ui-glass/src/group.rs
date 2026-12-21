use objc2::{
    msg_send,
    rc::Retained,
    runtime::{AnyClass, AnyObject, Bool, ClassBuilder, Sel},
    sel,
};
use objc2_foundation::NSPoint;
pub struct GlassGroupHost {
    view: Retained<AnyObject>,
    pub content: Retained<AnyObject>,
    spacing: f32,
}

impl GlassGroupHost {
    pub fn new(parent: &objc2_app_kit::NSView, spacing: f32) -> Option<Self> {
        let class = glass_container_class()?;
        // SAFETY: class lookup succeeded and AppKit view construction, configuration, and
        // attachment all happen on the owning window's main thread.
        let (view, content): (Retained<AnyObject>, Retained<AnyObject>) = unsafe {
            let view: Retained<AnyObject> = msg_send![class, new];
            let content: Retained<AnyObject> = msg_send![AnyClass::get(c"NSView")?, new];
            let bounds = parent.bounds();
            let _: () = msg_send![&*view, setContentView: &*content];
            let _: () = msg_send![&*view, setFrame: bounds];
            let _: () = msg_send![&*content, setFrame: bounds];
            let _: () = msg_send![&*view, setAutoresizingMask: 18usize];
            let _: () = msg_send![&*content, setAutoresizingMask: 18usize];
            let _: () = msg_send![&*view, setSpacing: f64::from(spacing)];
            let _: () = msg_send![&*view, setWantsLayer: true];
            let layer: Retained<AnyObject> = msg_send![&*view, layer];
            let _: () = msg_send![&*layer, setZPosition: 2.0f64];
            let _: () =
                msg_send![parent, addSubview: &*view, positioned: 1isize, relativeTo: std::ptr::null::<AnyObject>()];
            (view, content)
        };
        Some(Self { view, content, spacing })
    }

    pub fn update_spacing(&mut self, spacing: f32) {
        if self.spacing == spacing {
            return;
        }
        // SAFETY: the retained AppKit container remains live and updates run on the main thread.
        unsafe {
            let _: () = msg_send![&*self.view, setSpacing: f64::from(spacing)];
        }
        self.spacing = spacing;
    }
}

fn glass_container_class() -> Option<&'static AnyClass> {
    const NAME: &std::ffi::CStr = c"ElarisGlassEffectContainerView";
    if let Some(class) = AnyClass::get(NAME) {
        return Some(class);
    }
    let mut builder = ClassBuilder::new(NAME, AnyClass::get(c"NSGlassEffectContainerView")?)?;
    unsafe extern "C-unwind" fn hit_test(view: &AnyObject, _: Sel, point: NSPoint) -> *mut AnyObject {
        // SAFETY: AppKit invokes this with a live NSGlassEffectContainerView subclass on main.
        unsafe {
            let content: *mut AnyObject = msg_send![view, contentView];
            if content.is_null() {
                return std::ptr::null_mut();
            }
            let local: NSPoint = msg_send![&*content, convertPoint: point, fromView: view];
            let hit: *mut AnyObject = msg_send![&*content, hitTest: local];
            if hit == content { std::ptr::null_mut() } else { hit }
        }
    }
    unsafe extern "C-unwind" fn accessibility_element(_: &AnyObject, _: Sel) -> Bool {
        Bool::NO
    }
    unsafe extern "C-unwind" fn accessibility_ignored(_: &AnyObject, _: Sel) -> Bool {
        Bool::YES
    }
    // SAFETY: each callback matches the inherited public NSView/AppKit selector ABI.
    unsafe {
        builder.add_method(sel!(hitTest:), hit_test as unsafe extern "C-unwind" fn(_, _, _) -> _);
        builder
            .add_method(sel!(isAccessibilityElement), accessibility_element as unsafe extern "C-unwind" fn(_, _) -> _);
        builder
            .add_method(sel!(accessibilityIsIgnored), accessibility_ignored as unsafe extern "C-unwind" fn(_, _) -> _);
    }
    Some(builder.register())
}

impl Drop for GlassGroupHost {
    fn drop(&mut self) {
        // SAFETY: this host owns a live AppKit view and drops on the window's main thread.
        unsafe {
            let _: () = msg_send![&*self.view, removeFromSuperview];
        }
    }
}
