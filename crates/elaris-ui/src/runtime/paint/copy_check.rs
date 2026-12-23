//! Debug builds: lets a test draw from copies, as a release build does, and hold the frame it drew
//! to a full paint. A debug build otherwise paints what it would have copied and checks that.

use super::keep::is_pow2_scale;
use super::*;

/// What a paint leaves, which a copy must leave too.
pub(in crate::runtime) struct Painted {
    instances: Vec<Instance>,
    marks: Vec<u32>,
    hits: Vec<(NodeId, [f32; 4])>,
    wheel: Vec<(NodeId, [f32; 4])>,
    help: Vec<(NodeId, [f32; 4], usize, Option<usize>)>,
    drop: Vec<(NodeId, [f32; 4], usize)>,
    overlay: Vec<[f32; 4]>,
    seen: Vec<bool>,
    drawn_scale: Vec<f32>,
    drawn: Vec<[f32; 4]>,
    sticky: Vec<[f32; 8]>,
    nodes: Vec<Handed>,
}

/// What a node hands its children.
#[derive(PartialEq, Debug)]
struct Handed {
    cut: ([f32; 4], [f32; 4], f32, Option<([f32; 4], [f32; 4])>, bool),
    group: [f32; 4],
}

impl RuntimeCore {
    pub(in crate::runtime) fn painted(&self) -> Painted {
        let nodes = self.paint.inh_scratch.iter().take(self.tree.nodes.len()).enumerate().map(|(i, inh)| {
            let cold = self.paint.inh_cold_of(inh);
            // An empty clip cuts everything, wherever its edges are.
            let cut = |c: [f32; 4]| if c[2] <= c[0] || c[3] <= c[1] { [0.0; 4] } else { c };
            // Out of sight, a node draws nothing by its paint clip or rounded mask, and a paint may
            // reset them or leave them between whole pixels.
            let (paint_clip, rounded) = if self.paint.seen[i] { (cut(inh.paint_clip), cold.rounded) } else { ([0.0; 4], None) };
            Handed { cut: (cut(inh.clip), paint_clip, inh.opacity, rounded, cold.group_hidden), group: cold.group_rect }
        });
        Painted {
            instances: self.instances.clone(),
            marks: if self.track_marks { self.marks.clone() } else { Vec::new() },
            hits: self.hit.hits.clone(),
            wheel: self.hit.wheel_hits.clone(),
            help: self.hit.help_hits.clone(),
            drop: self.hit.drop_hits.clone(),
            overlay: self.hit.overlay_hits.clone(),
            seen: self.paint.seen.clone(),
            drawn_scale: self.paint.drawn_scale.clone(),
            drawn: self.paint.drawn.clone(),
            sticky: if self.tree.has_sticky { self.scroll.sticky_frame.clone() } else { Vec::new() },
            nodes: nodes.collect(),
        }
    }

    /// The first thing `copied` has that this paint doesn't. Points at a fractional display scale
    /// round a little differently each time they move, as in `check_shifted`; what cuts the pixels
    /// still has to be exact.
    pub(in crate::runtime) fn differs_from(&self, copied: &Painted) -> Option<String> {
        let fresh = self.painted();
        let slack = if is_pow2_scale(self.env.scale) { 0.0 } else { 1e-3 };
        let near = |a: &[f32], b: &[f32]| a.iter().zip(b).all(|(a, b)| a == b || (a - b).abs() <= slack);
        // A hover group's rect is in points and moves with each copy, so its rounding can add up.
        let off = if slack == 0.0 { 0.0 } else { 1.0 / 256.0 };
        let near_group = |a: &[f32; 4], b: &[f32; 4]| a.iter().zip(b).all(|(a, b)| a == b || (a - b).abs() <= off);
        // What a failure is about: a node by its place, an entry of a hit list by its node.
        let path = |i: usize| self.tree.nodes.get(i).map_or("?", |n| n.path.as_str());
        let node = |i: usize| format!(" ({})", path(i));
        let of = |id: NodeId| format!(" ({})", self.tree.node_index.get(&id).map_or("?", |&i| path(i)));
        let bytes = bytemuck::bytes_of::<Instance>;
        if copied.instances.len() != fresh.instances.len() {
            return Some(format!("{} instances, not {}", copied.instances.len(), fresh.instances.len()));
        }
        if let Some((a, b)) = copied.instances.iter().zip(&fresh.instances).find(|(a, b)| bytes(a) != bytes(b)) {
            return Some(format!("an instance: {a:?}, not {b:?}"));
        }
        macro_rules! lists {
            ($($list:ident, $what:literal, |$i:ident, $a:ident, $b:ident| $same:expr, $of:expr;)*) => {$(
                if copied.$list.len() != fresh.$list.len() {
                    return Some(format!("{} {}, not {}", copied.$list.len(), $what, fresh.$list.len()));
                }
                if let Some((i, ($a, $b))) = copied.$list.iter().zip(&fresh.$list).enumerate().find(|(_, ($a, $b))| !($same)) {
                    let $i = i;
                    return Some(format!("{} {i}{}: {:?}, not {:?}", $what, $of, $a, $b));
                }
            )*};
        }
        lists! {
            nodes, "handed down by node", |i, a, b| a.cut == b.cut && near_group(&a.group, &b.group), node(i);
            drawn, "drawn rect of node", |i, a, b| near(&a[..], &b[..]), node(i);
            drawn_scale, "drawn scale of node", |i, a, b| a == b, node(i);
            seen, "seen node", |i, a, b| a == b, node(i);
            sticky, "sticky frame", |i, a, b| near(&a[..], &b[..]), node(i);
            marks, "marks", |_i, a, b| a == b, "";
            hits, "hits", |_i, a, b| a.0 == b.0 && near(&a.1[..], &b.1[..]), of(a.0);
            wheel, "wheel hits", |_i, a, b| a.0 == b.0 && near(&a.1[..], &b.1[..]), of(a.0);
            help, "tooltips", |_i, a, b| (a.0, a.2, a.3) == (b.0, b.2, b.3) && near(&a.1[..], &b.1[..]), of(a.0);
            drop, "drop targets", |_i, a, b| (a.0, a.2) == (b.0, b.2) && near(&a.1[..], &b.1[..]), of(a.0);
            overlay, "input regions", |_i, a, b| near(&a[..], &b[..]), "";
        }
        None
    }
}

impl<S: 'static> Runtime<S> {
    /// Copies what it can from the last paint, as a release build does, instead of painting it to
    /// check the copy.
    #[doc(hidden)]
    pub fn set_paint_copies(&mut self, on: bool) { self.core_mut().paint.keep.force_copy = on; }

    /// How many nodes in sight the last paint drew from copies that a scroll moved.
    #[doc(hidden)]
    pub fn painted_scrolled_copies(&self) -> usize { self.core().paint.keep.last_shifted }

    /// Paints the frame again in full and says what differs from the frame just painted.
    #[doc(hidden)]
    pub fn check_painted_copies(&mut self) -> Option<String> {
        let core = self.core_mut();
        let copied = core.painted();
        core.paint.keep.off_once = true;
        core.build();
        // A frame's second paint copies nothing whatever the flag says, and leaves it for the next.
        core.paint.keep.off_once = false;
        core.differs_from(&copied)
    }
}
