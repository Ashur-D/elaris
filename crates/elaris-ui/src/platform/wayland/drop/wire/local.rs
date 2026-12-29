//! In-process moves share the data device with file drops. Only the local destination's
//! drop event can commit a move. The source's end callback alone proves nothing.

use super::*;
use crate::platform::wayland::drag_source::icon;
use std::cell::Cell;
use std::hash::{BuildHasher, RandomState};
use std::rc::Rc;
use std::time::{Duration, Instant};

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum WaylandDragEvent {
    Motion { surface: u32, point: [f32; 2] },
    Leave,
    DesktopDrop { exit: [f32; 2], travel: [f32; 2] },
    Drop { surface: u32, point: [f32; 2] },
    Cancelled,
}

struct Updates {
    event: Cell<Option<WaylandDragEvent>>,
    wake: Box<dyn Fn()>,
    locate_on_release: Cell<bool>,
    finish_by: Cell<Option<Instant>>,
}

impl Updates {
    // A foreign client can accept the marker yet never finish the protocol.
    // Allow a queued local drop to arrive, then release the grab without committing.
    fn performed(&self, now: Instant) {
        if self.finish_by.get().is_none() {
            self.finish_by.set(Some(now + Duration::from_secs(2)));
            (self.wake)();
        }
    }

    fn check_timeout(&self, now: Instant, tx: &mut crate::Tx) {
        if let Some(deadline) = self.finish_by.get() {
            if now < deadline {
                tx.wake_after(deadline - now);
            } else {
                self.send(WaylandDragEvent::Cancelled);
            }
        }
    }

    fn send(&self, event: WaylandDragEvent) {
        if matches!(self.event.get(), Some(WaylandDragEvent::Drop { .. } | WaylandDragEvent::DesktopDrop { .. } | WaylandDragEvent::Cancelled)) {
            return;
        }
        if self.event.replace(Some(event)).is_none() {
            (self.wake)();
        }
    }
}

/// A compositor drag owned by the source window. Dropping the handle cancels it.
pub struct WaylandDrag {
    display: usize,
    press: serial::CapturedSerial,
    scale: f32,
    grab: [f32; 2],
    origin: SurfaceId,
    updates: Rc<Updates>,
}

impl WaylandDrag {
    /// Compositors that retain pointer focus over other windows need a data-device grab.
    /// Elsewhere a regular pointer grab also distinguishes desktop release from Escape.
    pub fn needed(window: &crate::WindowHandle) -> bool {
        window.native_window().is_some_and(|w| serial::wire::retains_focus(&w))
    }

    pub fn start(
        window: &crate::WindowHandle,
        pixels: Option<&crate::Pixels>,
        grab: [f32; 2],
        wake: impl Fn() + 'static,
    ) -> Option<Self> {
        let window = window.native_window()?;
        let (display, origin, id) = wayland_surface_id(&window)?;
        let press = serial::wire::held_pointer(display, origin)?;
        CONTROLLERS.with_borrow_mut(|controllers| {
            let c = controllers.get_mut(&display)?;
            if c.state.manager.as_ref()?.version() < 3 || c.state.drag_source.is_active() {
                return None;
            }
            let updates = Rc::new(Updates { event: Cell::new(None), locate_on_release: Cell::new(false), finish_by: Cell::new(None), wake: Box::new(wake) });
            // The marker distinguishes this gesture's offer. No browser data goes on the wire.
            let nonce = RandomState::new().hash_one(press.serial);
            let mime = format!("application/x-elaris-local-{nonce:016x}");
            let offers = vec![OfferedMime { mime: mime.clone(), bytes: Arc::from([]) }];
            // The icon surface must be assigned when the grab starts, even if
            // the pointer beat the asynchronous capture to the window edge.
            let scale = window.scale_factor() as f32;
            let icon = pixels.and_then(|pixels| snapshot_icon(pixels, scale, grab)).unwrap_or_else(|| PreparedIcon {
                width: 1, height: 1, buffer_scale: 1, offset: (0, 0), defer_commit: true, argb8888: vec![0; 4],
            });
            let done = updates.clone();
            let handshake = c.state.seats.get(&press.seat)?.handshake.clone();
            handshake.set(Some(mime.clone()));
            c.begin_drag(press.seat, press.serial, origin, id, true, offers, DndAction::Move.bits(), Some(icon),
                Box::new(move |_| done.send(WaylandDragEvent::Cancelled)));
            let Some(id) = c.state.drag_source.active_id() else {
                handshake.set(None);
                return None;
            };
            if let Some(watch) = &c.watch { watch.receiving_drag(true); }
            c.state.local = Some(Session {
                id, seat: press.seat, origin, mime, target: None, updates: updates.clone(),
                inline: false, pending_frame: Some(origin),
                backgrounds: background::Background::create(c), exit: None,
            });
            Some(Self { display, press, origin, updates, scale, grab })
        })
    }

