use elaris_ui_glass::NoActions;
use objc2::{msg_send, rc::Retained, runtime::AnyObject};
use objc2_app_kit::{NSControl, NSGraphicsContext, NSView, NSWindowOrderingMode};
use objc2_core_graphics::{CGBitmapContextCreate, CGColorSpace, CGContext, CGImageAlphaInfo, CGImageByteOrderInfo, kCGColorSpaceSRGB};
use objc2_foundation::{NSRect, NSSize};
use std::collections::HashMap;
use winit::window::Window;

use super::super::content_view;
use super::{
    Hosts, appkit,
    events::{Events, NativeEvent, Target, retain_live_native_events},
    frame_for_rect,
};
use crate::{
    NodeId, Waker,
    native_view::{ControlKind, Declaration},
    runtime::{HashSet, NativeLayout, RuntimeCore},
};

#[derive(Default)]
pub(super) struct Controls {
    by_key: HashMap<String, Host>,
    layout: NativeLayout,
    ready: HashSet<NodeId>,
    events: Events,
    next_id: u64,
}

struct Host {
    view: Retained<NSControl>,
    _target: Retained<Target>,
    id: u64,
    node: NodeId,
    applied: Declaration,
    enabled: bool,
    seen: bool,
    visible: bool,
    track_dirty: bool,
    geometry: Option<Geometry>,
    snapshot_env: Option<(f32, bool)>,
}

#[derive(Clone, Copy, PartialEq)]
struct Geometry {
    frame: NSRect,
    scale: f32,
    opacity: f32,
    #[cfg(feature = "native-swiftui")]
    content: Option<[f32; 4]>,
}

impl Drop for Host {
    fn drop(&mut self) {
        // SAFETY: Both references are still retained. No stale SwiftUI closure holds a target.
        unsafe {
            self.view.setAction(None);
            self.view.setTarget(None);
        }
        self.view.removeFromSuperview();
    }
}

impl Host {
    fn hide(&mut self) {
        if self.visible {
            self.view.setHidden(true);
            self.visible = false;
        }
    }

    fn covered_snapshot(&mut self, parent: &NSView, frame: NSRect, scale: f32) -> Option<crate::Pixels> {
        let _guard = NoActions::begin();
        let mounted = self.parent();
        let destination = mounted.as_deref().unwrap_or(parent);
        let frame = destination.convertRect_fromView(frame, Some(parent));
        self.show(destination, Geometry {
            frame,
            scale,
            opacity: 1.0,
            #[cfg(feature = "native-swiftui")]
            content: None,
        });
        self.view.layoutSubtreeIfNeeded();
        let pixels = self.snapshot();
        self.hide();
        pixels
    }

    fn snapshot(&self) -> Option<crate::Pixels> {
        let bounds = self.view.bounds();
        let size = self.view.convertRectToBacking(bounds).size;
        let (w, h) = (size.width.round() as usize, size.height.round() as usize);
        let len = w.checked_mul(h)?.checked_mul(4)?;
        if len == 0 || len > 64 * 1024 * 1024 {
            return None;
        }
        let mut rgba = vec![0u8; len];
        let info = CGImageAlphaInfo::PremultipliedLast.0 | CGImageByteOrderInfo::Order32Big.0;
        self.view.displayIfNeeded();
        // SAFETY: The main-thread view owns its layer. The RGBA buffer outlives the context and holds h rows of w * 4 bytes.
        unsafe {
            let space = CGColorSpace::with_name(Some(kCGColorSpaceSRGB))?;
            let context = CGBitmapContextCreate(rgba.as_mut_ptr().cast(), w, h, 8, w * 4, Some(&space), info)?;
            CGContext::scale_ctm(Some(&context), w as f64 / bounds.size.width, h as f64 / bounds.size.height);
            let layer: Retained<AnyObject> = msg_send![&*self.view, layer];
            let _: () = msg_send![&*layer, renderInContext: &*context];
            if !rgba.as_chunks::<4>().0.iter().any(|pixel| pixel[3] != 0) {
                let graphics = NSGraphicsContext::graphicsContextWithCGContext_flipped(&context, false);
                self.view.displayRectIgnoringOpacity_inContext(bounds, &graphics);
            }
        }
        let mut drawn = false;
        for pixel in rgba.as_chunks_mut::<4>().0 {
            let alpha = u32::from(pixel[3]);
            drawn |= alpha != 0;
            if alpha != 0 && alpha != 255 {
                for c in &mut pixel[..3] {
                    *c = ((u32::from(*c) * 255 + alpha / 2) / alpha).min(255) as u8;
                }
            }
        }
        drawn.then(|| crate::Pixels::from_rgba(w as u32, h as u32, rgba))
    }

