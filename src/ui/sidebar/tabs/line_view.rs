// SPDX-License-Identifier: GPL-3.0-only

use std::rc::Rc;

use elaris_ui::{El, el};

use super::folder::{folder_header, folder_key, folder_slot};
use super::holder::{Holder, Tint};
use super::lines::Lines;
use super::placeholder::{drop_placeholder, outgoing_slot, source_placeholder};
use super::row::TabLook;
use super::split::view as split_tab_group;
use crate::app::AppState;
use crate::tab::{TabId, TabSection};
use crate::ui::components::hover_highlight::hovered;
use crate::ui::sidebar::drag::{PreviewItem, RowKind};
use crate::ui::tab_name;
use crate::ui::theme::{self, Theme};

const WINDOWED_ROWS: usize = 96;

/// How far each folder level steps rows in when the list goes `deepest` levels down. All the
/// levels together take at most a share of the width, so deep rows on a narrow sidebar keep room
/// for their titles.
fn folder_indent_step(deepest: usize, width: f32) -> f32 {
    theme::FOLDER_INDENT.min(width * theme::FOLDER_INDENT_SHARE / deepest.max(1) as f32)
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
        lines,
    });
    let navigation = Rc::clone(&layout);
    let rows = rows.on_key(move |state, event, tx| {
        super::navigation::move_focus(&navigation.lines, section, state, event, tx)
    });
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
    lines: Lines,
}

impl Layout {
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
            (PreviewItem::Tab(id), _) => {
                self.lines.tab(&state.browser, id).map_or_else(el, |tab| {
                    let active = Some(id) == self.active;
                    let look = TabLook::of(state, tab, section, active, index, count);
                    if tab_name::renaming(state, id) {
                        look.renamed_row(state, theme)
                    } else {
                        look.row(theme)
                    }
                })
            }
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
        let indent = line.depth as f32 * self.step;
        let width = (self.width - indent).max(0.0);
        let holder = Holder {
            key: line.key(state, self.section),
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
        };
        holder.hold(self.content(state, index, width, next_depth, theme), theme)
    }
}