    /// Fill the surface reserved for a capture that completed after the grab began.
    pub fn set_icon(&self, pixels: &crate::Pixels) {
        let Some(icon) = snapshot_icon(pixels, self.scale, self.grab) else { return };
        CONTROLLERS.with_borrow_mut(|controllers| {
            let Some(c) = controllers.get_mut(&self.display) else { return };
            let Some(drag) = c.state.local.as_ref().filter(|d| Rc::ptr_eq(&d.updates, &self.updates)) else { return };
            c.state.drag_source.set_icon_pixels(drag.id, &c.queue.handle(), &icon);
            if !drag.inline && drag.pending_frame.is_none() {
                c.state.drag_source.show_icon(drag.id, true);
            }
            c.queue.flush().ok();
        });
    }

    /// Hand off between an inline preview and the compositor when the window
    /// presents its replacement frame. Never hide an icon over a different surface.
    pub fn set_inline(&self, surface: u32, inline: bool) {
        CONTROLLERS.with_borrow_mut(|controllers| {
            let Some(c) = controllers.get_mut(&self.display) else { return };
            let Some(drag) = c.state.local.as_mut() else { return };
            if drag.inline != inline && Rc::ptr_eq(&drag.updates, &self.updates)
                && (drag.target.as_ref().is_some_and(|t| t.surface == surface)
                    || (drag.target.is_none() && drag.pending_frame == Some(surface) && drag.origin == surface))
            {
                drag.inline = inline;
                drag.pending_frame = Some(surface);
            }
        });
    }

    pub fn cancel(&self) {
        // Explicit cancellation (Escape or window closure) wins even over a queued drop.
        if self.updates.event.replace(Some(WaylandDragEvent::Cancelled)).is_none() {
            (self.updates.wake)();
        }
    }

    /// Only the last motion since the previous frame matters.
    pub fn take(&self, tx: &mut crate::Tx) -> Option<WaylandDragEvent> {
        self.updates.check_timeout(crate::time::now(), tx);
        let event = self.updates.event.take()?;
        if self.updates.locate_on_release.replace(false) && let WaylandDragEvent::Drop { surface: target, .. } = event {
            return Some(match serial::wire::returned_focus(self.display, self.press) {
                Some((surface, point)) if target == self.origin || surface == target =>
                    WaylandDragEvent::Drop { surface, point },
                _ => WaylandDragEvent::Cancelled,
            });
        }
        Some(event)
    }
}

/// A subtree capture is in physical pixels. wl_surface.buffer_scale accepts only
/// integral scales, so resample once if an exact scale would be unrepresentable.
fn snapshot_icon(pixels: &crate::Pixels, scale: f32, grab: [f32; 2]) -> Option<PreparedIcon> {
    let (width, height) = pixels.size();
    if width == 0 || height == 0 || width.max(height) > icon::MAX_ICON_DIM { return None; }
    let buffer_scale = icon::integer_buffer_scale(width, height, scale);
    let mut image = image::RgbaImage::from_raw(width, height, pixels.rgba())?;
    if buffer_scale == 1 && scale > 1.0 {
        let logical = |n: u32| ((n as f32 / scale).round() as u32).max(1);
        image = image::imageops::resize(&image, logical(width), logical(height), image::imageops::FilterType::Triangle);
    }
    Some(PreparedIcon {
        width: image.width(),
        height: image.height(),
        argb8888: icon::rgba_to_premultiplied_argb8888(&image),
        buffer_scale,
        offset: (-grab[0].round() as i32, -grab[1].round() as i32),
        defer_commit: true,
    })
}

