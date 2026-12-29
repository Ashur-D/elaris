//! Shared per-seat Wayland input serial tracker on winit's `wl_display` without patching winit.
//!
//! Captures pointer button press/release, touch-down, and keyboard key press/release serials
//! per `wl_seat` on a single separate non-watched Wayland `Connection` (so pointer motion never
//! wakes `WaylandWatch` or `set_wake_on_wayland_read`).
//!
//! - Drag-out (`drag_source`) queries press-only serials matched to the origin `wl_surface`
//!   via [`SerialState::latest_for_surface`] / [`wire::latest_press`].
//! - Selection protocols (e.g. `zwp_primary_selection_v1`) can query the latest pointer,
//!   keyboard, or touch serial via [`SerialState::latest_input`].
//! - Serial readers dispatch pending events on the UI thread immediately before reading.
//!   A drop outside the app also needs a roundtrip for focus changes following release.
//! - `Windows::about_to_wait` (via `window::wayland_wake::dispatch_pending_queues`) also drains
//!   all active serial queues with non-blocking `dispatch_pending()` at the end of every Wayland
//!   event-loop turn, so pointer motion and `wl_keyboard.keymap` fds never accumulate for
//!   layer-shell-only apps that rarely read a serial.

use std::collections::HashMap;

use crate::platform::wayland::drop::machine::SurfaceId;

/// Input device kind that produced a Wayland serial.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum InputKind {
    Pointer,
    Touch,
    Keyboard,
}

/// Captured input serial with its owning `wl_seat` global name and device kind.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct CapturedSerial {
    pub seat: u32,
    pub serial: u32,
    pub kind: InputKind,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct PressEntry {
    surface: Option<SurfaceId>,
    serial: u32,
    order: u64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct InputEntry {
    surface: Option<SurfaceId>,
    serial: u32,
    kind: InputKind,
    order: u64,
}

#[derive(Clone, Debug, Default, PartialEq)]
struct SeatSerials {
    has_pointer: bool,
    has_touch: bool,
    has_keyboard: bool,
    pointer_focus: Option<SurfaceId>,
    // The first enter following this grab. Later motion may already have crossed
    // another surface by the time the release-only synchronization completes.
    landing: Option<(SurfaceId, [f32; 2])>,
    pointer_down: bool,
    keyboard_focus: Option<SurfaceId>,
    pointer_press: Option<PressEntry>,
    last_touch_press: Option<PressEntry>,
    /// Latest input serial of any kind (pointer press/release, keyboard press/release, touch down).
    last_input: Option<InputEntry>,
}

/// Pure per-display seat capability & serial state machine.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct SerialState {
    seats: HashMap<u32, SeatSerials>,
    next_order: u64,
}

/// Inputs driving [`SerialState`].
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum SerialEvent {
    SeatAdded { seat: u32 },
    SeatRemoved { seat: u32 },
    Capabilities { seat: u32, pointer: bool, touch: bool, keyboard: bool },
    PointerEnter { seat: u32, surface: SurfaceId, point: [f32; 2] },
    PointerLeave { seat: u32, surface: SurfaceId },
    PointerButton { seat: u32, serial: u32, pressed: bool },
    TouchDown { seat: u32, surface: SurfaceId, id: i32, serial: u32 },
    TouchUp { seat: u32, id: i32 },
    TouchCancel { seat: u32 },
    KeyboardEnter { seat: u32, surface: SurfaceId },
    KeyboardLeave { seat: u32, surface: SurfaceId },
    KeyboardKey { seat: u32, serial: u32, pressed: bool },
    /// A registered window lost keyboard focus (reported by winit even if a compositor did not
    /// emit `wl_keyboard.enter` / `leave` on our secondary `wl_keyboard` proxy).
    WindowFocusLost { surface: SurfaceId },
    /// A registered `wl_surface` was destroyed; discard any focus or serial pointing at it.
    SurfaceDestroyed { surface: SurfaceId },
}

