// SPDX-License-Identifier: GPL-3.0-only

//! The proposed layout paints over the original drop targets without moving them.

use elaris_core::settings::{Toolbar, ToolbarArea, ToolbarItem, ToolbarSlot};
use elaris_ui::{El, Transition, el};

use super::{
    Bar, Dragged, Target, area_row, arrange, buttons_width, customize_button, customize_spacing,
};
use crate::app::AppState;
use crate::ui::theme::{self, Theme};

#[derive(Debug)]
pub(super) struct Preview {
    pub(super) toolbar: Toolbar,
    slot: ToolbarSlot,
}

impl Preview {
    pub(super) fn new(toolbar: Toolbar, dragged: Dragged, to: Target) -> Option<Self> {
        let (Target::Slot((area, _)) | Target::Center(area)) = to;
        let items = toolbar.area(area);
        let index = if let (ToolbarItem::Spacer, Target::Slot((_, at))) = (dragged.item, to) {
            // Removing an earlier spacer shifts the index. Adjacent spacers merge on drop.
            let earlier = dragged.from.is_some_and(|(from, i)| from == area && i < at);
            let at = at - usize::from(earlier);
            [at, at.saturating_sub(1)]
                .into_iter()
                .find(|&i| items.get(i) == Some(&ToolbarItem::Spacer))?
        } else {
            items.iter().position(|&item| item == dragged.item)?
        };
        Some(Self {
            toolbar,
            slot: (area, index),
        })
    }

    /// `area`'s row during a drag. The proposed layout is there before a drop has a place, unseen
    /// and matching the targets, so its buttons move from where the targets show them.
    pub(super) fn show(
        preview: Option<&Self>,
        state: &AppState,
        theme: &Theme,
        area: ToolbarArea,
        bar: Bar,
        targets: El,
    ) -> El {
        let original = super::area_items(state, area, bar);
        let preview = preview
            .filter(|preview| preview.slot.0 == area || preview.toolbar.area(area) != original);
        let items = preview.map_or(original, |preview| preview.toolbar.area(area));
        let slot = preview.map(|preview| preview.slot);
        let motion = theme::spatial_motion(state.reduced_motion(), theme::TAB_REORDER_MOTION);
        let spacing = customize_spacing(state, area, bar, items);
        let mut parts = Vec::new();
        for (index, &item) in items.iter().enumerate() {
            let button = if slot == Some((area, index)) {
                let slot = el()
                    .key("toolbar-drop-box")
                    .h(theme::ICON_BUTTON)
                    .radius(theme::ICON_BUTTON_RADIUS)
                    .continuous_corners()
                    .fill(theme.tab_drop_indicator)
                    .opacity(match bar {
                        Bar::Vertical => theme::ROW_BOX_OPACITY,
                        Bar::Horizontal => theme::HORIZONTAL_BOX_OPACITY,
                    })
                    .transition(Transition::none());
                if item == ToolbarItem::Spacer && bar == Bar::Vertical {
                    slot.grow(1.0)
                } else {
                    slot.w(theme::ICON_BUTTON)
                }
            } else {
                customize_button(theme, item, area, bar, index)
                    .key(format!("preview-{}", super::key(item, area, index)))
            };
            parts.push((item, button.motion(motion).animate_layout()));
        }
        if items.is_empty() {
            parts.push((ToolbarItem::Back, super::empty_slot(theme, area)));
        }
        let view = arrange(area, bar, parts, false, spacing, theme::ICON_BUTTON)
            .key("toolbar-preview")
            .motion(motion)
            .transition(Transition::none())
            .inert()
            .a11y_hidden();
        // Horizontal groups grow towards the address field. Keep their outside edge fixed.
        let targets = match bar {
            Bar::Vertical => targets.absolute(0.0, 0.0).w_full(),
            Bar::Horizontal => {
                let start = area == ToolbarArea::Start;
                targets
                    .pin(
                        start.then_some(0.0),
                        Some(0.0),
                        (!start).then_some(0.0),
                        None,
                    )
                    .w(buttons_width(original.len().max(1)))
            }
        };
        let (targets, view) = if preview.is_some() {
            (targets.dim(0.0), view)
        } else {
            (targets, view.dim(0.0))
        };
        area_row(area, bar).child(targets).child(view)
    }
}
