// SPDX-License-Identifier: GPL-3.0-only

//! Tabs & sidebar: where tabs, the sidebar and the address bar sit, pinned tabs and Split View.
//! Layout presets and the page style are in Appearance.

use elaris_ui::El;
use elaris_ui_kit::SegmentedControl;

use crate::app::AppState;
use crate::ui::components::menu::Dropdown;
use crate::ui::components::widgets::switch_kit;
use crate::ui::internal::PageContext;
use crate::ui::theme;
use elaris_core::settings::{
    AddressBarPosition, CompactToolbarStyle, NewTabPosition, PinnedClose, SidebarSide,
};

use super::entry::Entry;
use super::row::{preference, setting, toggle};
use super::{previewed_section, section, sketch};

const COMPACT_TABS: Entry = Entry::new(
    "compact-tabs",
    "Compact tabs",
    "Put the tabs, navigation and address bar in a single row.",
)
.keywords(&["single row", "toolbar"])
.when(horizontal);
const HORIZONTAL_PINNED: Entry = Entry::new(
    "horizontal-pinned-tabs",
    "Pinned tabs",
    "Show pinned tabs as icons, or as full tabs with their titles.",
)
.keywords(&["favourites", "icons"])
.when(horizontal);
const OPEN_TAB_ON_STARTUP: Entry = Entry::new(
    "open-tab-on-startup",
    "Open a new tab on startup",
    "Start horizontal windows with a blank tab ready for an address.",
)
.keywords(&["blank", "launch", "session"])
.when(horizontal);
const TAB_STRIP_WHEN_EMPTY: Entry = Entry::new(
    "tab-row-when-empty",
    "Show tab row when empty",
    "Keep the horizontal tab row visible when no tabs are open.",
)
.keywords(&["tab strip", "empty window"])
.when(horizontal);
const EMPTY_ADDRESS_BAR: Entry = Entry::new(
    "empty-window-address-bar",
    "Empty window address bar",
    "Choose a centered compact field or one that fills the available width.",
)
.keywords(&["width", "centered", "full width"])
.when(horizontal);
const NEW_TAB_BUTTON: Entry = Entry::new(
    "new-tab-button",
    "New Tab button",
    "Choose where New Tab sits in the vertical sidebar, or hide the button.",
)
.keywords(&["plus", "add tab", "top", "bottom"])
.when(vertical);
const PINNED_CLOSE: Entry = Entry::new(
    "pinned-close",
    "When closing a pinned tab",
    "Unless set to close the tab, favourites and pinned tabs stay in the sidebar. Resetting goes back to the page you pinned, with fresh history.",
)
.keywords(&["favourite", "favorite", "hibernate", "reset"]);
const PINNED_RESTORE: Entry = Entry::new(
    "pinned-restore-home",
    "Open pinned pages on launch",
    "Restore favourites and pinned tabs on the page you pinned instead of the last one you saw.",
)
.keywords(&["favourite", "restore", "session", "startup"]);
const PINNED_NEW_TAB: Entry = Entry::new(
    "pinned-other-sites",
    "Open other sites in a new tab",
    "An address for another site, typed into a favourite or pinned tab, opens in a new tab.",
)
.keywords(&["favourite", "navigate"]);
const SIDEBAR_SIDE: Entry = Entry::new(
    "sidebar-position",
    "Sidebar position",
    "Choose which side of the window the vertical sidebar sits on.",
)
.keywords(&["left", "right", "edge"]);
const ADDRESS_BAR: Entry = Entry::new(
    "address-bar",
    "Address bar",
    "Place the address bar in the sidebar, above the page, or in a compact toolbar inside the page.",
)
.keywords(&["omnibox", "url", "compact", "toolbar", "sidebar"])
.when(vertical);
const HIDDEN_SIDEBAR: Entry = Entry::new(
    "hidden-sidebar",
    "When the sidebar is hidden",
    "Keep a toolbar with the address bar above the page, or let the page fill the window.",
)
.keywords(&["collapse", "toolbar", "full window", "reveal"])
.when(hidden_sidebar_choice);
const COMPACT_TOOLBAR_STYLE: Entry = Entry::new(
    "compact-toolbar-style",
    "Compact toolbar",
    "Keep the toolbar in a row above the page, or float it over the page, shrinking as you scroll.",
)
.keywords(&["floating", "docked", "address bar", "scroll", "shrink"])
.when(compact_toolbar_choice);
const SPLIT_LIMIT: Entry = Entry::new(
    "split-view-limit",
    "Maximum panes",
    "Choose how many pages can appear in the split view grid. Higher limits are available in config.toml.",
)
.keywords(&["split view", "grid", "side by side"]);
const SPLIT_ALL_TITLES: Entry = Entry::new(
    "split-all-titles",
    "Show every pane's title",
    "Each tab in a split keeps its title until the sidebar runs out of room. The tab strip shows a split off screen as icons only. Off, only the focused tab keeps its title and the rest show their icons.",
)
.keywords(&["split view", "pane", "icons"]);

