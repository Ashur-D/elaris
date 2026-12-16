// SPDX-License-Identifier: GPL-3.0-only

//! Spaces in the sidebar: the dock of space badges under the tab list, the wash of the space's
//! colour behind it, and the pager that carries the tab list aside as a swipe pulls it and brings
//! the next space's tabs in from the side it lies on.

use elaris_session::spaces::SpaceId;
use elaris_ui::{Anim, El, Transition, col, el, icon, row};

use crate::app::AppState;
use crate::ui::space_look;
use crate::ui::theme::{self, Theme};

/// The key of the dock, which the editor popover opens above when it creates a space.
pub(crate) const DOCK: &str = "space-dock";
pub(crate) const NEW: &str = "space-new";

pub(crate) fn tab_key(id: SpaceId) -> String {
    format!("space-tab-{}", id.raw())
}

/// The row of space badges, with a button that makes another. Absent where spaces are.
pub(super) fn dock(state: &AppState, theme: &Theme) -> Option<El> {
    if !state.has_spaces() {
        return None;
    }
    let spaces = state.browser.spaces();
    let reduced = state.reduced_motion();
    let active = state.browser.active_space();
    // Each badge takes an equal share of the row up to a button's width, so a crowded dock
    // shrinks its badges rather than overflowing the sidebar.
    let inner = state.sidebar.width - 2.0 * theme::ICON_BUTTON_INSET;
    let cell = ((inner - theme::ICON_BUTTON) / spaces.len() as f32)
        .clamp(theme::SPACE_BADGE / 2.0, theme::ICON_BUTTON);
    let badge = cell.min(theme::SPACE_BADGE);
    let mut dock = row()
        .key(DOCK)
        .role("radiogroup")
        .label("Spaces")
        .focus_group()
        .directional_focus()
        .w_full()
        .h(theme::SPACE_DOCK_HEIGHT)
        .px(theme::ICON_BUTTON_INSET)
        .gap(theme::SPACE_DOCK_GAP)
        .center_y();
    for (ordinal, entry) in spaces.all().iter().enumerate() {
        let id = entry.id;
        let current = id == active;
        dock = dock.child(
            el().key(tab_key(id))
                .role("radio")
                .label(entry.name.clone())
                .help(entry.name.clone())
                .checked(current)
                .focus_selected(current)
                .position_in_set(ordinal + 1, spaces.len())
                .focusable(true)
                .w(cell)
                .h(theme::ICON_BUTTON)
                .radius(theme::ICON_BUTTON_RADIUS)
                .center()
                .focus_ring(theme::FOCUS_WIDTH, 1.0, theme.focus)
                .hover(theme.hover)
                .press(theme.press)
                .on_press_tx(move |state: &mut AppState, tx| state.switch_space(id, tx))
                .on_double_press_tx(move |state: &mut AppState, tx| {
                    state.open_space_editor(Some(id), tx);
                })
                .on_secondary_press(move |state: &mut AppState, _, tx| {
                    state.open_space_editor(Some(id), tx);
                })
                .child(space_look::badge(entry, ordinal, current, reduced, badge)),
        );
    }
    Some(
        dock.child(
            el().key(NEW)
                .role("button")
                .label("New space")
                .help("New space")
                .focusable(true)
                .size(theme::ICON_BUTTON, theme::ICON_BUTTON)
                .radius(theme::ICON_BUTTON_RADIUS)
                .center()
                .focus_ring(theme::FOCUS_WIDTH, 1.0, theme.focus)
                .hover(theme.hover)
                .press(theme.press)
                .on_press_tx(|state: &mut AppState, tx| state.open_space_editor(None, tx))
                .child(icon(&crate::ui::icons::PLUS, theme::ICON).color(theme.icon)),
        ),
    )
}

/// A soft wash of the space's own colour over the sidebar, which crossfades as the space changes.
pub(super) fn wash(state: &AppState) -> Option<El> {
    if !state.has_spaces() {
        return None;
    }
    let space = state.browser.spaces().get(state.browser.active_space())?;
    let color = space_look::wash(space)?;
    Some(
        el().key(format!("space-wash-{}", space.id.raw()))
            .absolute(0.0, 0.0)
            .w_full()
            .h_full()
            .fill(color)
            .inert()
            .a11y_hidden()
            .transition(if state.reduced_motion() {
                Transition::none()
            } else {
                Transition::opacity().springs(spring_pair())
            }),
    )
}

fn spring_pair() -> elaris_ui::SpringPair {
    elaris_ui::SpringPair::new(theme::SPACE_SETTLE, theme::SPACE_SETTLE)
}

/// Wraps the pinned and regular tab lists so a swipe carries them aside, and so a switched-to
/// space's tabs arrive from the side it lies on while the old ones fade out.
pub(super) fn pager(state: &AppState, content: El) -> El {
    if !state.has_spaces() {
        return content;
    }
    let reduced = state.reduced_motion();
    let ui = &state.spaces_ui;
    let width = state.sidebar.width;
    let min = theme::SPACE_SWIPE_MIN_OPACITY;
    let arrive = ui.arrival as f32 * theme::SPACE_ARRIVE_OFFSET;
    col()
        .key(format!(
            "space-pages-{}",
            state.browser.active_space().raw()
        ))
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .offset(-ui.position * width, 0.0)
        .offset_motion(if ui.swiping() || reduced {
            Anim::INSTANT
        } else {
            Anim::from(theme::SPACE_SETTLE)
        })
        .opacity(1.0 - (1.0 - min) * ui.position.abs().min(1.0))
        .transition(if reduced {
            Transition::none()
        } else {
            Transition::asymmetric(
                Transition::offset(arrive, 0.0)
                    .combined(Transition::opacity())
                    .springs(spring_pair()),
                Transition::opacity().springs(spring_pair()),
            )
        })
        .child(content)
}
