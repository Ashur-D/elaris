// SPDX-License-Identifier: GPL-3.0-only

use std::sync::atomic::Ordering;

use super::{GpuSurface, Linux};
use crate::engine::wayland;

#[cfg(test)]
mod tests;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum FrameMode {
    Gpu,
    Bitmap,
    Unavailable,
}

pub(super) fn frame_mode() -> FrameMode {
    static MODE: std::sync::OnceLock<FrameMode> = std::sync::OnceLock::new();
    *MODE.get_or_init(|| {
        let wayland = wayland::session();
        let x11 = std::env::var_os("DISPLAY").is_some_and(|display| !display.is_empty());
        // Unit tests model pages independently of the host compositor or hardware GPU.
        let disabled = cfg!(test)
            || elaris_ui::is_headless()
            || elaris_core::dev::var(super::GPU_FRAMES_VARIABLE).is_some_and(|value| value == "0");
        select_frames(
            wayland,
            x11,
            disabled,
            super::desktop_takes_gpu_frames,
            || {
                #[cfg(feature = "ladybird-bridge")]
                {
                    if wayland && let Some(presentation) = wayland::compositor_presentation() {
                        elaris::ladybird::set_presentation_device(
                            presentation.device,
                            &presentation.modifiers,
                        );
                    } else if let Some(device) = render_device() {
                        elaris::ladybird::set_presentation_device(device, &[]);
                    }
                    elaris::ladybird::gpu_frames_supported()
                }
                #[cfg(not(feature = "ladybird-bridge"))]
                true
            },
        )
    })
}

fn select_frames(
    wayland: bool,
    x11: bool,
    disabled: bool,
    compatible: impl FnOnce() -> bool,
    vulkan: impl FnOnce() -> bool,
) -> FrameMode {
    if disabled || !(wayland || x11) {
        return FrameMode::Bitmap;
    }
    if !wants_dmabufs(wayland, x11, disabled, compatible) || !vulkan() {
        elaris_core::log::warn!("engine", "Desktop pages require Vulkan DMA-BUF sharing");
        return FrameMode::Unavailable;
    }
    FrameMode::Gpu
}

pub(super) fn wants_dmabufs(
    wayland: bool,
    x11: bool,
    disabled: bool,
    wayland_compatible: impl FnOnce() -> bool,
) -> bool {
    !disabled && if wayland { wayland_compatible() } else { x11 }
}

#[cfg(feature = "ladybird-bridge")]
pub(super) fn render_device() -> Option<u64> {
    use std::os::unix::fs::{FileTypeExt, MetadataExt};

    let path = std::env::var_os("LADYBIRD_RENDER_DEVICE")
        .filter(|path| !path.is_empty())
        .or_else(|| {
            elaris_ui::native_surface::linux::import_target()?
                .render_node
                .map(Into::into)
        })?;
    let metadata = std::fs::metadata(path).ok()?;
    metadata
        .file_type()
        .is_char_device()
        .then(|| metadata.rdev())
}

#[cfg(any(test, feature = "ladybird-bridge"))]
pub(in crate::engine) struct Feedback {
    pub completed: u64,
    pub host_failed: bool,
    pub rune_failed: bool,
    pub buffer_ready: Option<bool>,
    #[cfg(feature = "ladybird-bridge")]
    pub refresh: Option<wayland::Refresh>,
}

impl Linux {
    fn host_failed(&self) -> bool {
        self.page
            .get()
            .and_then(Option::as_ref)
            .is_some_and(|page| page.failed())
    }

    fn accepts_frames(&self) -> bool {
        !self.refused.load(Ordering::Acquire) && !self.host_failed()
    }
}

impl GpuSurface {
    pub(in crate::engine) fn presentation_failed(&self) -> bool {
        self.presentation_failed.load(Ordering::Acquire)
    }

    #[cfg(any(test, feature = "ladybird-bridge"))]
    pub(in crate::engine) fn fail_presentation(&self, serial: u64) {
        let linux = self.linux();
        self.presentation_failed.store(true, Ordering::Release);
        self.set_hosted(false);
        self.native.clear();
        self.trim_buffers();
        linux.completion.supersede(serial.saturating_add(1));
    }

    #[cfg(any(test, feature = "ladybird-bridge"))]
    pub(in crate::engine) fn retry_presentation(&self, hosted: bool) {
        let linux = self.linux();
        linux.rune_failed.store(false, Ordering::Release);
        linux.refused.store(false, Ordering::Release);
        self.presentation_failed.store(false, Ordering::Release);
        self.set_hosted(hosted);
    }

    #[cfg(any(test, feature = "ladybird-bridge"))]
    pub(in crate::engine) fn feedback(&self) -> Feedback {
        let linux = self.linux();
        let rune_failed = linux.rune_failed.load(Ordering::Acquire)
            && linux.rune_failed.swap(false, Ordering::AcqRel)
            && !linux.hosted.load(Ordering::Acquire);
        let host_failed = linux.host_failed() && !linux.refused.swap(true, Ordering::AcqRel);
        if host_failed {
            self.set_hosted(false);
        }
        let completed = linux.completion.completed();
        let page = linux.page.get().and_then(Option::as_ref);
        let buffer_ready = page.and_then(|page| {
            let pending = *linux
                .pending_buffer
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            pending.map(|key| !page.buffer_pending(key))
        });
        Feedback {
            completed,
            host_failed,
            rune_failed,
            buffer_ready,
            #[cfg(feature = "ladybird-bridge")]
            refresh: page.and_then(|page| page.take_refresh()),
        }
    }

    /// Whether a subsurface has committed a frame.
    #[cfg(any(test, feature = "ladybird-bridge"))]
    pub(in crate::engine) fn subsurface_shown(&self) -> bool {
        if !wayland::available() {
            return false;
        }
        let linux = self.linux();
        linux.accepts_frames() && linux.attached.load(Ordering::Acquire)
    }

    /// Whether the frames can show in a subsurface of their own (Wayland).
    pub(crate) fn can_host(&self) -> bool {
        wayland::available() && self.linux().accepts_frames()
    }

    /// Shows the frames in the tab's own subsurface, or goes back to handing them to Rune. Rune
    /// shows whichever the window draws next. Wake the owner even if already unhosted so it
    /// sees changes to bitmap or refusal state. If unknown, wake all windows. Engine thread only.
    #[cfg_attr(not(feature = "ladybird-bridge"), allow(dead_code))]
    pub(in crate::engine) fn set_hosted(&self, hosted: bool) {
        let linux = self.linux();
        if !hosted {
            *linux
                .pending_buffer
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner) = None;
        }
        let page = (hosted && wayland::available() && linux.accepts_frames())
            .then(|| Self::page(&linux))
            .flatten();
        let handle = page.as_ref().and_then(wayland::PageSurface::handle);
        if handle.is_none()
            && let Some(Some(page)) = linux.page.get()
        {
            page.release();
        }
        linux.hosted.store(handle.is_some(), Ordering::Release);
        if handle.is_none() && linux.attached.swap(false, Ordering::AcqRel) {
            self.native.set_wayland_surface(None);
        }
        crate::engine::wake_for_tab(self.tab);
    }
}
