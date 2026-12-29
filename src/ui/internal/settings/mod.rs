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
mod experimental;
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
mod sharing;
mod shell;
mod sites;
mod style;
mod versions;
mod visual;
pub(in crate::ui) use visual::layout_sketch;

#[cfg(test)]
mod tests;

use elaris_ui::tok::{space, type_};
use elaris_ui::{El, Span, Tx, col, icon, rich, row, text};

use crate::app::AppState;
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
const SECTION_PREFIX: &str = "settings-section-";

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
            short: "General",
            icon: &icons::SETTINGS,
        },
        summary: "Set the default browser, startup options, downloads and profiles.",
        entries: general::ENTRIES,
        sections: general::sections,
    },
    Category {
        nav: NavItem {
            key: "settings-appearance",
            title: "Appearance",
            short: "Style",
            icon: &icons::PALETTE,
        },
        summary: "Choose colours, fonts, window effects and how websites look.",
        entries: appearance::ENTRIES,
        sections: appearance::sections,
    },
    Category {
        nav: NavItem {
            key: "settings-layout",
            title: "Tabs & sidebar",
            short: "Tabs",
            icon: &icons::SIDEBAR,
        },
        summary: "Arrange tabs and the address bar, and choose how tabs and links open.",
        entries: layout::ENTRIES,
        sections: layout::sections,
    },
    Category {
        nav: NavItem {
            key: "settings-search",
            title: "Search",
            short: "Search",
            icon: &icons::SEARCH,
        },
        summary: "Choose a default search engine and set up search keywords.",
        entries: engines::ENTRIES,
        sections: engines::sections,
    },
    Category {
        nav: NavItem {
            key: "settings-privacy",
            title: "Privacy & security",
            short: "Privacy",
            icon: &icons::LOCK,
        },
        summary: "Clear browsing data, send privacy requests and block ads and trackers.",
        entries: privacy::ENTRIES,
        sections: privacy::sections,
    },
    Category {
        nav: NavItem {
            key: "settings-sites",
            title: "Site settings",
            short: "Sites",
            icon: &icons::SITE_CONTROLS,
        },
        summary: "Set zoom and autoplay defaults, or review permissions for individual sites.",
        entries: sites::ENTRIES,
        sections: sites::sections,
    },
    Category {
        nav: NavItem {
            key: "settings-performance",
            title: "Performance",
            short: "Memory",
            icon: &icons::ACTIVITY,
        },
        summary: "Put inactive tabs to sleep and choose which sites stay awake.",
        entries: memory::ENTRIES,
        sections: memory::sections,
    },
    Category {
        nav: NavItem {
            key: "settings-bookmarks",
            title: "Bookmarks & import",
            short: "Import",
            icon: &icons::STAR,
        },
        summary: "Import bookmarks, tabs and history, or export bookmarks to a file.",
        entries: bookmarks::ENTRIES,
        sections: bookmarks::sections,
    },
    Category {
        nav: NavItem {
            key: KEYBOARD_CATEGORY,
            title: "Keyboard shortcuts",
            short: "Shortcuts",
            icon: &icons::KEYBOARD,
        },
        summary: "Find, change or reset keyboard shortcuts.",
        entries: keyboard::ENTRIES,
        sections: keyboard::sections,
    },
    Category {
        nav: NavItem {
            key: "settings-advanced",
            title: "Advanced",
            short: "Advanced",
            icon: &icons::SYSTEM,
        },
        summary: "Edit the configuration file or restore the default settings.",
        entries: advanced::ENTRIES,
        sections: advanced::sections,
    },
    Category {
        nav: NavItem {
            key: "settings-experimental",
            title: "Experimental",
            short: "Labs",
            icon: &icons::FLASK,
        },
        summary: "Try features that are still in development.",
        entries: experimental::ENTRIES,
        sections: experimental::sections,
    },
    Category {
        nav: NavItem {
            key: ABOUT_CATEGORY,
            title: "About",
            short: "About",
            icon: &icons::INFO,
        },
        summary: "Check the installed version of Elaris and look for updates.",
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

pub(super) fn open_bookmark_import(state: &mut AppState, tx: &mut Tx) {
    crate::app::open_settings(state, tx);
    nav::open_category(state, "settings-bookmarks", tx);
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
fn section(title: &str, hint: &str, theme: &Theme, rows: impl IntoIterator<Item = El>) -> El {
    section_content(title, hint, theme, None, settings_rows(theme, rows))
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
        .font(type_::BODY)
        .color(cx.theme.text_muted)
        .wrap();
    section_content(
        title,
        "",
        cx.theme,
        action,
        col()
            .w_full()
            .gap(theme::PAGE_ROW_PADDING)
            .child(row::marked(cx, entry.key(), caption).px(theme::PAGE_GROUP_PADDING))
            .child(settings_rows(cx.theme, rows)),
    )
}

fn section_content(title: &str, hint: &str, theme: &Theme, action: Option<El>, content: El) -> El {
    let heading = if hint.is_empty() {
        text(title)
            .font(theme::PAGE_SECTION_TITLE)
            .color(theme.text)
    } else {
        rich(
            format!("{title}   →   {hint}"),
            vec![
                Span::new(0, title.len())
                    .bold()
                    .size(theme::PAGE_SECTION_TITLE.size)
                    .color(theme.text),
                Span::new(title.len(), title.len() + "   →   ".len()).color(theme.icon.alpha(0.55)),
            ],
        )
        .font(type_::BODY)
        .color(theme.text_muted)
        .label(title)
        .description(hint)
    };
    let header = row()
        .key("section-heading")
        .w_full()
        .min_h(theme::FIELD_HEIGHT + space::S1 / 2.0)
        .px(theme::PAGE_GROUP_PADDING)
        .py(space::S1)
        .gap(space::S2)
        .center_y()
        .child(
            icon(style::section_icon(title), theme::ICON + space::S1 / 2.0)
                .color(theme.icon)
                .a11y_hidden(),
        )
        .child(heading.wrap().role("heading").w(0.0).grow(1.0))
        .children(action);
    col()
        .key(format!("{SECTION_PREFIX}{title}"))
        .w_full()
        .radius(style::SECTION_RADIUS)
        .continuous_corners()
        .fill(theme.text.alpha(if theme.dark { 0.07 } else { 0.055 }))
        .px(space::S1)
        .pb(space::S1)
        .child(header)
        .child(content)
}

fn settings_group(theme: &Theme) -> El {
    widgets::group(theme)
        .fill(theme.settings_panel.alpha(1.0))
        .border(1.0, theme.separator.alpha(0.07))
        .shadow(1.0, space::S1, theme.tab_active_shadow)
}

/// Settings groups resize immediately when their contents change.
fn settings_rows(theme: &Theme, rows: impl IntoIterator<Item = El>) -> El {
    settings_group(theme)
        .instant_changes()
        .children(widgets::padded_rows(theme, rows))
}
