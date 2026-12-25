// SPDX-License-Identifier: GPL-3.0-only

//! The tabs of the strip: its sections, the dividers between them, and each tab.

use std::collections::HashMap;

use super::folders::{Entry, Strip, chip, folder_slot, holder};
use super::key;
use super::widths::{CAPSULE_GAP, CAPSULE_INSET, Joined, joined, unit_width};
use crate::app::AppState;
use crate::tab::{Tab, TabId, TabSection};
use crate::ui::components::controls::{current_row_title, row_button_titled};
use crate::ui::components::hover_highlight;
use crate::ui::components::rule::HAIRLINE;
use crate::ui::components::surface;
use crate::ui::sidebar::drag::PreviewItem;
use crate::ui::sidebar::hover;
use crate::ui::sidebar::tabs::{
    Speaker, activate_pressed, close_pressed, dim_if_asleep, end_button, open_tab_menu,
    tab_drag_handler, tab_icon, with_audio,
};
use crate::ui::split_tabs::{self, SplitItem, Unit, units};
use crate::ui::tab_name;
use crate::ui::theme::{self, Theme};
use elaris_ui::{El, Spring, Tx, el, row};

/// The hairline before `section`, which sets it apart from the one before, as in the sidebar.
pub(super) fn divider(section: TabSection, theme: &Theme) -> El {
    el().key(match section {
        TabSection::Favourite => "horizontal-divider-favourites",
        TabSection::Pinned => "horizontal-divider-pinned",
        TabSection::Regular => "horizontal-divider-regular",
    })
    .w(HAIRLINE)
    .h(theme::HORIZONTAL_DIVIDER_HEIGHT)
    .mr(theme::HORIZONTAL_DIVIDER_SPACE - HAIRLINE)
    .fill(theme.overlay_border)
    .a11y_hidden()
}

/// One section of the strip. The regular tabs lay out from `strip`, with their folders.
pub(super) fn section_view(
    state: &AppState,
    section: TabSection,
    items: &[PreviewItem],
    strip: &Strip,
    widths: &HashMap<TabId, f32>,
    motion: Spring,
    theme: &Theme,
) -> El {
    let mut group = row()
        .key(match section {
            TabSection::Favourite => "horizontal-favourites",
            TabSection::Pinned => "horizontal-pinned",
            TabSection::Regular => "horizontal-regular",
        })
        .h(theme::HORIZONTAL_TAB_HEIGHT)
        .min_w(theme::HORIZONTAL_EMPTY_SECTION)
        .pr(if section != TabSection::Regular {
            theme::TAB_GAP
        } else {
            0.0
        })
        .gap(theme::TAB_GAP)
        .on_layout_tx(move |state: &mut AppState, rect, tx| {
            state.tab_drag.set_section_rect(section, rect);
            // The Pinned section leaves the strip with its last tab; Regular then lays out again.
            if section == TabSection::Regular
                && state.browser.section_root(TabSection::Pinned).is_empty()
                && !state
                    .browser
                    .shown_tabs()
                    .iter()
                    .any(|tab| tab.section() == TabSection::Pinned)
            {
                state.tab_drag.forget_section_rect(TabSection::Pinned);
            }
            tx.live_only();
        });

    if items.is_empty() && strip.lines.is_empty() && state.tab_drag.has_preview() {
        group = group.child(
            el().size(theme::HORIZONTAL_EMPTY_SECTION / 2.0, theme::CLOSE_BUTTON)
                .radius(theme::HORIZONTAL_TAB_RADIUS)
                .fill(theme.hover)
                .a11y_hidden(),
        );
    }
    if section != TabSection::Favourite {
        let count = strip.lines.len();
        let dragged_folder = state.tab_drag.dragged_folder();
        for (index, line) in strip.lines.iter().enumerate() {
            let element = match line.entry {
                Entry::Chip(folder) => state
                    .browser
                    .folder(folder)
                    .map(|folder| chip(state, folder, theme)),
                Entry::Unit(at) => {
                    let unit = &strip.units[at];
                    let width = unit_width(state, section, unit, widths);
                    let size = |element: El| element.size(width, theme::HORIZONTAL_TAB_HEIGHT);
                    match (unit, dragged_folder) {
                        (Unit::Item(PreviewItem::SourceSlot(_)), Some(folder)) => {
                            Some(folder_slot(state, folder, false, theme))
                        }
                        (Unit::Item(PreviewItem::DropSlot(_, true)), Some(folder)) => {
                            Some(folder_slot(state, folder, true, theme))
                        }
                        (Unit::Split(item), _) => {
                            split_view(state, section, item, widths, theme).map(size)
                        }
                        (Unit::Item(item), _) => {
                            item_view(state, section, *item, width, theme).map(size)
                        }
                    }
                }
            };
            let Some(element) = element else {
                continue;
            };
            let element = element.position_in_set(index + 1, count);
            group = group.child(
                holder(state, strip, index, element, theme)
                    .motion(motion)
                    .animate_layout(),
            );
        }
        return group;
    }
    let units = units(state, section, items);
    for (index, unit) in units.iter().enumerate() {
        let width = unit_width(state, section, unit, widths);
        let element = match unit {
            Unit::Split(item) => split_view(state, section, item, widths, theme),
            Unit::Item(item) => item_view(state, section, *item, width, theme),
        };
        let Some(element) = element else {
            continue;
        };
        group = group.child(
            element
                .size(width, theme::HORIZONTAL_TAB_HEIGHT)
                .position_in_set(index + 1, units.len())
                .motion(motion)
                .animate_layout(),
        );
    }
    group
}

