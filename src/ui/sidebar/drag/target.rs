// SPDX-License-Identifier: GPL-3.0-only

//! Drop geometry: where a pointer lands in the tab lists and which insertion slot that means.

use std::collections::HashMap;

use crate::browser::folders::{Line, LineKind, MAX_FOLDER_DEPTH, Node};
use crate::tab::{FolderId, Tab, TabId, TabSection};
use crate::ui::theme;

use super::TARGET_HYSTERESIS;
use super::geometry::{
    contains, favourite_columns, favourite_slot_rect, rect_before_pointer, section_index,
};
use super::outline;
use super::state::TabDragState;
use super::types::TabDropTarget;

/// What a drop may join.
#[derive(Clone, Copy)]
pub(super) struct Placement {
    /// Only places at the root, as for a tab from another window.
    pub(super) top_level: bool,
    /// The folder dragged whole, which stays within the depth limit.
    pub(super) folder: Option<FolderId>,
    /// The folder the tabs stay in among the strip's pinned tabs, which shows no folders.
    pub(super) keep: Option<FolderId>,
}

/// Where a drop lands: the tab index, the folder, and the exact entry slot when the list knows it.
pub(super) type Landing = (usize, Option<FolderId>, Option<usize>);

impl TabDragState {
    pub(crate) fn incoming_target(&self, tabs: &[Tab], point: [f32; 2]) -> Option<TabDropTarget> {
        let in_list = self.viewport.is_some_and(|rect| contains(rect, point));
        let section = if self.horizontal {
            self.section_at(point)?
        } else {
            match self.section_at(point) {
                Some(TabSection::Favourite) => TabSection::Favourite,
                Some(TabSection::Pinned) if in_list => TabSection::Pinned,
                _ if in_list
                    && self.section_rects[section_index(TabSection::Regular)]
                        .is_some_and(|rect| point[1] >= rect[1]) =>
                {
                    TabSection::Regular
                }
                _ => return None,
            }
        };
        // A tab from another window lands outside every folder.
        let (index, folder, slot) = self.insertion_target(
            tabs,
            &[],
            section,
            point,
            self.incoming.map(|(_, target)| target),
            Placement {
                top_level: true,
                folder: None,
                keep: None,
            },
        );
        Some(TabDropTarget {
            section,
            index,
            folder,
            slot,
        })
    }

    pub(crate) fn target_rect(
        &self,
        tabs: &[Tab],
        dragged: &[TabId],
        target: TabDropTarget,
    ) -> [f32; 4] {
        if target.section == TabSection::Favourite
            && let Some(grid) = self.favourite_grid
        {
            let columns = favourite_columns(grid[2]);
            let starts = self.favourite_starts(tabs, dragged);
            let slot = starts
                .iter()
                .position(|start| *start >= target.index)
                .unwrap_or(starts.len());
            return favourite_slot_rect(grid, slot, starts.len() + 1, columns);
        }
        let items = tabs.iter().filter(|tab| tab.section() == target.section);
        let count = items.clone().count();
        if target.index < count {
            if let Some(tab) = items.clone().nth(target.index)
                && let Some(rect) = self.tab_rects.get(&tab.id())
            {
                return *rect;
            }
        } else if let Some(tab) = items.clone().next_back()
            && let Some(rect) = self.tab_rects.get(&tab.id())
        {
            if self.horizontal {
                return [
                    rect[0] + rect[2] + theme::TAB_GAP,
                    rect[1],
                    rect[2],
                    rect[3],
                ];
            }
            return [
                rect[0],
                rect[1] + rect[3] + theme::TAB_GAP,
                rect[2],
                rect[3],
            ];
        }
        let section = self.section_rects[section_index(target.section)].unwrap_or([0.0; 4]);
        if self.horizontal {
            let width = if target.section == TabSection::Regular {
                theme::HORIZONTAL_TAB_MIN
            } else {
                theme::HORIZONTAL_COMPACT_TAB
            };
            return [section[0], section[1], width, theme::HORIZONTAL_TAB_HEIGHT];
        }
        [
            section[0],
            section[1] + section[3] - theme::ROW_HEIGHT,
            section[2],
            theme::ROW_HEIGHT,
        ]
    }

