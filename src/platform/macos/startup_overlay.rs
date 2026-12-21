// SPDX-License-Identifier: GPL-3.0-only

use elaris_ui::WindowHandle;
use objc2_05::{msg_send, rc::Retained};
use objc2_06::{AnyThread, rc::autoreleasepool};
use objc2_app_kit_02::{
    NSBackingStoreType, NSColor, NSScreen, NSWindow, NSWindowAnimationBehavior,
    NSWindowOrderingMode, NSWindowStyleMask, NSWorkspace,
};
use objc2_app_kit_06::NSSound;
use objc2_foundation_02::MainThreadMarker;
use objc2_foundation_06::NSData;
use std::{sync::mpsc, time::Duration};

use super::window;

const TIMELINE_FPS: f64 = 60.;

pub(crate) fn window_size(minimum: (f32, f32)) -> (f32, f32) {
    let mut width = 1280.;
    if !elaris_ui::is_headless()
        && let Some(screen) = MainThreadMarker::new().and_then(NSScreen::mainScreen)
    {
        let area = screen.visibleFrame().size;
        width = (area.width as f32 - 48.)
            .min((area.height as f32 - 48.) * 1.6)
            .min(width);
    }
    (
        width.round().max(minimum.0),
        (width / 1.6).round().max(minimum.1),
    )
}

#[derive(Default)]
pub(crate) struct Launch {
    backdrop: Option<Retained<NSWindow>>,
    music: Option<mpsc::Sender<()>>,
    shadow_to_restore: Option<WindowHandle>,
    waiting_since: Option<f64>,
    started: Option<f64>,
    pub frame: f32,
}

impl Launch {
    pub fn showing(&self) -> bool {
        self.started.is_some()
    }

    pub fn advance(&mut self, id: u64, clock: f64) -> bool {
        if !self.showing() && !elaris_ui::is_headless() {
            let Some(handle) =
                crate::app::native_window(id).filter(|_| window::application_active())
            else {
                return clock - *self.waiting_since.get_or_insert(clock) < 0.5;
            };
            self.backdrop = window::with_window(&handle, backdrop).flatten();
            self.music = start_music();
            if window::with_window(&handle, |w| {
                let shadow = w.hasShadow();
                w.setHasShadow(false);
                shadow
            }) == Some(true)
            {
                self.shadow_to_restore = Some(handle);
            }
        }
        let elapsed = clock - *self.started.get_or_insert(clock);
        self.frame = (elapsed * TIMELINE_FPS) as f32;
        if self.frame >= 266. {
            self.restore_shadow();
        }
        if let Some(panel) = &self.backdrop {
            if self.frame >= 447. {
                panel.orderOut(None);
                self.backdrop = None;
            } else {
                unsafe { panel.setAlphaValue(dim(self.frame).into()) };
            }
        }
        self.frame < 600.
    }

    fn restore_shadow(&mut self) {
        if let Some(handle) = self.shadow_to_restore.take() {
            window::with_window(&handle, |w| w.setHasShadow(true));
        }
    }
}

impl Drop for Launch {
    fn drop(&mut self) {
        if let Some(panel) = &self.backdrop {
            panel.orderOut(None);
        }
        self.restore_shadow();
    }
}

fn backdrop(owner: &NSWindow) -> Option<Retained<NSWindow>> {
    let main = MainThreadMarker::new()?;
    let screen = owner.screen()?;
    unsafe {
        let workspace = NSWorkspace::sharedWorkspace();
        let reduced: bool = msg_send![&workspace, accessibilityDisplayShouldReduceTransparency];
        if reduced {
            return None;
        }
        let panel = NSWindow::initWithContentRect_styleMask_backing_defer(
            main.alloc(),
            screen.frame(),
            NSWindowStyleMask::Borderless,
            NSBackingStoreType::NSBackingStoreBuffered,
            false,
        );
        panel.setReleasedWhenClosed(false);
        panel.setAnimationBehavior(NSWindowAnimationBehavior::None);
        panel.setExcludedFromWindowsMenu(true);
        panel.setHidesOnDeactivate(true);
        panel.setIgnoresMouseEvents(true);
        panel.setHasShadow(false);
        panel.setBackgroundColor(Some(&NSColor::blackColor()));
        panel.setAlphaValue(0.);
        panel.orderWindow_relativeTo(NSWindowOrderingMode::NSWindowBelow, owner.windowNumber());
        Some(panel)
    }
}

fn dim(frame: f32) -> f32 {
    let t = (frame / 82.).min((447. - frame) / 139.).clamp(0., 1.);
    0.87 * t * t * (3. - 2. * t)
}

fn start_music() -> Option<mpsc::Sender<()>> {
    let (lifetime, stopped) = mpsc::channel();
    let start = std::time::Instant::now();
    std::thread::Builder::new()
        .name("first-launch-music".into())
        .spawn(move || {
            autoreleasepool(|_| {
                let data = NSData::with_bytes(include_bytes!("../../../assets/first-launch.m4a"));
                let Some(sound) = NSSound::initWithData(NSSound::alloc(), &data) else {
                    return;
                };
                if !matches!(stopped.try_recv(), Err(mpsc::TryRecvError::Empty)) || !sound.play() {
                    return;
                }
                sound.setCurrentTime(start.elapsed().as_secs_f64());
                let _ = stopped.recv_timeout(Duration::from_secs_f64(sound.duration()));
                sound.stop();
            });
        })
        .ok()?;
    Some(lifetime)
}
