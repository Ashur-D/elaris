// SPDX-License-Identifier: GPL-3.0-only

use elaris_session::spaces::{SpaceTheme, ThemeMode, ThemePoint};
use std::hash::{BuildHasher, RandomState};

use crate::ui::theme::{CUSTOMIZE_FIELD, CUSTOMIZE_RADII};

pub(super) const PRESETS: [&str; 7] = [
    "Cloud", "Peach", "Sherbet", "Spring", "Pool", "Sorbet", "Aurora",
];

pub(super) fn preset(index: usize, mode: ThemeMode) -> SpaceTheme {
    let (start, end, intensity) = match index {
        0 => ((217, 22), (269, 38), 30),
        1 => ((352, 84), (34, 93), 66),
        2 => ((35, 94), (76, 69), 58),
        3 => ((95, 73), (173, 92), 65),
        4 => ((185, 75), (234, 88), 68),
        6 => ((276, 86), (213, 89), 75),
        _ => {
            return SpaceTheme {
                mode,
                ..SpaceTheme::default()
            };
        }
    };
    SpaceTheme {
        colors: [start, end, end].map(|(hue, saturation)| ThemePoint { hue, saturation }),
        count: if index == 0 { 1 } else { 2 },
        intensity,
        mode,
        ..SpaceTheme::default()
    }
}

const ROTATION: f32 = 26.0;

pub(super) fn position(point: ThemePoint) -> [f32; 2] {
    let (sin, cos) = (f32::from(point.hue) + ROTATION).to_radians().sin_cos();
    let radius = f32::from(point.saturation) / 100.0;
    [
        CUSTOMIZE_FIELD[0] / 2.0 + CUSTOMIZE_RADII[0] * radius * sin,
        CUSTOMIZE_FIELD[1] / 2.0 - CUSTOMIZE_RADII[1] * radius * cos,
    ]
}

pub(super) fn point(x: f32, y: f32) -> ThemePoint {
    let dx = (x - CUSTOMIZE_FIELD[0] / 2.0) / CUSTOMIZE_RADII[0];
    let dy = (y - CUSTOMIZE_FIELD[1] / 2.0) / CUSTOMIZE_RADII[1];
    ThemePoint {
        hue: (dx.atan2(-dy).to_degrees() - ROTATION)
            .round()
            .rem_euclid(360.0) as u16,
        saturation: (dx.hypot(dy).min(1.0) * 100.0).round() as u8,
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Change {
    Preset(usize),
    Mode(ThemeMode),
    Add,
    Remove,
    Shuffle,
    Point(usize, ThemePoint, bool),
    Intensity(u8),
    Noise(u8),
    Reset,
    Cancel,
    Close,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct Mixer {
    pub(crate) theme: Option<SpaceTheme>,
    pub(super) dragging: Option<usize>,
    pub(super) rolls: u32,
}

impl Mixer {
    pub(crate) fn new(theme: Option<SpaceTheme>) -> Self {
        Self {
            theme,
            ..Self::default()
        }
    }

    pub(crate) fn apply(&mut self, change: Change) {
        let mut mix = self.theme.unwrap_or_default();
        mix.noise_only =
            matches!(change, Change::Noise(_)) && (self.theme.is_none() || mix.noise_only);
        self.dragging = None;
        match change {
            Change::Preset(i) => {
                mix = SpaceTheme {
                    noise: mix.noise,
                    ..preset(i, mix.mode)
                }
            }
            Change::Mode(mode) => mix.mode = mode,
            Change::Point(index, point, down) => {
                mix.colors[index] = point;
                self.dragging = down.then_some(index);
            }
            Change::Intensity(value) => mix.intensity = value.min(100),
            Change::Noise(value) => mix.noise = value.min(100),
            Change::Add => {
                let hue = mix.colors[0].hue;
                match mix.count {
                    1 => {
                        mix.colors[1] = ThemePoint {
                            hue: (hue + 120) % 360,
                            saturation: 78,
                        }
                    }
                    2 => {
                        mix.colors[2] = mix.colors[1];
                        mix.colors[1] = ThemePoint {
                            hue: (hue + 55) % 360,
                            saturation: 42,
                        };
                    }
                    _ => return,
                }
                mix.count += 1;
            }
            Change::Remove => {
                if mix.count == 3 {
                    mix.colors[1] = mix.colors[2];
                }
                mix.count = mix.count.saturating_sub(1).max(1);
            }
            Change::Shuffle => {
                let seed = RandomState::new().hash_one(self.rolls);
                let hue = (mix.colors[0].hue + 40 + (seed % 280) as u16) % 360;
                mix.colors = [(0, 82), (58, 58), (100 + ((seed >> 16) % 76) as u16, 85)].map(
                    |(offset, saturation)| ThemePoint {
                        hue: (hue + offset) % 360,
                        saturation,
                    },
                );
                mix.count = 3;
                mix.intensity = 56 + ((seed >> 32) % 23) as u8;
                self.rolls = self.rolls.wrapping_add(1);
            }
            Change::Reset => {
                self.theme = None;
                return;
            }
            Change::Close | Change::Cancel => return,
        }
        self.theme = Some(mix);
    }
}