    fn new(decl: &Declaration, node: NodeId, id: u64, enabled: bool, events: Events, wake: Waker) -> Option<Self> {
        let view = appkit::make(decl)?;
        if !appkit::configure(&view, decl, enabled, None) {
            return None;
        }
        view.setWantsLayer(true);
        // SAFETY: Layer backing is enabled on this retained main-thread NSControl.
        unsafe {
            let layer: Option<Retained<AnyObject>> = msg_send![&*view, layer];
            let _: () = msg_send![&*layer?, setZPosition: 3.0f64];
        }
        let target = Target::bind(&view, decl.key.clone(), decl.control, id, events, wake);
        Some(Self {
            view,
            _target: target,
            id,
            node,
            applied: decl.clone(),
            enabled,
            seen: true,
            visible: true,
            track_dirty: false,
            geometry: None,
            snapshot_env: None,
        })
    }

    fn matches(&self, node: NodeId, decl: &Declaration) -> bool {
        #[cfg(feature = "native-swiftui")]
        if self.applied.component() != decl.component() {
            return false;
        }
        self.node == node && self.applied.control == decl.control
    }

    fn update(&mut self, decl: &Declaration, enabled: bool) -> bool {
        if decl.control == ControlKind::Switch && self.applied.tint != decl.tint {
            self.applied.tint = decl.tint;
            self.track_dirty = true;
        }
        let previous = std::mem::replace(&mut self.applied.value, decl.value);
        if self.enabled == enabled && self.applied == *decl {
            if previous != decl.value {
                appkit::set_value(&self.view, decl);
            }
            return true;
        }
        if !appkit::configure(&self.view, decl, enabled, Some(&self.applied)) {
            return false;
        }
        self.applied.clone_from(decl);
        self.enabled = enabled;
        true
    }

    fn set_switch_track(&self) {
        let color = self.applied.tint.map(|color| appkit::native_color(color).CGColor());
        // SAFETY: The switch's backing layer is live and the color lasts through the setter.
        unsafe {
            let layer: Retained<AnyObject> = msg_send![&*self.view, layer];
            let _: () = msg_send![&*layer, setCornerRadius: self.view.bounds().size.height / 2.0];
            let _: () = msg_send![&*layer, setBackgroundColor: color.as_deref()];
        }
    }

    fn parent(&self) -> Option<Retained<NSView>> {
        // SAFETY: Both views are retained during the hierarchy comparison on the main thread.
        unsafe { self.view.superview() }
    }

