// SPDX-License-Identifier: GPL-3.0-only

//! Two-row browser chrome using the shared browser, tab actions and drag gesture.

mod folders;
mod tab;
mod toolbar;
mod widths;

use elaris_ui::{Cx, El, Transition, col, el, row};

use super::sidebar::drag::PreviewItem;
use super::sidebar::header;
use super::theme::{self, Theme};
use crate::app::AppState;
use crate::tab::{TabId, TabSection};
use crate::ui::toolbar::{self as areas, Bar};
use elaris_core::settings::{ToolbarArea, ToolbarItem};
use tab::{divider, section_view};
use toolbar::{navigation, new_tab_button, overflow_menu};
pub(in crate::ui) use widths::full_tab;
use widths::{fixed_width, icon_tab_width, joined, joined_chrome, regular_widths, unit_width};

pub(crate) const SCROLL: &str = "horizontal-tabs-scroll";

pub(crate) fn tab_bar_visible(state: &AppState) -> bool {
    !state.browser.shown_tabs().is_empty()
        || state.settings.open_tab_on_startup
        || state.settings.show_tab_strip_when_empty
}

pub(crate) fn key(id: TabId) -> String {
    format!("horizontal-tab-{}", id.raw())
}

/// A row level with the window controls, which both rows of the chrome that sit in the title bar
/// start from: the strip of tabs and, with no tabs, the toolbar.
fn titlebar_row(key: &'static str, inset: f32, theme: &Theme) -> El {
    let bar = row()
        .key(key)
        .w_full()
        .h(theme::HORIZONTAL_STRIP_HEIGHT)
        .pr(theme::SIDEBAR_PADDING)
        .gap(theme::NAV_GAP)
        .center_y()
        .window_drag()
        .on_secondary_press(|state: &mut AppState, press, _| {
            state.open_context_menu(None, press);
        });
    // macOS reserves the traffic lights' room; elsewhere the row starts at the sidebar padding.
    #[cfg(not(elaris_ui = "linux"))]
    if inset > 0.0 {
        return bar.child(header::window_controls(inset, theme));
    }
    let _ = (inset, theme);
    bar.pl(theme::SIDEBAR_PADDING)
}

