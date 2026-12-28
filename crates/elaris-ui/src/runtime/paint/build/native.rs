use super::*;
use crate::native_view::ControlKind;
use crate::runtime::paint::{content::clip::rounded_contains, soft_edges::in_fade};

#[cfg(test)]
#[path = "native_tests.rs"]
mod tests;

#[cfg(target_os = "macos")]
#[derive(Default)]
pub(crate) struct NativeLayout {
    pub(crate) slots: Vec<NativeSlot>,
    by_node: Vec<usize>,
    rows: Vec<Vec<usize>>,
}

#[cfg(target_os = "macos")]
pub(crate) struct NativeSlot {
    pub(crate) declaration: usize,
    pub(crate) index: usize,
    pub(crate) node: NodeId,
    pub(crate) enabled: bool,
    pub(crate) presentation: Option<([f32; 4], f32)>,
    pub(crate) frame: [f32; 4],
    pub(crate) covered: bool,
    #[cfg(feature = "native-swiftui")]
    pub(crate) content: Option<[f32; 4]>,
    pub(crate) scale: f32,
}

#[cfg(target_os = "macos")]
impl NativeSlot {
    fn new(rt: &RuntimeCore, index: usize, declaration: usize) -> Self {
        let control = &rt.native_views()[declaration];
        let geometry = rt.native_geometry(index, control.control, Some(rt.viewport));
        let presentation = geometry.filter(|_| rt.allowed(index));
        let scale = rt.paint.inh_scratch.get(index).map_or(1.0, |h| h.scale);
        Self {
            declaration,
            index,
            node: rt.tree.nodes[index].id,
            enabled: control.enabled && !rt.node_disabled(index),
            presentation,
            frame: rt.paint.drawn[index],
            covered: geometry.is_some() && presentation.is_none(),
            #[cfg(feature = "native-swiftui")]
            content: presentation.and_then(|(visible, _)| {
                let full @ [x, y, w, h] = rt.paint.drawn[index];
                (full != visible).then(|| [x - visible[0], y - visible[1], w, h].map(|p| p / scale))
            }),
            scale: scale * rt.host.zoom(),
        }
    }
}

#[cfg(target_os = "macos")]
impl NativeLayout {
    pub(crate) fn update(&mut self, rt: &RuntimeCore) {
        self.slots.clear();
        if rt.native_views().is_empty() {
            return;
        }
        self.by_node.clear();
        self.by_node.resize(rt.tree.nodes.len(), usize::MAX);
        for (declaration, control) in rt.native_views().iter().enumerate() {
            let Some(index) = rt.live_named(None, &control.key) else { continue };
            if self.by_node[index] == usize::MAX {
                self.by_node[index] = declaration;
            }
        }
        for row in &mut self.rows {
            row.clear();
        }
        let order = rt.paint.layer_paint_order();
        if order.is_empty() {
            for i in 0..rt.tree.nodes.len() {
                self.visit(rt, i);
            }
        } else {
            for &i in order {
                self.visit(rt, i);
            }
        }
    }

    fn visit(&mut self, rt: &RuntimeCore, i: usize) {
        let declaration = self.by_node[i];
        let slot = self.slots.len();
        if declaration != usize::MAX {
            self.slots.push(NativeSlot::new(rt, i, declaration));
        }
        let presentation = self.slots.get(slot).and_then(|s| s.presentation);
        if slot != 0
            && !self.rows.is_empty()
            && let Some(bounds) = rt.native_cover(i, presentation.is_some())
        {
            let last = band(bounds[3]).min(self.rows.len() - 1);
            for row in band(bounds[1])..=last {
                for &previous in &self.rows[row] {
                    let entry = &mut self.slots[previous];
                    if let Some((rect, _)) = entry.presentation
                        && overlaps(rect, bounds)
                        && !rt.tree.is_descendant(i, entry.index)
                    {
                        entry.presentation = None;
                        entry.covered = true;
                    }
                }
            }
        }
        if let Some(([_, y, _, height], _)) = presentation {
            let last = band(y + height);
            if self.rows.len() <= last {
                self.rows.resize_with(last + 1, Vec::new);
            }
            for row in band(y)..=last {
                self.rows[row].push(slot);
            }
        }
    }
}

