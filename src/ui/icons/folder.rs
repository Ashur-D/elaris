// SPDX-License-Identifier: GPL-3.0-only

use super::icon;
use elaris_ui::Icon;

pub(crate) static FOLDER: Icon = icon(
    "folder",
    r#"<g transform="scale(0.6666667)" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M6 4H8.59A1 1 0 0 1 9.29 4.29L10.71 5.71A1 1 0 0 0 11.41 6H18A3 3 0 0 1 21 9V17A3 3 0 0 1 18 20H6A3 3 0 0 1 3 17V7A3 3 0 0 1 6 4Z"/><path d="M3 10H21"/></g>"#,
);

pub(crate) static FOLDER_OPEN: Icon = icon(
    "folder-open",
    r#"<g transform="scale(0.6666667)" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M3 17V7A3 3 0 0 1 6 4H8.59A1 1 0 0 1 9.29 4.29L10.71 5.71A1 1 0 0 0 11.41 6H17A3 3 0 0 1 20 9V10"/><path d="M6 20H17.2A2 2 0 0 0 19.1 18.6L21.9 11.3A1 1 0 0 0 20.9 10H8A2 2 0 0 0 6.1 11.4L3 17A3 3 0 0 0 6 20Z"/></g>"#,
);