    fn show(&mut self, parent: &NSView, next: Geometry) {
        let mounted = self.parent().is_some_and(|view| std::ptr::eq(&*view, parent));
        if mounted && self.visible && !self.track_dirty && self.geometry == Some(next) {
            return;
        }
        let _guard = NoActions::begin();
        if !mounted {
            self.view.removeFromSuperview();
            parent.addSubview_positioned_relativeTo(&self.view, NSWindowOrderingMode::Above, None);
        }
        if !self.visible {
            self.view.setHidden(false);
            self.visible = true;
        }
        let mut layout = false;
        #[cfg(feature = "native-swiftui")]
        if self.geometry.and_then(|g| g.content) != next.content {
            super::swift::set_content(&self.view, next.content);
            layout = true;
        }
        if self.geometry.is_none_or(|g| g.frame.size != next.frame.size || g.scale != next.scale) {
            self.view.setFrame(next.frame);
            let scale = f64::from(next.scale);
            let size = NSSize::new(next.frame.size.width / scale, next.frame.size.height / scale);
            if self.view.bounds().size != size {
                self.view.setBoundsSize(size);
                self.view.setNeedsLayout(true);
            }
            layout = true;
        } else if self.geometry.is_some_and(|g| g.frame.origin != next.frame.origin) {
            self.view.setFrameOrigin(next.frame.origin);
        }
        if self.applied.control == ControlKind::Switch && (layout || self.track_dirty) {
            self.set_switch_track();
            self.track_dirty = false;
        }
        if layout {
            self.view.layoutSubtreeIfNeeded();
        }
        if self.geometry.is_none_or(|g| g.opacity != next.opacity) {
            self.view.setAlphaValue(f64::from(next.opacity.clamp(0.0, 1.0)));
        }
        self.geometry = Some(next);
    }
}

impl Controls {
    pub(super) fn is_empty(&self) -> bool {
        self.by_key.is_empty()
    }

    pub(super) fn clear(&mut self) {
        self.by_key.clear();
        self.layout.slots.clear();
        self.discard_events();
    }

    pub(super) fn discard_events(&self) {
        let events = std::mem::take(&mut *crate::sync::lock_unpoisoned(&self.events));
        for event in events {
            match event {
                NativeEvent::Value(key, id, _) => {
                    if let Some(host) = self.by_key.get(&key).filter(|host| host.id == id) {
                        appkit::set_value(&host.view, &host.applied);
                    }
                }
                #[cfg(feature = "native-swiftui")]
                NativeEvent::Message(key, id, _) => {
                    if let Some(host) = self.by_key.get(&key).filter(|host| host.id == id)
                        && host.applied.control == ControlKind::SwiftUi(crate::native_view::SwiftKind::TextField)
                    {
                        super::swift::configure(&host.view, &host.applied);
                    }
                }
                _ => {}
            }
        }
    }

    pub(super) fn dispatch(&mut self, rt: &mut RuntimeCore) -> bool {
        if self.by_key.is_empty() {
            return false;
        }
        let mut events = std::mem::take(&mut *crate::sync::lock_unpoisoned(&self.events));
        retain_live_native_events(&mut events, |key| {
            self.by_key.get(key).filter(|h| h.visible && h.enabled).map(|h| h.id)
        });
        let mut queued = false;
        for event in events {
            queued |= match event {
                NativeEvent::Press(key, _) => rt.queue_native_press(&key),
                NativeEvent::Value(key, _, value) => {
                    let accepted = rt.queue_native_value(&key, value);
                    if let Some(host) = self.by_key.get_mut(&key) {
                        if accepted {
                            host.applied.value = Some(value);
                        } else {
                            appkit::set_value(&host.view, &host.applied);
                        }
                    }
                    accepted
                }
                #[cfg(feature = "native-swiftui")]
                NativeEvent::Message(key, _, message) => {
                    let field = self.by_key.get_mut(&key).filter(|host| {
                        host.applied.control == ControlKind::SwiftUi(crate::native_view::SwiftKind::TextField)
                    });
                    if let Some(host) = field {
                        if rt.queue_native_message(&key, message.clone()) {
                            host.applied.payload = message;
                            true
                        } else {
                            super::swift::configure(&host.view, &host.applied);
                            false
                        }
                    } else {
                        rt.queue_native_message(&key, message)
                    }
                }
            };
        }
        queued
    }