#[cfg(target_os = "macos")]
fn band(y: f32) -> usize {
    ((y / 64.0) as usize).min(511)
}

fn overlaps([x, y, w, h]: [f32; 4], [left, top, right, bottom]: [f32; 4]) -> bool {
    x < right && y < bottom && x + w > left && y + h > top
}

impl RuntimeCore {
    #[cfg(target_os = "macos")]
    pub(crate) fn has_embedded_views(&self) -> bool {
        !self.native_views().is_empty() || !self.native_glass().is_empty()
    }

    #[cfg_attr(not(target_os = "macos"), allow(dead_code))]
    pub(crate) fn native_views(&self) -> &[crate::native_view::Declaration] {
        &self.commit.defaults.native_views
    }

    #[cfg(test)]
    pub(crate) fn native_view_node(&self, key: &str) -> Option<NodeId> {
        self.live_named(None, key).map(|i| self.tree.nodes[i].id)
    }

    #[cfg(test)]
    pub(crate) fn native_view_enabled(&self, key: &str) -> bool {
        self.live_named(None, key).is_some_and(|index| !self.node_disabled(index))
    }

    #[cfg(test)]
    pub(crate) fn native_view_subtree(&self, key: &str) -> Vec<NodeId> {
        let Some(root) = self.live_named(None, key) else { return Vec::new() };
        let mut ids = Vec::new();
        self.extend_native_subtree(root, &mut ids);
        ids
    }

    #[cfg(any(test, target_os = "macos"))]
    pub(crate) fn extend_native_subtree(&self, root: usize, ids: &mut impl Extend<NodeId>) {
        if self.scene.exiting().is_empty() {
            ids.extend(self.tree.nodes[root..=self.tree.subtree_end(root)].iter().map(|node| node.id));
        } else {
            let mut indices = self.capture_order(root);
            indices.sort_unstable();
            ids.extend(indices.into_iter().map(|i| self.tree.nodes[i].id));
        }
    }

    fn native_geometry(
        &self,
        index: usize,
        kind: ControlKind,
        viewport: Option<(f32, f32)>,
    ) -> Option<([f32; 4], f32)> {
        let rect @ [x, y, w, h] = *self.paint.drawn.get(index)?;
        let inherited = self.paint.inh_scratch.get(index)?;
        if inherited.opacity <= 0.001
            || inherited.turn != 0
            || inherited.scale <= 0.0
            || inherited.anchor_hidden()
            || w <= 0.0
            || h <= 0.0
            || !rect.iter().all(|v| v.is_finite())
        {
            return None;
        }
        let scale = self.env.scale;
        let clip =
            viewport.map_or(inherited.clip, |(w, h)| intersect(inherited.clip, [0.0, 0.0, w * scale, h * scale]));
        let full = [x, y, x + w, y + h].map(|v| v * scale);
        let bounds = intersect(full, clip);
        if bounds[0] >= bounds[2] || bounds[1] >= bounds[3] {
            return None;
        }
        let rect = if bounds == full {
            rect
        } else {
            match kind {
                #[cfg(feature = "native-swiftui")]
                ControlKind::SwiftUi(_) => {
                    let [l, t, r, b] = bounds;
                    [l, t, r - l, b - t].map(|v| v / scale)
                }
                ControlKind::AppKitButton | ControlKind::Switch | ControlKind::Slider | ControlKind::Segmented => {
                    return None;
                }
            }
        };
        let cold = self.paint.inh_cold_of(inherited);
        if cold.blur > 0.0
            || cold.brightness != 1.0
            || in_fade(bounds, inherited.clip, cold.fade, cold.fade_origin)
            || cold.outer.is_some_and(|[clip, width, origin]| in_fade(bounds, clip, width, origin))
        {
            return None;
        }
        for i in std::iter::successors(Some(index), |&i| self.tree.nodes[i].parent) {
            let node = &self.tree.nodes[i];
            if node.vis.unpainted || !node.vis.cutouts.is_empty() {
                return None;
            }
            let h = self.paint.inh_scratch.get(i)?;
            if self.paint.inh_cold_of(h).rounded.is_some_and(|mask| !rounded_contains(mask, (bounds, [0.0; 4]))) {
                return None;
            }
            if node.vis_flags.raise() {
                break;
            }
        }
        Some((rect, inherited.opacity))
    }

