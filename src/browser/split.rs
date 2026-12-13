// SPDX-License-Identifier: GPL-3.0-only

use super::{Browser, TabId};

pub(crate) const DIVIDER: f32 = 8.0;
const MIN_PANE: f32 = 240.0;
pub(crate) const MAX_PANES: usize = 64;

#[derive(Clone, Copy)]
pub(crate) struct Split {
    pub(crate) panes: [Option<TabId>; MAX_PANES],
    pub(crate) pane_count: usize,
    pub(crate) ratio: f32,
    /// The row each pane sits in, never decreasing along `panes`, once panes were moved by
    /// hand. `None` lays them out as an even grid.
    pub(crate) rows: Option<[u8; MAX_PANES]>,
}

/// Where a pane dragged over another lands: in its place, beside it in its row, or in a new row
/// above or below that row.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum PaneDrop {
    Swap,
    Before,
    After,
    Above,
    Below,
}

impl PaneDrop {
    /// The drop for `point` as fractions of the pane under it: the nearest edge within a quarter
    /// of the pane, else the middle.
    pub(crate) fn at(point: [f32; 2]) -> Self {
        let [x, y] = point;
        [
            (x, Self::Before),
            (1.0 - x, Self::After),
            (y, Self::Above),
            (1.0 - y, Self::Below),
        ]
        .into_iter()
        .filter(|(distance, _)| *distance < 0.25)
        .min_by(|a, b| a.0.total_cmp(&b.0))
        .map_or(Self::Swap, |(_, drop)| drop)
    }
}

impl Split {
    /// The split's panes, empty ones included. A split never holds more than the Maximum panes
    /// limit: [`Browser::trim_splits`] turns the rest into normal tabs.
    pub(crate) fn panes(&self) -> &[Option<TabId>] {
        &self.panes[..self.pane_count.min(MAX_PANES)]
    }

    /// This split cut to its first `limit` tabs, without empty panes, and the tabs past them.
    /// The split is gone when fewer than two tabs remain.
    pub(crate) fn trimmed(&self, limit: usize) -> (Option<Self>, Vec<TabId>) {
        let Some(mut split) = self.compacted(None) else {
            return (None, Vec::new());
        };
        let limit = limit.min(split.pane_count);
        let leaving = split.panes[limit..split.pane_count]
            .iter_mut()
            .filter_map(Option::take)
            .collect();
        split.pane_count = limit;
        (split.compacted(None), leaving)
    }

