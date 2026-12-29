// SPDX-License-Identifier: GPL-3.0-only

//! Edge auto-scroll: how fast the list scrolls while a dragged tab rests near its edge.

use crate::tab::TabSection;
use crate::ui::theme;

use super::geometry::section_index;
use super::state::{Gesture, TabDragState};

impl TabDragState {
    pub(crate) fn scroll_at_edge(
        &mut self,
        incoming: Option<[f32; 2]>,
        refresh_rate: f64,
        tx: &mut elaris_ui::Tx,
    ) {
        self.scroll_hz = if refresh_rate.is_finite() && refresh_rate > 0.0 {
            refresh_rate
        } else {
            60.0
        };
        let next = match incoming {
            Some(point) => self.edge_scroll_target(tx.clock(), point),
            None => self.scroll_target(tx.clock()),
        };
        if let Some(offset) = next {
            if self.horizontal {
                tx.scroll_to_instant(crate::ui::horizontal_tabs::SCROLL, offset, 0.0);
            } else {
                tx.scroll_to_instant("tabs-scroll", 0.0, offset);
            }
            tx.wake_after(std::time::Duration::ZERO);
        }
    }

    /// Scrolls at the list edge by a speed that grows with the pointer's proximity to it.
    pub(crate) fn scroll_target(&mut self, now: f64) -> Option<f32> {
        let Some(Gesture::Dragging(dragging)) = &self.gesture else {
            self.last_scroll_tick = None;
            return None;
        };
        if self.outside {
            self.last_scroll_tick = None;
            return None;
        }
        self.edge_scroll_target(now, dragging.pressed.pointer)
    }

    pub(crate) fn edge_scroll_target(&mut self, now: f64, pointer: [f32; 2]) -> Option<f32> {
        let viewport = self.viewport?;
        if !self.horizontal {
            // Above and below the list count, but only in the sidebar's own column: the page is not
            // the list. A tab can drop on the favourites above it, so from their bottom edge up it
            // stops; a folder can't. The first favourite's preview shows below their empty area.
            let side = theme::SIDEBAR_PAGE_PADDING;
            let column = viewport[0] - side..=viewport[0] + viewport[2] + side;
            let favourites = [
                self.empty_favourite_area,
                self.section_rects[section_index(TabSection::Favourite)],
            ];
            let at_favourites = self.dragged_folder().is_none()
                && favourites
                    .into_iter()
                    .flatten()
                    .any(|rect| pointer[1] <= rect[1] + rect[3]);
            if !column.contains(&pointer[0]) || at_favourites {
                self.last_scroll_tick = None;
                return None;
            }
        }
        let axis = usize::from(!self.horizontal);
        let start = viewport[axis];
        let end = start + viewport[axis + 2];
        if self.horizontal && !(viewport[1]..=viewport[1] + viewport[3]).contains(&pointer[1]) {
            self.last_scroll_tick = None;
            return None;
        }
        let position = pointer[axis];
        let edge = theme::TAB_DRAG_SCROLL_EDGE.min(viewport[axis + 2] / 2.0);
        let top_pressure = ((start + edge - position) / edge).clamp(0.0, 1.0);
        let bottom_pressure = ((position - (end - edge)) / edge).clamp(0.0, 1.0);
        let pressure = if top_pressure > 0.0 {
            -top_pressure * top_pressure
        } else {
            bottom_pressure * bottom_pressure
        };
        if pressure == 0.0 {
            self.last_scroll_tick = None;
            return None;
        }
        let [offset, max] = self.scroll.get();
        if (pressure < 0.0 && offset <= 0.0) || (pressure > 0.0 && offset >= max) {
            self.last_scroll_tick = None;
            return None;
        }
        let elapsed = self
            .last_scroll_tick
            .replace(now)
            .map_or_else(|| self.scroll_hz.recip(), |last| now - last)
            .clamp(0.0, 0.05);
        let next =
            (offset + pressure * theme::TAB_DRAG_SCROLL_MAX * elapsed as f32).clamp(0.0, max);
        ((next - offset).abs() > 0.01).then_some(next)
    }
}
