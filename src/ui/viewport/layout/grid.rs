// SPDX-License-Identifier: GPL-3.0-only

use super::super::divider::live_divider;
use super::slot;
use crate::app::AppState;
use crate::browser::split::{self, Split};
use crate::ui::theme::Theme;
use elaris_ui::El;

pub(super) fn view(
    layout: El,
    state: &AppState,
    theme: &Theme,
    split: &Split,
    mut panel: impl FnMut(usize) -> El,
) -> El {
    let rows = split.row_ranges();
    // Flex weights that reproduce the panes' whole-pixel rects, so page and engine agree. They
    // stay raw sizes: Taffy mishandles grow factors that sum to just under one.
    let rects: Vec<_> = (0..split.panes().len())
        .map(|side| split.pane_rect(state.split_rect, side))
        .collect();
    let pair = rows.len() == 1 && split.pane_count == 2;
    let mut fill_row = |mut row: El, range: std::ops::Range<usize>| {
        let width: f32 = rects[range.clone()].iter().map(|rect| rect[2]).sum();
        let count = range.len();
        for (column, side) in range.enumerate() {
            if column > 0 {
                let key = if pair {
                    "split-divider".to_owned()
                } else {
                    format!("split-grid-divider-{}", side - 1)
                };
                row = row.child(live_divider(state, key, side - 1, theme));
            }
            row = row.child(slot(panel(side), share(rects[side][2], width, count)));
        }
        row
    };
    if pair {
        return fill_row(layout, 0..2);
    }
    let mut grid = elaris_ui::col()
        .key("split-grid")
        .w_full()
        .h_full()
        .min_h(0.0)
        .gap(split::DIVIDER);
    let row_count = rows.len();
    let height: f32 = rows.iter().map(|range| rects[range.start][3]).sum();
    for (row_index, range) in rows.into_iter().enumerate() {
        let grid_row = elaris_ui::row()
            .key(format!("split-grid-row-{row_index}"))
            .w_full()
            .h(0.0)
            .min_h(0.0)
            .grow(share(rects[range.start][3], height, row_count));
        grid = grid.child(fill_row(grid_row, range));
    }
    layout.child(grid)
}

fn share(size: f32, total: f32, count: usize) -> f32 {
    if total > 0.0 {
        size
    } else {
        1.0 / count as f32
    }
}
