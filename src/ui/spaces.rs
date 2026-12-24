// SPDX-License-Identifier: GPL-3.0-only

use elaris_session::spaces::Space;
use elaris_ui::tok::type_;
use elaris_ui::{El, el, icon, text};

mod creator;
mod editor;
mod fields;

pub(super) use creator::view as creator;
pub(super) use editor::view as editor;

use super::components::identity::{DISC_ALPHA, Resolved, resolve};
use super::theme;

/// How much stronger the badge of the space on screen is tinted than the others.
const ACTIVE_DISC_ALPHA: f32 = 0.38;
/// The glyph's share of the badge.
const GLYPH_SHARE: f32 = 0.58;

pub(super) fn look_of(space: &Space) -> Resolved {
    resolve(space.icon.as_deref())
}

/// The space's first letter, uppercased, for a space with no icon.
fn initial(space: &Space) -> String {
    space
        .name
        .chars()
        .find(|c| c.is_alphanumeric())
        .map(|c| c.to_uppercase().collect())
        .unwrap_or_else(|| "•".into())
}

/// A round badge `size` wide. The space on screen is ringed and tinted more. Hidden from
/// assistive technology: the button or field around it carries the name.
fn badge(space: &Space, theme: &theme::Theme, active: bool, reduced: bool, size: f32) -> El {
    let look = look_of(space);
    let color = theme.icon;
    let tint = if active {
        ACTIVE_DISC_ALPHA
    } else {
        DISC_ALPHA
    };
    let mut disc = el()
        .key(format!("space-badge-{}", space.id.raw()))
        .size(size, size)
        .radius(size / 2.0)
        .fill(color.alpha(tint))
        .center()
        .a11y_hidden();
    if active {
        disc = disc.border(theme::SPACE_RING_WIDTH, color);
    }
    let glyph = match look.icon {
        Some(glyph) => icon(glyph, size * GLYPH_SHARE).color(color),
        None => text(initial(space))
            .font(type_::TITLE)
            .color(color)
            .single_line(),
    };
    disc.child(
        glyph
            .key(format!(
                "glyph-{}",
                space.icon.as_deref().unwrap_or("initial")
            ))
            .transition(theme::glyph_morph(reduced))
            .animated_changes(),
    )
}
