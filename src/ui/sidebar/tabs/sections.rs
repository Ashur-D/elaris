// SPDX-License-Identifier: GPL-3.0-only

//! Section rendering for the sidebar: the favourites grid, the pinned and regular tab lists, and their dividers and new-tab button.

use elaris_ui::tok::type_;
use elaris_ui::{El, GrowthSpec, MotionSource, Transition, col, el, icon, row, text};

use super::folder::{folder_header, folder_key, folder_slot};
use super::placeholder::{drop_placeholder, pin_spot, source_placeholder};
use super::row::{favourite_split_tile, favourite_tile, tab_row};
use super::split::{TabRowStyle, view as split_tab_group};
use crate::app;
use crate::app::AppState;
use crate::tab::{FolderId, TabId, TabSection};
use crate::ui::components::controls::row_button;
use crate::ui::components::hover_highlight::hovered;
use crate::ui::components::rule::hairline;
use crate::ui::icons;
use crate::ui::sidebar::drag::{
    PreviewItem, RowKind, favourite_columns, favourite_row_ranges, favourite_tile_width,
};
use crate::ui::split_tabs::{Unit, units};
use crate::ui::theme::{self, Theme};

pub(super) fn favourites(
    state: &AppState,
    active: Option<TabId>,
    items: &[PreviewItem],
    theme: &Theme,
    reduced_motion: bool,
) -> El {
    let motion = theme::spatial_motion(reduced_motion, theme::TAB_REORDER_MOTION);
    let content_width = (state.sidebar.width
        - crate::ui::sidebar::leading_padding(state)
        - crate::ui::sidebar::trailing_padding(state))
    .max(0.0);
    let columns = favourite_columns(content_width);
    let tabs: std::collections::HashMap<_, _> = state
        .browser
        .tabs()
        .iter()
        .map(|tab| (tab.id(), tab))
        .collect();
    let units = units(state, TabSection::Favourite, items);
    let ranges = favourite_row_ranges(units.len(), columns);
    let mut grid = col()
        .key("favourites-grid")
        .w_full()
        .gap(theme::FAVOURITE_GAP)
        .growth(GrowthSpec {
            spring: motion,
            ..GrowthSpec::default()
        })
        .on_layout_tx(|state: &mut AppState, rect, tx| {
            state.tab_drag.set_favourite_grid(rect);
            tx.live_only();
        });
    for (row_index, range) in ranges.iter().enumerate() {
        let row_count = range.len();
        let width = favourite_tile_width(content_width, row_count);
        let mut tile_row = row()
            .key(format!("favourites-row-{row_index}"))
            .w_full()
            .gap(theme::FAVOURITE_GAP)
            .motion(motion)
            .animate_layout();
        for index in range.clone() {
            let item = match &units[index] {
                Unit::Split(split) => {
                    tile_row = tile_row.child(favourite_split_tile(
                        state,
                        split,
                        index,
                        units.len(),
                        width,
                        motion,
                        theme,
                    ));
                    continue;
                }
                Unit::Item(item) => *item,
            };
            let tile = match item {
                PreviewItem::Tab(id) => tabs.get(&id).map_or_else(el, |tab| {
                    favourite_tile(
                        state,
                        tab,
                        Some(id) == active,
                        index,
                        units.len(),
                        width,
                        motion,
                        theme,
                    )
                }),
                PreviewItem::SourceSlot(id) => source_placeholder(
                    id,
                    state.tab_drag.members(id),
                    TabSection::Favourite,
                    index,
                    units.len(),
                    width,
                ),
                PreviewItem::DropSlot(id, same_section) => drop_placeholder(
                    id,
                    state.tab_drag.members(id),
                    same_section,
                    TabSection::Favourite,
                    index,
                    units.len(),
                    width,
                    motion,
                    theme,
                ),
            };
            tile_row = tile_row.child(tile);
        }
        grid = grid.child(tile_row);
    }
    col()
        .key("favourites-section")
        .w_full()
        .on_layout_tx(|state: &mut AppState, rect, tx| {
            state.tab_drag.set_section_rect(TabSection::Favourite, rect);
            tx.live_only();
        })
        .child(grid)
        .diagnostic_animation_source(MotionSource::Favourites)
}