    pub(super) fn section_at(&self, point: [f32; 2]) -> Option<TabSection> {
        // The strip's row, from the tabs' left edge: room past the last tab still ends the regular
        // tabs, so dropping there appends.
        if self.horizontal
            && !self.viewport.is_some_and(|[x, y, _, height]| {
                point[0] >= x && point[1] >= y && point[1] <= y + height
            })
        {
            return None;
        }
        if self
            .empty_favourite_area
            .is_some_and(|area| contains(area, point) && point[1] < area[1] + area[3])
        {
            return Some(TabSection::Favourite);
        }
        TabSection::ORDER
            .into_iter()
            .find(|section| {
                self.section_rects[section_index(*section)]
                    .is_some_and(|rect| contains(rect, point))
            })
            .or_else(|| {
                (self.horizontal
                    && self.section_rects[section_index(TabSection::Regular)]
                        .is_some_and(|rect| point[0] >= rect[0]))
                .then_some(TabSection::Regular)
            })
    }

    pub(super) fn insertion_target(
        &self,
        tabs: &[Tab],
        dragged: &[TabId],
        section: TabSection,
        pointer: [f32; 2],
        previous: Option<TabDropTarget>,
        placement: Placement,
    ) -> Landing {
        let previous = previous.filter(|target| target.section == section);
        if section == TabSection::Favourite
            && let Some(grid) = self.favourite_grid
        {
            let index = self.favourite_insertion_index(tabs, dragged, pointer, previous, grid);
            return (index, None, None);
        }
        if self.horizontal && section != TabSection::Regular {
            // The strip's pinned tabs show no folders, so a tab keeps its own and lands nearest
            // inside it.
            let others: Vec<&Tab> = tabs
                .iter()
                .filter(|tab| tab.section() == section && !dragged.contains(&tab.id()))
                .collect();
            let keep = placement.keep.filter(|_| !placement.top_level);
            let held = strip_entries(&self.outline(section, tabs), keep);
            let entries: Vec<Option<Node>> = others
                .iter()
                .map(|tab| {
                    held.get(&tab.id())
                        .copied()
                        .flatten()
                        .or_else(|| (tab.folder() == keep).then_some(Node::Tab(tab.id())))
                })
                .collect();
            let mut index = self.strip_index(&others, pointer, previous);
            // The folder's run spans its subfolders too, which the strip shows flat.
            if keep.is_some()
                && let Some(first) = entries.iter().position(Option::is_some)
                && let Some(last) = entries.iter().rposition(Option::is_some)
            {
                index = index.clamp(first, last + 1);
            }
            // An index inside a subfolder's run goes to its nearer edge, a tie to the start,
            // as the drop does.
            let mut start = 0;
            for end in 1..=entries.len() {
                if end < entries.len() && entries[end] == entries[start] {
                    continue;
                }
                if matches!(entries[start], Some(Node::Folder(_))) && start < index && index < end {
                    index = if index - start <= end - index {
                        start
                    } else {
                        end
                    };
                }
                start = end;
            }
            return (index, keep, None);
        }
        self.list_target(tabs, section, dragged, pointer, previous, placement)
    }

    fn strip_index(
        &self,
        others: &[&Tab],
        pointer: [f32; 2],
        previous: Option<TabDropTarget>,
    ) -> usize {
        let mut index = 0;
        for tab in others {
            let Some(rect) = self.tab_rects.get(&tab.id()) else {
                continue;
            };
            let hysteresis = match previous {
                Some(target) if index >= target.index => TARGET_HYSTERESIS,
                Some(_) => -TARGET_HYSTERESIS,
                None => 0.0,
            };
            if pointer[0] > rect[0] + rect[2] / 2.0 + hysteresis {
                index += 1;
            } else {
                break;
            }
        }
        index
    }