    pub(crate) fn tabs(&self) -> impl Iterator<Item = TabId> + '_ {
        self.panes().iter().flatten().copied()
    }

    pub(crate) fn contains(&self, id: TabId) -> bool {
        self.tabs().any(|tab| tab == id)
    }

    /// The split's tabs in order without `drop` or empty panes, while at least two remain.
    pub(crate) fn compacted(&self, drop: Option<TabId>) -> Option<Self> {
        let mut panes = [None; MAX_PANES];
        let mut rows = [0; MAX_PANES];
        let mut pane_count = 0;
        for (index, pane) in self.panes().iter().enumerate() {
            let Some(tab) = *pane else { continue };
            if Some(tab) != drop && !panes[..pane_count].contains(&Some(tab)) {
                panes[pane_count] = Some(tab);
                rows[pane_count] = self.rows.map_or(0, |rows| rows[index]);
                pane_count += 1;
            }
        }
        (pane_count >= 2).then_some(Self {
            panes,
            pane_count,
            ratio: self.ratio,
            rows: self.rows.map(|_| rows),
        })
    }

    /// A split of `tabs` in this order, laid out as an even grid.
    pub(crate) fn of(tabs: &[TabId], ratio: f32) -> Option<Self> {
        let mut panes = [None; MAX_PANES];
        for (pane, tab) in panes.iter_mut().zip(tabs) {
            *pane = Some(*tab);
        }
        Self {
            panes,
            pane_count: tabs.len().min(MAX_PANES),
            ratio,
            rows: None,
        }
        .compacted(None)
    }

    /// The panes of each row, in order.
    pub(crate) fn row_ranges(&self) -> Vec<std::ops::Range<usize>> {
        let count = self.panes().len();
        let Some(rows) = self.rows else {
            let columns = (count as f32).sqrt().ceil().max(1.0) as usize;
            return (0..count)
                .step_by(columns)
                .map(|start| start..(start + columns).min(count))
                .collect();
        };
        let mut ranges: Vec<std::ops::Range<usize>> = Vec::new();
        for index in 0..count {
            match ranges.last_mut() {
                Some(range) if rows[range.start] == rows[index] => range.end = index + 1,
                _ => ranges.push(index..index + 1),
            }
        }
        ranges
    }

    /// Pane `index`'s rect within `rect`. Rows share the height evenly, and every row with
    /// more than one pane gives its first pane the ratio's share. Edges sit on whole pixels from
    /// `rect`'s origin, since a page drawn off the pixel grid is resampled and blurs.
    pub(crate) fn pane_rect(&self, rect: [f32; 4], index: usize) -> [f32; 4] {
        let [x, y, width, height] = self.exact_rect(rect, index);
        let left = (x - rect[0]).round();
        let top = (y - rect[1]).round();
        [
            rect[0] + left,
            rect[1] + top,
            (x + width - rect[0]).round() - left,
            (y + height - rect[1]).round() - top,
        ]
    }

    fn exact_rect(&self, rect: [f32; 4], index: usize) -> [f32; 4] {
        let [x, y, width, height] = rect;
        let ranges = self.row_ranges();
        let Some(row) = ranges.iter().position(|range| range.contains(&index)) else {
            return [x, y, 0.0, 0.0];
        };
        let rows = ranges.len();
        let cell_height = (height - DIVIDER * (rows - 1) as f32).max(0.0) / rows as f32;
        let top = y + row as f32 * (cell_height + DIVIDER);
        let columns = ranges[row].len();
        let column = index - ranges[row].start;
        if columns == 1 {
            return [x, top, width, cell_height];
        }
        if rows == 1 && columns == 2 {
            let [left, right] = widths(width, self.ratio);
            return if column == 0 {
                [x, top, left, cell_height]
            } else {
                [x + left + DIVIDER, top, right, cell_height]
            };
        }
        let available = (width - DIVIDER * (columns - 1) as f32).max(0.0);
        let first = available * grid_first_share(columns, self.ratio);
        let rest = (available - first) / (columns - 1) as f32;
        if column == 0 {
            [x, top, first, cell_height]
        } else {
            let left = first + DIVIDER + (column - 1) as f32 * (rest + DIVIDER);
            [x + left, top, rest, cell_height]
        }
    }

    /// The pane under `point`, outside the gaps between panes.
    pub(crate) fn pane_at(&self, rect: [f32; 4], point: [f32; 2]) -> Option<usize> {
        (0..self.panes().len()).find(|index| {
            let [x, y, width, height] = self.pane_rect(rect, *index);
            point[0] >= x && point[0] < x + width && point[1] >= y && point[1] < y + height
        })
    }

    /// This split with one more empty pane, at the end of the last row.
    pub(crate) fn grown(&self) -> Self {
        let mut split = *self;
        if split.pane_count < MAX_PANES {
            if let (Some(rows), Some(last)) = (&mut split.rows, split.pane_count.checked_sub(1)) {
                rows[split.pane_count] = rows[last];
            }
            split.panes[split.pane_count] = None;
            split.pane_count += 1;
        }
        split
    }

    /// Takes out pane `index`; the panes after it move up, keeping their rows.
    fn remove_pane(&mut self, index: usize) {
        let count = self.pane_count.min(MAX_PANES);
        if index >= count {
            return;
        }
        self.panes.copy_within(index + 1..count, index);
        if let Some(rows) = &mut self.rows {
            rows.copy_within(index + 1..count, index);
        }
        self.pane_count = count - 1;
        self.panes[self.pane_count] = None;
    }

    /// This split with pane `from` dropped on pane `to`, or `None` when that changes nothing.
    pub(crate) fn moved(&self, from: usize, to: usize, drop: PaneDrop) -> Option<Self> {
        let count = self.panes().len();
        if from == to || from >= count || to >= count {
            return None;
        }
        let mut split = *self;
        if drop == PaneDrop::Swap {
            split.panes.swap(from, to);
            return Some(split);
        }
        // Rows are numbered with gaps, so a new row fits between two others.
        let mut row = vec![0; count];
        for (index, range) in self.row_ranges().into_iter().enumerate() {
            row[range].fill(index * 2 + 1);
        }
        let mut panes: Vec<_> = self.panes().iter().copied().zip(row).collect();
        let target = panes[to];
        let (pane, _) = panes.remove(from);
        let to = if from < to { to - 1 } else { to };
        let (index, row) = match drop {
            PaneDrop::Before => (to, target.1),
            PaneDrop::After => (to + 1, target.1),
            PaneDrop::Above => (
                panes
                    .iter()
                    .position(|entry| entry.1 == target.1)
                    .unwrap_or(to),
                target.1 - 1,
            ),
            PaneDrop::Below => (
                panes
                    .iter()
                    .rposition(|entry| entry.1 == target.1)
                    .unwrap_or(to)
                    + 1,
                target.1 + 1,
            ),
            PaneDrop::Swap => unreachable!(),
        };
        panes.insert(index, (pane, row));
        let mut rows = [0; MAX_PANES];
        let mut number = 0;
        for (index, (pane, row)) in panes.iter().enumerate() {
            if index > 0 && *row != panes[index - 1].1 {
                number += 1;
            }
            split.panes[index] = *pane;
            rows[index] = number;
        }
        split.rows = Some(rows);
        (split.panes() != self.panes() || split.row_ranges() != self.row_ranges()).then_some(split)
    }
}

pub(crate) fn widths(width: f32, ratio: f32) -> [f32; 2] {
    let available = (width - DIVIDER).max(0.0);
    let min = MIN_PANE.min(available / 2.0);
    let left = (available * ratio).clamp(min, available - min);
    [left, available - left]
}

// Keep the default ratio at equal widths for any number of columns.
pub(crate) fn grid_first_share(columns: usize, ratio: f32) -> f32 {
    let equal = 1.0 / columns as f32;
    (equal + ratio - 0.5).clamp(equal * 0.5, 1.0 - equal * 0.5)
}

impl Browser {
    /// Sets the Maximum panes limit and trims every split down to it.
    pub(crate) fn set_split_view_limit(&mut self, limit: usize) {
        if self.split_view_limit != limit {
            self.split_view_limit = limit;
            self.mark_session_changed();
            self.trim_splits();
        }
    }

    /// Makes every split fit the Maximum panes limit. Panes past it leave as normal tabs, placed
    /// right after the split's other tabs in their section, and a split left with one tab ends.
    /// An active tab that leaves the split on screen stays active and shows alone.
    pub(crate) fn trim_splits(&mut self) {
        let limit = self.split_view_limit.min(MAX_PANES);
        let mut groups = Vec::new();
        let mut trim = |split: Split| {
            if split.pane_count <= limit {
                return Some(split);
            }
            let (kept, leaving) = split.trimmed(limit);
            groups.push((split, leaving));
            kept
        };
        let active_was_shown = self.displayed_split().is_some();
        let current = self.split.take().and_then(&mut trim);
        let parked: Vec<_> = std::mem::take(&mut self.parked_splits)
            .into_iter()
            .filter_map(&mut trim)
            .collect();
        self.split = current;
        self.parked_splits = parked;
        if groups.is_empty() {
            return;
        }
        for (split, leaving) in groups {
            let mut placed = Vec::new();
            for &tab in &leaving {
                let section = self.tab(tab).map(|tab| tab.section());
                // The last tab of the split in this tab's section: kept, or one placed already.
                // With none, the tab stays where it is and the next ones follow it.
                let anchor = split
                    .tabs()
                    .filter(|other| !leaving.contains(other) || placed.contains(other))
                    .filter(|other| self.tab(*other).map(|tab| tab.section()) == section)
                    .max_by_key(|other| self.tabs.iter().position(|tab| tab.id() == *other));
                if anchor.is_none_or(|after| self.place_after(tab, after)) {
                    placed.push(tab);
                }
            }
        }
        if active_was_shown && self.displayed_split().is_none() {
            self.park_split();
        }
        self.mark_session_changed();
    }

