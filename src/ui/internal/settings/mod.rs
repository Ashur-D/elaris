// SPDX-License-Identifier: GPL-3.0-only

//! The browser's native settings page: a sidebar of categories and search beside the page.
//!
//! To add a category, write a module with its [`Entry`] statics, an `ENTRIES` list and a
//! `sections` function, and list it in [`CATEGORIES`]. Rows are built with [`row::setting`] from an
//! entry, so search and the page can't disagree.

mod about;
mod advanced;
mod appearance;
mod blocking;
mod bookmarks;
mod engines;
mod entry;
mod general;
mod keyboard;

mod layout;
mod memory;
mod nav;
mod privacy;
mod row;
mod search;
mod shell;
mod sites;
mod versions;
mod visual;

#[cfg(test)]
mod tests;

use elaris_ui::El;

use crate::ui::icons;
use crate::ui::theme::Theme;

use super::widgets;
use super::{PageAction, PageContext};
use entry::Category;
use nav::NavItem;

const SCROLL: &str = "settings-scroll";
pub(crate) const ABOUT_CATEGORY: &str = "settings-about";
const KEYBOARD_CATEGORY: &str = "settings-keyboard";

pub(super) const ACTIONS: &[PageAction] = &[
    PageAction {
        label: "Edit config.toml",
        enabled: |_| true,
        run: |state, _| state.open_config_file(),
    },
    PageAction {
        label: "Reload config.toml",
        enabled: |_| true,
        run: |state, _| state.reload_configuration(),
    },
];

static CATEGORIES: &[Category] = &[
    Category {
        nav: NavItem {
            key: "settings-general",
            title: "General",
            icon: &icons::SETTINGS,
        },
        summary: "Startup, default browser and downloads.",
        entries: general::ENTRIES,
        sections: general::sections,
    },
    Category {
        nav: NavItem {
            key: "settings-appearance",
            title: "Appearance",
            icon: &icons::PALETTE,
        },
        summary: "How the window looks.",
        entries: appearance::ENTRIES,
        sections: appearance::sections,
    },
    Category {
        nav: NavItem {
            key: "settings-search",
            title: "Search",
            icon: &icons::SEARCH,
        },
        summary: "The address bar's search engines and their keywords.",
        entries: engines::ENTRIES,
        sections: engines::sections,
    },
    Category {
        nav: NavItem {
            key: "settings-bookmarks",
            title: "Bookmarks",
            icon: &icons::STAR,
        },
        summary: "Bring bookmarks in from another browser, or take them with you.",
        entries: bookmarks::ENTRIES,
        sections: bookmarks::sections,
    },
    Category {
        nav: NavItem {
            key: "settings-layout",
            title: "Tabs & sidebar",
            icon: &icons::SIDEBAR,
        },
        summary: "Where tabs and the address bar sit, and how pinned tabs behave.",
        entries: layout::ENTRIES,
        sections: layout::sections,
    },
    Category {
        nav: NavItem {
            key: "settings-sites",
            title: "Site settings",
            icon: &icons::SITE_CONTROLS,
        },
        summary: "How pages load, and what individual sites may do.",
        entries: sites::ENTRIES,
        sections: sites::sections,
    },
    Category {
        nav: NavItem {
            key: "settings-privacy",
            title: "Privacy & security",
            icon: &icons::LOCK,
        },
        summary: "Content blocking, browsing data and what is cleared when Elaris quits.",
        entries: privacy::ENTRIES,
        sections: privacy::sections,
    },
    Category {
        nav: NavItem {
            key: "settings-performance",
            title: "Performance",
            icon: &icons::ACTIVITY,
        },
        summary: "Memory Saver hibernates tabs you aren't using.",
        entries: memory::ENTRIES,
        sections: memory::sections,
    },
    Category {
        nav: NavItem {
            key: KEYBOARD_CATEGORY,
            title: "Keyboard shortcuts",
            icon: &icons::KEYBOARD,
        },
        summary: "Rebind any action. Changes are saved to config.toml.",
        entries: keyboard::ENTRIES,
        sections: keyboard::sections,
    },
    Category {
        nav: NavItem {
            key: "settings-advanced",
            title: "Advanced",
            icon: &icons::SYSTEM,
        },
        summary: "Platform options and the configuration file.",
        entries: advanced::ENTRIES,
        sections: advanced::sections,
    },
    Category {
        nav: NavItem {
            key: ABOUT_CATEGORY,
            title: "About",
            icon: &icons::INFO,
        },
        summary: "Version, updates and acknowledgements.",
        entries: about::ENTRIES,
        sections: about::sections,
    },
];

#[cfg(test)]
pub(crate) fn settings_categories() -> impl Iterator<Item = &'static str> {
    CATEGORIES.iter().map(|category| category.nav.key)
}

pub(super) fn view(cx: &mut PageContext) -> El {
    let current = cx
        .state
        .page_category
        .and_then(|key| CATEGORIES.iter().find(|category| category.nav.key == key))
        .unwrap_or(&CATEGORIES[0]);
    shell::shell(cx, current)
}

/// A settings section, keyed by its title so tests and focus can find it. Its rows pad
/// themselves, so each is a [`row::setting`] or another full row.
fn section(title: &str, theme: &Theme, rows: impl IntoIterator<Item = El>) -> El {
    widgets::section(
        format!("settings-section-{title}"),
        title,
        theme,
        settings_rows(theme, rows),
    )
}

/// Settings groups resize immediately when their contents change.
fn settings_rows(theme: &Theme, rows: impl IntoIterator<Item = El>) -> El {
    widgets::rows(theme, rows).instant_changes()
}
