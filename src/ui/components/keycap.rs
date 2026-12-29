// SPDX-License-Identifier: GPL-3.0-only

//! A shortcut drawn as a row of keycaps.

use elaris_ui::tok::{radius, space, type_};
use elaris_ui::{Align, El, row, text};

use crate::ui::theme::{self, Theme};

/// One cap per label, such as `["⇧", "⌘", "T"]` or `["Ctrl", "Shift", "T"]`.
pub(in crate::ui) fn keycaps(theme: &Theme, caps: &[String]) -> El {
    keycap_row(theme, caps).a11y_hidden()
}

pub(in crate::ui) fn keycap_row(theme: &Theme, caps: &[String]) -> El {
    row()
        .gap(space::S1)
        .center_y()
        .children(caps.iter().map(|cap| {
            text(cap.as_str())
                .a11y_hidden()
                .font(type_::LABEL)
                .color(theme.text)
                .single_line()
                .align(Align::Center)
                .align_y(Align::Center)
                .min_w(theme::KEYCAP_SIZE)
                .h(theme::KEYCAP_SIZE)
                .px(space::S1 + 1.0)
                .radius(radius::SM)
                .fill(theme.overlay_control)
                .continuous_corners()
                .border(1.0, theme.overlay_border)
        }))
}