    /// Puts `split`, whose tabs just arrived from another window, on screen with `shown` focused,
    /// without waking any page: [`Self::activate_tab`] shows it once the move is kept. It is
    /// trimmed to the Maximum panes limit first, so a pane that leaves keeps sleeping as a
    /// normal tab.
    pub(crate) fn receive_split(&mut self, split: Split, shown: TabId) {
        self.split = Some(split);
        self.mark_session_changed();
        if self.active != Some(shown) {
            self.reset_input();
            self.set_active(shown);
        }
        self.trim_splits();
    }

    /// Moves `id` right after `after` when both sit in the same section, into `after`'s folder
    /// when it has one. True when it moved.
    fn place_after(&mut self, id: TabId, after: TabId) -> bool {
        use super::folders::Node;

        let Some(section) = self.tab(id).map(|tab| tab.section()) else {
            return false;
        };
        if section != crate::tab::TabSection::Favourite {
            if self.tab(after).map(|tab| tab.section()) != Some(section) {
                return false;
            }
            let parent = self.parent_of(Node::Tab(after));
            let entries = match parent {
                Some(folder) => self
                    .folder(folder)
                    .map_or(&[][..], |found| &found.children[..]),
                None => self.section_root(section),
            };
            let Some(slot) = entries
                .iter()
                .filter(|node| **node != Node::Tab(id))
                .position(|node| *node == Node::Tab(after))
            else {
                return false;
            };
            return self.place_tabs_at(&[id], section, parent, slot + 1).is_ok();
        }
        let Some(index) = self
            .section_tabs(section)
            .filter(|tab| tab.id() != id)
            .position(|tab| tab.id() == after)
        else {
            return false;
        };
        self.move_tab_to(id, section, index + 1).is_ok()
    }

    pub(crate) fn focused_side(&self) -> usize {
        self.displayed_split()
            .and_then(|split| split.panes().iter().position(|pane| *pane == self.active))
            .unwrap_or(0)
    }

    pub(crate) fn visible_tabs(&self) -> Vec<Option<TabId>> {
        self.displayed_split().map_or_else(
            || vec![self.active, None],
            |split| {
                let visible = split.panes();
                if visible.contains(&None) || visible.contains(&self.active) {
                    visible.to_vec()
                } else {
                    vec![self.active, None]
                }
            },
        )
    }

    pub(crate) fn displayed_split(&self) -> Option<Split> {
        self.split.filter(|split| {
            if self.fullscreen_tab().is_some() {
                return false;
            }
            let panes = split.panes();
            panes.contains(&None) || panes.contains(&self.active)
        })
    }

    pub(crate) fn begin_split(&mut self, id: TabId, side: usize) {
        if self.tab(id).is_none() {
            return;
        }
        self.park_split();
        self.release_parked(id);
        let mut panes = [None; MAX_PANES];
        let pane_count = 2;
        panes[side.min(pane_count - 1)] = Some(id);
        self.split = Some(Split {
            panes,
            pane_count,
            ratio: 0.5,
            rows: None,
        });
        self.mark_session_changed();
        self.activate_tab(id);
    }

    pub(crate) fn place_split(&mut self, id: TabId, side: usize) {
        if self.tab(id).is_none() {
            return;
        }
        if self.displayed_split().is_none() {
            let Some(partner) = self.split_partner(id) else {
                self.activate_tab(id);
                return;
            };
            self.begin_split(partner, usize::from(side == 0));
        }
        if let Some(split) = &mut self.split {
            while side >= split.pane_count && side < self.split_view_limit.min(MAX_PANES) {
                *split = split.grown();
            }
            let side = side.min(split.pane_count.saturating_sub(1));
            if let Some(existing) = split.panes.iter().position(|pane| *pane == Some(id)) {
                split.panes.swap(existing, side);
            } else {
                split.panes[side] = Some(id);
            }
        }
        self.release_parked(id);
        self.mark_session_changed();
        self.activate_tab(id);
    }

    /// Split Left and Split Right on a split that is full on screen: moves `id` to its first or
    /// last pane, adding a pane below the Maximum panes limit and replacing that edge's page at it.
    /// Without a split on screen, `id` pairs with the page there as [`Self::place_split`] does.
    pub(crate) fn split_to_edge(&mut self, id: TabId, left: bool) {
        if self.tab(id).is_none() {
            return;
        }
        let limit = self.split_view_limit.min(MAX_PANES);
        let Some(split) = self.displayed_split() else {
            self.place_split(id, usize::from(!left));
            return;
        };
        let edge = if left {
            split.panes().first()
        } else {
            split.panes().last()
        };
        // A tab already at that edge keeps the layout, rows included.
        if edge == Some(&Some(id)) {
            self.activate_tab(id);
            return;
        }
        // A pane added at an edge joins the first or last row of a split arranged by hand.
        let mut panes: Vec<_> = (0..split.panes().len())
            .filter_map(|index| {
                let tab = split.panes[index].filter(|tab| *tab != id)?;
                Some((tab, split.rows.map_or(0, |rows| rows[index])))
            })
            .collect();
        // A replaced pane hands its row to `id`.
        let replaced = if panes.len() < limit {
            None
        } else if left {
            Some(panes.remove(0))
        } else {
            panes.pop()
        };
        if left {
            let row = replaced.or(panes.first().copied()).map_or(0, |pane| pane.1);
            panes.insert(0, (id, row));
        } else {
            let row = replaced.or(panes.last().copied()).map_or(0, |pane| pane.1);
            panes.push((id, row));
        }
        let tabs: Vec<_> = panes.iter().map(|pane| pane.0).collect();
        self.split = Split::of(&tabs, split.ratio).map(|mut new| {
            if split.rows.is_some() {
                let mut rows = [0; MAX_PANES];
                for (row, pane) in rows.iter_mut().zip(&panes) {
                    *row = pane.1;
                }
                new.rows = Some(rows);
            }
            new
        });
        self.release_parked(id);
        self.mark_session_changed();
        self.activate_tab(id);
    }