    fn native_cover(&self, i: usize, control: bool) -> Option<[f32; 4]> {
        let inherited = self.paint.inh_scratch.get(i)?;
        if inherited.opacity <= 0.001 {
            return None;
        }
        let node = &self.tree.nodes[i];
        if !(control
            || inherited.covers_native
            || node.above.is_some()
            || node.vis.native_glass_root
            || self.native_view_is_hosted(node.id))
        {
            return None;
        }
        let &[x, y, w, h] = self.paint.drawn.get(i)?;
        let clip = inherited.clip.map(|px| px / self.env.scale);
        let bounds = intersect(clip, [x, y, x + w, y + h]);
        (bounds[0] < bounds[2] && bounds[1] < bounds[3]).then_some(bounds)
    }

    pub(in crate::runtime) fn native_presentation(
        &self,
        index: usize,
        kind: ControlKind,
        viewport: Option<(f32, f32)>,
    ) -> Option<([f32; 4], f32)> {
        if !self.allowed(index) {
            return None;
        }
        let geometry = self.native_geometry(index, kind, viewport)?;
        let covers = |i| {
            self.native_cover(i, false)
                .is_some_and(|bounds| overlaps(geometry.0, bounds) && !self.tree.is_descendant(i, index))
        };
        let order = self.paint.layer_paint_order();
        let covered = if order.is_empty() {
            (index + 1..self.tree.nodes.len()).rev().any(covers)
        } else {
            order.iter().rev().copied().take_while(|&i| i != index).any(covers)
        };
        (!covered).then_some(geometry)
    }

    #[cfg(test)]
    pub(crate) fn native_view_presentation(&self, key: &str) -> Option<([f32; 4], f32)> {
        let index = self.live_named(None, key)?;
        let control = self.native_views().iter().find(|d| d.key == key)?;
        self.native_presentation(index, control.control, Some(self.viewport))
    }

    #[cfg(test)]
    pub(crate) fn native_view_rect(&self, key: &str) -> Option<[f32; 4]> {
        self.paint.drawn.get(self.live_named(None, key)?).copied()
    }

    #[cfg(test)]
    pub(crate) fn native_view_visible(&self, key: &str) -> bool {
        self.native_view_presentation(key).is_some()
    }

    pub(crate) fn native_view_is_hosted(&self, id: NodeId) -> bool {
        self.paint.hosted_native_views.contains(&id)
    }

    pub(in crate::runtime) fn inactive_native_fallback(&self, i: usize) -> bool {
        if self.native_view_is_hosted(self.tree.nodes[i].id) {
            return true;
        }
        let native = self.native_views();
        !native.is_empty()
            && self.node_disabled(i)
            && std::iter::successors(Some(i), |&p| self.tree.nodes[p].parent)
                .filter_map(|p| self.tree.nodes[p].key.as_deref())
                .any(|key| native.iter().any(|d| d.key == key))
    }

    #[cfg(all(test, target_os = "macos"))]
    pub(crate) fn repaint_hosted_native_views(&mut self, ready: Vec<NodeId>) {
        self.sync_native_subtrees(&mut ready.into_iter().collect());
    }

    #[cfg(target_os = "macos")]
    pub(crate) fn clear_hosted_views(&mut self) {
        self.set_hosted_glass(Vec::new());
        self.paint.native_snapshots.clear();
        if !self.paint.hosted_native_views.is_empty() {
            self.paint.hosted_native_views.clear();
            self.paint.keep.off_once = true;
        }
    }

    #[cfg(target_os = "macos")]
    pub(crate) fn sync_native_subtrees(&mut self, ready: &mut HashSet<NodeId>) {
        self.paint.native_snapshots.retain(|node, _| ready.contains(node));
        if self.paint.hosted_native_views == *ready && !self.paint.native_snapshots_dirty {
            return;
        }
        self.paint.native_snapshots_dirty = false;
        if let Some(i) = self.focused_index()
            && ready.contains(&self.tree.nodes[i].id)
            && !self.native_view_is_hosted(self.tree.nodes[i].id)
        {
            self.frame.queue.push(Action::Blur);
        }
        std::mem::swap(&mut self.paint.hosted_native_views, ready);
        self.paint.keep.off_once = true;
        self.build();
    }
}
