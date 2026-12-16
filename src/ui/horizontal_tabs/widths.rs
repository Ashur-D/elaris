// SPDX-License-Identifier: GPL-3.0-only

//! How wide each tab in the strip is, from its title and the room left.

use std::collections::{HashMap, HashSet};

use super::key;
use crate::app::AppState;
use crate::tab::{Tab, TabId, TabSection};
use crate::ui::components::hover_highlight;
use crate::ui::sidebar::drag::PreviewItem;
use crate::ui::split_tabs::{self, SplitItem, Unit};
use crate::ui::theme;
use elaris_core::settings::PinnedClose;

/// How a tab of a split joined into one item draws in the strip. Icon sections hold a split as a
/// capsule of icons; full tabs as a row of segments.
#[derive(Clone, Copy)]
pub(super) enum Joined {
    Capsule,
    Segment { folded: bool },
}

pub(super) fn joined(state: &AppState) -> HashMap<TabId, Joined> {
    let mut joined = HashMap::new();
    for section in TabSection::ORDER {
        let items: Vec<_> = state
            .browser
            .section_tabs(section)
            .map(|tab| PreviewItem::Tab(tab.id()))
            .collect();
        for unit in split_tabs::units(state, section, &items) {
            let Unit::Split(item) = unit else {
                continue;
            };
            let fold = strip_fold(state, &item);
            for id in item.panes.iter().copied() {
                let layout = if full_tab(state, section) {
                    Joined::Segment {
                        folded: fold.folds(id, item.focus) && state.renaming_tab != Some(id),
                    }
                } else {
                    Joined::Capsule
                };
                joined.insert(id, layout);
            }
        }
    }
    joined
}

/// How a split's segments fold in the strip: the pointer never wakes a resting split there, only
/// a click on it does. The compact bar keeps only the focused pane's title.
fn strip_fold(state: &AppState, item: &SplitItem) -> split_tabs::Fold {
    split_tabs::fold(
        state.settings.split_all_titles && !state.compact_tabs(),
        item.shown,
        false,
        f32::INFINITY,
        item.panes.len(),
    )
}

/// The width a joined tab keeps however wide the strip is.
pub(super) fn fixed_width(joined: Option<&Joined>, tab: &Tab) -> Option<f32> {
    matches!(joined?, Joined::Segment { folded: true }).then(|| split_tabs::folded_width(tab))
}

/// Each tab's width. Tabs `hidden` in closed folders take no share of the `spare` room.
pub(super) fn regular_widths(
    state: &AppState,
    joined: &HashMap<TabId, Joined>,
    hidden: &HashSet<TabId>,
    spare: f32,
) -> HashMap<TabId, f32> {
    let tabs = state.browser.shown_tabs();
    let mut preferred = state.sidebar.preferred_tab_widths.borrow_mut();
    let freeze = state.tab_drag.has_preview();
    let mut widths = HashMap::with_capacity(tabs.len());
    let mut extra = 0.0;
    for tab in tabs {
        let id = tab.id();
        let label = tab.label();
        let width = if freeze || tab.loading {
            preferred
                .get(&id)
                .copied()
                .unwrap_or_else(|| preferred_width(label))
        } else {
            preferred_width(label)
        };
        preferred.insert(id, width);
        widths.insert(id, width);
        if full_tab(state, tab.section())
            && fixed_width(joined.get(&id), tab).is_none()
            && !hidden.contains(&id)
        {
            extra += width - theme::HORIZONTAL_TAB_MIN;
        }
    }
    preferred.retain(|id, _| widths.contains_key(id));
    let fraction = if extra > 0.0 {
        (spare / extra).clamp(0.0, 1.0)
    } else {
        0.0
    };
    for tab in tabs {
        let id = tab.id();
        if let Some(width) = widths.get_mut(&id) {
            *width = fixed_width(joined.get(&id), tab).unwrap_or(
                theme::HORIZONTAL_TAB_MIN + (*width - theme::HORIZONTAL_TAB_MIN) * fraction,
            );
        }
    }
    widths
}

/// About how wide `title` draws on one line, up to its first 32 characters. The real text is
/// shaped and truncated when drawn.
pub(super) fn label_width(title: &str) -> f32 {
    use elaris_ui::tok::space;
    title
        .chars()
        .take(32)
        .map(|ch| match ch {
            'i' | 'l' | 'I' | ' ' | '.' | ':' | '!' => space::S1,
            'm' | 'w' | 'M' | 'W' => space::S3,
            ch if ch.is_ascii() => space::S2,
            _ => theme::ICON,
        })
        .sum::<f32>()
}

