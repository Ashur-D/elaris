// SPDX-License-Identifier: GPL-3.0-only

//! The colours a favicon lends to the border of its favourite tile.

use elaris_ui::Color;
use elaris_ui::color::srgb_decode;

/// The colour near each corner of a favicon.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct FaviconColors {
    pub(crate) top_left: Color,
    pub(crate) top_right: Color,
    pub(crate) bottom_left: Color,
    pub(crate) bottom_right: Color,
}

/// How far from the centre each corner's colour is taken, and how widely it blends in what is
/// around it, where the favicon's edges are at 1.
const CORNER: f32 = 0.7;
const SPREAD: f32 = 0.35;
/// The difference between a pixel's strongest and weakest channel up to which it counts as grey.
const GREY: f32 = 0.1;
/// A favicon counts as grey altogether when its coloured pixels are fainter than this on average,
/// or fill less than this share of it.
const COLORLESS: f32 = 0.01;
const SPECK: f32 = 0.005;
/// The most pixels read along each side. Larger favicons are sampled.
const SAMPLES: u32 = 64;

impl FaviconColors {
    /// The colours of straight-alpha `rgba` pixels, or none for a favicon with nothing to see or
    /// only greys. Stronger colours count for more, so a white background or a black outline
    /// does not dull them.
    pub(crate) fn of(width: u32, height: u32, rgba: &[u8]) -> Option<Self> {
        let size = (width as usize)
            .checked_mul(height as usize)?
            .checked_mul(4)?;
        if size == 0 || rgba.len() < size {
            return None;
        }
        let samples = |side: u32| {
            let step = side.div_ceil(SAMPLES);
            (step / 2..side).step_by(step as usize)
        };
        // Each corner's red, green, blue and weight.
        let mut corners = [[0.0f32; 4]; 4];
        let (mut colorfulness, mut colored, mut coverage) = (0.0, 0.0, 0.0);
        for y in samples(height) {
            for x in samples(width) {
                let start = (y as usize * width as usize + x as usize) * 4;
                let &[red, green, blue, alpha] = rgba.get(start..start + 4)? else {
                    return None;
                };
                let strongest = f32::from(red.max(green).max(blue)) / 255.0;
                let weakest = f32::from(red.min(green).min(blue)) / 255.0;
                let alpha = f32::from(alpha) / 255.0;
                let chroma = (strongest - weakest - GREY).max(0.0);
                coverage += alpha;
                colorfulness += alpha * chroma;
                if alpha * chroma <= 0.0 {
                    continue;
                }
                colored += alpha;
                let color =
                    [red, green, blue].map(|channel| srgb_decode(f32::from(channel) / 255.0));
                let place = |at: u32, side: u32| (at as f32 + 0.5) / side as f32 * 2.0 - 1.0;
                let (across, down) = (place(x, width), place(y, height));
                for (corner, [left, top]) in corners.iter_mut().zip([
                    [-CORNER, -CORNER],
                    [CORNER, -CORNER],
                    [-CORNER, CORNER],
                    [CORNER, CORNER],
                ]) {
                    let distance = (across - left).powi(2) + (down - top).powi(2);
                    let near = (-distance / (2.0 * SPREAD * SPREAD)).exp();
                    let weight = alpha * chroma * chroma * near;
                    for (sum, channel) in corner.iter_mut().zip(color) {
                        *sum += weight * channel;
                    }
                    corner[3] += weight;
                }
            }
        }
        if colored <= 0.0 || colored / coverage < SPECK || colorfulness / colored < COLORLESS {
            return None;
        }
        let [top_left, top_right, bottom_left, bottom_right] =
            corners.map(|[r, g, b, weight]| Color {
                r: r / weight,
                g: g / weight,
                b: b / weight,
                a: 1.0,
            });
        Some(Self {
            top_left,
            top_right,
            bottom_left,
            bottom_right,
        })
    }