    /// The tab a new split pairs with `id`: the page on screen, or the last one used when `id`
    /// is that page.
    pub(crate) fn split_partner(&self, id: TabId) -> Option<TabId> {
        self.recent_tabs().into_iter().find(|tab| *tab != id)
    }

    /// Opens the link a page menu was opened on in tab `source` in a new tab beside it in split
    /// view. The new tab loads the navigation Ladybird prepared, keeping its referrer and origin
    /// as a middle click does. A page outside the split on screen starts a split of its own.
    pub(crate) fn split_context_link(
        &mut self,
        source: TabId,
        url: String,
        request: u64,
    ) -> Option<TabId> {
        if !self.tab(source).is_some_and(|tab| !tab.is_internal())
            || elaris_core::internal::InternalRoute::is_internal_address(&url)
        {
            return None;
        }
        let in_split = self
            .displayed_split()
            .is_some_and(|split| split.contains(source));
        if !in_split {
            self.begin_split(source, 0);
        }
        let side = self.link_side(source);
        self.send(source, super::ViewCommand::PrepareContext(request));
        let tab = self.insert_tab(url);
        if let Some(page) = self.tab_mut(tab) {
            page.engine.pending_load = None;
        }
        self.send(tab, super::ViewCommand::LoadPrepared { source, request });
        self.place_split(tab, side);
        Some(tab)
    }

    /// The pane a page opened from `source` takes in the split on screen: an empty pane, else a
    /// new pane below the Maximum panes limit, else the neighbour of `source`, which stays. A
    /// neighbour in `source`'s own row goes first.
    pub(crate) fn link_side(&self, source: TabId) -> usize {
        self.displayed_split()
            .map_or(1, |split| self.link_side_in(&split, source))
    }

    /// [`Self::link_side`] in `split`.
    pub(super) fn link_side_in(&self, split: &Split, source: TabId) -> usize {
        let limit = self.split_view_limit.min(MAX_PANES);
        let panes = split.panes();
        let at = panes.iter().position(|pane| *pane == Some(source));
        if let Some(empty) = panes.iter().position(Option::is_none) {
            empty
        } else if split.pane_count < limit {
            split.pane_count
        } else {
            let Some(at) = at else { return 1 };
            let row = split
                .row_ranges()
                .into_iter()
                .find(|row| row.contains(&at))
                .unwrap_or(at..at + 1);
            if at + 1 < row.end {
                at + 1
            } else if at > row.start {
                at - 1
            } else if at + 1 < panes.len() {
                at + 1
            } else {
                at.saturating_sub(1)
            }
        }
    }

    pub(crate) fn add_split_pane(&mut self) -> bool {
        let Some(split) = &mut self.split else {
            return false;
        };
        if split.pane_count >= self.split_view_limit.min(MAX_PANES) {
            return false;
        }
        *split = split.grown();
        self.mark_session_changed();
        true
    }

    pub(crate) fn cancel_split_picker(&mut self, side: usize) {
        let Some(split) = &mut self.split else { return };
        let count = split.panes().len();
        if split.panes().get(side) != Some(&None) {
            return;
        }
        if count == 2 {
            self.exit_split(None);
        } else {
            split.remove_pane(side);
            self.mark_session_changed();
        }
    }

    pub(crate) fn swap_split(&mut self) {
        if let Some(split) = &mut self.split {
            split.panes.swap(0, 1);
            self.mark_session_changed();
        }
    }

    /// Swaps the first two panes of the split holding `id`, on screen or put away.
    pub(crate) fn swap_split_of(&mut self, id: TabId) {
        let Some(split) = self
            .split
            .iter_mut()
            .chain(&mut self.parked_splits)
            .find(|split| split.contains(id))
        else {
            return;
        };
        split.panes.swap(0, 1);
        self.mark_session_changed();
    }

    /// Drops pane `from` of the split on screen on pane `to`. True when the layout changed.
    pub(crate) fn move_pane(&mut self, from: usize, to: usize, drop: PaneDrop) -> bool {
        let Some(moved) = self
            .displayed_split()
            .and_then(|split| split.moved(from, to, drop))
        else {
            return false;
        };
        self.split = Some(moved);
        self.mark_session_changed();
        true
    }

    /// Ends the split holding `id`, on screen or put away.
    pub(crate) fn exit_split_of(&mut self, id: TabId) {
        if self.split.is_some_and(|split| split.contains(id)) {
            self.exit_split(None);
        } else if let Some(index) = self
            .parked_splits
            .iter()
            .position(|split| split.contains(id))
        {
            self.parked_splits.remove(index);
            self.mark_session_changed();
        }
    }

    /// Takes `id` out of the split holding it. The split stays while two tabs remain. When `id`
    /// was the active page of the split on screen, the pane that takes its place becomes active;
    /// otherwise the active tab is kept.
    pub(crate) fn remove_from_split(&mut self, id: TabId) {
        self.release_parked(id);
        let Some(mut split) = self.split.filter(|split| split.contains(id)) else {
            return;
        };
        let shown = self.active == Some(id) && self.displayed_split().is_some();
        let count = split.pane_count.min(MAX_PANES);
        let at = split.panes[..count]
            .iter()
            .position(|pane| *pane == Some(id))
            .unwrap_or(0);
        split.remove_pane(at);
        let remaining = split.tabs().count();
        self.split = (remaining >= 2).then_some(split);
        self.mark_session_changed();
        if shown {
            let visible = split.panes();
            let next = visible
                .get(at.min(visible.len().saturating_sub(1)))
                .copied()
                .flatten()
                .or_else(|| split.tabs().next());
            if let Some(next) = next {
                self.activate_tab(next);
            }
        }
    }

    pub(crate) fn exit_split(&mut self, keep: Option<TabId>) {
        if self.split.take().is_some() {
            self.mark_session_changed();
        }
        if let Some(id) = keep {
            self.activate_tab(id);
        }
    }

