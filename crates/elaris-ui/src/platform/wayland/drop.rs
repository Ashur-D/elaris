//! Native Wayland file drops via `wl_data_device` / `wl_data_offer`.
//!
//! The drag state machine, RFC 2483 URI-list decoder, surface routing table, and bounded pipe-read
//! loop live in `machine` so they compile and run unit tests on every platform; the Wayland wire
//! binding and reader thread live in `wire` on desktop Unix targets.

pub(crate) mod binding;
pub(crate) mod machine;
pub(crate) mod uri;

#[cfg(all(unix, not(target_os = "macos")))]
pub(crate) mod watch;
#[cfg(all(unix, not(target_os = "macos")))]
mod wire;

#[cfg(all(unix, not(target_os = "macos")))]
pub(crate) use wire::{
    ClipboardCmd, ClipboardHold, DropTarget, begin_drag, has_active_drag, has_clipboard, hold_clipboard, install,
    pump_clipboard, send_clipboard, shutdown, take,
};

#[cfg(target_os = "linux")]
pub use wire::local::{WaylandDrag, WaylandDragEvent};

#[cfg(target_os = "linux")]
pub(crate) fn surface_id(window: &winit::window::Window) -> Option<u32> {
    watch::wayland_ids(window).map(|(_, surface)| surface)
}

#[cfg(test)]
#[path = "drop/tests.rs"]
mod tests;
