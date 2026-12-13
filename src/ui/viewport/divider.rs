// SPDX-License-Identifier: GPL-3.0-only

//! The split view's draggable dividers, which resize the panes on either side.
use crate::platform::haptics::{self, Haptic};

use crate::app::AppState;
use crate::browser::split;
use crate::ui::components::hover_highlight;
use crate::ui::theme::Theme;
use elaris_ui::{El, MotionSource, Phase, el};

/// A divider between two panes. Live ones resize on drag and turn their notch to the accent
/// while the pointer is over them.
pub(super) fn divider(state: &AppState, live: bool, theme: &Theme) -> El {
    notch(state, "split-divider".to_owned(), live, theme)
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
        .help("Drag to resize, double-click to even out")
        .on_hover_change(move |state: &mut AppState, inside, tx| {
            hover_highlight::update(state, &key, inside, tx);
        })
}

pub(super) fn live_divider(state: &AppState, theme: &Theme) -> El {
    divider(state, true, theme).on_drag(|state: &mut AppState, drag, tx| {
        if drag.phase == Phase::Down {
            if drag.clicks == 2 {
                state.browser.even_split();
                tx.animated();
            }
            if let Some(split) = state.browser.displayed_split() {
                drag.data = split::widths(state.browser.content_width(), split.ratio)[0];
            }
        } else if !drag.cancelled() && drag.clicks < 2 {
            if state.browser.resize_split(drag.data + drag.dx) {
                haptics::play(Haptic::Snap);
            }
            tx.instant();
        }
    })
}

pub(super) fn grid_divider(state: &AppState, row: usize, columns: usize, theme: &Theme) -> El {
    notch(state, format!("split-grid-divider-{row}"), true, theme).on_drag(
        move |state: &mut AppState, drag, tx| {
            if drag.phase == Phase::Down && drag.clicks == 2 {
                state.browser.even_split();
                tx.animated();
            }
            let available =
                (state.browser.content_width() - split::DIVIDER * (columns - 1) as f32).max(1.0);
            let Some(split) = &mut state.browser.split else {
                return;
            };
            if drag.phase == Phase::Down {
                drag.data = split::grid_first_share(columns, split.ratio);
            } else if !drag.cancelled() && drag.clicks < 2 {
                let share = drag.data + drag.dx / available;
                let equal = 1.0 / columns as f32;
                let ratio = (share - equal + 0.5).clamp(0.0, 1.0);
                if ratio != split.ratio {
                    if matches!(ratio, 0.0 | 1.0) {
                        haptics::play(Haptic::Snap);
                    }
                    split.ratio = ratio;
                    state.browser.mark_session_changed();
                }
                tx.instant();
            }
        },
    )
}
