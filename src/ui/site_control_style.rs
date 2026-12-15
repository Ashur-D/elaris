// SPDX-License-Identifier: GPL-3.0-only

//! Shared dimensions for the Site Control Centre.

#[cfg(test)]
use elaris_ui::Color;
use elaris_ui::TextStyle;
use elaris_ui::tok::space;

pub(crate) const WIDTH: f32 = 300.0;
/// The panel's padding. Every inner surface is concentric with the panel: its radius is the
/// panel's less this padding.
pub(crate) const PADDING: f32 = space::S2;
pub(crate) const OUTER_RADIUS: f32 = 16.0;
pub(crate) const INNER_RADIUS: f32 = OUTER_RADIUS - PADDING;
/// Where every icon and line of text starts inside the padded panel, so they share one edge.
pub(crate) const INSET: f32 = space::S2;
pub(crate) const ACTION_HEIGHT: f32 = 36.0;
pub(crate) const ACTION_GAP: f32 = space::S1 + space::S1 / 2.0;
pub(crate) const HEADER_HEIGHT: f32 = 44.0;
pub(crate) const ROW_HEIGHT: f32 = 40.0;
/// Rows that cycle a setting are a single line, so they sit tighter than the two-line rows.
pub(crate) const CYCLE_ROW_HEIGHT: f32 = 32.0;
pub(crate) const GLYPH: f32 = 16.0;
pub(crate) const ROW_GLYPH: f32 = 16.0;
pub(crate) const ROW_GAP: f32 = 2.0;
pub(crate) const ICON_GAP: f32 = space::S3 - 2.0;
pub(crate) const SECTION_GAP: f32 = space::S2;
pub(crate) const CAPTION_HEIGHT: f32 = 28.0;
/// A note takes this many lines of its text, so the popover's height doesn't depend on wrapping.
pub(crate) const NOTE_LINES: f32 = 2.0;
pub(crate) const NOTE_LINE_HEIGHT: f32 = 18.0;
pub(crate) const NOTE_HEIGHT: f32 = NOTE_LINES * NOTE_LINE_HEIGHT + SECTION_GAP;
/// The security page's explanation takes this many lines, for the same reason.
pub(crate) const EXPLANATION_HEIGHT: f32 = 3.0 * 16.0;
pub(crate) const TITLE: TextStyle = TextStyle::new(13.0, 600.0).lh(17.0);
pub(crate) const ROW_TITLE: TextStyle = TextStyle::new(13.0, 500.0).lh(17.0);
pub(crate) const SUBTITLE: TextStyle = TextStyle::new(11.5, 400.0).lh(15.0);
pub(crate) const CAPTION: TextStyle = TextStyle::new(11.5, 600.0).lh(15.0);

#[cfg(test)]
mod tests {
    use super::*;

    fn luminance(color: Color) -> f32 {
        let r = elaris_ui::color::srgb_encode(color.r);
        let g = elaris_ui::color::srgb_encode(color.g);
        let b = elaris_ui::color::srgb_encode(color.b);
        0.2126 * r + 0.7152 * g + 0.0722 * b
    }

    fn contrast(a: Color, b: Color) -> f32 {
        let (lighter, darker) = if luminance(a) > luminance(b) {
            (luminance(a), luminance(b))
        } else {
            (luminance(b), luminance(a))
        };
        (lighter + 0.05) / (darker + 0.05)
    }

    fn composite(foreground: Color, background: Color) -> Color {
        Color {
            r: foreground.r * foreground.a + background.r * (1.0 - foreground.a),
            g: foreground.g * foreground.a + background.g * (1.0 - foreground.a),
            b: foreground.b * foreground.a + background.b * (1.0 - foreground.a),
            a: 1.0,
        }
    }

    #[test]
    fn semantic_icons_contrast_with_site_control_surfaces() {
        for dark in [false, true] {
            let theme = super::super::theme::palette(
                dark,
                false,
                100,
                elaris_core::appearance::AccentColor::Blue,
            );
            assert!(contrast(theme.text, theme.overlay_panel) >= 3.0);
            let selected_surface = composite(theme.overlay_selected, theme.overlay_panel);
            assert!(contrast(theme.text_muted, selected_surface) >= 3.0);
        }
    }
}