fn horizontal(state: &AppState) -> bool {
    state.horizontal_tabs()
}

fn vertical(state: &AppState) -> bool {
    !state.horizontal_tabs()
}

fn hidden_sidebar_choice(state: &AppState) -> bool {
    vertical(state) && state.settings.address_bar == AddressBarPosition::Sidebar
}

fn compact_toolbar_choice(state: &AppState) -> bool {
    state.compact_toolbar()
}

pub(super) const ENTRIES: &[&Entry] = &[
    &COMPACT_TABS,
    &HORIZONTAL_PINNED,
    &OPEN_TAB_ON_STARTUP,
    &TAB_STRIP_WHEN_EMPTY,
    &EMPTY_ADDRESS_BAR,
    &NEW_TAB_BUTTON,
    &PINNED_CLOSE,
    &PINNED_RESTORE,
    &PINNED_NEW_TAB,
    &SIDEBAR_SIDE,
    &ADDRESS_BAR,
    &HIDDEN_SIDEBAR,
    &COMPACT_TOOLBAR_STYLE,
    &SPLIT_LIMIT,
    &SPLIT_ALL_TITLES,
];

pub(super) fn sections(cx: &mut PageContext) -> Vec<El> {
    vec![tabs(cx), pinned_tabs(cx), sidebar(cx), split_view(cx)]
}

/// A switch for a layout setting: the layout animates to its new shape.
fn layout_switch(
    cx: &PageContext,
    label: &'static str,
    on: bool,
    set: fn(&mut AppState, bool),
) -> El {
    elaris_ui_kit::Switch::new(on)
        .standard()
        .label(label)
        .hide_label()
        .on_toggle_tx(move |state: &mut AppState, tx| {
            set(state, !on);
            tx.animated();
            tx.motion(theme::SIDEBAR_TOGGLE);
        })
        .build(&switch_kit(&cx.kit))
}

/// A segmented control over `labels` that applies `pick` and animates the layout.
fn layout_segments(
    cx: &PageContext,
    label: &'static str,
    labels: &[&str],
    selected: Option<usize>,
    pick: fn(&mut AppState, usize),
) -> El {
    SegmentedControl::new(labels, selected)
        .width(Some(theme::PAGE_CONTROL_WIDTH))
        .label(label)
        .on_pick(move |state: &mut AppState, index, tx| {
            pick(state, index);
            tx.animated();
            tx.motion(theme::SIDEBAR_TOGGLE);
        })
        .build(&cx.kit)
}

/// Where tabs go, and the choices that only make sense for the chosen layout.
fn tabs(cx: &mut PageContext) -> El {
    let state = cx.state;
    let settings = &state.settings;
    let mut rows = Vec::new();
    if horizontal(state) {
        rows.extend([
            toggle(
                cx,
                &COMPACT_TABS,
                layout_switch(
                    cx,
                    "Compact tabs",
                    settings.compact_tabs,
                    AppState::set_compact_tabs,
                ),
            ),
            setting(
                cx,
                &HORIZONTAL_PINNED,
                layout_segments(
                    cx,
                    "Pinned tabs",
                    &["Icons", "Full tabs"],
                    Some(usize::from(settings.horizontal_full_pinned_tabs)),
                    |state, index| state.set_horizontal_full_pinned_tabs(index == 1),
                ),
            ),
            preference(
                cx,
                &OPEN_TAB_ON_STARTUP,
                |s| s.settings.open_tab_on_startup,
                AppState::set_open_tab_on_startup,
            ),
            preference(
                cx,
                &TAB_STRIP_WHEN_EMPTY,
                |s| s.settings.show_tab_strip_when_empty,
                AppState::set_show_tab_strip_when_empty,
            ),
            setting(
                cx,
                &EMPTY_ADDRESS_BAR,
                layout_segments(
                    cx,
                    "Empty window address bar",
                    &["Centered compact", "Full width"],
                    Some(usize::from(settings.horizontal_address_bar_full_width)),
                    |state, index| state.set_horizontal_address_bar_full_width(index == 1),
                ),
            ),
        ]);
    } else {
        let new_tab = SegmentedControl::new(
            &NewTabPosition::ALL.map(NewTabPosition::label),
            NewTabPosition::ALL
                .iter()
                .position(|position| *position == settings.new_tab_position),
        )
        .width(Some(theme::PAGE_CONTROL_WIDTH))
        .label("New Tab Button")
        .on_pick(|state: &mut AppState, index, tx| {
            state.set_new_tab_position(NewTabPosition::ALL[index]);
            tx.animated();
            tx.motion(theme::TAB_REORDER_MOTION);
        })
        .build(&cx.kit);
        rows.push(setting(cx, &NEW_TAB_BUTTON, new_tab));
    }
    section("Tabs", cx.theme, rows)
}

