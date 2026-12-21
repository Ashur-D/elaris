// SPDX-License-Identifier: GPL-3.0-only

use elaris_ui::{
    App, Availability, Color, Cx, El, OverlayHandle, OverlayInput, OverlayOptions,
    OverlayPlacement, OverlaySpec, WindowHandle, el,
};
use objc2_06::{AnyThread, rc::Retained};
use objc2_app_kit_02::NSScreen;
use objc2_app_kit_06::NSSound;
use objc2_foundation_02::MainThreadMarker;
use objc2_foundation_06::NSData;

use super::window;
use crate::app::AppState;

#[derive(Default)]
pub(crate) struct Launch {
    overlay: Option<OverlayHandle<Glow>>,
    sound: Option<Retained<NSSound>>,
    shadow_to_restore: Option<WindowHandle>,
    waiting_since: Option<f64>,
    started: Option<f64>,
    pub progress: f32,
}

#[derive(Default)]
struct Glow {
    center: [f32; 2],
    progress: f32,
}

impl Launch {
    pub fn showing(&self) -> bool {
        self.started.is_some()
    }

    pub fn install(&mut self, app: &mut App<AppState>) {
        if elaris_ui::is_headless() {
            return;
        }
        let spec =
            OverlaySpec::new("Elaris first launch", (1., 1.), view).options(OverlayOptions {
                input: OverlayInput::None,
                ..Default::default()
            });
        self.overlay = Some(app.overlay(spec, Glow::default()));
        self.sound = NSSound::initWithData(
            NSSound::alloc(),
            &NSData::with_bytes(include_bytes!("../../../assets/first-launch.wav")),
        );
    }

    pub fn advance(&mut self, id: u64, clock: f64) -> bool {
        let Some(overlay) = &self.overlay else {
            return false;
        };
        if overlay.availability() == Availability::Unavailable {
            return false;
        }
        if !self.showing() {
            let Some(handle) =
                crate::app::native_window(id).filter(|_| window::application_active())
            else {
                return clock - *self.waiting_since.get_or_insert(clock) < 0.5;
            };
            let Some((placement, center)) = geometry(&handle) else {
                return false;
            };
            overlay.set_placement(Some(placement));
            overlay.update(move |glow, _| glow.center = center);
            overlay.show();
            if let Some(sound) = &self.sound {
                sound.play();
            }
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
        let progress = (elapsed / 1.4).clamp(0., 1.) as f32;
        self.progress = progress;
        if progress >= 1. {
            return false;
        }
        overlay.update(move |glow, tx| {
            tx.instant();
            glow.progress = progress;
        });
        true
    }
}

impl Drop for Launch {
    fn drop(&mut self) {
        if let Some(sound) = &self.sound {
            sound.stop();
        }
        if let Some(overlay) = &self.overlay {
            overlay.close();
        }
        if let Some(handle) = &self.shadow_to_restore {
            window::with_window(handle, |w| w.setHasShadow(true));
        }
    }
}

fn geometry(handle: &WindowHandle) -> Option<(OverlayPlacement, [f32; 2])> {
    let main = MainThreadMarker::new()?;
    let primary = NSScreen::screens(main).iter().next()?.frame();
    window::with_window(handle, |w| {
        let screen = w.screen()?.frame();
        let frame = w.frame();
        let placement = OverlayPlacement::Rect {
            x: (screen.origin.x - primary.origin.x) as f32,
            y: (primary.origin.y + primary.size.height - screen.origin.y - screen.size.height)
                as f32,
            width: screen.size.width as f32,
            height: screen.size.height as f32,
        };
        let center = [
            ((frame.origin.x + frame.size.width * 0.5 - screen.origin.x) / screen.size.width)
                as f32,
            (1. - (frame.origin.y + frame.size.height * 0.5 - screen.origin.y) / screen.size.height)
                as f32,
        ];
        Some((placement, center))
    })?
}

fn view(glow: &Glow, cx: &mut Cx<Glow>) -> El {
    if cx.system_reduced_motion() || cx.system_reduced_transparency() {
        return el();
    }
    let p = glow.progress;
    let fade = |from: f32, to: f32| {
        let t = ((p - from) / (to - from)).clamp(0., 1.);
        t * t * (3. - 2. * t)
    };
    let dim = fade(0., 0.27) * (1. - fade(0.52, 1.));
    let light = fade(0.05, 0.31) * (1. - fade(0.49, 0.82));
    let charge = fade(0.02, 0.29);
    let pull = fade(0.27, 0.44);
    let release = fade(0.44, 0.83);
    let radius = 70. + 180. * charge - 126. * pull + 350. * release;
    let blue = elaris_ui::color::hex("#416eff").unwrap_or(Color::WHITE);
    let ice = elaris_ui::color::hex("#9addff").unwrap_or(Color::WHITE);
    let mut panel = el()
        .w_full()
        .h_full()
        .a11y_hidden()
        .fill(Color::BLACK.alpha(0.78 * dim))
        .radial_gradient(
            glow.center,
            [radius, radius * 0.88],
            [
                (0., ice.alpha(0.98 * light)),
                (0.23, blue.alpha(0.9 * light)),
                (0.48, blue.alpha(0.4 * light)),
                (0.72, blue.alpha(0.09 * light)),
                (1., Color::TRANSPARENT),
            ],
        );
    let orbit = (1. - pull) * charge;
    let angle = p * 11.;
    for side in [-1., 1.] {
        let flare = if side < 0. { ice } else { blue };
        panel = panel.child(
            el().pin(Some(0.), Some(0.), Some(0.), Some(0.))
                .radial_gradient(
                    glow.center,
                    [148., 122.],
                    [(0., flare.alpha(0.65 * orbit)), (1., Color::TRANSPARENT)],
                )
                .offset(
                    side * orbit * 108. * angle.cos(),
                    side * orbit * 74. * angle.sin(),
                ),
        );
    }
    panel
}