fn item_view(
    state: &AppState,
    section: TabSection,
    item: PreviewItem,
    width: f32,
    theme: &Theme,
) -> Option<El> {
    Some(match item {
        PreviewItem::Tab(id) => tab_view(state, state.browser.tab(id)?, width, theme),
        PreviewItem::SourceSlot(id) => held_slot(state, el().key(key(id)), id),
        PreviewItem::DropSlot(id, same_section) => {
            let slot = el()
                .key(if same_section {
                    key(id)
                } else {
                    format!("{}-drop", key(id))
                })
                .radius(theme::HORIZONTAL_TAB_RADIUS)
                .fill(theme.tab_drop_indicator)
                .opacity(0.38)
                .on_layout_tx(move |state: &mut AppState, rect, tx| {
                    state.tab_drag.record_placeholder(section, rect);
                    tx.live_only();
                });
            if same_section {
                held_slot(state, slot, id)
            } else {
                slot
            }
        }
    })
}

/// The slot of the dragged tab, which keeps holding the press. A dragged split's slot stays under
/// its group's key, so the press keeps its path when the split stops being drawn as one item.
fn held_slot(state: &AppState, slot: El, id: TabId) -> El {
    let members = state.tab_drag.members(id);
    let group = (members.len() > 1).then(|| split_tabs::group_key(members[0]));
    let slot = tab_drag_handler(slot.w_full().h_full(), id, move |_| members.clone());
    match group {
        Some(key) => row().key(key).child(slot),
        None => slot,
    }
}

