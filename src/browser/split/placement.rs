// SPDX-License-Identifier: GPL-3.0-only

use super::{MAX_PANES, Split, TabId};

pub(super) fn picker(id: TabId, side: usize) -> Split {
    let mut panes = [None; MAX_PANES];
    panes[side.min(1)] = Some(id);
    Split {
        panes,
        pane_count: 2,
        dividers: [0.0; MAX_PANES],
        rows: None,
    }
}

pub(super) fn at_side(mut split: Split, id: TabId, side: usize, limit: usize) -> Option<Split> {
    let existing = split.panes().iter().position(|pane| *pane == Some(id));
    if existing.is_some() && split.panes().get(side) == Some(&None) {
        return None;
    }
    while side >= split.pane_count && side < limit {
        split = split.grown();
    }
    let side = side.min(split.pane_count.saturating_sub(1));
    if let Some(existing) = existing {
        split.panes.swap(existing, side);
    } else {
        split.panes[side] = Some(id);
    }
    Some(split)
}

pub(super) fn at_edge(split: &Split, id: TabId, left: bool, limit: usize) -> Option<Split> {
    let mut tabs = [id; MAX_PANES];
    let mut rows = [0; MAX_PANES];
    let mut count = 0;
    for (index, pane) in split.panes().iter().enumerate() {
        if let Some(tab) = pane.filter(|tab| *tab != id) {
            tabs[count] = tab;
            rows[count] = split.rows.as_ref().map_or(0, |rows| rows[index]);
            count += 1;
        }
    }
    if count == 0 {
        return None;
    }
    if count < limit {
        if left {
            tabs.copy_within(..count, 1);
            rows.copy_within(..count, 1);
        } else {
            rows[count] = rows[count - 1];
        }
        count += 1;
    }
    tabs[if left { 0 } else { count - 1 }] = id;
    let mut placed = Split::of(&tabs[..count], 0.5)?;
    placed.rows = split.rows.map(|_| rows);
    Some(placed.keep_dividers(split))
}