/// A hairline between sidebar sections, from the rows' icon column to their trailing icon. Its
/// vertical spacing comes from `SIDEBAR_DIVIDER_PADDING` alone.
/// With `has_clear`, the hairline reserves space for a trailing Clear button that reveals when
/// `revealed` is true (pointer hovering the sidebar), without shifting the rows below.
pub(super) fn divider(
    key: &'static str,
    has_clear: bool,
    revealed: bool,
    reduced: bool,
    theme: &Theme,
) -> El {
    let mut line = row()
        .key(key)
        .w_full()
        .px(theme::ROW_PADDING)
        .py(theme::SIDEBAR_DIVIDER_PADDING)
        .gap(theme::ROW_GAP)
        .center_y()
        .child(
            hairline(theme.overlay_border)
                .key(format!("{key}-line"))
                .grow(1.0),
        );
    if has_clear {
        line = line
            .min_h(theme::SIDEBAR_CLEAR_HEIGHT + 2.0 * theme::SIDEBAR_DIVIDER_PADDING)
            .animate_layout()
            .children(revealed.then(|| clear_button(theme, reduced)));
    }
    line
}

/// The divider's trailing button that closes every regular tab, leaving favourites open.
fn clear_button(theme: &Theme, reduced: bool) -> El {
    row()
        .key("clear-tabs")
        .h(theme::SIDEBAR_CLEAR_HEIGHT)
        .gap(theme::SIDEBAR_CLEAR_GAP)
        .center_y()
        .transition(if reduced {
            Transition::none()
        } else {
            Transition::opacity().hold_layout()
        })
        .press_scale(theme::PRESS_SCALE)
        .focus_ring(theme::FOCUS_WIDTH, 1.0, theme.focus)
        .label("Clear tabs")
        .hover_group()
        .child(
            icon(&icons::ARROW_DOWN, theme::SIDEBAR_CLEAR_ICON)
                .color(theme.text_muted)
                .group_color(theme.text),
        )
        .child(
            text("Clear")
                .font(type_::LABEL)
                .color(theme.text_muted)
                .group_color(theme.text)
                .single_line(),
        )
        .on_press(|state: &mut AppState| state.clear_regular_tabs())
}

/// The button that opens a new tab, at the top or bottom of the tab list.
pub(super) fn new_tab_button(theme: &Theme) -> El {
    row_button(
        "new-tab",
        icon(&icons::PLUS, theme::ICON).color(theme.text_muted),
        "New Tab",
        theme.text_muted,
        theme,
    )
    .hover(theme.hover)
    .on_press_tx(app::open_new_tab_omnibox)
}

/// Whether the Pinned section shows a spot to drop into: a tab is dragged over a window with no
/// pinned tabs, which private windows never keep.
pub(super) fn shows_pin_spot(state: &AppState) -> bool {
    !state.browser.private
        && state.tab_drag.drag_over()
        && state.browser.section_root(TabSection::Pinned).is_empty()
}

/// How far each folder level steps rows in when the list goes `deepest` levels down. All the
/// levels together take at most a share of the width, so deep rows on a narrow sidebar keep room
/// for their titles.
fn folder_indent_step(deepest: usize, width: f32) -> f32 {
    theme::FOLDER_INDENT.min(width * theme::FOLDER_INDENT_SHARE / deepest.max(1) as f32)
}

/// The key of the growth row that holds one line of a pinned or regular list. A tab or folder
/// keeps its line while it turns into its drag slot, so the held press keeps its place in the
/// tree. A slot for something from the other section is the section's own, as its source keeps
/// the held line. A split shown whole keys its line by its first pane, whichever pane is pressed.
/// `prefix` keeps another list's lines apart from the sidebar's.
pub(in crate::ui) fn line_key(
    state: &AppState,
    section: TabSection,
    kind: RowKind,
    dragged_folder: Option<FolderId>,
    prefix: &str,
) -> String {
    let line_tab =
        |id: TabId| crate::ui::split_tabs::members(state, section, id).map_or(id, |panes| panes[0]);
    match (kind, dragged_folder) {
        (RowKind::Item(PreviewItem::DropSlot(_, false)), _) => {
            format!("{prefix}{section:?}-drop-line")
        }
        (RowKind::Header(folder), _)
        | (RowKind::Item(PreviewItem::SourceSlot(_) | PreviewItem::DropSlot(..)), Some(folder)) => {
            format!("{prefix}folder-line-{}", folder.raw())
        }
        (
            RowKind::Item(
                PreviewItem::Tab(id)
                | PreviewItem::SourceSlot(id)
                | PreviewItem::DropSlot(id, true),
            ),
            _,
        ) => format!("{prefix}tab-line-{}", line_tab(id).raw()),
    }
}