/// A split joined into one item: a capsule of icons or a row of segments.
fn split_view(
    state: &AppState,
    section: TabSection,
    item: &SplitItem,
    widths: &HashMap<TabId, f32>,
    theme: &Theme,
) -> Option<El> {
    let panes = item.panes.clone();
    let record = move |state: &mut AppState, rect, tx: &mut Tx| {
        if state.tab_drag.record_group_rect(section, &panes, rect) {
            tx.animated();
            tx.motion(theme::TAB_REORDER_MOTION);
            tx.wake_after(std::time::Duration::ZERO);
        } else {
            tx.live_only();
        }
    };
    let joined = joined(state);
    let layout = joined.get(&item.panes[0]).copied()?;
    let capsule = matches!(layout, Joined::Capsule);
    let inset = if capsule {
        CAPSULE_INSET
    } else {
        theme::SPLIT_INSET
    };
    let group = row()
        .key(item.key())
        .h(theme::HORIZONTAL_TAB_HEIGHT)
        .px(inset)
        .gap(if capsule {
            CAPSULE_GAP
        } else {
            theme::SPLIT_PANE_GAP
        })
        .center_y()
        .radius(theme::HORIZONTAL_TAB_RADIUS)
        .continuous_corners()
        .on_layout_tx(record);
    let mut group = if item.shown {
        active_tab(state.connected_tabs(), group, theme)
    } else {
        surface::split_tab(group, false, theme)
    };
    if item.panes.iter().all(|id| state.tab_drag.is_hidden(*id)) {
        group = group.opacity(0.0).opacity_motion(elaris_ui::Anim::INSTANT);
    }
    let reorder = theme::spatial_motion(state.reduced_motion(), theme::TAB_REORDER_MOTION);
    let lit = |id: TabId| id == item.focus || hover_highlight::hovered(state, &key(id));
    let mut previous = None;
    for id in item.panes.iter().copied() {
        let Some(tab) = state.browser.tab(id) else {
            continue;
        };
        let active = state.browser.active_tab().is_some_and(|tab| tab.id() == id);
        let folded = match joined.get(&id) {
            Some(Joined::Segment { folded }) => *folded,
            _ => true,
        };
        let color = if active { theme.text } else { theme.text_muted };
        let width = widths
            .get(&id)
            .copied()
            .unwrap_or(theme::HORIZONTAL_COMPACT_TAB);
        let mut pane = if capsule || (!folded && icon_only(tab, width)) {
            el().key(key(id))
                .center()
                .child(split_tabs::badged_icon(
                    state,
                    tab,
                    active,
                    theme::ICON,
                    theme,
                ))
                .hover_group()
                .children(split_tabs::folded_close(state, tab, theme))
        } else {
            let icon = if folded {
                split_tabs::badged_icon(state, tab, active, theme::ICON, theme)
            } else {
                tab_icon(state, tab, active, theme::ICON, theme)
            };
            let title = if tab_name::renaming(state, id) {
                tab_name::field(state, id, theme)
            } else {
                current_row_title(tab.label(), active, color)
            };
            let title = title
                .opacity(if folded { 0.0 } else { 1.0 })
                .opacity_motion(theme::spatial_motion(
                    state.reduced_motion(),
                    theme::TAB_PRESENCE_MOTION,
                ));
            let end = if folded {
                split_tabs::folded_close(state, tab, theme)
            } else if width >= theme::HORIZONTAL_TAB_MIN {
                end_button(state, tab, section, active, theme)
            } else {
                None
            };
            row_button_titled(
                &key(id),
                with_audio(icon, Speaker::of(tab), id, active, theme),
                tab.label(),
                title,
                theme,
            )
            .hover_group()
            .children(end)
        };
        pane = pane
            .h(theme::HORIZONTAL_TAB_HEIGHT - 2.0 * inset)
            .radius(theme::HORIZONTAL_TAB_RADIUS - inset)
            .continuous_corners()
            .min_w(0.0)
            .motion(reorder)
            .animate_layout();
        pane = if !capsule {
            pane.w(width).min_w(width).grow(0.0)
        } else {
            pane.w(0.0).grow(1.0)
        };
        if !active && state.tab_selected(id) {
            pane = pane.fill(theme.tab_drag);
        } else if item.shown && id == item.focus {
            pane = pane.fill(theme.address_field);
        }
        if let Some(previous) = previous {
            pane = pane.child(split_tabs::separator(
                state,
                !lit(previous) && !lit(id),
                5.0,
                theme,
            ));
        }
        previous = Some(id);
        group = group.child(tab_actions(
            dim_if_asleep(pane, tab),
            state,
            tab,
            active,
            item.panes.clone(),
        ));
    }
    Some(group)
}

pub(in crate::ui) fn active_tab(connected: bool, tile: El, theme: &Theme) -> El {
    if !connected {
        return surface::current_tab(tile, theme);
    }
    let radius = theme::ICON_BUTTON_RADIUS;
    let base = (theme::HORIZONTAL_STRIP_HEIGHT - theme::HORIZONTAL_TAB_HEIGHT) / 2.0;
    let fill = theme.tab_active.alpha(1.0);
    let corner = |glyph, left, right| {
        elaris_ui::icon(glyph, 2.0 * radius)
            .color(fill)
            .pin(left, None, right, Some(-base))
            .inert()
            .a11y_hidden()
    };
    tile.corners([radius, radius, 0.0, 0.0])
        .fill(fill)
        .hover(fill)
        .press(fill)
        .press_scale(1.0)
        .child(
            el().key("connected-tab-base")
                .pin(Some(0.0), None, Some(0.0), Some(-base))
                .h(base)
                .fill(fill)
                .inert()
                .a11y_hidden(),
        )
        .child(corner(
            &crate::ui::icons::TAB_CORNER_LEFT,
            Some(-radius),
            None,
        ))
        .child(corner(
            &crate::ui::icons::TAB_CORNER_RIGHT,
            None,
            Some(-radius),
        ))
}

