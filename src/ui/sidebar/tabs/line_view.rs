// SPDX-License-Identifier: GPL-3.0-only

use std::ops::Range;
use std::rc::Rc;

use elaris_ui::{El, el, row};

use super::folder::{folder_header, folder_key, folder_slot};
use super::holder::{Holder, Tint};
use super::lines::{Line, Lines};
use super::placeholder::{drop_placeholder, outgoing_slot, source_placeholder};
use super::row::{TabLook, tab_tile};
use super::split::view as split_tab_group;
use crate::app::AppState;
use crate::tab::{TabId, TabSection};
use crate::ui::components::hover_highlight::hovered;
use crate::ui::sidebar::drag::{PreviewItem, RowKind, pinned_tiles};
use crate::ui::tab_name;
use crate::ui::theme::{self, Theme};

const WINDOWED_ROWS: usize = 96;

/// How far each folder level steps rows in when the list goes `deepest` levels down. All the
/// levels together take at most a share of the width, so deep rows on a narrow sidebar keep room
/// for their titles.
fn folder_indent_step(deepest: usize, width: f32) -> f32 {
    theme::FOLDER_INDENT.min(width * theme::FOLDER_INDENT_SHARE / deepest.max(1) as f32)
}

/// Whether `line` is one tab, or the slot of one, that the pinned grid shows as a tile. Folders and
/// splits keep a row of their own.
fn is_tile(state: &AppState, section: TabSection, line: &Line) -> bool {
    let RowKind::Item(item) = line.kind else {
        return false;
    };
    line.split.is_none()
        && match item {
            PreviewItem::Tab(_) => true,
            PreviewItem::SourceSlot(id) | PreviewItem::DropSlot(id, _) => {
                state.tab_drag.dragged_folder().is_none()
                    && state.tab_drag.outgoing_tab(section).is_none()
                    && state.tab_drag.members(id).len() == 1
            }
        }
}

/// The lines each row of the pinned grid shows: neighbouring tiles of one folder, up to the
/// columns that fit, or one full-width line.
fn grid_rows(state: &AppState, layout: &Layout) -> Vec<Range<usize>> {
    let lines = &layout.lines.rows;
    let tile: Vec<_> = lines
        .iter()
        .map(|line| is_tile(state, layout.section, line))
        .collect();
    let mut rows: Vec<Range<usize>> = Vec::new();
    for (index, line) in lines.iter().enumerate() {
        if let Some(last) = rows.last_mut()
            && tile[index]
            && tile[last.start]
            && lines[last.start].depth == line.depth
            && lines[last.start].folders == line.folders
            && last.len() < pinned_tiles(layout.row_width(line.depth)).0
        {
            last.end = index + 1;
        } else {
            rows.push(index..index + 1);
        }
    }
    rows
}

pub(super) fn populate(
    rows: El,
    state: &AppState,
    section: TabSection,
    active: Option<TabId>,
    theme: &Theme,
    reduced_motion: bool,
) -> El {
    let lines = Lines::new(state, section);
    let count = lines.rows.len();
    let width = (state.sidebar.width
        - crate::ui::sidebar::leading_padding(state)
        - crate::ui::sidebar::trailing_padding(state))
    .max(0.0);
    let layout = Rc::new(Layout {
        section,
        active,
        width,
        step: folder_indent_step(lines.deepest, width),
        reduced_motion,
        colours: theme.digest(),
        lines,
    });
    let grid = (section == TabSection::Pinned && state.pinned_grid())
        .then(|| Rc::new(grid_rows(state, &layout)));
    let navigation = Rc::clone(&layout);
    let grid_navigation = grid.clone();
    let rows = rows.on_key(move |state, event, tx| {
        let grid = grid_navigation.as_deref().map(Vec::as_slice);
        super::navigation::move_focus(&navigation.lines, grid, section, state, event, tx)
    });
    if let Some(grid) = grid {
        let mut tile_rows = std::collections::HashMap::new();
        return rows.children(grid.iter().map(|range| {
            let line = &layout.lines.rows[range.start];
            if !is_tile(state, section, line) {
                return layout.row(state, range.start, theme);
            }
            // Counted within the folder, so a reorder keeps every row's key.
            let folder = line.folders.last().map(|(folder, _)| *folder);
            let nth = tile_rows.entry(folder).or_insert(0);
            let key = format!(
                "pinned-tiles-{}-{nth}",
                folder.map_or_else(|| "root".to_owned(), |folder| folder.raw().to_string())
            );
            *nth += 1;
            let tiles = layout.tiles(state, range.clone(), theme);
            layout
                .holder(state, range.clone(), key)
                .hold_grid(tiles, theme)
        }));
    }
    let rows = rows.number_items();
    if count < WINDOWED_ROWS {
        return rows.children((0..count).map(|index| layout.row(state, index, theme)));
    }
    let keys = Rc::clone(&layout);
    let visible = Rc::clone(&layout);
    let version = layout.lines.version;
    let held = layout.lines.held;
    let theme = theme.clone();
    rows.virtual_rows(
        count,
        theme::ROW_HEIGHT + theme::TAB_GAP,
        move |state: &AppState, index| keys.lines.rows[index].key(state, section).into(),
        move |state: &AppState, index| layout.row(state, index, &theme),
    )
    .virtual_rows_version(version)
    .virtual_keep_row(held)
    .virtual_overscan(theme::LIST_OVERSCAN, theme::LIST_REMOUNT_EDGE)
    .on_visible_rows(move |state: &mut AppState, range| {
        visible.lines.retain_visible(&mut state.tab_drag, range);
        false
    })
}

