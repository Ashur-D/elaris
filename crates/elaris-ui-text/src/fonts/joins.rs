//! Whether neighbouring letters touch: in a script that joins them, or in a face that sets them
//! so close that they share pixels, as handwriting does.

use skrifa::MetadataProvider;
use skrifa::instance::{LocationRef, Size};

use crate::raster::macos::smoothing::radius_for_bucket;
use crate::*;

/// Letters nearer than this (device px) count as touching. Two that share a pixel cover at most
/// half of it between them at this distance, so blending it twice hardly shows.
const APART: f32 = 0.5;

/// Whether `c` is in a script whose letters join, or stack and reorder across graphemes: Arabic,
/// Syriac, N'Ko, Mandaic, Mongolian, Adlam, Hanifi Rohingya, the Indic scripts and Tibetan,
/// Myanmar, Khmer and the other Brahmic scripts of Southeast Asia.
pub(crate) fn joins(c: char) -> bool {
    matches!(c as u32, 0x0600..=0x08FF | 0x0900..=0x0DFF | 0x0F00..=0x0FFF | 0x1000..=0x109F | 0x1780..=0x18AF
        | 0x1A00..=0x1AAF | 0x1B00..=0x1C4F | 0xA800..=0xA8FF | 0xA980..=0xAAFF | 0xABC0..=0xABFF | 0xFB50..=0xFDFF
        | 0xFE70..=0xFEFF | 0x10D00..=0x10D3F | 0x11000..=0x11FFF | 0x1E900..=0x1E95F)
}

/// The least space, in ems, that a plain Latin letter of `font` leaves beside its like: below
/// zero in a handwriting face, next to nothing in a tight serif. Infinite in a face without them.
pub(crate) fn letter_space(font: &FontRef<'_>) -> f32 {
    let (size, location) = (Size::unscaled(), LocationRef::default());
    let (letters, glyphs) = (font.charmap(), font.glyph_metrics(size, location));
    let em = f32::from(font.metrics(size, location).units_per_em);
    let space = |c: char| {
        let glyph = letters.map(c)?;
        let ink = glyphs.bounds(glyph)?;
        Some((glyphs.advance_width(glyph)? + ink.x_min - ink.x_max) / em)
    };
    "aemnu".chars().filter_map(space).fold(f32::INFINITY, f32::min)
}

impl TextSystem {
    /// Whether neighbouring letters on `lines` of `layout` can share pixels when it is drawn at
    /// `k` times its size with `tracking` device px between them: `words`, what those lines say,
    /// are in a script that joins them, or a face leaves too little space. With font smoothing
    /// on, as on a Mac, letters are drawn fatter and leave less of it.
    pub fn letters_touch(
        &mut self,
        words: &[&str],
        layout: &Layout<Ink>,
        lines: std::ops::Range<usize>,
        k: f32,
        tracking: f32,
    ) -> bool {
        if words.iter().any(|w| !w.is_ascii() && w.chars().any(joins)) {
            return true;
        }
        let grows = self.apple.pipeline().dilate;
        lines.filter_map(|at| layout.get(at)).flat_map(|line| line.runs()).any(|run| {
            let (font, size) = (run.font(), run.font_size());
            let space = *self.letter_spaces.entry((font.data.id(), font.index)).or_insert_with(|| {
                FontRef::from_index(font.data.as_ref(), font.index).map_or(f32::INFINITY, |f| letter_space(&f))
            });
            // By the most a colour can make it.
            let grown = if grows { 2.0 * radius_for_bucket(f64::from(size * k), 4) as f32 } else { 0.0 };
            !is_hidden_size(size) && space * size * k + tracking - grown < APART
        })
    }
}

#[cfg(test)]
#[path = "joins_tests.rs"]
mod tests;
