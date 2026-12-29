// SPDX-License-Identifier: GPL-3.0-only

//! Shared Settings metrics. Keep the page-specific treatment out of global theme defaults.

use elaris_ui::Icon;
use elaris_ui::tok::space;

use crate::ui::icons;
use crate::ui::internal::PageContext;
use crate::ui::theme;

pub(super) const SECTION_RADIUS: f32 = theme::PAGE_GROUP_RADIUS + space::S1;
pub(super) const SECTION_GAP: f32 = space::S3 + space::S2;

pub(super) fn section_icon(title: &str) -> &'static Icon {
    match title {
        "Browser" | "Window" | "Dock" => &icons::SYSTEM,
        "Startup & quitting" => &icons::POWER,
        "Downloads" => &icons::DOWNLOAD,
        "Profiles" => &icons::PERSON,
        "Interface" => &icons::PALETTE,
        "Window effects" | "Layout" => &icons::LAYERS,
        "Websites" | "Saved site settings" | "Regional filters" => &icons::GLOBE,
        "Sidebar" => &icons::SIDEBAR,
        "Tabs" | "New tabs" | "Windows and tabs" | "Tab actions" => &icons::OPEN_TAB,
        "Tab positions" => &icons::GRID,
        "Spaces" => &icons::SPACES,
        "Page" | "Peek" => &icons::PAGE,
        "Navigation" => &icons::FORWARD,
        "Developer" => &icons::INSPECT,
        "Pinned tabs" => &icons::PIN,
        "Split view" => &icons::SPLIT_VIEW,
        "Links" | "Links from other apps" => &icons::LINK,
        "Address bar" => &icons::SEARCH,
        "Custom engines" => &icons::GLOBE,
        "Search keywords" => &icons::KEYBOARD,
        "Browsing data" => &icons::HISTORY,
        "Website privacy" => &icons::LOCK,
        "Elaris Shields" | "Sites without protection" => &icons::SHIELD,
        "What to block" | "Custom filters" => &icons::FILTER,
        "Privacy notice" => &icons::INFO,
        "Help & feedback" => &icons::FEEDBACK,
        "Defaults" | "Configuration" | "Exceptions" => &icons::SLIDERS,
        "Memory Saver" => &icons::BED,
        "Import options" | "Bookmarks and history" => &icons::STAR,
        "Import from a browser" => &icons::DOWNLOAD,
        "Import from a file" | "Folders" => &icons::FOLDER,
        "Export" => &icons::OPEN,
        "Reset" => &icons::RELOAD,
        _ => super::CATEGORIES
            .iter()
            .find(|category| category.nav.title == title)
            .map_or(&icons::KEYBOARD, |category| category.nav.icon),
    }
}

pub(super) fn configure_controls(cx: &mut PageContext) {
    cx.kit.c.border_base = cx.theme.separator;
    if !cx.reduced_motion {
        cx.kit.motion.hover = Some((theme::HOVER_ENTER, theme::HOVER_EXIT));
    }
}
