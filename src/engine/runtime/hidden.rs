// SPDX-License-Identifier: GPL-3.0-only

use super::{Runtime, Verdict, View, thumbnails};
use elaris_core::perf::{self, Stage};

const RETAINED_HIDDEN_FRAMES: usize = 2;
const FALLBACK_MAX_SIDE: usize = 160;

impl Runtime {
    /// Keeps full frames for the newest hidden views that have painted.
    pub(super) fn trim_hidden_frames(&mut self) {
        if !std::mem::take(&mut self.hidden_frames_dirty) {
            return;
        }
        let Some(order) = &self.hidden_order else {
            return;
        };
        let mut retained = 0;
        let mut changed = false;
        for id in order.iter().rev() {
            let Some(view) = self.views.get_mut(id) else {
                continue;
            };
            if view.visible || !view.holds_full_frame() {
                continue;
            }
            retained += 1;
            if retained > RETAINED_HIDDEN_FRAMES
                && perf::time(Stage::EvictFrame, || view.evict_frame())
            {
                changed = true;
            }
        }
        if changed && perf::enabled() {
            self.report_surfaces();
        }
    }
}

impl View {
    pub(super) fn holds_full_frame(&self) -> bool {
        if self.showing_fallback || !self.gate.has_frame() {
            return false;
        }
        #[cfg(target_os = "macos")]
        if self.surface.gpu.is_some() {
            return !self.hosted && !self.surface.hosts_layer();
        }
        #[cfg(target_os = "linux")]
        if self
            .surface
            .gpu
            .as_ref()
            .is_some_and(|gpu| !gpu.shows_bitmap())
        {
            return true;
        }
        self.surface.pixels.size() != (0, 0)
    }

    fn evict_frame(&mut self) -> bool {
        let Ok(Some(frame)) = self.view.frame() else {
            return false;
        };
        #[cfg(target_os = "linux")]
        let evicted = match self.surface.gpu.as_ref().filter(|gpu| !gpu.shows_bitmap()) {
            Some(gpu) => gpu.evict(frame.serial),
            None => self.store_fallback(&frame).is_some(),
        };
        #[cfg(not(target_os = "linux"))]
        let evicted = self.store_fallback(&frame).is_some();
        if !evicted {
            return false;
        }
        self.showing_fallback = true;
        self.gate.forget_frame();
        true
    }

    fn store_fallback(&mut self, frame: &elaris::ladybird::Frame) -> Option<()> {
        #[cfg(target_os = "macos")]
        if let Some(gpu) = &self.surface.gpu {
            use elaris_ui::native_surface::{ByteFrame, Format};

            let current = gpu.native().latest()?;
            let [w, h] = current.size;
            let (width, height, bytes) = current.with_bgra_rows(|row| sample(w, h, row))?;
            let preview = ByteFrame {
                width,
                height,
                format: Format::Bgra,
                color: current.color,
                planes: [bytes, Vec::new()],
            };
            self.view.set_gpu_frames(false).ok()?;
            gpu.native()
                .push_preview(preview, 0)
                .expect("valid BGRA fallback");
            self.gpu_waiting = false;
            return Some(());
        }

        let cached = if self.gate.check(frame.serial, frame.scale) == Verdict::Duplicate {
            self.surface.pixels.with_rgba(bitmap_fallback)
        } else {
            None
        };
        let (width, height, bytes) = match cached {
            Some(fallback) => fallback,
            None => {
                let rgba = self.view.copy_frame(frame).ok()?;
                bitmap_fallback(frame.width, frame.height, &rgba)
            }
        };
        self.surface.pixels.set_preview(width, height, bytes);
        Some(())
    }
}

fn bitmap_fallback(width: u32, height: u32, rgba: &[u8]) -> (u32, u32, Vec<u8>) {
    let stride = width as usize * 4;
    sample(width, height, |y| &rgba[y * stride..][..stride])
}

fn sample<'a>(width: u32, height: u32, row: impl Fn(usize) -> &'a [u8]) -> (u32, u32, Vec<u8>) {
    let longest = u64::from(width.max(height));
    let side = (FALLBACK_MAX_SIDE as u64).min(longest);
    let scaled = |size| (u64::from(size) * side / longest).max(1) as usize;
    let (w, h) = (scaled(width), scaled(height));
    let fallback = thumbnails::sample_region(row, 0, [width as usize, height as usize], [w, h]);
    (w as u32, h as u32, fallback)
}

#[cfg(test)]
mod tests {
    #[test]
    fn hidden_previews_sample_the_whole_page_without_upscaling_or_touching_padding() {
        for (width, height, out_w, out_h) in [
            (1, 1, 1, 1),
            (13, 7, 13, 7),
            (1081, 1920, 90, 160),
            (2048, 1, 160, 1),
            (1, 4096, 1, 160),
            (800, 600, 160, 120),
        ] {
            let pixel = |x: u32, y: u32| [x as u8, y as u8, (x + y) as u8, 255];
            let row = |y: u32| (0..width).flat_map(move |x| pixel(x, y));
            let packed: Vec<_> = (0..height).flat_map(row).collect();
            let padded: Vec<_> = (0..height).flat_map(|y| row(y).chain([51; 16])).collect();
            let stride = width as usize * 4 + 16;
            let preview = super::sample(width, height, |y| &padded[y * stride..][..stride]);
            assert_eq!(preview, super::bitmap_fallback(width, height, &packed));
            assert_eq!((preview.0, preview.1), (out_w, out_h));
            assert_eq!(preview.2.len(), (out_w * out_h * 4) as usize);
            for y in 0..out_h {
                for x in 0..out_w {
                    let index = ((y * out_w + x) * 4) as usize;
                    let expected = pixel(
                        (2 * x + 1) * width / (2 * out_w),
                        (2 * y + 1) * height / (2 * out_h),
                    );
                    assert_eq!(preview.2[index..index + 4], expected);
                }
            }
        }
    }
}