impl Drop for WaylandDrag {
    fn drop(&mut self) {
        CONTROLLERS.try_with(|controllers| {
            let mut controllers = controllers.borrow_mut();
            let Some(c) = controllers.get_mut(&self.display) else { return };
            if c.state.local.as_ref().is_none_or(|s| Rc::ptr_eq(&s.updates, &self.updates)) {
                if let Some(watch) = &c.watch { watch.receiving_drag(false); }
                c.state.end_local();
                c.queue.flush().ok();
            }
        }).ok();
    }
}

pub(super) struct Session {
    pub(super) id: DragId,
    pub(super) seat: u32,
    origin: SurfaceId,
    mime: String,
    target: Option<Target>,
    pub(super) backgrounds: Vec<background::Background>,
    exit: Option<[f32; 2]>,
    inline: bool,
    pending_frame: Option<SurfaceId>,
    updates: Rc<Updates>,
}

struct Target {
    surface: SurfaceId,
    offer: machine::OfferInfo,
    point: Option<[f32; 2]>,
    background: bool,
    first: Option<[f32; 2]>,
}

impl DropTarget {
    /// Publish the icon with the first frame that omits the inline preview. Mapping
    /// it during input dispatch leaves two cards visible until the source repaints.
    pub(crate) fn present_drag_icon(&self) {
        CONTROLLERS.with_borrow_mut(|controllers| {
            let Some(c) = controllers.get_mut(&self.display) else { return };
            let Some(drag) = c.state.local.as_mut() else { return };
            if drag.pending_frame == Some(self.surface) {
                drag.pending_frame = None;
                c.state.drag_source.show_icon(drag.id, !drag.inline);
                c.queue.flush().ok();
            }
        });
    }
}

impl Session {
    pub(super) fn performed(&self) {
        self.updates.performed(crate::time::now());
    }

    pub(super) fn involves(&self, surface: SurfaceId) -> bool {
        self.origin == surface || self.target.as_ref().is_some_and(|t| t.surface == surface)
    }

    pub(super) fn action(&mut self, offer: OfferId, action: SelectedAction) {
        if let Some(t) = self.target.as_mut().filter(|t| t.offer.id == offer) {
            t.offer.selected_action = action;
        }
    }
}

impl QueueState {
    pub(super) fn end_local(&mut self) {
        let Some(drag) = self.local.take() else { return };
        if let Some(seat) = self.seats.get(&drag.seat) { seat.handshake.set(None); }
        if let Some(target) = drag.target {
            self.destroy_offer(target.offer.id);
        }
        if self.drag_source.active_id() == Some(drag.id) {
            self.drag_source.on_window_closed(drag.origin, &self.wakers, &mut self.needs_flush);
        }
    }