/// The rows of the pinned or regular tab list.
pub(super) fn section_rows(
    state: &AppState,
    section: TabSection,
    active: Option<TabId>,
    theme: &Theme,
    reduced_motion: bool,
) -> El {
    let (rows_key, section_key, list_label) = match section {
        TabSection::Pinned => ("pinned-rows", "pinned-section", "Pinned tabs"),
        TabSection::Regular | TabSection::Favourite => ("regular-rows", "regular-section", "Tabs"),
    };
    let items = state
        .tab_drag
        .preview_items(state.browser.shown_tabs(), section);
    let motion = theme::spatial_motion(reduced_motion, theme::TAB_REORDER_MOTION);
    let fold = theme::spatial_motion(reduced_motion, theme::TAB_FOLD_MOTION);
    let section_holder = col().key(section_key).w_full();
    // Measure the actual rows for drops, not the spacing the holder folds with.
    let mut rows = col()
        .key(rows_key)
        .folds_from_bottom()
        .role("tablist")
        .label(list_label)
        .focus_group()
        .w_full()
        .motion(motion)
        .on_layout_tx(move |state: &mut AppState, rect, tx| {
            state.tab_drag.set_section_rect(section, rect);
            tx.live_only();
        })
        .growth(GrowthSpec {
            spring: theme::spatial_motion(reduced_motion, theme::TAB_PRESENCE_MOTION),
            edge: theme::TAB_PRESENCE_EDGE,
        });
    if section == TabSection::Pinned && shows_pin_spot(state) {
        let targeted = !items.is_empty();
        return section_holder.child(rows.child(pin_spot(targeted, motion, theme).arrives_whole()));
    }
    let tabs: std::collections::HashMap<_, _> = state
        .browser
        .tabs()
        .iter()
        .map(|tab| (tab.id(), tab))
        .collect();
    let lines = state
        .tab_drag
        .preview_rows(section, &state.folder_outline(section));
    let items: Vec<PreviewItem> = lines
        .iter()
        .filter_map(|line| match line.kind {
            RowKind::Item(item) => Some(item),
            RowKind::Header(_) => None,
        })
        .collect();
    let units = units(state, section, &items);
    // Each unit shows at the row of its first item; a split's other panes add no row. A split's
    // panes need not sit next to each other, so each unit finds its own row. A split shows at
    // its first visible pane, since a closed folder can hide one pane and peek the other.
    let mut unit_at: std::collections::HashMap<PreviewItem, usize> = Default::default();
    for (index, unit) in units.iter().enumerate() {
        let first = match unit {
            Unit::Item(item) => Some(*item),
            Unit::Split(split) => {
                lines
                    .iter()
                    .filter(|line| !line.hidden)
                    .find_map(|line| match line.kind {
                        RowKind::Item(item @ PreviewItem::Tab(id)) if split.panes.contains(&id) => {
                            Some(item)
                        }
                        _ => None,
                    })
            }
        };
        if let Some(first) = first {
            unit_at.insert(first, index);
        }
    }
    let dragged_folder = state.tab_drag.dragged_folder();
    let content_width = (state.sidebar.width
        - crate::ui::sidebar::leading_padding(state)
        - crate::ui::sidebar::trailing_padding(state))
    .max(0.0);
    // Only lines that draw a row, so a folder's last row is the last one shown.
    let visible: Vec<_> = lines
        .iter()
        .filter(|line| match line.kind {
            RowKind::Header(_) => !line.hidden,
            RowKind::Item(item) => !line.hidden && unit_at.contains_key(&item),
        })
        .collect();
    let count = visible
        .iter()
        .filter(|line| match line.kind {
            RowKind::Header(_) => true,
            RowKind::Item(item) => unit_at.contains_key(&item),
        })
        .count();
    let deepest = visible.iter().map(|line| line.depth).max().unwrap_or(0);
    let step = folder_indent_step(deepest, content_width);
    let mut index = 0;
    let mut visible = visible.into_iter().peekable();
    // The folders the current line sits in, outermost first, with their depths.
    let mut folders: Vec<(FolderId, usize)> = Vec::new();
    while let Some(line) = visible.next() {
        let indent = line.depth as f32 * step;
        let row_width = (content_width - indent).max(0.0);
        while folders
            .last()
            .is_some_and(|&(_, depth)| depth >= line.depth)
        {
            folders.pop();
        }
        if let RowKind::Header(folder) = line.kind {
            folders.push((folder, line.depth));
        }
        let element = match line.kind {
            RowKind::Header(folder) => {
                let Some(folder) = state.browser.folder(folder) else {
                    continue;
                };
                let showing_children = visible.peek().is_some_and(|next| next.depth > line.depth);
                folder_header(state, folder, showing_children, index, count, theme)
            }
            RowKind::Item(item) => {
                let Some(unit) = unit_at.get(&item).map(|at| &units[*at]) else {
                    continue;
                };
                match unit {
                    Unit::Split(split) => {
                        split_tab_group(state, section, split, index, count, row_width, theme)
                    }
                    Unit::Item(item) => match (*item, dragged_folder) {
                        (PreviewItem::Tab(id), _) => tabs.get(&id).map_or_else(el, |tab| {
                            tab_row(
                                state,
                                tab,
                                section,
                                Some(id) == active,
                                index,
                                count,
                                theme,
                                TabRowStyle::Standalone,
                            )
                        }),
                        (PreviewItem::SourceSlot(_), Some(dragged)) => {
                            folder_slot(dragged, false, index, count, motion, theme)
                        }
                        (PreviewItem::DropSlot(_, true), Some(dragged)) => {
                            folder_slot(dragged, true, index, count, motion, theme)
                        }
                        (PreviewItem::SourceSlot(id), None) => source_placeholder(
                            id,
                            state.tab_drag.members(id),
                            section,
                            index,
                            count,
                            0.0,
                        ),
                        (PreviewItem::DropSlot(id, same_section), _) => drop_placeholder(
                            id,
                            state.tab_drag.members(id),
                            same_section,
                            section,
                            index,
                            count,
                            0.0,
                            motion,
                            theme,
                        ),
                    },
                }
            }
        };
        let element = if indent > 0.0 {
            element.w(row_width).ml(indent)
        } else {
            element
        };
        // Each row carries the gap above it, so a row folding shut takes its gap along and the
        // rows below never jump by it. The partial row slides behind the top of its holder.
        let element = if line.depth > 0 {
            element.ride_bottom(f32::NEG_INFINITY)
        } else {
            element
        };
        let key = line_key(state, section, line.kind, dragged_folder, "");
        let gap = if index == 0 { 0.0 } else { theme::TAB_GAP };
        let next_depth = visible.peek().map(|next| next.depth);
        // Each folder the row sits in paints its part of that folder's block under the row: from
        // the folder's indent, over the gap above (except at the header), rounded at the block's
        // ends. It takes no layout, so hovering moves nothing, and only its colour changes.
        let tints = folders.iter().map(|&(folder, depth)| {
            let header = line.kind == RowKind::Header(folder);
            let last = next_depth.is_none_or(|next| next <= depth);
            let r = theme::ROW_RADIUS;
            let (top, bottom) = (if header { r } else { 0.0 }, if last { r } else { 0.0 });
            let lit = !state.tab_drag.is_dragging() && hovered(state, &folder_key(folder));
            let tint = theme
                .hover
                .alpha(if lit { theme.hover.a * 0.75 } else { 0.0 });
            el().key(format!("{key}-tint-{}", folder.raw()))
                .pin(
                    Some(depth as f32 * step),
                    Some(if header { gap } else { 0.0 }),
                    Some(0.0),
                    Some(0.0),
                )
                .fill(tint)
                .corners([top, top, bottom, bottom])
                .continuous_corners()
        });
        let tints: Vec<_> = tints.collect();
        let holder = col()
            .key(key)
            .w_full()
            .pt(gap)
            .children(tints)
            .child(element)
            .fold_glide(fold);
        let holder = if line.depth > 0 && !reduced_motion {
            holder
                .fold_feather(0.0)
                .clip_soft(0.0)
                .transition(Transition::identity().fade_last(0.01))
        } else {
            holder
        };
        index += 1;
        rows = rows.child(holder);
    }
    section_holder.child(rows)
}