    /// The drop in a sidebar list, read from the section's folder outline without the dragged
    /// rows. The middle of a header drops into that folder: at the top when it shows rows inside,
    /// else at the end. A gap lands in the deepest folder holding the rows on both sides, where a
    /// header above counts as inside its folder, so the gap under an open header leads into it
    /// and the gap under a folder's last row leads out. Rows hidden in collapsed folders take no
    /// drops but count. The strip's regular tabs run sideways, so there it reads every rect and
    /// the pointer with their axes swapped.
    fn list_target(
        &self,
        tabs: &[Tab],
        section: TabSection,
        dragged: &[TabId],
        pointer: [f32; 2],
        previous: Option<TabDropTarget>,
        placement: Placement,
    ) -> Landing {
        let full = self.outline(section, tabs);
        let lines = outline::prune(&full, dragged, placement.folder);
        // A folder from the other section counts the levels it spans there.
        let height = placement.folder.map_or(0, |folder| {
            [TabSection::Pinned, TabSection::Regular]
                .into_iter()
                .map(|from| self.outline(from, tabs))
                .find(|lines| outline::header(lines, folder).is_some())
                .map_or(1, |lines| outline::height(&lines, folder))
        });
        let fits = |container: Option<FolderId>| {
            outline::inner_depth(&lines, container) + height <= MAX_FOLDER_DEPTH
        };
        let pointer = if self.horizontal {
            [pointer[1], pointer[0]]
        } else {
            pointer
        };
        let along = |[x, y, w, h]: [f32; 4]| {
            if self.horizontal {
                [y, x, h, w]
            } else {
                [x, y, w, h]
            }
        };
        let rows: Vec<(usize, [f32; 4])> = lines
            .iter()
            .enumerate()
            .filter(|(_, line)| !line.hidden)
            .filter_map(|(at, line)| {
                let rect = match line.kind {
                    LineKind::Header(folder) => self.folder_rects.get(&folder),
                    LineKind::Tab(tab) => self.tab_rects.get(&tab),
                }?;
                Some((at, along(*rect)))
            })
            .collect();
        let landing = |container: Option<FolderId>, slot: usize| {
            let at = outline::position(&lines, container, slot);
            (outline::tabs_before(&lines, at), container, Some(slot))
        };
        let mut boundary: usize = 0;
        for (at, rect) in &rows {
            let before = outline::tabs_before(&lines, *at);
            let moving_down = previous.is_some_and(|target| before >= target.index);
            let moving_up = previous.is_some_and(|target| before < target.index);
            if let LineKind::Header(folder) = lines[*at].kind
                && !placement.top_level
                && fits(Some(folder))
                && contains(*rect, pointer)
                && pointer[1] >= rect[1] + rect[3] * 0.2
            {
                // The lower edge of a closed or empty folder drops past its entire subtree,
                // even if a tab is peeking out.
                if pointer[1] > rect[1] + rect[3] * 0.8
                    && (self.collapsed.contains(&folder) || !outline::shows_inside(&lines, folder))
                {
                    let parent = lines[*at].parent;
                    return landing(parent, outline::slot_after(&lines, parent, *at));
                }
                // An open folder takes it at the top, where the slot shows right under the
                // header; one that shows nothing inside takes it at the end.
                let slot = if outline::shows_inside(&lines, folder) {
                    0
                } else {
                    outline::entries(&lines, Some(folder)).len()
                };
                return landing(Some(folder), slot);
            }
            if rect_before_pointer(*rect, pointer, moving_down, moving_up) {
                boundary += 1;
            } else {
                break;
            }
        }
        let Some(above) = boundary.checked_sub(1).map(|row| rows[row].0) else {
            return landing(None, 0);
        };
        let below = rows
            .get(boundary)
            .map_or_else(Vec::new, |(at, _)| outline::chain(&lines, *at, false));
        let mut container = if placement.top_level {
            None
        } else {
            outline::chain(&lines, above, true)
                .into_iter()
                .find(|folder| below.contains(folder))
        };
        let mut slot = outline::slot_after(&lines, container, above);
        // A folder too deep to fit goes up to the level where it does, just past its parent.
        while !fits(container) {
            let Some(folder) = container else { break };
            let parent = outline::header(&lines, folder).and_then(|at| lines[at].parent);
            slot = outline::header(&lines, folder)
                .map_or(0, |at| outline::slot_after(&lines, parent, at));
            container = parent;
        }
        landing(container, slot)
    }

