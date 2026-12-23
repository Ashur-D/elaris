// SPDX-License-Identifier: GPL-3.0-only

//! What holds a row of the pinned or regular list: the gap above it, its indent, and the blocks of
//! the folders it sits in.

use elaris_ui::{El, Transition, col, el};

use crate::tab::FolderId;
use crate::ui::theme::{self, Theme};

/// Everything that holds a row, apart from the theme.
pub(super) struct Holder {
    pub(super) key: String,
    /// The list's first row, with no gap above it.
    pub(super) first: bool,
    pub(super) in_folder: bool,
    /// How far in the row starts, and how wide that leaves it.
    pub(super) inset: Option<[f32; 2]>,
    pub(super) tints: Vec<Tint>,
    pub(super) reduced_motion: bool,
}

/// The part of a folder's block behind one of its rows.
pub(super) struct Tint {
    pub(super) folder: FolderId,
    pub(super) indent: f32,
    /// The row is the folder's own, where the block starts.
    pub(super) header: bool,
    /// The row is the folder's last, where the block ends.
    pub(super) last: bool,
    pub(super) lit: bool,
}

impl Holder {
    /// `row` in its place in the list. It carries the gap above it, so a row folding shut takes
    /// its gap along and the rows below never jump by it.
    pub(super) fn hold(&self, row: El, theme: &Theme) -> El {
        let row = match self.inset {
            Some([indent, width]) => row.w(width).ml(indent),
            None => row,
        };
        // A partly folded row slides behind the top of its holder.
        let row = if self.in_folder {
            row.ride_bottom(f32::NEG_INFINITY)
        } else {
            row
        };
        let gap = if self.first { 0.0 } else { theme::TAB_GAP };
        let holder = col()
            .key(self.key.as_str())
            .w_full()
            .pt(gap)
            .children(
                self.tints
                    .iter()
                    .map(|tint| tint.show(&self.key, gap, theme)),
            )
            .child(row)
            .fold_glide(theme::spatial_motion(
                self.reduced_motion,
                theme::TAB_FOLD_MOTION,
            ));
        if self.in_folder && !self.reduced_motion {
            holder
                .fold_feather(0.0)
                .clip_soft(0.0)
                .transition(Transition::identity().fade_last(0.01))
        } else {
            holder
        }
    }
}

impl Tint {
    /// From the folder's indent over the `gap` above, except at the header, rounded at the
    /// block's ends. It takes no layout, so hovering moves nothing, and only its colour changes.
    fn show(&self, line: &str, gap: f32, theme: &Theme) -> El {
        let round = |end| if end { theme::ROW_RADIUS } else { 0.0 };
        let (top, bottom) = (round(self.header), round(self.last));
        let alpha = if self.lit { theme.hover.a * 0.75 } else { 0.0 };
        el().key(format!("{line}-tint-{}", self.folder.raw()))
            .pin(
                Some(self.indent),
                Some(if self.header { gap } else { 0.0 }),
                Some(0.0),
                Some(0.0),
            )
            .fill(theme.hover.alpha(alpha))
            .corners([top, top, bottom, bottom])
            .continuous_corners()
    }
}
