// SPDX-License-Identifier: GPL-3.0-only

use super::icon;
use elaris_ui::Icon;

pub(crate) static DICE: Icon = icon(
    "dice",
    r#"<rect x="1.6" y="1.6" width="12.8" height="12.8" rx="2.5" stroke="currentColor" stroke-width="1.25" fill="none"/><g fill="currentColor"><circle cx="5" cy="5" r="1"/><circle cx="11" cy="5" r="1"/><circle cx="8" cy="8" r="1"/><circle cx="5" cy="11" r="1"/><circle cx="11" cy="11" r="1"/></g>"#,
);