#[cfg(test)]
mod tests {
    use elaris_ui::tok::type_;
    use elaris_ui::{Env, Runtime};

    use crate::app::AppState;
    use crate::tab::TabSection;
    use crate::ui::theme;

    fn element_rect(runtime: &Runtime<AppState>, key: &str) -> Option<[f32; 4]> {
        runtime
            .elements()
            .into_iter()
            .find(|el| !el.exiting && el.key.as_deref() == Some(key))
            .map(|el| el.rect)
    }

    #[test]
    fn clear_button_shows_only_on_sidebar_hover_without_shifting_layout() {
        let natural_height = type_::LABEL.line_px().max(theme::SIDEBAR_CLEAR_ICON);
        assert!(
            (theme::SIDEBAR_CLEAR_HEIGHT - natural_height).abs() < 0.05,
            "SIDEBAR_CLEAR_HEIGHT ({}) should match natural clear button height ({})",
            theme::SIDEBAR_CLEAR_HEIGHT,
            natural_height
        );

        let mut state = AppState::new(Some("https://one.example"));
        let second = state.browser.open_tab("https://two.example").unwrap();
        let mut runtime = Runtime::new(
            state,
            crate::ui::view,
            (1080.0, 720.0),
            Env::new(false, 1.0),
        );
        runtime.frame(0.0);
        runtime.frame(1.0);

        let expected_divider_h = natural_height + 2.0 * theme::SIDEBAR_DIVIDER_PADDING;
        let divider_before =
            element_rect(&runtime, "tabs-divider-content").expect("divider rendered");
        assert!(
            (divider_before[3] - expected_divider_h).abs() < 0.1,
            "resting divider height ({}) should match clearable height ({})",
            divider_before[3],
            expected_divider_h
        );

        let tab_key = format!("tab-{}", second.raw());
        let before_tab = element_rect(&runtime, &tab_key).expect("regular tab rendered");
        assert!(
            element_rect(&runtime, "clear-tabs").is_none(),
            "clear button should stay hidden while pointer is outside the sidebar"
        );

        let sidebar = element_rect(&runtime, "sidebar").expect("sidebar rendered");
        runtime.pointer_move(sidebar[0] + 24.0, sidebar[1] + 120.0);
        for _ in 0..20 {
            runtime.frame(1.0 / 60.0);
        }

        assert!(
            element_rect(&runtime, "clear-tabs").is_some(),
            "clear button should appear when hovering the sidebar"
        );
        let hovered_tab = element_rect(&runtime, &tab_key).expect("regular tab rendered");
        assert!(
            (hovered_tab[1] - before_tab[1]).abs() < 0.05,
            "revealing Clear should not shift tabs vertically ({} -> {})",
            before_tab[1],
            hovered_tab[1]
        );

        // On unhover, hold_layout keeps the hairline from crossing the fading Clear button.
        runtime.pointer_move(sidebar[0] + sidebar[2] + 80.0, sidebar[1] + 120.0);
        let mut saw_exiting = false;
        for f in 0..40 {
            runtime.frame(1.0 / 60.0);
            if let Some((clear, _)) = runtime.presented("clear-tabs") {
                saw_exiting = true;
                let (line, _) = runtime
                    .presented("tabs-divider-content-line")
                    .expect("divider hairline presented");
                assert!(
                    line[0] + line[2] <= clear[0] + 0.5,
                    "frame {f}: hairline ({line:?}) overlapped exiting clear button ({clear:?})"
                );
            } else {
                break;
            }
        }
        assert!(saw_exiting, "clear button should fade out on unhover");
        assert!(
            runtime.presented("clear-tabs").is_none(),
            "clear button should unmount once exit settles"
        );
    }