    /// Puts the split away without its empty panes, to come back when one of its tabs is shown.
    pub(crate) fn park_split(&mut self) {
        if let Some(split) = self.split.take() {
            self.parked_splits.extend(split.compacted(None));
            self.mark_session_changed();
        }
    }

    /// Brings back the parked split that holds `id`, parking the split it replaces.
    pub(super) fn restore_parked_split(&mut self, id: TabId) {
        if self.split.is_some_and(|split| split.contains(id)) {
            return;
        }
        let Some(index) = self
            .parked_splits
            .iter()
            .position(|split| split.contains(id))
        else {
            return;
        };
        let split = self.parked_splits.remove(index);
        self.park_split();
        self.split = Some(split);
        self.mark_session_changed();
    }

    /// Takes `id` out of the parked splits, forgetting one it leaves with a single tab.
    pub(super) fn release_parked(&mut self, id: TabId) {
        let Some(index) = self
            .parked_splits
            .iter()
            .position(|split| split.contains(id))
        else {
            return;
        };
        match self.parked_splits[index].compacted(Some(id)) {
            Some(split) => self.parked_splits[index] = split,
            None => {
                self.parked_splits.remove(index);
            }
        }
        self.mark_session_changed();
    }

    /// Every split the window keeps: the current one, shown or not, then the parked ones.
    pub(crate) fn splits(&self) -> impl Iterator<Item = &Split> {
        self.split.iter().chain(&self.parked_splits)
    }

    /// The tabs split with `id`, itself included, in pane order; only `id` outside a split.
    pub(crate) fn split_members(&self, id: TabId) -> Vec<TabId> {
        self.splits()
            .find(|split| split.contains(id))
            .map_or_else(|| vec![id], |split| split.tabs().collect())
    }

    /// Whether `card`, the tabs a drag of `id` carries, still move as one: `id` alone, or the
    /// split `id` is in, pane for pane in the card's order. A config reload lowering the pane
    /// limit can break a split up, and a pane drop can reorder it.
    pub(crate) fn carries(&self, id: TabId, card: &[TabId]) -> bool {
        if card.len() <= 1 {
            return card == [id];
        }
        self.split_members(id) == card
    }

