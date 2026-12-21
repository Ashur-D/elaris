// SPDX-License-Identifier: GPL-3.0-only

//! The split view's draggable dividers, which resize the panes on either side.
use crate::platform::haptics::{self, Haptic};

use crate::app::AppState;
use crate::browser::split;
use crate::ui::components::hover_highlight;
use crate::ui::theme::Theme;
use elaris_ui::{El, Key, MotionSource, Orientation, Phase, el};

const STEP: f32 = 16.0;
const SNAP_DISTANCE: f32 = 12.0;

pub(super) fn preview_divider(state: &AppState, theme: &Theme) -> El {
    notch(state, "split-divider".to_owned(), false, theme)
}

fn notch(state: &AppState, key: String, live: bool, theme: &Theme) -> El {
    let hovered = live && hover_highlight::hovered(state, &key);
    let handle = el()
        .key(key.clone())
        .w(split::DIVIDER)
        .h_full()
        .center()
        .diagnostic_animation_source(MotionSource::SplitView)
        .child(
            el().w(if hovered { 2.0 } else { 1.0 })
                .h(if hovered { 32.0 } else { 24.0 })
                .radius(1.0)
                .fill(if hovered {
                    theme.accent
                } else {
                    theme.overlay_border
                })
                .inert(),
        );
    if !live {
        return handle;
    }
    handle
        .cursor(elaris_ui::Cursor::ResizeColumn)
        .label("Resize split panes")
        .help(
            "Drag or use ← and → to resize. Double-click or press Enter to balance adjacent panes.",
        )
        .on_hover_change(move |state: &mut AppState, inside, tx| {
            hover_highlight::update(state, &key, inside, tx);
        })
}

pub(super) fn live_divider(state: &AppState, key: String, index: usize, theme: &Theme) -> El {
    let handle = notch(state, key, true, theme);
    let Some(split) = state.browser.displayed_split() else {
        return handle;
    };
    let width = state.browser.content_width();
    let Some((min, max)) = split.divider_limits(width, index) else {
        return handle;
    };
    let position = split.divider_position(width, index).unwrap_or(min);
    let middle = (min + max) / 2.0;
    let current_position = move |state: &AppState| {
        state
            .browser
            .displayed_split()?
            .divider_position(state.browser.content_width(), index)
    };
    handle
        .role("separator")
        .orientation(Orientation::Vertical)
        .range_value(position.into(), min.into(), max.into())
        .range_step(STEP.into())
        .focusable(true)
        .focus_ring(2.0, -2.0, theme.focus)
        .on_key(move |state: &mut AppState, event, tx| {
            if event.mods.cmd || event.mods.ctrl || event.mods.alt {
                return false;
            }
            let Some(position) = current_position(state) else {
                return false;
            };
            let step = if event.mods.shift { 1.0 } else { STEP };
            let target = match event.key {
                Key::Left => position - step,
                Key::Right => position + step,
                Key::Home => min,
                Key::End => max,
                Key::Enter => middle,
                _ => return false,
            };
            state.browser.resize_split(index, target);
            tx.instant();
            true
        })
        .on_drag(move |state: &mut AppState, drag, tx| {
            if drag.phase == Phase::Down {
                if drag.clicks == 2 {
                    state.browser.resize_split(index, middle);
                    tx.animated();
                }
                state.divider_drag_start = state.browser.displayed_split();
                drag.data = current_position(state).unwrap_or(position);
            } else if drag.cancelled() {
                // Escape or focus loss: put the divider back, unless a pane closed or moved since.
                if let Some(before) = state.divider_drag_start {
                    state.browser.restore_split_divider(&before, index);
                }
                tx.animated();
            } else if drag.clicks < 2 {
                let target = drag.data + drag.dx;
                let snap = drag.dx != 0.0
                    && (target - middle).abs() < SNAP_DISTANCE.min((max - min) / 4.0);
                let arrived = snap
                    && current_position(state)
                        .is_some_and(|current| (current - middle).abs() > 0.01);
                let limit = state
                    .browser
                    .resize_split(index, if snap { middle } else { target });
                if limit || arrived {
                    haptics::play(Haptic::Snap);
                }
                tx.instant();
            }
            if drag.phase == Phase::Up {
                state.divider_drag_start = None;
            }
        })
}