struct Layout {
    section: TabSection,
    active: Option<TabId>,
    width: f32,
    step: f32,
    reduced_motion: bool,
    /// Stands for the theme in what a kept row is compared by.
    colours: u64,
    lines: Lines,
}

impl Layout {
    fn look<'a>(&self, state: &'a AppState, id: TabId) -> Option<TabLook<'a>> {
        let tab = self.lines.tab(&state.browser, id)?;
        let active = Some(id) == self.active;
        Some(TabLook::of(state, tab, self.section, active))
    }

    /// What the row at `index` holds, unless it is a tab on its own: [`Layout::row`] keeps those,
    /// and only one being renamed gets here.
    fn content(
        &self,
        state: &AppState,
        index: usize,
        width: f32,
        next_depth: Option<usize>,
        theme: &Theme,
    ) -> El {
        let line = &self.lines.rows[index];
        let count = self.lines.rows.len();
        let section = self.section;
        if let Some(split) = &line.split {
            return split_tab_group(state, section, split, index, count, width, theme);
        }
        let item = match line.kind {
            RowKind::Header(id) => {
                let Some(folder) = state.browser.folder(id) else {
                    return el();
                };
                let open = next_depth.is_some_and(|next| next > line.depth);
                return folder_header(state, folder, open, index, count, theme);
            }
            RowKind::Item(item) => item,
        };
        let motion = theme::spatial_motion(self.reduced_motion, theme::TAB_REORDER_MOTION);
        match (item, state.tab_drag.dragged_folder()) {
            (PreviewItem::Tab(id), _) => self
                .look(state, id)
                .map_or_else(el, |look| look.renamed_row(state, theme)),
            (PreviewItem::SourceSlot(_), Some(dragged)) => {
                folder_slot(dragged, false, index, count, motion, theme)
            }
            (PreviewItem::DropSlot(_, true), Some(dragged)) => {
                folder_slot(dragged, true, index, count, motion, theme)
            }
            (PreviewItem::SourceSlot(id), None) => {
                source_placeholder(id, state.tab_drag.members(id), section, index, count, 0.0)
            }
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
        }
    }

    fn row_width(&self, depth: usize) -> f32 {
        (self.width - depth as f32 * self.step).max(0.0)
    }

    fn tiles(&self, state: &AppState, range: Range<usize>, theme: &Theme) -> El {
        let count = self.lines.rows.len();
        let (_, width) = pinned_tiles(self.row_width(self.lines.rows[range.start].depth));
        let motion = theme::spatial_motion(self.reduced_motion, theme::TAB_REORDER_MOTION);
        let section = self.section;
        let tiles = range.map(|index| match self.lines.rows[index].kind {
            RowKind::Item(PreviewItem::Tab(id)) => {
                self.lines.tab(&state.browser, id).map_or_else(el, |tab| {
                    tab_tile(
                        state,
                        tab,
                        section,
                        Some(id) == self.active,
                        index,
                        count,
                        width,
                        motion,
                        theme,
                    )
                })
            }
            RowKind::Item(PreviewItem::SourceSlot(id)) => {
                source_placeholder(id, vec![id], section, index, count, width)
            }
            RowKind::Item(PreviewItem::DropSlot(id, same_section)) => drop_placeholder(
                id,
                vec![id],
                same_section,
                section,
                index,
                count,
                width,
                motion,
                theme,
            ),
            RowKind::Header(_) => el(),
        });
        row()
            .w_full()
            .gap(theme::TAB_GAP)
            .motion(motion)
            .animate_layout()
            .children(tiles)
    }

    fn holder(&self, state: &AppState, range: Range<usize>, key: String) -> Holder {
        let index = range.start;
        let line = &self.lines.rows[index];
        let next_depth = self.lines.rows.get(range.end).map(|next| next.depth);
        let indent = line.depth as f32 * self.step;
        let width = (self.width - indent).max(0.0);
        Holder {
            key,
            first: index == 0,
            in_folder: line.depth > 0,
            inset: (indent > 0.0).then_some([indent, width]),
            tints: line
                .folders
                .iter()
                .map(|&(folder, depth)| Tint {
                    folder,
                    indent: depth as f32 * self.step,
                    header: line.kind == RowKind::Header(folder),
                    last: next_depth.is_none_or(|next| next <= depth),
                    lit: !state.tab_drag.is_dragging() && hovered(state, &folder_key(folder)),
                })
                .collect(),
            reduced_motion: self.reduced_motion,
        }
    }
    fn row(&self, state: &AppState, index: usize, theme: &Theme) -> El {
        let line = &self.lines.rows[index];
        if self.lines.held == Some(index)
            && let Some(tab) = state.tab_drag.outgoing_tab(self.section)
        {
            return el()
                .key(line.key(state, self.section))
                .h(0.0)
                .a11y_hidden()
                .child(outgoing_slot(state, tab, self.section));
        }
        let next_depth = self.lines.rows.get(index + 1).map(|next| next.depth);
        let width = self.row_width(line.depth);
        let holder = self.holder(state, index..index + 1, line.key(state, self.section));
        if let RowKind::Item(PreviewItem::Tab(id)) = line.kind
            && line.split.is_none()
            && !tab_name::renaming(state, id)
            && let Some(look) = self.look(state, id)
        {
            return holder.hold_tab(&look, theme, self.colours);
        }
        holder.hold(self.content(state, index, width, next_depth, theme), theme)
    }
}