pub(super) fn view(
    state: &AppState,
    cx: &mut Cx<AppState>,
    theme: &Theme,
    overlays: &mut Vec<El>,
    reduced: bool,
) -> El {
    let motion = theme::spatial_motion(reduced, theme::TAB_REORDER_MOTION);
    #[cfg(elaris_ui = "macos")]
    let inset = cx.titlebar_inset();
    #[cfg(not(any(elaris_ui = "macos", elaris_ui = "linux")))]
    let inset = 0.0;
    #[cfg(elaris_ui = "linux")]
    let window_controls = header::linux_window_controls(state, theme);
    #[cfg(elaris_ui = "linux")]
    let inset = (theme::ICON_BUTTON + theme::NAV_GAP) * window_controls.len() as f32;
    let mut strip = titlebar_row("horizontal-tab-strip", inset, theme).on_layout_tx(
        |state: &mut AppState, rect, tx| {
            if state.sidebar.horizontal_strip_width == Some(rect[2]) {
                tx.live_only();
            } else {
                state.sidebar.horizontal_strip_width = Some(rect[2]);
            }
        },
    );

    // Compact tabs share their row with the toolbar: its start area and the address bar lead,
    // the tabs follow, and its end area trails.
    let compact = state.compact_tabs();
    if !tab_bar_visible(state) {
        let navigation_width = areas::area_width(state, ToolbarArea::Start);
        let navigation = areas::area(state, theme, ToolbarArea::Start, Bar::Horizontal, overlays);
        let address = super::omnibox::address_bar(state, cx, theme, reduced, overlays);
        // Without a tab strip, the row keeps a New Tab button unless the toolbar has one.
        let mut trailing = Vec::new();
        if !state.settings.toolbar.contains(ToolbarItem::NewTab) {
            trailing.push(new_tab_button(theme));
        }
        trailing.extend(super::bookmarks::expand_button(state, theme));
        let button = theme::ICON_BUTTON + theme::NAV_GAP;
        let trailing_buttons =
            trailing.len() as f32 * button + areas::area_width(state, ToolbarArea::End);
        trailing.extend(areas::area(
            state,
            theme,
            ToolbarArea::End,
            Bar::Horizontal,
            overlays,
        ));
        #[cfg(elaris_ui = "linux")]
        let trailing_buttons = trailing_buttons + window_controls.len() as f32 * button;
        #[cfg(not(elaris_ui = "linux"))]
        let leading_width = if inset > 0.0 {
            inset
        } else {
            theme::SIDEBAR_PADDING
        };
        #[cfg(elaris_ui = "linux")]
        let leading_width = theme::SIDEBAR_PADDING;
        let trailing_width = trailing_buttons + theme::SIDEBAR_PADDING;
        let window_width = cx
            .layout_size("window")
            .map_or(theme::WINDOW_MIN_SIZE.0, |size| size[0]);
        let minimum_left = leading_width + navigation_width + theme::NAV_GAP;
        let maximum_right = window_width - trailing_width - theme::NAV_GAP;
        let available = (maximum_right - minimum_left).max(0.0);
        // Editing spans the whole toolbar, like the suggestions that hang from it.
        let address_width =
            if state.settings.horizontal_address_bar_full_width || super::omnibox::editing(state) {
                available
            } else {
                theme::COMPACT_ADDRESS_WIDTH.min(available)
            };
        let address_left = ((window_width - address_width) / 2.0).clamp(
            minimum_left,
            (maximum_right - address_width).max(minimum_left),
        );
        let address = if state.settings.horizontal_address_bar_full_width {
            address.grow(1.0)
        } else {
            address
                .absolute(
                    address_left,
                    (theme::HORIZONTAL_STRIP_HEIGHT - theme::HORIZONTAL_FIELD_HEIGHT) / 2.0,
                )
                .w(address_width)
                .min_w(address_width)
                .grow(0.0)
        };
        let mut top_row = titlebar_row("horizontal-navigation", inset, theme);
        top_row = top_row.children(navigation);
        let full_width = state.settings.horizontal_address_bar_full_width;
        if full_width {
            top_row = top_row.child(address).children(trailing);
            #[cfg(elaris_ui = "linux")]
            {
                top_row = top_row.children(window_controls);
            }
        } else {
            top_row = top_row
                .child(
                    el().key("horizontal-empty-drag-space")
                        .grow(1.0)
                        .min_w(0.0)
                        .h_full()
                        .window_drag(),
                )
                .children(trailing);
            #[cfg(elaris_ui = "linux")]
            {
                top_row = top_row.children(window_controls);
            }
            top_row = top_row.child(address);
        }
        return col()
            .key("horizontal-chrome")
            .w_full()
            .transition(if reduced {
                Transition::none()
            } else {
                Transition::opacity()
            })
            .child(top_row);
    }

    let mut toolbar = Vec::new();
    let mut trailing = Vec::new();
    // Each button takes its width and the gap after it.
    let button = theme::ICON_BUTTON + theme::NAV_GAP;
    let (mut toolbar_buttons, mut trailing_buttons) = (0.0, 0.0);
    if compact {
        toolbar_buttons = areas::area_width(state, ToolbarArea::Start);
        toolbar.extend(areas::area(
            state,
            theme,
            ToolbarArea::Start,
            Bar::Horizontal,
            overlays,
        ));
        trailing.extend(super::bookmarks::expand_button(state, theme));
        trailing_buttons =
            trailing.len() as f32 * button + areas::area_width(state, ToolbarArea::End);
        trailing.extend(areas::area(
            state,
            theme,
            ToolbarArea::End,
            Bar::Horizontal,
            overlays,
        ));
    }
    // The address bar holds its width so the tabs, not it, give way in a narrow window.
    let mut toolbar_width = toolbar_buttons + (trailing_buttons - button).max(0.0);
    let mut editing_address = None;
    if compact {
        let address = super::omnibox::address_bar(state, cx, theme, reduced, overlays);
        if super::omnibox::editing(state) {
            // The tabs keep their place while the field spans the strip above them.
            editing_address = Some((address, toolbar_buttons, trailing_buttons));
            toolbar.push(
                el().w(theme::COMPACT_ADDRESS_WIDTH)
                    .min_w(theme::COMPACT_ADDRESS_WIDTH)
                    .grow(0.0),
            );
        } else {
            toolbar.push(
                address
                    .w(theme::COMPACT_ADDRESS_WIDTH)
                    .min_w(theme::COMPACT_ADDRESS_WIDTH)
                    .grow(0.0),
            );
        }
        toolbar_width += theme::COMPACT_ADDRESS_WIDTH + theme::NAV_GAP;
    }

    let strip_width = state.sidebar.horizontal_strip_width.unwrap_or_else(|| {
        cx.layout_size("window")
            .map_or(theme::WINDOW_MIN_SIZE.0, |size| size[0])
    });
    #[cfg(not(elaris_ui = "linux"))]
    let leading = inset.max(theme::SIDEBAR_PADDING);
    #[cfg(elaris_ui = "linux")]
    let leading = inset + theme::SIDEBAR_PADDING;
    // Between the tabs' scroll area, the new tab button and the drag space, plus the one after
    // macOS's window controls.
    let gaps = 2 + usize::from(cfg!(not(elaris_ui = "linux")) && inset > 0.0);
    let viewport_width = strip_width
        - leading
        - theme::SIDEBAR_PADDING
        - theme::ICON_BUTTON
        - theme::ROW_PADDING
        - gaps as f32 * theme::NAV_GAP
        - toolbar_width;
    // Pinned tabs show only once there are some; tabs join them from the context menu. Private
    // windows keep no favourites, so they show no empty spot for them either.
    let sections: Vec<_> = TabSection::ORDER
        .into_iter()
        .map(|section| {
            (
                section,
                state
                    .tab_drag
                    .preview_items(state.browser.shown_tabs(), section),
            )
        })
        .filter(|(section, items)| {
            *section == TabSection::Regular
                || !items.is_empty()
                || *section == TabSection::Favourite && !state.browser.private
        })
        .collect();
    // Tabs in closed folders show only as their folder's chip.
    let outline = state.folder_outline(TabSection::Regular);
    let hidden = folders::hidden_tabs(&outline);
    let strip_entries = folders::strip(state, &outline);
    let none = std::collections::HashSet::new();
    let count = |section| {
        state
            .browser
            .shown_tabs()
            .iter()
            .filter(|tab| tab.section() == section && !hidden.contains(&tab.id()))
            .count()
    };
    let regular = count(TabSection::Regular);
    let joined = joined(state);
    // Full pinned tabs size like regular tabs, each followed by a gap. A joined split in a full
    // section takes its own chrome in place of the gaps between its panes.
    let pinned_spacing = if state.settings.horizontal_full_pinned_tabs {
        count(TabSection::Pinned) as f32 * theme::TAB_GAP
            + joined_chrome(state, TabSection::Pinned, &none)
    } else {
        0.0
    };
    // Chips count as entries too, so the gaps are one fewer than tabs and chips together.
    let regular_spacing = (regular as f32 * theme::TAB_GAP
        + folders::chips_width(state, &strip_entries)
        - theme::TAB_GAP)
        .max(0.0)
        + joined_chrome(state, TabSection::Regular, &hidden);
    let dividers = sections
        .windows(2)
        .filter(|pair| !pair[0].1.is_empty() && !pair[1].1.is_empty())
        .count();
    let divider_width = dividers as f32 * theme::HORIZONTAL_DIVIDER_SPACE;
    // Icon tabs, each followed by a gap, and the dividers keep their width as the strip narrows.
    // An empty section still takes its spot.
    let compact_width = sections
        .iter()
        .filter(|(section, _)| !full_tab(state, *section))
        .map(|(section, _)| {
            let tabs = state
                .browser
                .shown_tabs()
                .iter()
                .filter(|tab| tab.section() == *section)
                .map(|tab| icon_tab_width(state, tab, *section) + theme::TAB_GAP)
                .sum::<f32>();
            (tabs + joined_chrome(state, *section, &none)).max(theme::HORIZONTAL_EMPTY_SECTION)
        })
        .sum::<f32>()
        + divider_width;
    // A folded pane keeps its width as the strip narrows.
    let min_width = |section| {
        state
            .browser
            .shown_tabs()
            .iter()
            .filter(|tab| {
                tab.section() == section && full_tab(state, section) && !hidden.contains(&tab.id())
            })
            .map(|tab| fixed_width(joined.get(&tab.id()), tab).unwrap_or(theme::HORIZONTAL_TAB_MIN))
            .sum::<f32>()
    };
    let min_regular = (min_width(TabSection::Regular) + regular_spacing)
        .max(theme::HORIZONTAL_EMPTY_SECTION)
        + min_width(TabSection::Pinned)
        + pinned_spacing;
    let overflow = compact_width + min_regular > viewport_width + 0.5;
    let reserve = if overflow {
        theme::ICON_BUTTON + theme::NAV_GAP
    } else {
        0.0
    };
    let widths = regular_widths(
        state,
        &joined,
        &hidden,
        viewport_width - reserve - compact_width - min_regular,
    );
    let width_of = |section, items: &[PreviewItem]| {
        if section == TabSection::Regular {
            return folders::strip_width(state, &strip_entries, &widths)
                .max(theme::HORIZONTAL_EMPTY_SECTION);
        }
        let units = crate::ui::split_tabs::units(state, section, items);
        let tabs = units
            .iter()
            .map(|unit| unit_width(state, section, unit, &widths))
            .sum::<f32>();
        let gaps = match section {
            TabSection::Favourite | TabSection::Pinned => units.len(),
            TabSection::Regular => units.len().saturating_sub(1),
        } as f32
            * theme::TAB_GAP;
        (tabs + gaps).max(theme::HORIZONTAL_EMPTY_SECTION)
    };
    let regular_width = state
        .browser
        .shown_tabs()
        .iter()
        .filter(|tab| full_tab(state, tab.section()) && !hidden.contains(&tab.id()))
        .map(|tab| widths[&tab.id()])
        .sum::<f32>()
        + regular_spacing
        + pinned_spacing;
    let committed_width = compact_width + regular_width.max(theme::HORIZONTAL_EMPTY_SECTION);
    let preview_width = sections
        .iter()
        .map(|(section, items)| width_of(*section, items))
        .sum::<f32>()
        + divider_width;
    // Keep the viewport from contracting beneath the pointer when a drag removes a tab.
    let content_width = committed_width.max(preview_width);
    let mut content = row()
        .key("horizontal-tab-sections")
        .role("tablist")
        .label("Tabs")
        .h(theme::HORIZONTAL_TAB_HEIGHT)
        .center_y();
    for (index, (section, items)) in sections.iter().enumerate() {
        if index > 0 && !items.is_empty() && !sections[index - 1].1.is_empty() {
            content = content.child(divider(*section, theme));
        }
        content = content.child(section_view(
            state,
            *section,
            items,
            &strip_entries,
            &widths,
            motion,
            theme,
        ));
    }
    strip = strip
        .children(toolbar)
        .child(
            row()
                .key(SCROLL)
                .w(content_width.min((viewport_width - reserve).max(0.0)))
                .min_w(0.0)
                .shrink()
                .h_full()
                .center_y()
                .window_drag()
                .clip_soft(0.0)
                .on_layout_tx(move |state: &mut AppState, rect, tx| {
                    state.tab_drag.set_horizontal_viewport(rect);
                    if !overflow && state.sidebar.overflow_menu_open {
                        state.sidebar.overflow_menu_open = false;
                    } else {
                        tx.live_only();
                    }
                })
                .on_secondary_press(|state: &mut AppState, press, _| {
                    state.open_context_menu(None, press)
                })
                .child(content),
        )
        .child(new_tab_button(theme));
    if overflow {
        strip = strip.child(overflow_menu(state, cx, theme, overlays));
    }
    strip = strip.child(
        el().key("horizontal-window-drag")
            .grow(1.0)
            .min_w(theme::ROW_PADDING)
            .h_full()
            .window_drag()
            .on_secondary_press(|state: &mut AppState, press, _| {
                state.open_context_menu(None, press);
            }),
    );
    strip = strip.children(trailing);
    #[cfg(elaris_ui = "linux")]
    {
        strip = strip.children(window_controls);
    }

    if let Some((address, before, after)) = editing_address {
        let left = leading + before;
        let right = strip_width - theme::SIDEBAR_PADDING - after;
        strip = strip.child(
            address
                .absolute(
                    left,
                    (theme::HORIZONTAL_STRIP_HEIGHT - theme::HORIZONTAL_FIELD_HEIGHT) / 2.0,
                )
                .w((right - left).max(theme::COMPACT_ADDRESS_WIDTH))
                .min_w(0.0)
                .grow(0.0),
        );
    }

    let chrome = col()
        .key("horizontal-chrome")
        .w_full()
        .transition(if reduced {
            Transition::none()
        } else {
            Transition::opacity()
        })
        .child(strip.arrives_whole());
    if compact {
        chrome
    } else {
        chrome.child(navigation(state, cx, theme, overlays, reduced))
    }
}