    #[test]
    fn clicking_clear_button_on_hover_clears_regular_tabs() {
        let mut state = AppState::new(Some("https://fav.example"));
        let fav = state.browser.active_tab().unwrap().id();
        let regular = state.browser.open_tab("https://regular.example").unwrap();
        state
            .browser
            .move_tab_to(fav, TabSection::Favourite, 0)
            .unwrap();
        let mut runtime = Runtime::new(
            state,
            crate::ui::view,
            (1080.0, 720.0),
            Env::new(false, 1.0),
        );
        runtime.frame(0.0);
        runtime.frame(1.0);

        let sidebar = element_rect(&runtime, "sidebar").expect("sidebar rendered");
        runtime.pointer_move(sidebar[0] + 24.0, sidebar[1] + 120.0);
        for _ in 0..20 {
            runtime.frame(1.0 / 60.0);
        }

        let clear = element_rect(&runtime, "clear-tabs").expect("clear button visible on hover");
        runtime.pointer_down(clear[0] + clear[2] / 2.0, clear[1] + clear[3] / 2.0);
        runtime.pointer_up(clear[0] + clear[2] / 2.0, clear[1] + clear[3] / 2.0);
        for _ in 0..20 {
            runtime.frame(1.0 / 60.0);
        }

        assert!(runtime.state.browser.tab(fav).is_some());
        assert!(runtime.state.browser.tab(regular).is_none());
    }