pub(in crate::ui) fn icon_only(tab: &Tab, width: f32) -> bool {
    let audio = if tab.playing_audio || tab.muted {
        theme::AUDIO_GAP + theme::AUDIO_BUTTON
    } else {
        0.0
    };
    width < 2.0 * theme::HORIZONTAL_COMPACT_TAB + audio
}

fn tab_view(state: &AppState, tab: &Tab, width: f32, theme: &Theme) -> El {
    let id = tab.id();
    let active = state.browser.active_tab().is_some_and(|tab| tab.id() == id);
    let section = tab.section();
    let label = tab.label();
    let mut tile = if !icon_only(tab, width) {
        let icon = tab_icon(state, tab, active, theme::ICON, theme);
        let color = if active { theme.text } else { theme.text_muted };
        let title = if tab_name::renaming(state, id) {
            tab_name::field(state, id, theme)
        } else {
            current_row_title(label, active, color)
        };
        row_button_titled(
            &key(id),
            with_audio(icon, Speaker::of(tab), id, active, theme),
            label,
            title,
            theme,
        )
        .hover_group()
        .children(if width >= theme::HORIZONTAL_TAB_MIN {
            end_button(state, tab, section, active, theme)
        } else {
            split_tabs::folded_close(state, tab, theme)
        })
    } else {
        el().key(key(id))
            .center()
            .radius(theme::HORIZONTAL_TAB_RADIUS)
            .continuous_corners()
            .focus_ring(theme::FOCUS_WIDTH, 1.0, theme.focus)
            .child(split_tabs::badged_icon(
                state,
                tab,
                active,
                theme::ICON,
                theme,
            ))
            .hover_group()
            .children(split_tabs::folded_close(state, tab, theme))
    };
    tile = dim_if_asleep(
        tile.radius(theme::HORIZONTAL_TAB_RADIUS)
            .continuous_corners()
            .hover(theme.hover)
            .press(theme.press)
            .press_scale(theme::PRESS_SCALE),
        tab,
    );
    if active {
        tile = active_tab(state.connected_tabs(), tile, theme);
    } else if state.tab_selected(id) {
        tile = tile.fill(theme.tab_drag);
    } else if section == TabSection::Favourite {
        tile = tile.fill(theme.address_field);
    }
    if split_tabs::scattered(state, id) {
        tile = tile.child(
            row()
                .pin(
                    Some(0.0),
                    None,
                    Some(0.0),
                    Some(theme::SPLIT_MARKER_THICKNESS),
                )
                .justify_center()
                .inert()
                .a11y_hidden()
                .child(
                    el().key(format!("split-tab-marker-{}", id.raw()))
                        .size(theme::ICON, theme::SPLIT_MARKER_THICKNESS)
                        .radius(theme::SPLIT_MARKER_THICKNESS / 2.0)
                        .fill(if active {
                            theme.accent
                        } else {
                            theme.text_muted
                        }),
                ),
        );
    }
    tab_actions(tile, state, tab, active, vec![id])
}

/// What every tab in the strip answers to: its label and role, presses, its place for drops,
/// dragging `members` with it, and the hover preview.
fn tab_actions(tile: El, state: &AppState, tab: &Tab, active: bool, members: Vec<TabId>) -> El {
    let id = tab.id();
    let section = tab.section();
    let mut tile = tile;
    if state.tab_drag.is_hidden(id) {
        tile = tile.opacity(0.0).opacity_motion(elaris_ui::Anim::INSTANT);
    }
    let renaming = tab_name::renaming(state, id);
    let mut tile = tile
        .label(tab.label())
        .role("tab")
        .checked(active)
        .focusable(true);
    if !renaming {
        tile = tile.on_press_tx(move |state: &mut AppState, tx| {
            activate_pressed(state, id, tx);
        });
    }
    let tile = tile
        .on_middle_press(move |state: &mut AppState, tx| {
            close_pressed(state, id, tx);
        })
        .on_secondary_press(move |state: &mut AppState, press, tx| {
            open_tab_menu(state, id, press, &key(id), tx);
        })
        .on_layout_tx(move |state: &mut AppState, rect, tx| {
            let settled = state.tab_drag.record_tab_rect(section, id, rect);
            if settled {
                tx.animated();
                tx.motion(theme::TAB_REORDER_MOTION);
                tx.wake_after(std::time::Duration::ZERO);
            } else {
                tx.live_only();
            }
        });
    let tile = if renaming {
        tile
    } else {
        tab_drag_handler(tile, id, move |_| members.clone())
    };
    hover::attach(tile, id)
}