/// Proxy lifecycle actions emitted by [`step`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum SerialEffect {
    GetPointer { seat: u32 },
    ReleasePointer { seat: u32 },
    GetTouch { seat: u32 },
    ReleaseTouch { seat: u32 },
    GetKeyboard { seat: u32 },
    ReleaseKeyboard { seat: u32 },
}

/// The destination of a released pointer grab on this Wayland connection.
#[cfg(target_os = "linux")]
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum WaylandDrop {
    /// No client surface took focus.
    Outside,
    /// The surface under the pointer and its local logical coordinates.
    Window { surface: u32, point: [f32; 2] },
}

impl SerialState {
    #[cfg(target_os = "linux")]
    fn held_pointer(&self, surface: SurfaceId) -> Option<CapturedSerial> {
        let press = self.latest_for_surface(surface)?;
        let seat = self.seats.get(&press.seat)?;
        (press.kind == InputKind::Pointer && seat.pointer_down
            && seat.pointer_focus == Some(surface)
            && seat.pointer_press?.surface == Some(surface)).then_some(press)
    }

    #[cfg(target_os = "linux")]
    fn pointer_drop(&self, surface: SurfaceId, allow_source_focus: bool) -> Option<WaylandDrop> {
        let press = self.latest_for_surface(surface)?;
        let seat = self.seats.get(&press.seat)?;
        if press.kind != InputKind::Pointer || seat.pointer_down || seat.pointer_press?.surface != Some(surface) {
            return None;
        }
        match seat.landing {
            Some((id, point)) => Some(WaylandDrop::Window { surface: id, point }),
            None if seat.pointer_focus.is_none() || allow_source_focus && seat.pointer_focus == Some(surface) =>
                Some(WaylandDrop::Outside),
            None => None,
        }
    }

    #[cfg(target_os = "linux")]
    fn returned_focus(&self, press: CapturedSerial) -> Option<(SurfaceId, [f32; 2])> {
        let seat = self.seats.get(&press.seat)?;
        (seat.pointer_press?.serial == press.serial).then_some(seat.landing).flatten()
    }

    fn bump_order(&mut self) -> u64 {
        self.next_order = self.next_order.wrapping_add(1);
        self.next_order
    }

    /// Returns the most recent press/touch-down serial matching `surface` for
    /// `wl_data_device.start_drag` (never returning key or button-release serials).
    pub(crate) fn latest_for_surface(&self, surface: SurfaceId) -> Option<CapturedSerial> {
        let mut exact: Option<(u64, CapturedSerial)> = None;
        let mut fallback: Option<(u64, CapturedSerial)> = None;
        let consider = |slot: &mut Option<(u64, CapturedSerial)>, order: u64, cap: CapturedSerial| {
            if slot.is_none_or(|(best, _)| order > best) {
                *slot = Some((order, cap));
            }
        };
        for (&seat, info) in &self.seats {
            if let Some(p) = info.pointer_press {
                let cap = CapturedSerial { seat, serial: p.serial, kind: InputKind::Pointer };
                if p.surface == Some(surface) {
                    consider(&mut exact, p.order, cap);
                } else if p.surface.is_none() {
                    consider(&mut fallback, p.order, cap);
                }
            }
            if let Some(t) = info.last_touch_press {
                let cap = CapturedSerial { seat, serial: t.serial, kind: InputKind::Touch };
                if t.surface == Some(surface) {
                    consider(&mut exact, t.order, cap);
                }
            }
        }
        exact.or(fallback).map(|(_, cap)| cap)
    }

    /// Returns the most recent input serial across all seats (pointer press/release, keyboard
    /// press/release, or touch down), for selection requests such as `set_selection`.
    #[cfg_attr(not(any(test, all(unix, not(target_os = "macos")))), allow(dead_code))]
    pub(crate) fn latest_input(&self) -> Option<CapturedSerial> {
        let mut best: Option<(u64, CapturedSerial)> = None;
        for (&seat, info) in &self.seats {
            if let Some(entry) = info.last_input {
                let cap = CapturedSerial { seat, serial: entry.serial, kind: entry.kind };
                if best.is_none_or(|(b, _)| entry.order > b) {
                    best = Some((entry.order, cap));
                }
            }
        }
        best.map(|(_, cap)| cap)
    }

