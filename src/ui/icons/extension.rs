// SPDX-License-Identifier: GPL-3.0-only

use super::icon;
use elaris_ui::Icon;

pub(crate) static PIN: Icon = icon(
    "extension-pin",
    r#"<path d="m9 1.75 5.25 5.25M10 2.75 5.75 6.5C4.5 6.25 3.5 6.5 2.5 7.5l6 6c1-1 1.25-2 1-3.25L13.25 6M5.5 10.5l-4 4" fill="none" stroke="currentColor" stroke-width="1.4" stroke-linecap="round" stroke-linejoin="round"/>"#,
);

pub(crate) static PIN_FILLED: Icon = icon(
    "extension-pin-filled",
    r#"<path d="m9 1.75 5.25 5.25M10 2.75 5.75 6.5C4.5 6.25 3.5 6.5 2.5 7.5l6 6c1-1 1.25-2 1-3.25L13.25 6Z M5.5 10.5l-4 4" fill="currentColor" stroke="currentColor" stroke-width="1.4" stroke-linecap="round" stroke-linejoin="round"/>"#,
);

/// Three blocks and a fourth set at an angle: parts that plug together.
pub(crate) static EXTENSION: Icon = icon(
    "extension",
    r#"<g transform="scale(0.6666667)" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><rect x="3" y="13" width="8" height="8" rx="1.5"/><rect x="13" y="13" width="8" height="8" rx="1.5"/><rect x="3" y="3" width="8" height="8" rx="1.5"/><path d="M17 2.5 21.5 7 17 11.5 12.5 7Z"/></g>"#,
);