    /// Moves the divider to `left`, within the panes' minimum widths. True when this move
    /// newly pinned the divider against one of those limits.
    pub(crate) fn resize_split(&mut self, left: f32) -> bool {
        let width = self.window.viewport[0];
        let Some(split) = &mut self.split else {
            return false;
        };
        let available = (width - DIVIDER).max(1.0);
        let clamped = widths(width, left / available)[0];
        let ratio = clamped / available;
        let arrived = clamped != left && ratio != split.ratio;
        let changed = ratio != split.ratio;
        split.ratio = ratio;
        if changed {
            self.mark_session_changed();
        }
        arrived
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hit_testing_checks_bounds_and_the_actual_divider() {
        let split = Split::of(&[TabId::from_raw(1), TabId::from_raw(2)], 0.5).unwrap();
        let rect = [100.0, 10.0, 800.0, 400.0];
        assert_eq!(split.pane_at(rect, [99.0, 10.0]), None);
        assert_eq!(split.pane_at(rect, [200.0, 200.0]), Some(0));
        assert_eq!(split.pane_at(rect, [700.0, 200.0]), Some(1));
        assert_eq!(split.pane_at(rect, [899.0, 410.0]), None);
    }

    #[test]
    fn clamps_resize_and_shares_space_when_the_window_is_narrow() {
        assert_eq!(widths(1008.0, 0.0), [240.0, 760.0]);
        assert_eq!(widths(1008.0, 1.0), [760.0, 240.0]);
        assert_eq!(widths(408.0, 0.9), [200.0, 200.0]);
    }

    #[test]
    fn picker_cancellation_and_pane_removal_leave_tabs_open() {
        let mut browser = Browser::default();
        let first = browser.open_tab("one.example").unwrap();
        let second = browser.open_tab("two.example").unwrap();
        browser.begin_split(first, 1);
        assert_eq!(browser.visible_tabs(), [None, Some(first)]);
        browser.exit_split(None);
        assert_eq!(browser.visible_tabs(), [Some(first), None]);
        browser.begin_split(first, 1);
        browser.activate_tab(second);
        assert_eq!(browser.visible_tabs(), [Some(second), Some(first)]);
        browser.exit_split(Some(first));
        assert_eq!(browser.visible_tabs(), [Some(first), None]);
        assert_eq!(browser.tabs().len(), 2);
    }

    #[test]
    fn activating_another_tab_preserves_the_split_group() {
        let mut browser = Browser::default();
        let left = browser.open_tab("left.example").unwrap();
        let right = browser.open_tab("right.example").unwrap();
        let other = browser.open_tab("other.example").unwrap();
        browser.place_split(left, 0);
        browser.place_split(right, 1);

        browser.activate_tab(other);
        assert_eq!(browser.visible_tabs(), [Some(other), None]);
        assert_eq!(
            browser.split.map(|split| split.panes[..2].to_vec()),
            Some(vec![Some(left), Some(right)])
        );

        browser.activate_tab(right);
        assert_eq!(browser.visible_tabs(), [Some(left), Some(right)]);
        assert_eq!(browser.active_tab().map(|tab| tab.id()), Some(right));
    }

    #[test]
    fn swapping_preserves_the_group_when_another_tab_is_selected() {
        let mut browser = Browser::default();
        let first = browser.open_tab("one.example").unwrap();
        let second = browser.open_tab("two.example").unwrap();
        let third = browser.open_tab("three.example").unwrap();
        browser.place_split(second, 1);
        browser.place_split(first, 1);
        assert_eq!(browser.visible_tabs(), [Some(second), Some(first)]);
        assert_eq!(browser.focused_side(), 1);
        browser.swap_split();
        assert_eq!(browser.focused_side(), 0);
        browser.activate_tab(third);
        assert_eq!(browser.visible_tabs(), [Some(third), None]);
        assert!(browser.tab(first).is_some());
        browser.close_tab(third);
        assert_eq!(
            browser.split.map(|split| split.panes[..2].to_vec()),
            Some(vec![Some(first), Some(second)])
        );
        assert_eq!(browser.visible_tabs(), [Some(first), Some(second)]);
    }

    #[test]
    fn placing_the_page_on_screen_pairs_it_with_the_last_used_tab() {
        let mut browser = Browser::default();
        let first = browser.open_tab("one.example").unwrap();
        let second = browser.open_tab("two.example").unwrap();
        browser.open_tab("three.example").unwrap();
        browser.activate_tab(second);
        browser.activate_tab(first);
        browser.place_split(first, 1);
        assert_eq!(browser.visible_tabs(), [Some(second), Some(first)]);

        browser.exit_split(Some(first));
        browser.place_split(first, 0);
        assert_eq!(browser.visible_tabs(), [Some(first), Some(second)]);
    }

    #[test]
    fn a_new_split_parks_the_hidden_one_until_its_tab_is_shown() {
        let mut browser = Browser::default();
        let first = browser.open_tab("one.example").unwrap();
        let second = browser.open_tab("two.example").unwrap();
        let third = browser.open_tab("three.example").unwrap();
        let fourth = browser.open_tab("four.example").unwrap();
        browser.activate_tab(first);
        browser.place_split(second, 1);
        browser.activate_tab(third);
        browser.place_split(fourth, 1);
        assert_eq!(browser.visible_tabs(), [Some(third), Some(fourth)]);

        browser.activate_tab(first);
        assert_eq!(browser.visible_tabs(), [Some(first), Some(second)]);
        browser.activate_tab(fourth);
        assert_eq!(browser.visible_tabs(), [Some(third), Some(fourth)]);
        assert_eq!(browser.parked_splits.len(), 1);
    }

    #[test]
    fn a_tab_leaves_its_parked_split_when_closed_or_split_again() {
        let mut browser = Browser::default();
        let first = browser.open_tab("one.example").unwrap();
        let second = browser.open_tab("two.example").unwrap();
        let third = browser.open_tab("three.example").unwrap();
        browser.activate_tab(first);
        browser.place_split(second, 1);
        browser.park_split();
        browser.activate_tab(third);
        // Splitting a parked tab with another page takes it out of its old split.
        browser.place_split(first, 1);
        assert_eq!(browser.visible_tabs(), [Some(third), Some(first)]);
        assert!(browser.parked_splits.is_empty());
        browser.activate_tab(second);
        assert_eq!(browser.visible_tabs(), [Some(second), None]);

        // So does picking it for an open split picker.
        browser.place_split(first, 0);
        browser.park_split();
        browser.begin_split(third, 0);
        browser.activate_tab(second);
        assert_eq!(browser.visible_tabs(), [Some(third), Some(second)]);
        assert_eq!(browser.parked_splits.len(), 0);

        browser.park_split();
        browser.close_tab(second);
        assert!(browser.parked_splits.is_empty());
        browser.activate_tab(third);
        assert_eq!(browser.visible_tabs(), [Some(third), None]);
    }

    #[test]
    fn a_lone_tab_has_nothing_to_split_with() {
        let mut browser = Browser::default();
        let only = browser.open_tab("one.example").unwrap();
        browser.place_split(only, 1);
        assert!(browser.split.is_none());
        assert_eq!(browser.visible_tabs(), [Some(only), None]);
    }

    #[test]
    fn configured_split_limit_exposes_additional_grid_cells() {
        let mut browser = Browser {
            split_view_limit: 4,
            ..Browser::default()
        };
        let tabs: Vec<_> = [
            "one.example",
            "two.example",
            "three.example",
            "four.example",
        ]
        .into_iter()
        .map(|url| browser.open_tab(url).unwrap())
        .collect();
        browser.place_split(tabs[0], 0);
        browser.place_split(tabs[1], 1);
        assert_eq!(browser.visible_tabs().len(), 2);
        assert!(browser.add_split_pane());
        browser.place_split(tabs[2], 2);
        assert_eq!(browser.visible_tabs().len(), 3);
        assert!(browser.add_split_pane());
        browser.place_split(tabs[3], 3);
        assert!(!browser.add_split_pane());
        assert_eq!(
            browser.visible_tabs(),
            tabs.into_iter().map(Some).collect::<Vec<_>>()
        );
    }

    #[test]
    fn lowering_the_pane_limit_turns_the_last_panes_into_normal_tabs() {
        let mut browser = Browser {
            split_view_limit: 4,
            ..Browser::default()
        };
        let [a, b, x, c, d, e, f, g] = [
            "a.example",
            "b.example",
            "x.example",
            "c.example",
            "d.example",
            "e.example",
            "f.example",
            "g.example",
        ]
        .map(|url| browser.open_tab(url).unwrap());
        let split = |browser: &mut Browser, tabs: &[TabId]| {
            browser.activate_tab(tabs[0]);
            for (side, tab) in tabs.iter().enumerate().skip(1) {
                if side > 1 {
                    assert!(browser.add_split_pane());
                }
                browser.place_split(*tab, side);
            }
        };
        split(&mut browser, &[e, f, g]);
        browser.park_split();
        split(&mut browser, &[a, b, c, d]);
        browser.activate_tab(b);
        let revision = browser.session_revision();

        browser.set_split_view_limit(2);
        assert_eq!(browser.visible_tabs(), [Some(a), Some(b)]);
        assert_eq!(browser.active_tab().map(|tab| tab.id()), Some(b));
        assert_eq!(browser.parked_splits[0].tabs().collect::<Vec<_>>(), [e, f]);
        // The panes that left sit right after the split's other tabs.
        assert_eq!(
            browser
                .tabs()
                .iter()
                .map(|tab| tab.id())
                .collect::<Vec<_>>(),
            [a, b, c, d, x, e, f, g]
        );
        assert_ne!(browser.session_revision(), revision);

        // Raising the limit does not pull them back in.
        browser.set_split_view_limit(4);
        assert_eq!(browser.split.unwrap().tabs().collect::<Vec<_>>(), [a, b]);
        assert!(!browser.splits().any(|split| split.contains(g)));
    }

    #[test]
    fn a_pane_past_the_limit_lands_after_the_split_in_its_own_section() {
        use crate::tab::TabSection;

        let mut browser = Browser {
            split_view_limit: 3,
            ..Browser::default()
        };
        let [q, p, a] =
            ["q.example", "p.example", "a.example"].map(|url| browser.open_tab(url).unwrap());
        browser.move_tab_to(q, TabSection::Pinned, 0).unwrap();
        browser.move_tab_to(p, TabSection::Pinned, 1).unwrap();
        browser.split = Split::of(&[p, a, q], 0.5);
        browser.activate_tab(p);

        browser.set_split_view_limit(2);
        assert_eq!(browser.visible_tabs(), [Some(p), Some(a)]);
        assert_eq!(
            browser
                .section_tabs(TabSection::Pinned)
                .map(|tab| tab.id())
                .collect::<Vec<_>>(),
            [p, q]
        );
    }

    #[test]
    fn a_pane_past_the_limit_leaves_its_folder_to_follow_the_kept_panes() {
        use crate::browser::folders::Node;
        use crate::tab::TabSection;

        let mut browser = Browser {
            split_view_limit: 3,
            ..Browser::default()
        };
        let [a, b, c] =
            ["a.example", "b.example", "c.example"].map(|url| browser.open_tab(url).unwrap());
        let folder = browser.create_folder(&[c], "F").unwrap();
        assert!(browser.move_folder(folder, None, 0));
        browser.split = Split::of(&[a, b, c], 0.5);
        browser.activate_tab(a);

        browser.set_split_view_limit(2);
        assert_eq!(
            browser.section_root(TabSection::Regular),
            [
                Node::Folder(folder),
                Node::Tab(a),
                Node::Tab(b),
                Node::Tab(c)
            ]
        );
    }

    #[test]
    fn panes_past_the_limit_keep_their_order_without_a_kept_tab_to_follow() {
        use crate::tab::TabSection;

        let mut browser = Browser {
            split_view_limit: 4,
            ..Browser::default()
        };
        let [a, b, c, d, x] = [
            "a.example",
            "b.example",
            "c.example",
            "d.example",
            "x.example",
        ]
        .map(|url| browser.open_tab(url).unwrap());
        browser.move_tab_to(d, TabSection::Pinned, 0).unwrap();
        browser.move_tab_to(x, TabSection::Pinned, 1).unwrap();
        browser.move_tab_to(c, TabSection::Pinned, 2).unwrap();
        browser.split = Split::of(&[a, b, c, d], 0.5);
        browser.activate_tab(a);

        browser.set_split_view_limit(2);
        assert_eq!(browser.visible_tabs(), [Some(a), Some(b)]);
        assert_eq!(
            browser
                .section_tabs(TabSection::Pinned)
                .map(|tab| tab.id())
                .collect::<Vec<_>>(),
            [x, c, d]
        );
    }

    #[test]
    fn a_full_split_keeps_its_rows_when_an_edge_pane_is_replaced() {
        let mut browser = Browser {
            split_view_limit: 2,
            ..Browser::default()
        };
        let [a, b, c] =
            ["a.example", "b.example", "c.example"].map(|url| browser.open_tab(url).unwrap());
        let mut split = Split::of(&[a, b], 0.5).unwrap();
        let mut rows = [0; MAX_PANES];
        rows[1] = 1;
        split.rows = Some(rows);
        browser.split = Some(split);
        browser.activate_tab(a);

        browser.split_to_edge(c, false);
        let split = browser.split.unwrap();
        assert_eq!(split.tabs().collect::<Vec<_>>(), [a, c]);
        assert_eq!(split.row_ranges(), [0..1, 1..2]);
    }

    #[test]
    fn a_link_from_a_full_split_replaces_a_neighbour_in_its_own_row() {
        let mut browser = Browser {
            split_view_limit: 4,
            ..Browser::default()
        };
        let [a, b, c, d] = ["a.example", "b.example", "c.example", "d.example"]
            .map(|url| browser.open_tab(url).unwrap());
        let mut split = Split::of(&[a, b, c, d], 0.5).unwrap();
        let mut rows = [0; MAX_PANES];
        rows[1..4].copy_from_slice(&[1, 1, 2]);
        split.rows = Some(rows);
        browser.split = Some(split);
        browser.activate_tab(c);

        assert_eq!(browser.link_side(c), 1);
        assert_eq!(browser.link_side(b), 2);
        // A tab alone in its row falls back to the next pane, else the one before.
        assert_eq!(browser.link_side(a), 1);
        assert_eq!(browser.link_side(d), 2);
    }

    #[test]
    fn splitting_a_tab_to_the_edge_it_holds_keeps_the_layout() {
        let mut browser = Browser {
            split_view_limit: 2,
            ..Browser::default()
        };
        let [a, b] = ["a.example", "b.example"].map(|url| browser.open_tab(url).unwrap());
        let mut split = Split::of(&[a, b], 0.5).unwrap();
        let mut rows = [0; MAX_PANES];
        rows[1] = 1;
        split.rows = Some(rows);
        browser.split = Some(split);
        browser.activate_tab(a);

        browser.split_to_edge(b, false);
        let split = browser.split.unwrap();
        assert_eq!(split.tabs().collect::<Vec<_>>(), [a, b]);
        assert_eq!(split.row_ranges(), [0..1, 1..2]);
        assert_eq!(browser.active_tab().unwrap().id(), b);
    }

    #[test]
    fn a_closed_tab_does_not_take_an_edge_of_a_full_split() {
        let mut browser = Browser {
            split_view_limit: 2,
            ..Browser::default()
        };
        let [a, b, c] =
            ["a.example", "b.example", "c.example"].map(|url| browser.open_tab(url).unwrap());
        browser.split = Split::of(&[a, b], 0.5);
        browser.activate_tab(a);
        browser.close_tab(c);

        browser.split_to_edge(c, true);
        assert_eq!(browser.split.unwrap().tabs().collect::<Vec<_>>(), [a, b]);
    }

    #[test]
    fn an_active_tab_that_leaves_the_split_shows_alone() {
        let mut browser = Browser {
            split_view_limit: 3,
            ..Browser::default()
        };
        let [a, b, c] =
            ["a.example", "b.example", "c.example"].map(|url| browser.open_tab(url).unwrap());
        browser.activate_tab(a);
        browser.place_split(b, 1);
        assert!(browser.add_split_pane());
        browser.place_split(c, 2);

        browser.set_split_view_limit(2);
        assert_eq!(browser.active_tab().map(|tab| tab.id()), Some(c));
        assert_eq!(browser.visible_tabs(), [Some(c), None]);
        assert_eq!(
            browser
                .splits()
                .map(|split| split.tabs().collect::<Vec<_>>())
                .collect::<Vec<_>>(),
            [vec![a, b]]
        );
        browser.activate_tab(a);
        assert_eq!(browser.visible_tabs(), [Some(a), Some(b)]);
    }

    #[test]
    fn grid_hit_testing_finds_each_cell_and_ignores_gaps() {
        let split = Split::of(
            &[
                TabId::from_raw(1),
                TabId::from_raw(2),
                TabId::from_raw(3),
                TabId::from_raw(4),
            ],
            0.5,
        )
        .unwrap();
        let rect = [0.0, 0.0, 408.0, 408.0];
        assert_eq!(split.pane_at(rect, [100.0, 100.0]), Some(0));
        assert_eq!(split.pane_at(rect, [300.0, 100.0]), Some(1));
        assert_eq!(split.pane_at(rect, [100.0, 300.0]), Some(2));
        assert_eq!(split.pane_at(rect, [300.0, 300.0]), Some(3));
        assert_eq!(split.pane_at(rect, [204.0, 100.0]), None);
    }

    fn tabs(count: u64) -> Vec<TabId> {
        (1..=count).map(TabId::from_raw).collect()
    }

    #[test]
    fn dropping_panes_beside_each_other_turns_a_grid_into_one_row() {
        let grid = Split::of(&tabs(4), 0.5).unwrap();
        assert_eq!(grid.row_ranges(), [0..2, 2..4]);
        let row = grid
            .moved(2, 1, PaneDrop::After)
            .and_then(|split| split.moved(3, 2, PaneDrop::After))
            .unwrap();
        assert_eq!(row.row_ranges(), vec![0..4]);
        assert_eq!(row.panes(), grid.panes());
        assert_eq!(
            row.pane_rect([0.0, 0.0, 1032.0, 600.0], 3),
            [780.0, 0.0, 252.0, 600.0]
        );
    }

    #[test]
    fn dropping_on_a_top_or_bottom_edge_starts_a_new_row() {
        let pair = Split::of(&tabs(2), 0.5).unwrap();
        let below = pair.moved(1, 0, PaneDrop::Below).unwrap();
        assert_eq!(below.panes(), pair.panes());
        assert_eq!(below.row_ranges(), [0..1, 1..2]);
        assert_eq!(
            below.pane_rect([0.0, 0.0, 800.0, 608.0], 1),
            [0.0, 308.0, 800.0, 300.0]
        );
        let above = pair.moved(1, 0, PaneDrop::Above).unwrap();
        assert_eq!(above.panes()[0], pair.panes()[1]);
        assert_eq!(above.row_ranges(), [0..1, 1..2]);

        let column = Split::of(&tabs(3), 0.5)
            .and_then(|split| split.moved(0, 2, PaneDrop::Above))
            .unwrap();
        assert_eq!(column.row_ranges(), [0..1, 1..2, 2..3]);
        assert_eq!(
            column.panes(),
            [2, 1, 3].map(|id| Some(TabId::from_raw(id)))
        );
    }

    #[test]
    fn swapping_keeps_the_layout_and_a_drop_in_place_changes_nothing() {
        let grid = Split::of(&tabs(4), 0.5).unwrap();
        let swapped = grid.moved(0, 3, PaneDrop::Swap).unwrap();
        assert_eq!(
            swapped.panes(),
            [4, 2, 3, 1].map(|id| Some(TabId::from_raw(id)))
        );
        assert!(swapped.rows.is_none());
        assert!(grid.moved(0, 0, PaneDrop::Swap).is_none());
        assert!(grid.moved(0, 1, PaneDrop::Before).is_none());
        assert!(grid.moved(1, 0, PaneDrop::After).is_none());
    }

    #[test]
    fn a_drop_lands_on_the_nearest_edge_or_swaps_in_the_middle() {
        assert_eq!(PaneDrop::at([0.5, 0.5]), PaneDrop::Swap);
        assert_eq!(PaneDrop::at([0.1, 0.5]), PaneDrop::Before);
        assert_eq!(PaneDrop::at([0.9, 0.5]), PaneDrop::After);
        assert_eq!(PaneDrop::at([0.5, 0.05]), PaneDrop::Above);
        assert_eq!(PaneDrop::at([0.2, 0.95]), PaneDrop::Below);
    }

    #[test]
    fn panes_arranged_by_hand_keep_their_rows_as_tabs_come_and_go() {
        let mut browser = Browser {
            split_view_limit: 5,
            ..Browser::default()
        };
        let [a, b, c, d, e] = ["a", "b", "c", "d", "e"]
            .map(|host| browser.open_tab(&format!("{host}.example")).unwrap());
        browser.split = Split::of(&[a, b, c], 0.5);
        browser.activate_tab(a);
        assert!(browser.move_pane(1, 0, PaneDrop::Below));
        let rows = |browser: &Browser| browser.split.unwrap().row_ranges();
        assert_eq!(rows(&browser), [0..1, 1..2, 2..3]);

        browser.split_to_edge(d, false);
        assert_eq!(rows(&browser), [0..1, 1..2, 2..4]);
        browser.split_to_edge(e, true);
        assert_eq!(browser.visible_tabs()[..2], [Some(e), Some(a)]);
        assert_eq!(rows(&browser), [0..2, 2..3, 3..5]);

        browser.remove_from_split(b);
        assert_eq!(rows(&browser), [0..2, 2..4]);
        assert!(browser.add_split_pane());
        assert_eq!(rows(&browser), [0..2, 2..5]);
    }
}