    /// Returns the most recent input serial across all seats together with the source `wl_surface`
    /// where the input occurred, for requesting an `xdg_activation_v1` token.
    pub(crate) fn latest_activation_input(&self) -> Option<crate::platform::wayland::activation::InputContext> {
        let mut best: Option<(u64, crate::platform::wayland::activation::InputContext)> = None;
        for (&seat, info) in &self.seats {
            if let Some(entry) = info.last_input {
                let ctx = crate::platform::wayland::activation::InputContext {
                    seat,
                    serial: entry.serial,
                    source_surface: entry.surface,
                };
                if best.is_none_or(|(b, _)| entry.order > b) {
                    best = Some((entry.order, ctx));
                }
            }
        }
        best.map(|(_, ctx)| ctx)
    }

    /// Drains already-read buffered events from `pending` into `self` without reading the socket
    /// or blocking, then returns the latest drag-start press serial for `surface`.
    #[cfg(test)]
    pub(crate) fn drain_pending_and_read(
        &mut self,
        surface: SurfaceId,
        pending: impl IntoIterator<Item = SerialEvent>,
    ) -> Option<CapturedSerial> {
        for ev in pending {
            let _ = step(self, ev);
        }
        self.latest_for_surface(surface)
    }
}

/// Advances `state` by `event` and returns proxy creation/release effects.
pub(crate) fn step(state: &mut SerialState, event: SerialEvent) -> Vec<SerialEffect> {
    let mut effects = Vec::new();
    match event {
        SerialEvent::SeatAdded { seat } => {
            state.seats.entry(seat).or_default();
        }
        SerialEvent::SeatRemoved { seat } => {
            if let Some(info) = state.seats.remove(&seat) {
                if info.has_pointer {
                    effects.push(SerialEffect::ReleasePointer { seat });
                }
                if info.has_touch {
                    effects.push(SerialEffect::ReleaseTouch { seat });
                }
                if info.has_keyboard {
                    effects.push(SerialEffect::ReleaseKeyboard { seat });
                }
            }
        }
        SerialEvent::Capabilities { seat, pointer, touch, keyboard } => {
            let info = state.seats.entry(seat).or_default();
            if pointer && !info.has_pointer {
                info.has_pointer = true;
                effects.push(SerialEffect::GetPointer { seat });
            } else if !pointer && info.has_pointer {
                info.has_pointer = false;
                info.pointer_focus = None;
                info.pointer_press = None;
                if info.last_input.is_some_and(|e| e.kind == InputKind::Pointer) {
                    info.last_input = None;
                }
                effects.push(SerialEffect::ReleasePointer { seat });
            }
            if touch && !info.has_touch {
                info.has_touch = true;
                effects.push(SerialEffect::GetTouch { seat });
            } else if !touch && info.has_touch {
                info.has_touch = false;
                info.last_touch_press = None;
                if info.last_input.is_some_and(|e| e.kind == InputKind::Touch) {
                    info.last_input = None;
                }
                effects.push(SerialEffect::ReleaseTouch { seat });
            }
            if keyboard && !info.has_keyboard {
                info.has_keyboard = true;
                effects.push(SerialEffect::GetKeyboard { seat });
            } else if !keyboard && info.has_keyboard {
                info.has_keyboard = false;
                info.keyboard_focus = None;
                if info.last_input.is_some_and(|e| e.kind == InputKind::Keyboard) {
                    info.last_input = None;
                }
                effects.push(SerialEffect::ReleaseKeyboard { seat });
            }
        }
        SerialEvent::PointerEnter { seat, surface, point } => {
            let info = state.seats.entry(seat).or_default();
            info.pointer_focus = Some(surface);
            if info.pointer_press.is_some() {
                info.landing.get_or_insert((surface, point));
            }
        }
        SerialEvent::PointerLeave { seat, surface } => {
            if let Some(info) = state.seats.get_mut(&seat) {
                if info.pointer_focus == Some(surface) {
                    info.pointer_focus = None;
                }
                if info.last_input.is_some_and(|e| e.kind == InputKind::Pointer && e.surface == Some(surface)) {
                    info.last_input = None;
                }
            }
        }
        SerialEvent::PointerButton { seat, serial, pressed } => {
            let order = state.bump_order();
            let info = state.seats.entry(seat).or_default();
            info.last_input = Some(InputEntry {
                surface: info.pointer_focus,
                serial,
                kind: InputKind::Pointer,
                order,
            });
            info.pointer_down = pressed;
            if pressed {
                // A return to the source must have its own enter, even after a very fast drag.
                info.landing = None;
                info.pointer_press = Some(PressEntry {
                    surface: info.pointer_focus,
                    serial,
                    order,
                });
            }
        }
        SerialEvent::TouchDown { seat, surface, id: _, serial } => {
            let order = state.bump_order();
            let info = state.seats.entry(seat).or_default();
            info.last_touch_press = Some(PressEntry { surface: Some(surface), serial, order });
            info.last_input = Some(InputEntry {
                surface: Some(surface),
                serial,
                kind: InputKind::Touch,
                order,
            });
        }
        // Only the latest touch-down serial is kept (for `wl_data_device.start_drag`), so a
        // lifted or cancelled finger has nothing to clear: tracking every live touch `id` would
        // let a peer that never lifts grow an unbounded map.
        SerialEvent::TouchUp { .. } | SerialEvent::TouchCancel { .. } => {}
        SerialEvent::KeyboardEnter { seat, surface } => {
            let info = state.seats.entry(seat).or_default();
            info.keyboard_focus = Some(surface);
        }
        SerialEvent::KeyboardLeave { seat, surface } => {
            if let Some(info) = state.seats.get_mut(&seat) {
                if info.keyboard_focus == Some(surface) {
                    info.keyboard_focus = None;
                }
                if info.last_input.is_some_and(|e| e.kind == InputKind::Keyboard && e.surface == Some(surface)) {
                    info.last_input = None;
                }
            }
        }
        SerialEvent::KeyboardKey { seat, serial, pressed: _ } => {
            let order = state.bump_order();
            let info = state.seats.entry(seat).or_default();
            info.last_input = Some(InputEntry {
                surface: info.keyboard_focus,
                serial,
                kind: InputKind::Keyboard,
                order,
            });
        }
        SerialEvent::WindowFocusLost { surface } => {
            for info in state.seats.values_mut() {
                if info.keyboard_focus == Some(surface) {
                    info.keyboard_focus = None;
                }
                if info.last_input.is_some_and(|e| {
                    e.kind == InputKind::Keyboard && (e.surface == Some(surface) || e.surface.is_none())
                }) {
                    info.last_input = None;
                }
            }
        }
        SerialEvent::SurfaceDestroyed { surface } => {
            for info in state.seats.values_mut() {
                if info.landing.is_some_and(|(target, _)| target == surface) {
                    info.landing = None;
                    info.pointer_press = None;
                }
                if info.pointer_focus == Some(surface) {
                    info.pointer_focus = None;
                }
                if info.keyboard_focus == Some(surface) {
                    info.keyboard_focus = None;
                }
                if info.pointer_press.is_some_and(|p| p.surface == Some(surface)) {
                    info.pointer_press = None;
                }
                if info.last_touch_press.is_some_and(|t| t.surface == Some(surface)) {
                    info.last_touch_press = None;
                }
                if info.last_input.is_some_and(|e| e.surface == Some(surface)) {
                    info.last_input = None;
                }
            }
        }
    }
    effects
}

#[cfg(all(unix, not(target_os = "macos")))]
pub(crate) mod wire;

#[cfg(test)]
#[path = "serial_tests.rs"]
mod tests;
