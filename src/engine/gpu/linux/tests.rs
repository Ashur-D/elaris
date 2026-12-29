// SPDX-License-Identifier: GPL-3.0-only

use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

use super::super::{Completion, GpuSurface, RuneFrame};

#[test]
fn unit_tests_do_not_require_gpu_presentation() {
    assert_eq!(super::frame_mode(), super::FrameMode::Bitmap);
}

#[test]
fn desktop_frame_failures_are_not_software_opt_ins() {
    use super::{FrameMode, select_frames};
    let unused = || panic!("unexpected GPU probe");
    for (wayland, x11) in [(false, true), (true, false), (true, true)] {
        assert_eq!(
            select_frames(wayland, x11, false, || true, || false),
            FrameMode::Unavailable
        );
        assert_eq!(
            select_frames(wayland, x11, false, || true, || true),
            FrameMode::Gpu
        );
        assert_eq!(
            select_frames(wayland, x11, true, unused, unused),
            FrameMode::Bitmap
        );
    }
    assert_eq!(
        select_frames(true, true, false, || false, unused),
        FrameMode::Unavailable
    );
    assert_eq!(
        select_frames(false, false, false, unused, unused),
        FrameMode::Bitmap
    );
}

#[test]
fn an_import_error_from_before_retry_cannot_stop_the_new_frames() {
    let gpu = GpuSurface::new();
    let linux = gpu.linux();
    let read = |serial| {
        linux.completion.rune_submitted(serial);
        RuneFrame {
            linux: linux.clone(),
            serial,
        }
    };
    let previous = read(4);
    gpu.fail_presentation(5);
    gpu.retry_presentation(false);
    let current = read(6);
    previous.import_failed();
    drop(previous);
    assert!(!gpu.feedback().rune_failed);
    assert_eq!(gpu.completed(), 5);
    current.import_failed();
    drop(current);
    assert!(gpu.feedback().rune_failed);
    assert_eq!(gpu.completed(), 6);
}

#[test]
fn failed_presentation_retires_only_stores_without_readers() {
    let gpu = GpuSurface::new();
    let linux = gpu.linux();
    assert!(linux.completion.display(7));
    linux.completion.wayland_submitted(7);
    linux.completion.rune_submitted(8);
    gpu.fail_presentation(9);
    assert!(gpu.presentation_failed());
    assert!(!gpu.shows_bitmap());
    assert_eq!(gpu.completed(), 6);
    linux.completion.wayland_finished(7);
    assert_eq!(gpu.completed(), 7);
    linux.completion.rune_finished(8);
    assert_eq!(gpu.completed(), 9);
    gpu.retry_presentation(false);
    assert!(!gpu.presentation_failed());
    assert!(!linux.completion.display(9));
    assert!(linux.completion.display(10));
}

#[test]
fn x11_tries_vulkan_without_wayland_feedback() {
    let unasked = || panic!("X11 has no Wayland modifier list");
    assert!(super::wants_dmabufs(false, true, false, unasked));
    assert!(!super::wants_dmabufs(false, false, false, unasked));
    assert!(!super::wants_dmabufs(false, true, true, unasked));
    assert!(super::wants_dmabufs(true, true, false, || true));
    assert!(!super::wants_dmabufs(true, true, false, || false));
    assert!(!super::wants_dmabufs(true, true, true, unasked));
}

fn counted_surface() -> (GpuSurface, Arc<AtomicU64>) {
    let gpu = GpuSurface::new();
    let wakes = Arc::new(AtomicU64::new(0));
    let counted = wakes.clone();
    gpu.on_completed(move || {
        counted.fetch_add(1, Ordering::Relaxed);
    });
    (gpu, wakes)
}

#[test]
fn a_late_window_import_error_cannot_disable_a_starting_wayland_page() {
    let gpu = GpuSurface::new();
    let linux = gpu.linux();
    linux.hosted.store(true, Ordering::Release);
    linux.rune_failed.store(true, Ordering::Release);
    assert!(!gpu.feedback().rune_failed);
    gpu.set_hosted(false);
    assert!(!gpu.feedback().rune_failed);
    linux.rune_failed.store(true, Ordering::Release);
    assert!(gpu.feedback().rune_failed);
}

#[test]
fn feedback_consumes_import_failures_once_and_ignores_old_views() {
    let gpu = GpuSurface::new();
    let old = gpu.linux();
    old.rune_failed.store(true, Ordering::Release);
    gpu.complete_bitmap(4);
    let feedback = gpu.feedback();
    assert!(feedback.rune_failed);
    assert!(!feedback.host_failed);
    assert_eq!(feedback.completed, 4);
    assert_eq!(feedback.buffer_ready, None);
    assert!(!gpu.feedback().rune_failed);

    gpu.begin_view();
    old.rune_failed.store(true, Ordering::Release);
    let feedback = gpu.feedback();
    assert!(!feedback.rune_failed);
    assert_eq!(feedback.completed, 0);
}

#[test]
fn a_finished_bitmap_wakes_once_and_respects_outstanding_readers() {
    let (gpu, wakes) = counted_surface();
    let linux = gpu.linux();
    gpu.complete_bitmap(8);
    assert_eq!(gpu.completed(), 8);
    assert_eq!(wakes.load(Ordering::Relaxed), 1);
    linux.completion.rune_submitted(9);
    linux.completion.wayland_submitted(10);
    gpu.complete_bitmap(11);
    assert_eq!(gpu.completed(), 8);
    assert_eq!(wakes.load(Ordering::Relaxed), 1);
    linux.completion.rune_finished(9);
    assert_eq!(gpu.completed(), 9);
    linux.completion.wayland_finished(10);
    assert_eq!(gpu.completed(), 11);
    gpu.complete_bitmap(11);
    assert_eq!(wakes.load(Ordering::Relaxed), 3);
}

#[test]
fn evicting_a_hidden_frame_waits_for_wayland_and_keeps_the_newest_frame() {
    let gpu = GpuSurface::new();
    let linux = gpu.linux();
    assert!(linux.completion.display(8));
    linux.completion.wayland_submitted(8);
    assert!(gpu.evict(10));
    assert_eq!(gpu.completed(), 7);
    linux.completion.wayland_finished(8);
    assert_eq!(gpu.completed(), 9);
    gpu.release_outdated(12);
    assert_eq!(gpu.completed(), 11);
    assert!(linux.completion.display(12));
}

#[test]
fn finishing_a_rune_read_wakes_once_even_when_the_display_holds_the_frame() {
    let (gpu, wakes) = counted_surface();
    let linux = gpu.linux();
    let read = |serial| {
        linux.completion.rune_submitted(serial);
        RuneFrame {
            linux: linux.clone(),
            serial,
        }
    };
    drop(read(1));
    assert_eq!(gpu.completed(), 1);
    assert_eq!(wakes.load(Ordering::Relaxed), 1);
    assert!(linux.completion.display(2));
    drop(read(2));
    assert_eq!(gpu.completed(), 1);
    assert_eq!(wakes.load(Ordering::Relaxed), 2);
}

#[test]
fn wayland_watermarks_are_inclusive_and_keep_newer_readers() {
    let completion = Completion::default();
    for serial in [3, 3, 5, u64::MAX] {
        completion.wayland_submitted(serial);
    }
    completion.wayland_finished(3);
    assert_eq!(completion.completed(), 4);
    completion.wayland_finished(2);
    assert_eq!(completion.completed(), 4);
    completion.wayland_finished(5);
    assert_eq!(completion.completed(), u64::MAX - 1);
    completion.wayland_finished(u64::MAX);
    assert_eq!(completion.completed(), u64::MAX);
}
