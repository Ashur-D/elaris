// SPDX-License-Identifier: GPL-3.0-only

//! How a profile looks: the colour and icon the registry stores as tokens, resolved against the
//! theme and the icon library, and the small badge every surface that names a profile shows.
//! A profile with no choice, or with a token this build does not know, gets a stable default
//! from its own number, so a profile never changes look because another was made or deleted.

use elaris_core::appearance::AccentColor;
use elaris_core::profiles::ProfileInfo;
use elaris_ui::{Color, El, Icon, el, icon};

use super::icons;
use super::theme::{self, Theme};

/// The icons a profile may use, with the token the registry stores and the name shown to people.
pub(crate) const ICONS: [(&str, &str, &Icon); 8] = [
    ("person", "Person", &icons::PERSON),
    ("star", "Star", &icons::STAR),
    ("folder", "Folder", &icons::FOLDER),
    ("lock", "Lock", &icons::LOCK),
    ("location", "Place", &icons::LOCATION),
    ("palette", "Palette", &icons::PALETTE),
    ("camera", "Camera", &icons::CAMERA),
    ("activity", "Activity", &icons::ACTIVITY),
];

/// A badge's diameter in the sidebar and the profile menu, its glyph, and the dot that marks a
/// profile with an open window.
const BADGE: f32 = 20.0;
const BADGE_GLYPH: f32 = 12.0;
const OPEN_DOT: f32 = 6.0;
/// How much of its colour a badge's disc keeps, so the glyph reads on it in both appearances.
pub(super) const DISC_ALPHA: f32 = 0.22;

/// What a profile is shown as.
#[derive(Clone, Copy)]
pub(crate) struct Look {
    pub(crate) accent: AccentColor,
    pub(crate) icon: &'static Icon,
}

pub(crate) fn look_of(profile: &ProfileInfo) -> Look {
    let ordinal = usize::try_from(profile.id.raw().saturating_sub(1)).unwrap_or(0);
    let look = resolve(profile.color.as_deref(), profile.icon.as_deref(), ordinal);
    Look {
        icon: look.icon.unwrap_or(ICONS[0].2),
        accent: look.accent,
    }
}

/// A saved colour and icon token resolved: an unknown or unset colour is the palette's
/// `ordinal`th, and an unknown or unset icon is `None`, for the caller's own default.
pub(crate) struct Resolved {
    pub(crate) accent: AccentColor,
    pub(crate) icon: Option<&'static Icon>,
}

pub(crate) fn resolve(color: Option<&str>, icon: Option<&str>, ordinal: usize) -> Resolved {
    Resolved {
        accent: color
            .and_then(AccentColor::from_config_key)
            .unwrap_or(AccentColor::ALL[ordinal % AccentColor::ALL.len()]),
        icon: icon.and_then(icon_for),
    }
}

fn icon_for(token: &str) -> Option<&'static Icon> {
    ICONS
        .iter()
        .find(|(known, _, _)| *known == token)
        .map(|(_, _, glyph)| *glyph)
}

/// A round badge of the profile's glyph on a tint of its colour. `open` adds a small dot for a
/// profile that has a window open. Hidden from assistive technology: the name beside it, or the
/// row's own label, carries the meaning.
pub(crate) fn badge(profile: &ProfileInfo, open: bool, theme: &Theme, reduced: bool) -> El {
    disc(profile, open, theme, reduced, BADGE)
}

pub(super) fn disc(
    profile: &ProfileInfo,
    open: bool,
    theme: &Theme,
    reduced: bool,
    size: f32,
) -> El {
    let look = look_of(profile);
    let color = theme::accent_color(look.accent);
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
                    "glyph-{}-{}",
                    profile.icon.as_deref().unwrap_or("person"),
                    look.accent.config_key()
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
