// SPDX-License-Identifier: GPL-3.0-only

mod editor;
mod fields;
pub(crate) mod icon_picker;
mod switcher;

use super::{components::identity, icons, theme};
use elaris_ui::{Color, El, Icon, el};

const SYMBOLS: [(&str, &str, &Icon); 20] = [
    ("planet", "Planet", &icons::PLANET),
    ("flask", "Flask", &icons::FLASK),
    ("graduation", "Graduation cap", &icons::GRADUATION),
    ("pizza", "Pizza", &icons::PIZZA),
    ("star", "Star", &icons::STAR_FILLED),
    ("folder", "Folder", &icons::FOLDER),
    ("lock", "Lock", &icons::LOCK),
    ("person", "Person", &icons::PERSON),
    ("location", "Place", &icons::LOCATION),
    ("palette", "Palette", &icons::PALETTE),
    ("camera", "Camera", &icons::CAMERA),
    ("activity", "Activity", &icons::ACTIVITY),
    ("globe", "Globe", &icons::GLOBE),
    ("layers", "Layers", &icons::LAYERS),
    ("sun", "Sun", &icons::SUN),
    ("moon", "Moon", &icons::MOON),
    ("dice", "Dice", &icons::DICE),
    ("keyboard", "Keyboard", &icons::KEYBOARD),
    ("microphone", "Microphone", &icons::MICROPHONE),
    ("grid", "Grid", &icons::GRID),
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