pub(super) fn preferred_width(title: &str) -> f32 {
    let label = label_width(title);
    let chrome = theme::ICON
        + theme::HORIZONTAL_CLOSE_BUTTON
        + 1.5 * theme::ROW_PADDING
        + 2.0 * theme::ROW_GAP;
    (label + chrome).clamp(theme::HORIZONTAL_TAB_MIN, theme::HORIZONTAL_TAB_MAX)
}

/// The room a split's own background takes around and between its `panes` in `section`.
pub(super) fn split_chrome(state: &AppState, section: TabSection, panes: usize) -> f32 {
    let (inset, gap) = if full_tab(state, section) {
        (theme::SPLIT_INSET, theme::SPLIT_PANE_GAP)
    } else {
        (CAPSULE_INSET, CAPSULE_GAP)
    };
    2.0 * inset + panes.saturating_sub(1) as f32 * gap
}

/// What the joined splits in `section` add to their panes' widths: each draws as one item, with
/// its own inset and pane gaps where separate tabs would take a strip gap between each pane. A
/// split `hidden` in a closed folder adds nothing; its panes share one folder.
pub(super) fn joined_chrome(state: &AppState, section: TabSection, hidden: &HashSet<TabId>) -> f32 {
    state
        .browser
        .splits()
        .filter_map(|split| split_tabs::members(state, section, split.tabs().next()?))
        .filter(|panes| !hidden.contains(&panes[0]))
        .map(|panes| {
            split_chrome(state, section, panes.len()) - (panes.len() - 1) as f32 * theme::TAB_GAP
        })
        .sum()
}

pub(super) const CAPSULE_INSET: f32 = 2.0;
pub(super) const CAPSULE_GAP: f32 = 1.0;

/// Whether `section` shows its tabs with titles; the others show only their icons.
pub(in crate::ui) fn full_tab(state: &AppState, section: TabSection) -> bool {
    section == TabSection::Regular
        || section == TabSection::Pinned && state.settings.horizontal_full_pinned_tabs
}

/// Whether `tab`, shown as its icon in `section`, grows to hold a button: a pinned tab away from
/// its pinned page holds its back arrow, and a hovered one holds its close button when closing it
/// really closes it. A split's capsule holds neither: its back badge sits on the icon.
pub(super) fn icon_tab_widens(state: &AppState, tab: &Tab, section: TabSection) -> bool {
    (section == TabSection::Pinned && tab.left_pinned_page()
        || state.settings.pinned_close == PinnedClose::Close
            && hover_highlight::hovered(state, &key(tab.id())))
        && split_tabs::members(state, section, tab.id()).is_none()
}

pub(super) fn icon_tab_width(state: &AppState, tab: &Tab, section: TabSection) -> f32 {
    if section == TabSection::Pinned && tab.left_pinned_page() {
        theme::HORIZONTAL_AWAY_TAB
    } else if icon_tab_widens(state, tab, section) {
        theme::HORIZONTAL_CLOSE_TAB
    } else {
        theme::HORIZONTAL_COMPACT_TAB
    }
}

pub(super) fn item_width(
    state: &AppState,
    section: TabSection,
    item: PreviewItem,
    widths: &HashMap<TabId, f32>,
) -> f32 {
    let id = match item {
        PreviewItem::Tab(id) => id,
        PreviewItem::SourceSlot(id) | PreviewItem::DropSlot(id, _) => {
            // A dragged split's slot keeps the room of all its panes.
            let members = state.tab_drag.members(id);
            if members.len() > 1 {
                return members
                    .iter()
                    .map(|member| item_width(state, section, PreviewItem::Tab(*member), widths))
                    .sum::<f32>()
                    + split_chrome(state, section, members.len());
            }
            id
        }
    };
    if full_tab(state, section) {
        return widths
            .get(&id)
            .copied()
            .unwrap_or(theme::HORIZONTAL_TAB_MIN);
    }
    state
        .browser
        .tab(id)
        .map_or(theme::HORIZONTAL_COMPACT_TAB, |tab| {
            icon_tab_width(state, tab, section)
        })
}

/// The width `unit` takes in the strip: a joined split holds its panes and its own chrome.
pub(super) fn unit_width(
    state: &AppState,
    section: TabSection,
    unit: &Unit,
    widths: &HashMap<TabId, f32>,
) -> f32 {
    match unit {
        Unit::Split(item) => {
            item.panes
                .iter()
                .map(|id| item_width(state, section, PreviewItem::Tab(*id), widths))
                .sum::<f32>()
                + split_chrome(state, section, item.panes.len())
        }
        Unit::Item(item) => item_width(state, section, *item, widths),
    }
}