    pub(super) fn prepare(&mut self, window: &Window, rt: &mut RuntimeCore, wake: Waker) {
        self.ready.clear();
        let parent = (!rt.native_views().is_empty()).then(|| content_view(window)).flatten();
        let Some(parent) = parent else {
            if !self.is_empty() {
                self.clear();
            }
            rt.sync_native_subtrees(&mut self.ready);
            return;
        };
        self.layout.update(rt);
        for host in self.by_key.values_mut() {
            host.seen = false;
        }
        for slot in &self.layout.slots {
            if self.ready.contains(&slot.node) {
                continue;
            }
            if !slot.covered && rt.paint.native_snapshots.remove(&slot.node).is_some() {
                rt.paint.native_snapshots_dirty = true;
            }
            let decl = &rt.native_views()[slot.declaration];
            let existing = self.by_key.get_mut(&decl.key).filter(|h| h.matches(slot.node, decl));
            if slot.presentation.is_none() && !slot.covered {
                if let Some(host) = existing {
                    host.seen = true;
                }
                continue;
            }
            let host = if let Some(host) = existing {
                host.seen = true;
                if host.applied != *decl || host.enabled != slot.enabled {
                    host.snapshot_env = None;
                }
                if !host.update(decl, slot.enabled) {
                    host.seen = false;
                    continue;
                }
                host
            } else {
                self.next_id = self.next_id.wrapping_add(1).max(1);
                let Some(host) =
                    Host::new(decl, slot.node, self.next_id, slot.enabled, self.events.clone(), wake.clone())
                else {
                    continue;
                };
                self.by_key.entry(decl.key.clone()).insert_entry(host).into_mut()
            };
            if slot.covered {
                let zoom = rt.zoom();
                let frame = frame_for_rect(parent.bounds(), parent.isFlipped(), slot.frame.map(|p| p * zoom));
                let env = (rt.env.scale, rt.env.system_dark);
                if host.snapshot_env != Some(env) || host.visible || !rt.paint.native_snapshots.contains_key(&slot.node)
                    || host.geometry.is_none_or(|g| g.frame.size != frame.size || g.scale != slot.scale)
                {
                    if let Some(pixels) = host.covered_snapshot(&parent, frame, slot.scale) {
                        host.snapshot_env = Some(env);
                        rt.paint.native_snapshots.insert(slot.node, pixels);
                        rt.paint.native_snapshots_dirty = true;
                    } else if !rt.paint.native_snapshots.contains_key(&slot.node) {
                        continue;
                    }
                }
            }
            rt.extend_native_subtree(slot.index, &mut self.ready);
        }
        self.by_key.retain(|_, host| host.seen);
        rt.sync_native_subtrees(&mut self.ready);
    }
}

impl Hosts {
    pub(crate) fn sync_native_view_hierarchy(&mut self, window: &Window, rt: &RuntimeCore) {
        if self.controls.is_empty() {
            return;
        }
        let Some(parent) = content_view(window) else { return };
        let bounds = parent.bounds();
        let flipped = parent.isFlipped();
        let zoom = rt.zoom();
        for slot in &self.controls.layout.slots {
            let Some(decl) = rt.native_views().get(slot.declaration) else { continue };
            let Some(host) = self.controls.by_key.get_mut(&decl.key) else { continue };
            let Some((rect, opacity)) = slot.presentation else {
                host.hide();
                continue;
            };
            let glass = (!self.by_key.is_empty())
                .then(|| {
                    let key = rt.native_glass_ancestor_for_node(slot.node)?;
                    self.by_key.get(key)?.panel.content().downcast_ref::<NSView>()
                })
                .flatten();
            let destination = glass.or_else(|| {
                if self.glass_groups.is_empty() {
                    return None;
                }
                let (key, _) = rt.native_glass_group_for_node(slot.node)?;
                self.glass_groups.get(key)?.content.downcast_ref::<NSView>()
            });
            let mut frame = frame_for_rect(bounds, flipped, rect.map(|p| p * zoom));
            if let Some(view) = destination {
                frame = view.convertRect_fromView(frame, Some(&parent));
            }
            let geometry = Geometry {
                frame,
                scale: slot.scale,
                opacity,
                #[cfg(feature = "native-swiftui")]
                content: slot.content,
            };
            host.show(destination.unwrap_or(&parent), geometry);
        }
    }
}