    /// Where each favourite tile starts among the favourite tabs, leaving out `dragged`. A split
    /// the grid joins is one tile, placed where its first tab is.
    fn favourite_starts(&self, tabs: &[Tab], dragged: &[TabId]) -> Vec<usize> {
        let mut joined = Vec::new();
        let mut starts = Vec::new();
        for (index, tab) in tabs
            .iter()
            .filter(|tab| tab.section() == TabSection::Favourite && !dragged.contains(&tab.id()))
            .enumerate()
        {
            match self
                .favourite_splits
                .iter()
                .find(|split| split.contains(&tab.id()))
            {
                Some(split) if joined.contains(&split[0]) => {}
                Some(split) => {
                    joined.push(split[0]);
                    starts.push(index);
                }
                None => starts.push(index),
            }
        }
        starts
    }

    fn favourite_insertion_index(
        &self,
        tabs: &[Tab],
        dragged: &[TabId],
        pointer: [f32; 2],
        previous: Option<TabDropTarget>,
        grid: [f32; 4],
    ) -> usize {
        let starts = self.favourite_starts(tabs, dragged);
        let tab_count = tabs
            .iter()
            .filter(|tab| tab.section() == TabSection::Favourite && !dragged.contains(&tab.id()))
            .count();
        let index = |slot: usize| starts.get(slot).copied().unwrap_or(tab_count);
        let existing_count = starts.len();
        let final_count = existing_count + 1;
        let columns = favourite_columns(grid[2]);
        let center = |slot: usize| {
            let rect = favourite_slot_rect(grid, slot, final_count, columns);
            [rect[0] + rect[2] / 2.0, rect[1] + rect[3] / 2.0]
        };
        let distance = |slot: usize| {
            let [x, y] = center(slot);
            (pointer[0] - x).hypot(pointer[1] - y)
        };
        let closest = (0..=existing_count)
            .min_by(|left, right| distance(*left).total_cmp(&distance(*right)))
            .unwrap_or(0);

        if let Some(previous) = previous.filter(|target| target.section == TabSection::Favourite)
            && let Some(previous) = (0..=existing_count).find(|slot| index(*slot) == previous.index)
            && distance(previous) <= distance(closest) + 2.0 * TARGET_HYSTERESIS
        {
            return index(previous);
        }
        index(closest)
    }
}

/// For each tab in `lines`, the entry of `container` (the section root when `None`) that holds
/// it, or `None` when the tab sits outside it. One pass: a folder's header comes before its rows.
fn strip_entries(lines: &[Line], container: Option<FolderId>) -> HashMap<TabId, Option<Node>> {
    let mut folders: HashMap<FolderId, Option<Node>> = HashMap::new();
    let mut tabs = HashMap::new();
    for line in lines {
        let node = match line.kind {
            LineKind::Header(folder) => Node::Folder(folder),
            LineKind::Tab(tab) => Node::Tab(tab),
        };
        let entry = if line.parent == container {
            Some(node)
        } else {
            line.parent
                .and_then(|parent| folders.get(&parent).copied().flatten())
        };
        match line.kind {
            LineKind::Header(folder) => folders.insert(folder, entry),
            LineKind::Tab(tab) => tabs.insert(tab, entry),
        };
    }
    tabs
}
