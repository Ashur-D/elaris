// SPDX-License-Identifier: GPL-3.0-only

mod editor;
mod fields;
mod switcher;

use super::{components::identity, icons, theme};
use elaris_ui::{Color, El, Icon, el};

const SYMBOLS: [(&str, &str, &Icon); 8] = [
    ("planet", "Planet", &icons::PLANET),
    ("flask", "Flask", &icons::FLASK),
    ("graduation", "Graduation cap", &icons::GRADUATION),
    ("pizza", "Pizza", &icons::PIZZA),
    ("star", "Star", &icons::STAR_FILLED),
    ("folder", "Folder", &icons::FOLDER),
    ("lock", "Lock", &icons::LOCK),
    ("person", "Person", &icons::PERSON),
];

pub(super) fn symbol(token: Option<&str>) -> Option<&'static Icon> {
    let token = token?;
    SYMBOLS
        .iter()
        .find(|entry| entry.0 == token)
        .map(|entry| entry.2)
        .or_else(|| identity::resolve(Some(token)).icon)
}

pub(super) fn dot(cell: f32, color: Color) -> El {
    let diameter = theme::SPACE_DOT_SQUEEZED.min((cell - 2.0).max(0.0));
    el().size(diameter, diameter)
        .radius(diameter / 2.0)
        .fill(color)
}

pub(super) use editor::view as editor;
#[cfg(test)]
pub(crate) use fields::engine_options;
pub(super) use switcher::{management_menu, space_items, switcher, titlebar_width};