    pub(super) fn local_event(&mut self, seat: u32, event: &wl_data_device::Event) -> bool {
        let Some(drag) = self.local.as_mut().filter(|s| s.seat == seat) else { return false };
        if self.drag_source.active_id() != Some(drag.id) { return false; }
        match event {
            wl_data_device::Event::Enter { surface, id: Some(offer), .. } => {
                let id = offer.id().protocol_id();
                let surface = surface.id().protocol_id();
                let background = drag.backgrounds.iter().any(|bg| bg.id() == surface);
                if (!background && self.windows.token(surface).is_none())
                    || !self.mimes.get(&id).is_some_and(|types| types.contains(&drag.mime)) {
                    return false;
                }
                let Some(info) = self.seats.get_mut(&seat).and_then(|s| s.pending.take(id)) else { return false };
                // Hyprland sends the surface centre on enter, even when the pointer is
                // outside it. Wait for real surface-local motion before choosing a slot.
                drag.target = Some(Target { surface, offer: info, point: None, background, first: None });
            }
            wl_data_device::Event::Motion { x, y, .. } => {
                let Some(target) = &mut drag.target else { return false };
                let point = [*x as f32, *y as f32];
                target.point = Some(point);
                if target.background {
                    target.first.get_or_insert(point);
                } else {
                    drag.updates.send(WaylandDragEvent::Motion { surface: target.surface, point });
                }
            }
            wl_data_device::Event::Leave | wl_data_device::Event::Drop => {
                let Some(target) = drag.target.take() else { return false };
                let event = if matches!(event, wl_data_device::Event::Leave) {
                    if target.surface == drag.origin {
                        drag.exit = target.point;
                    }
                    if drag.inline {
                        drag.inline = false;
                        drag.pending_frame = None;
                        self.drag_source.show_icon(drag.id, true);
                        self.needs_flush = true;
                    }
                    WaylandDragEvent::Leave
                } else if target.offer.selected_action == SelectedAction::Move
                    && let Some(offer) = self.offers.get(&target.offer.id)
                    && let Some((_read, write)) = make_pipe()
                {
                    // The marker contains zero bytes. Request it before finish so the
                    // compositor sees a completed transfer without any blocking read.
                    offer.receive(drag.mime.clone(), write.as_fd());
                    offer.finish();
                    if target.background {
                        match (drag.exit, target.first, target.point) {
                            (Some(exit), Some(start), Some(end)) if drag.backgrounds.iter().any(|bg| bg.id() == target.surface) =>
                                WaylandDragEvent::DesktopDrop { exit, travel: [end[0] - start[0], end[1] - start[1]] },
                            _ => WaylandDragEvent::Cancelled,
                        }
                    } else {
                        drag.updates.locate_on_release.set(target.point.is_none());
                        WaylandDragEvent::Drop { surface: target.surface, point: target.point.unwrap_or_default() }
                    }
                } else {
                    WaylandDragEvent::Cancelled
                };
                if event != WaylandDragEvent::Leave {
                    drag.backgrounds.clear();
                }
                drag.updates.send(event);
                self.destroy_offer(target.offer.id);
            }
            _ => return false,
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_fractional_capture_keeps_its_logical_size_and_grab_point() {
        let pixels = crate::Pixels::from_rgba(270, 51, vec![255; 270 * 51 * 4]);
        let icon = snapshot_icon(&pixels, 1.5, [31., 9.]).unwrap();
        assert_eq!((icon.width, icon.height, icon.buffer_scale, icon.offset), (180, 34, 1, (-31, -9)));
    }

    #[test]
    fn a_stalled_receiver_cancels_without_timing_out_a_held_drag() {
        let updates = Updates { event: Cell::new(None), locate_on_release: Cell::new(false), finish_by: Cell::new(None), wake: Box::new(|| {}) };
        let now = crate::time::now();
        let mut tx = crate::Tx::default();
        updates.check_timeout(now + Duration::from_secs(60), &mut tx);
        assert_eq!(updates.event.get(), None);
        updates.performed(now);
        updates.check_timeout(now, &mut tx);
        assert_eq!(updates.event.get(), None);
        updates.check_timeout(now + Duration::from_secs(3), &mut tx);
        assert_eq!(updates.event.get(), Some(WaylandDragEvent::Cancelled));
    }

    #[test]
    fn a_local_drop_survives_source_cancellation_and_coalesces_motion() {
        let wakes = Rc::new(Cell::new(0));
        let w = wakes.clone();
        let updates = Updates { event: Cell::new(None), locate_on_release: Cell::new(false), finish_by: Cell::new(None), wake: Box::new(move || w.set(w.get() + 1)) };
        let point = [58., 123.];
        updates.send(WaylandDragEvent::Motion { surface: 3, point });
        updates.send(WaylandDragEvent::Leave);
        updates.send(WaylandDragEvent::Motion { surface: 4, point });
        let drop = WaylandDragEvent::Drop { surface: 4, point };
        updates.send(drop);
        updates.send(WaylandDragEvent::Cancelled);
        assert_eq!(updates.event.take(), Some(drop));
        assert_eq!(wakes.get(), 1);
        updates.send(WaylandDragEvent::Cancelled);
        updates.send(drop);
        assert_eq!(updates.event.take(), Some(WaylandDragEvent::Cancelled));
    }
}
