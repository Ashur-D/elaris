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
mod link_routes;
mod memory;
mod nav;
mod privacy;
mod profiles;
mod results;
mod row;
mod search;
mod shell;
mod sites;
mod style;
mod versions;
mod visual;

#[cfg(test)]
mod tests;

use elaris_ui::tok::type_;
use elaris_ui::{El, col, row, text};

use crate::ui::icons;
use crate::ui::theme::{self, Theme};

use super::widgets;
use super::{PageAction, PageContext};
use elaris_session::internal::{InternalPage, InternalRoute};
use entry::{Category, Entry};
use nav::NavItem;

pub(super) const SCROLL: &str = "settings-scroll";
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
            group: Some("Browser"),
            icon: &icons::SETTINGS,
        },
        summary: "Startup, downloads and profiles.",
        entries: general::ENTRIES,
        sections: general::sections,
    },
    Category {
        nav: NavItem {
            key: "settings-appearance",
            title: "Appearance",
            group: Some("Browser"),
            icon: &icons::PALETTE,
        },
        summary: "Colours, fonts, window effects and how websites are framed.",
        entries: appearance::ENTRIES,
        sections: appearance::sections,
    },
    Category {
        nav: NavItem {
            key: "settings-layout",
            title: "Tabs & sidebar",
            group: Some("Browser"),
            icon: &icons::SIDEBAR,
        },
        summary: "Choose a layout, then fine-tune how your tabs behave.",
        entries: layout::ENTRIES,
        sections: layout::sections,
    },
    Category {
        nav: NavItem {
            key: "settings-search",
            title: "Search",
            group: Some("Browser"),
            icon: &icons::SEARCH,
        },
        summary: "Your default search engine and shortcuts to others.",
        entries: engines::ENTRIES,
        sections: engines::sections,
    },
    Category {
        nav: NavItem {
            key: "settings-privacy",
            title: "Privacy & security",
            group: Some("Privacy & websites"),
            icon: &icons::LOCK,
        },
        summary: "Block ads and trackers, and control what Elaris remembers.",
        entries: privacy::ENTRIES,
        sections: privacy::sections,
    },
    Category {
        nav: NavItem {
            key: "settings-sites",
            title: "Site settings",
            group: Some("Privacy & websites"),
            icon: &icons::SITE_CONTROLS,
        },
        summary: "Zoom, autoplay and permissions for websites.",
        entries: sites::ENTRIES,
        sections: sites::sections,
    },
    Category {
        nav: NavItem {
            key: "settings-performance",
            title: "Performance",
            group: Some("Privacy & websites"),
            icon: &icons::ACTIVITY,
        },
        summary: "Free up memory by letting unused tabs sleep.",
        entries: memory::ENTRIES,
        sections: memory::sections,
    },
    Category {
        nav: NavItem {
            key: "settings-bookmarks",
            title: "Bookmarks & import",
            group: Some("More"),
            icon: &icons::STAR,
        },
        summary: "Bring bookmarks, tabs and history from another browser, or save a copy of yours.",
        entries: bookmarks::ENTRIES,
        sections: bookmarks::sections,
    },
    Category {
        nav: NavItem {
            key: KEYBOARD_CATEGORY,
            title: "Keyboard shortcuts",
            group: Some("More"),
            icon: &icons::KEYBOARD,
        },
        summary: "See every shortcut and change the ones you want.",
        entries: keyboard::ENTRIES,
        sections: keyboard::sections,
    },
    Category {
        nav: NavItem {
            key: "settings-advanced",
            title: "Advanced",
            group: Some("More"),
            icon: &icons::SYSTEM,
        },
        summary: "System options, the settings file and starting over.",
        entries: advanced::ENTRIES,
        sections: advanced::sections,
    },
    Category {
        nav: NavItem {
            key: ABOUT_CATEGORY,
            title: "About",
            group: Some("More"),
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

/// The category a route's section names; General when it names none.
pub(crate) fn category_for(section: Option<&str>) -> &'static str {
    section
        .and_then(|slug| {
            CATEGORIES
                .iter()
                .find(|category| category.nav.key.strip_prefix("settings-") == Some(slug))
        })
        .map_or(CATEGORIES[0].nav.key, |category| category.nav.key)
}

/// The route that opens Settings at `category`.
pub(crate) fn route_for(category: &str) -> InternalRoute {
    let section = InternalPage::Settings
        .sections()
        .iter()
        .find(|slug| category.strip_prefix("settings-") == Some(**slug));
    InternalRoute::parse(&format!(
        "{}/{}",
        InternalPage::Settings.address(),
        section.copied().unwrap_or_default()
    ))
    .unwrap_or(InternalRoute::Page(InternalPage::Settings))
}

/// What the About category lists, for the standalone About page.
pub(super) fn about_sections(cx: &mut PageContext) -> Vec<El> {
    about::sections(cx)
}

pub(super) fn view(cx: &mut PageContext) -> El {
    let current = CATEGORIES
        .iter()
        .find(|category| category.nav.key == category_for(cx.route.section()))
        .unwrap_or(&CATEGORIES[0]);
    style::configure_controls(cx);
    shell::shell(cx, current)
}

/// A settings section, keyed by its title so tests and focus can find it. Its rows pad
/// themselves, so each is a [`row::setting`] or another full row.
fn section(title: &str, theme: &Theme, rows: impl IntoIterator<Item = El>) -> El {
    section_content(title, theme, None, settings_rows(theme, rows))
}

/// A section introduced by `entry`'s description under its heading, for a group whose rows
/// share one explanation. `caption` replaces the description when the state has more to say.
fn captioned_section(
    cx: &PageContext,
    title: &str,
    entry: &Entry,
    caption: Option<&str>,
    action: Option<El>,
    rows: impl IntoIterator<Item = El>,
) -> El {
    let caption = text(caption.unwrap_or(entry.description))
        .px(theme::PAGE_GROUP_PADDING)
        .font(type_::BODY)
        .color(cx.theme.text_muted)
        .wrap();
    section_content(
        title,
        cx.theme,
        action,
        col()
            .w_full()
            .gap(theme::PAGE_ROW_PADDING)
            .child(row::marked(cx, entry.key(), caption))
            .child(settings_rows(cx.theme, rows)),
    )
}

fn section_content(title: &str, theme: &Theme, action: Option<El>, content: El) -> El {
    let header = row()
        .w_full()
        .center_y()
        .child(
            text(title)
                .px(theme::PAGE_GROUP_PADDING)
                .font(theme::PAGE_SECTION_TITLE)
                .color(theme.text)
                .role("heading")
                .w(0.0)
                .grow(1.0),
        )
        .children(action);
    col()
        .key(format!("settings-section-{title}"))
        .w_full()
        .gap(theme::PAGE_SECTION_TITLE_GAP)
        .child(header)
        .child(content)
}

fn settings_group(theme: &Theme) -> El {
    widgets::group(theme)
        .fill(theme.settings_panel)
        .border(1.0, theme.separator)
}

/// Settings groups resize immediately when their contents change.
fn settings_rows(theme: &Theme, rows: impl IntoIterator<Item = El>) -> El {
    settings_group(theme)
        .instant_changes()
        .children(widgets::padded_rows(theme, rows))
}