/// What favourites and pinned tabs do on close, on launch, and when the address bar leaves their site.
fn pinned_tabs(cx: &mut PageContext) -> El {
    let settings = &cx.state.settings;
    let close = Dropdown::new("settings-pinned-close", "When closing a pinned tab")
        .options(PinnedClose::ALL.map(|option| (option, option.label())))
        .current(settings.pinned_close)
        .on_choose(AppState::set_pinned_close)
        .build(cx.state, cx.theme, cx.overlays);
    section(
        "Pinned tabs",
        cx.theme,
        [
            setting(cx, &PINNED_CLOSE, close),
            preference(
                cx,
                &PINNED_RESTORE,
                |s| s.settings.pinned_restore_home,
                AppState::set_pinned_restore_home,
            ),
            preference(
                cx,
                &PINNED_NEW_TAB,
                |s| s.settings.pinned_other_sites_in_new_tab,
                AppState::set_pinned_other_sites_in_new_tab,
            ),
        ],
    )
}

/// The sidebar's side and, for vertical tabs, where the address bar lives.
fn sidebar(cx: &mut PageContext) -> El {
    let state = cx.state;
    let mut rows = vec![setting(
        cx,
        &SIDEBAR_SIDE,
        layout_segments(
            cx,
            "Sidebar Position",
            &SidebarSide::ALL.map(SidebarSide::label),
            SidebarSide::ALL
                .iter()
                .position(|side| *side == state.settings.sidebar_side),
            |state, index| state.set_sidebar_side(SidebarSide::ALL[index]),
        ),
    )];
    if vertical(state) {
        rows.push(setting(
            cx,
            &ADDRESS_BAR,
            layout_segments(
                cx,
                "Address Bar",
                &AddressBarPosition::ALL.map(AddressBarPosition::label),
                AddressBarPosition::ALL
                    .iter()
                    .position(|position| *position == state.settings.address_bar),
                |state, index| state.set_address_bar(AddressBarPosition::ALL[index]),
            ),
        ));
        if hidden_sidebar_choice(state) {
            rows.push(setting(
                cx,
                &HIDDEN_SIDEBAR,
                layout_segments(
                    cx,
                    "When the sidebar is hidden",
                    &["Keep toolbar", "Fill window"],
                    Some(usize::from(!state.settings.collapsed_toolbar)),
                    |state, index| state.set_collapsed_toolbar(index == 0),
                ),
            ));
        }
    }
    if compact_toolbar_choice(state) {
        rows.push(setting(
            cx,
            &COMPACT_TOOLBAR_STYLE,
            layout_segments(
                cx,
                "Compact toolbar",
                &CompactToolbarStyle::ALL.map(CompactToolbarStyle::label),
                CompactToolbarStyle::ALL
                    .iter()
                    .position(|style| *style == state.settings.compact_toolbar_style),
                |state, index| state.set_compact_toolbar_style(CompactToolbarStyle::ALL[index]),
            ),
        ));
    }
    let state = cx.state;
    let theme = cx.theme;
    previewed_section(
        "Sidebar",
        theme,
        state.sidebar_preview_shut,
        |state| state.sidebar_preview_shut = !state.sidebar_preview_shut,
        || sketch::sidebar(state, theme),
        rows,
    )
}

fn split_view(cx: &mut PageContext) -> El {
    const OPTIONS: [usize; 3] = [2, 3, 4];
    let selected = OPTIONS
        .iter()
        .position(|limit| *limit == cx.state.settings.split_view_limit);
    let limit = SegmentedControl::new(&["2", "3", "4"], selected)
        .width(Some(theme::PAGE_CONTROL_WIDTH))
        .label("Maximum split panes")
        .on_pick(|state: &mut AppState, index, _| state.set_split_view_limit(OPTIONS[index]))
        .build(&cx.kit);
    let state = cx.state;
    let theme = cx.theme;
    previewed_section(
        "Split view",
        theme,
        state.split_preview_shut,
        |state| state.split_preview_shut = !state.split_preview_shut,
        || sketch::split(state, theme),
        [
            setting(cx, &SPLIT_LIMIT, limit),
            preference(
                cx,
                &SPLIT_ALL_TITLES,
                |s| s.settings.split_all_titles,
                AppState::set_split_all_titles,
            ),
        ],
    )
}
