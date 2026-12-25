// SPDX-License-Identifier: GPL-3.0-only

use super::icon;
use elaris_ui::Icon;

// Each corner fills half the view and runs one unit past the middle, under the tab it joins, so
// no seam shows between them at fractional positions or scales.
pub(crate) static TAB_CORNER_LEFT: Icon = icon(
    "tab-corner-left",
    r#"<path fill="currentColor" d="M0 16A8 8 0 0 0 8 8H9V16Z"/>"#,
);
pub(crate) static TAB_CORNER_RIGHT: Icon = icon(
    "tab-corner-right",
    r#"<path fill="currentColor" d="M16 16A8 8 0 0 1 8 8H7V16Z"/>"#,
);