    #[test]
    fn favourites_and_pinned_dividers_reveal_clear_only_on_hover() {
        for section in [TabSection::Favourite, TabSection::Pinned] {
            let mut state = AppState::new(Some("https://first.example"));
            let first = state.browser.active_tab().unwrap().id();
            let regular = state.browser.open_tab("https://regular.example").unwrap();
            state.browser.move_tab_to(first, section, 0).unwrap();
            let mut runtime = Runtime::new(
                state,
                crate::ui::view,
                (1080.0, 720.0),
                Env::new(false, 1.0),
            );
            runtime.frame(0.0);
            runtime.frame(1.0);

            let tab_key = format!("tab-{}", regular.raw());
            let before_tab = element_rect(&runtime, &tab_key).expect("regular tab rendered");
            assert!(
                element_rect(&runtime, "clear-tabs").is_none(),
                "{section:?}: clear button should stay hidden before hover"
            );

            let sidebar = element_rect(&runtime, "sidebar").expect("sidebar rendered");
            runtime.pointer_move(sidebar[0] + 24.0, sidebar[1] + 120.0);
            for _ in 0..20 {
                runtime.frame(1.0 / 60.0);
            }

            assert!(
                element_rect(&runtime, "clear-tabs").is_some(),
                "{section:?}: clear button should appear on sidebar hover"
            );
            let hovered_tab = element_rect(&runtime, &tab_key).expect("regular tab rendered");
            assert!(
                (hovered_tab[1] - before_tab[1]).abs() < 0.05,
                "{section:?}: revealing Clear should not shift tabs vertically"
            );
        }
    }

    #[test]
    fn floating_sidebar_and_reduced_motion_toggle_clear_button_immediately() {
        let mut state = AppState::new(Some("https://one.example"));
        state.settings.reduce_motion = true;
        state.sidebar.collapsed = true;
        let mut runtime = Runtime::new(
            state,
            crate::ui::view,
            (1080.0, 720.0),
            Env::new(false, 1.0),
        );
        runtime.frame(0.0);
        runtime.frame(1.0);

        // Reveal the floating sidebar from the left edge and enter it.
        runtime.pointer_move(1.0, 240.0);
        runtime.frame(0.2);
        runtime.pointer_move(60.0, 240.0);
        runtime.frame(0.05);
        assert!(
            element_rect(&runtime, "sidebar-peek").is_some(),
            "floating sidebar should be peeking"
        );
        assert!(
            element_rect(&runtime, "clear-tabs").is_some(),
            "clear button should appear while pointer is inside floating sidebar"
        );

        // Leaving while still in the keep delay hides Clear immediately under reduced motion.
        runtime.pointer_move(800.0, 240.0);
        runtime.frame(0.05);
        assert!(
            element_rect(&runtime, "sidebar-peek").is_some(),
            "floating sidebar should remain visible during keep delay"
        );
        assert!(
            runtime.presented("clear-tabs").is_none(),
            "clear button should hide immediately under reduced motion once pointer leaves"
        );
    }
}
