// SPDX-License-Identifier: GPL-3.0-only

use super::{DARK_BELOW_LIGHTNESS, Theme, WEBPAGE_COLOR_MOTION};
use crate::app::AppState;
use elaris_session::spaces::ThemeMode;
use elaris_ui::{Animated, Color, El, Live, Spring, Tx};
use std::cell::{Cell, OnceCell, RefCell};

#[derive(Default)]
pub(crate) struct WebpageTint {
    layers: OnceCell<Box<Layers>>,
    frame_start: f64,
    clock: f64,
}

struct Layers {
    color: Live<Color>,
    opacity: Live<f32>,
    peek: OnceCell<Live<Color>>,
    lightness: RefCell<Animated<f32>>,
    dark: Cell<bool>,
}

impl WebpageTint {
    pub(crate) fn active(&self) -> bool {
        self.layers.get().is_some()
    }

    pub(crate) fn poll(&mut self, clock: f64, tx: &mut Tx) -> bool {
        if clock != self.clock {
            const MAX_FRAME_GAP: f64 = 0.05;
            self.frame_start = if clock - self.clock > MAX_FRAME_GAP {
                clock
            } else {
                self.clock
            };
            self.clock = clock;
        }
        let Some(layers) = self.layers.get_mut() else {
            return false;
        };
        let dark = layers.lightness.get_mut().sample(clock) < DARK_BELOW_LIGHTNESS;
        if dark == layers.dark.get() {
            return false;
        }
        tx.color_motion(Spring::NONE);
        true
    }

    pub(in crate::ui) fn present(&self, state: &AppState, theme: &mut Theme, system_dark: bool) {
        let base = theme.window.alpha(1.0);
        let layers = self.layers.get_or_init(|| {
            Box::new(Layers {
                color: Live::new(base),
                opacity: Live::new(theme.window.a),
                peek: OnceCell::new(),
                lightness: RefCell::new(Animated::new(base.to_oklab()[0])),
                dark: Cell::new(theme.dark),
            })
        });
        let mut lightness = layers.lightness.borrow_mut();
        if state.reduced_motion() {
            layers.opacity.snap(theme.window.a);
            if layers.color.snap(base) {
                lightness.set(base.to_oklab()[0]);
            }
        } else {
            layers.opacity.set(theme.window.a);
            if layers.color.set(base) {
                lightness.animate_to(base.to_oklab()[0], WEBPAGE_COLOR_MOTION, self.frame_start);
            }
        }
        let dark = lightness.sample(self.clock) < DARK_BELOW_LIGHTNESS;
        layers.dark.set(dark);
        if dark == theme.dark {
            return;
        }
        let mut chrome = if let Some(mut mix) = state.color_mix() {
            mix.mode = if dark {
                ThemeMode::Dark
            } else {
                ThemeMode::Light
            };
            super::for_mix(&state.settings, mix, system_dark)
        } else {
            super::for_settings(&state.settings, dark)
        };
        chrome.window = theme.window;
        chrome.wash = theme.wash;
        chrome.page = theme.page;
        *theme = chrome;
    }

    pub(in crate::ui) fn base(&self, layer: El) -> El {
        if let Some(layers) = self.layers.get() {
            layer.live_fill(layers.color.smooth(WEBPAGE_COLOR_MOTION))
        } else {
            layer
        }
    }

    pub(in crate::ui) fn window(&self, layer: El) -> El {
        if let Some(layers) = self.layers.get() {
            self.base(layer)
                .live_opacity(layers.opacity.smooth(WEBPAGE_COLOR_MOTION))
        } else {
            layer
        }
    }

    pub(in crate::ui) fn peek(&self, panel: El, color: Color, reduced_motion: bool) -> El {
        let Some(layers) = self.layers.get() else {
            return panel;
        };
        let tint = layers.peek.get_or_init(|| Live::new(color));
        if reduced_motion {
            tint.snap(color);
        } else {
            tint.set(color);
        }
        panel.live_fill(tint.smooth(WEBPAGE_COLOR_MOTION))
    }
}
