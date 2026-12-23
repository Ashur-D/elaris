// SPDX-License-Identifier: GPL-3.0-only

use elaris::ladybird::Frame;
use std::time::{Duration, Instant};

#[derive(Default)]
pub(super) struct BitmapSpare {
    bytes: Vec<u8>,
    deadline: Option<Instant>,
}

impl BitmapSpare {
    const MAX_BYTES: usize = 16 * 1024 * 1024;
    const IDLE: Duration = Duration::from_millis(200);

    pub(super) fn take(&mut self, frame: &Frame) -> Vec<u8> {
        let bytes = std::mem::take(self).bytes;
        if frame.stride.checked_mul(frame.height as usize) == Some(bytes.len()) {
            bytes
        } else {
            Vec::new()
        }
    }

    pub(super) fn recycle(&mut self, bytes: Vec<u8>, size: usize) {
        if bytes.len() == size && size != 0 && bytes.capacity() <= Self::MAX_BYTES {
            self.bytes = bytes;
            self.deadline = Some(Instant::now() + Self::IDLE);
        } else {
            *self = Self::default();
        }
    }

    pub(super) fn idle_timeout(&mut self) -> Option<Duration> {
        let left = self.deadline?.saturating_duration_since(Instant::now());
        if left.is_zero() {
            *self = Self::default();
            return None;
        }
        Some(left)
    }

    pub(super) fn retained_bytes(&self) -> usize {
        self.bytes.capacity()
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn bitmap_spare_keeps_only_matching_unborrowed_storage_until_idle() {
        use super::*;
        use elaris_ui::Pixels;

        let frame = Frame {
            width: 2,
            height: 1,
            stride: 8,
            damage: [0; 4],
            serial: 1,
            scale: 1.0,
        };
        let mut spare = BitmapSpare::default();
        let pixels = Pixels::new();
        let original = vec![1; 8];
        let address = original.as_ptr();
        pixels.set(2, 1, original);
        spare.recycle(pixels.replace(2, 1, vec![2; 8]), 8);
        let reused = spare.take(&frame);
        assert_eq!(reused.as_ptr(), address);
        assert_eq!(spare.idle_timeout(), None);
        pixels
            .with_rgba(|_, _, borrowed| {
                spare.recycle(pixels.replace(2, 1, vec![3; 8]), 8);
                assert_eq!(borrowed, [2; 8]);
                assert_eq!(spare.idle_timeout(), None);
            })
            .unwrap();
        spare.recycle(vec![0; 8], 4);
        assert_eq!(spare.retained_bytes(), 0);
        spare.recycle(vec![0; 8], 8);
        assert!(spare.take(&Frame { height: 2, ..frame }).is_empty());
        let mut oversized = Vec::with_capacity(BitmapSpare::MAX_BYTES + 1);
        oversized.resize(8, 0);
        spare.recycle(oversized, 8);
        assert_eq!(spare.retained_bytes(), 0);
        spare.recycle(vec![0; 8], 8);
        assert_eq!(spare.retained_bytes(), 8);
        spare.deadline = Some(Instant::now());
        assert_eq!(spare.idle_timeout(), None);
        assert_eq!(spare.retained_bytes(), 0);
    }
}
