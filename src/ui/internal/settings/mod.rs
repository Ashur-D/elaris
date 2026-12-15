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
mod profiles;
mod row;
mod search;
mod shell;
mod sites;
mod sketch;
mod versions;
mod visual;

#[cfg(test)]
mod tests;

use elaris_ui::tok::{radius, space, type_};
use elaris_ui::{El, GrowthSpec, Transition, col, row, text};

use crate::app::AppState;
use crate::ui::icons;
use crate::ui::theme::{self, Theme};

use super::widgets;
use super::{PageAction, PageContext};
use elaris_session::internal::{InternalPage, InternalRoute};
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
        .find(|category| category.nav.key == cx.state.settings_category())
        .unwrap_or(&CATEGORIES[0]);
    shell::shell(cx, current)
}

/// A settings section, keyed by its title so tests and focus can find it. Its rows pad
/// themselves, so each is a [`row::setting`] or another full row.
fn section(title: &str, theme: &Theme, rows: impl IntoIterator<Item = El>) -> El {
    section_content(title, theme, None, settings_rows(theme, rows))
}

fn section_content(title: &str, theme: &Theme, action: Option<El>, content: El) -> El {
    let header = row()
        .w_full()
        .center_y()
        .child(
            text(title)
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

/// A [`section`] whose card opens with a live `preview`, which the Preview button beside its
/// title folds shut and open. `shut` is the fold; `toggle` flips it. A shut preview isn't built.
fn previewed_section(
    title: &str,
    theme: &Theme,
    shut: bool,
    toggle: fn(&mut AppState),
    preview: impl FnOnce() -> El,
    rows: impl IntoIterator<Item = El>,
) -> El {
    let chevron = elaris_ui::icon(&icons::CHEVRON_DOWN, 12.0)
        .color(theme.icon)
        .rotate(if shut {
            -std::f32::consts::FRAC_PI_2
        } else {
            0.0
        })
        .rotate_motion(theme::TAB_PRESENCE_MOTION);
    let button = row()
        .key(format!("settings-preview-toggle-{title}"))
        .h(23.0)
        // Overhangs the title's line so the heading keeps its height.
        .my(-2.0)
        .px(space::S2)
        .gap(space::S1)
        .center_y()
        .radius(radius::SM)
        .hover(theme.hover)
        .press(theme.press)
        .focus_ring(theme::FOCUS_WIDTH, 1.0, theme.focus)
        .focusable(true)
        .role("button")
        .label(format!("{title} preview"))
        .expanded(!shut)
        .on_press_tx(move |state: &mut AppState, tx| {
            toggle(state);
            tx.animated();
        })
        .child(
            text("Preview")
                .font(type_::LABEL)
                .color(theme.text_muted)
                .a11y_hidden(),
        )
        .child(chevron);
    let preview = (!shut).then(|| {
        col()
            .key(format!("settings-preview-{title}"))
            .w_full()
            .fold_glide(theme::TAB_PRESENCE_MOTION)
            .transition(Transition::opacity())
            .child(
                col()
                    .w_full()
                    .padding(theme::PAGE_GROUP_PADDING)
                    .child(preview()),
            )
            .child(widgets::separator(theme))
    });
    section_content(
        title,
        theme,
        Some(button),
        // The preview folds on the group's growth while the rows below snap, as in any
        // other settings group. Each is keyed, so neither takes the other's place.
        settings_group(theme)
            .growth(GrowthSpec::default())
            .children(preview)
            .child(
                col()
                    .key(format!("settings-rows-{title}"))
                    .w_full()
                    .instant_changes()
                    .children(widgets::padded_rows(theme, rows)),
            ),
    )
}

/// Settings groups resize immediately when their contents change.
fn settings_rows(theme: &Theme, rows: impl IntoIterator<Item = El>) -> El {
    settings_group(theme)
        .instant_changes()
        .children(widgets::padded_rows(theme, rows))
}
