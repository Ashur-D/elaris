// SPDX-License-Identifier: GPL-3.0-only

use elaris_core::profiles::ProfileInfo;
use elaris_ui::{Color, El, Icon, el, icon};

mod editor;
pub(super) use editor::view as editor;

use super::components::identity::{DISC_ALPHA, resolve};
use super::theme::{self, Theme};

/// A badge's diameter in the sidebar and the profile menu, its glyph, and the dot that marks a
/// profile with an open window.
const BADGE: f32 = 20.0;
const BADGE_GLYPH: f32 = 12.0;
const OPEN_DOT: f32 = 6.0;
/// What a profile is shown as.
#[derive(Clone, Copy)]
struct Look {
    icon: &'static Icon,
}

fn look_of(profile: &ProfileInfo) -> Look {
    let look = resolve(profile.icon.as_deref());
    Look {
        icon: look.icon.unwrap_or(&super::icons::PERSON),
    }
}

/// A round badge of the profile's glyph on a tint of its colour. `open` adds a small dot for a
/// profile that has a window open. Hidden from assistive technology: the name beside it, or the
/// row's own label, carries the meaning.
pub(super) fn badge(profile: &ProfileInfo, open: bool, theme: &Theme, reduced: bool) -> El {
    disc(profile, open, theme, reduced, BADGE)
}

fn disc(profile: &ProfileInfo, open: bool, theme: &Theme, reduced: bool, size: f32) -> El {
    let look = look_of(profile);
    let color = theme.icon;
    let mut badge = el()
        .key(format!("profile-badge-{}", profile.id.raw()))
        .size(size, size)
        .radius(size / 2.0)
        .fill(Color {
            a: DISC_ALPHA,
            ..color
        })
        .center()
        .a11y_hidden()
        .child(
            icon(look.icon, size * BADGE_GLYPH / BADGE)
                .key(format!(
                    "glyph-{}",
                    profile.icon.as_deref().unwrap_or("person")
                ))
                .transition(theme::glyph_morph(reduced))
                .animated_changes()
                .color(color),
        );
    if open {
        badge = badge.child(
            el().key("profile-open-dot")
                .absolute(size - OPEN_DOT, size - OPEN_DOT)
                .size(OPEN_DOT, OPEN_DOT)
                .radius(OPEN_DOT / 2.0)
                .fill(color)
                .border(1.0, theme.window),
        );
    }
    badge
}