    /// Changes every corner's colour by `change`.
    pub(crate) fn map(self, change: impl Fn(Color) -> Color) -> Self {
        Self {
            top_left: change(self.top_left),
            top_right: change(self.top_right),
            bottom_left: change(self.bottom_left),
            bottom_right: change(self.bottom_right),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const PURPLE: [u8; 4] = [92, 88, 240, 255];
    const RED: [u8; 4] = [226, 30, 40, 255];
    const WHITE: [u8; 4] = [255, 255, 255, 255];
    const CLEAR: [u8; 4] = [0, 0, 0, 0];

    fn colors(side: u32, pixel: impl Fn(u32, u32) -> [u8; 4]) -> Option<FaviconColors> {
        let rgba: Vec<u8> = (0..side * side)
            .flat_map(|at| pixel(at % side, at / side))
            .collect();
        FaviconColors::of(side, side, &rgba)
    }

    fn corners(colors: FaviconColors) -> [Color; 4] {
        [
            colors.top_left,
            colors.top_right,
            colors.bottom_left,
            colors.bottom_right,
        ]
    }

    /// Whether `color` is `rgb`, give or take rounding.
    fn is(color: Color, [r, g, b, _]: [u8; 4]) -> bool {
        [(color.r, r), (color.g, g), (color.b, b)]
            .into_iter()
            .all(|(have, want)| (have - srgb_decode(f32::from(want) / 255.0)).abs() < 0.01)
    }

    #[test]
    fn a_badge_colours_its_own_corner() {
        let found = colors(32, |x, y| if x >= 16 && y >= 16 { RED } else { PURPLE }).unwrap();
        assert!(found.top_left.b > 3.0 * found.top_left.r);
        assert!(found.bottom_right.r > 3.0 * found.bottom_right.b);
    }

    #[test]
    fn one_colour_goes_all_round_whatever_surrounds_it() {
        for around in [CLEAR, WHITE, [0, 0, 0, 255], [120, 120, 124, 255]] {
            let found = colors(32, |x, y| {
                if (12..20).contains(&x) && (12..20).contains(&y) {
                    RED
                } else {
                    around
                }
            })
            .unwrap();
            assert!(
                corners(found).into_iter().all(|color| is(color, RED)),
                "{around:?}"
            );
        }
    }

    #[test]
    fn a_small_mark_counts_but_a_speck_or_a_faint_tint_does_not() {
        let mark = |size: u32, color: [u8; 4], around: [u8; 4]| {
            colors(
                32,
                move |x, y| {
                    if x < size && y < size { color } else { around }
                },
            )
        };
        for around in [WHITE, [0, 0, 0, 255], [120, 120, 124, 255]] {
            let found = mark(3, RED, around).unwrap();
            assert!(corners(found).into_iter().all(|color| is(color, RED)));
            assert_eq!(mark(1, RED, around), None);
        }
        assert_eq!(mark(32, [200, 200, 173, 255], WHITE), None);
    }

    #[test]
    fn grey_and_unseen_favicons_have_no_colours() {
        for pixel in [
            CLEAR,
            WHITE,
            [0, 0, 0, 255],
            [36, 41, 47, 255],
            [255, 0, 0, 0],
        ] {
            assert_eq!(colors(16, |_, _| pixel), None, "{pixel:?}");
        }
        assert_eq!(FaviconColors::of(0, 0, &[]), None);
        let short = RED.repeat(65 * 64);
        assert_eq!(FaviconColors::of(65, 65, &short), None, "a row is missing");
    }

    #[test]
    fn size_makes_no_difference() {
        for (width, height) in [(129, 1), (1, 512), (512, 4)] {
            let rgba = PURPLE.repeat((width * height) as usize);
            assert!(FaviconColors::of(width, height, &rgba).is_some());
        }
        for side in [1, 2, 16, 63, 65, 256] {
            let found = colors(side, |_, _| PURPLE).unwrap();
            assert!(
                corners(found).into_iter().all(|color| is(color, PURPLE)),
                "{side}"
            );
        }
    }
}
