// SPDX-License-Identifier: GPL-3.0-only

//! A tab's name field. It takes the place of the title where the tab shows one, and sits in a
//! small card under the tab where the tab shows only its icon.

use elaris_ui::tok::{radius, space, type_};
use elaris_ui::{Cx, El, Key, row, text_input};

use crate::app::AppState;
use crate::app::tab_rename::rename_key;
use crate::tab::{Tab, TabId, TabSection};
use crate::ui::components::widgets::block_pointer;
use crate::ui::theme::{self, Theme};

const CARD_WIDTH: f32 = 220.0;
const EDGE: f32 = space::S3;
const GAP: f32 = space::S2;

/// The field. Return or leaving it saves the name; Escape keeps the old one.
pub(in crate::ui) fn field(state: &AppState, tab: TabId, theme: &Theme) -> El {
    text_input(&state.tab_name_input, type_::BODY)
        .key(rename_key(tab))
        .single_line()
        .grow(1.0)
        .min_w(0.0)
        .color(theme.text)
        .caret(theme.text, theme.selection)
        .no_focus_ring()
        .label("Tab name")
        .on_edit(|state: &mut AppState| &mut state.tab_name_input)
        .on_input_key(|state: &mut AppState, event, _| match event.key {
            Key::Enter => {
                state.commit_tab_rename();
                true
            }
            Key::Escape => {
                state.cancel_tab_rename();
                true
            }
            _ => false,
        })
        .on_focus_change(move |state: &mut AppState, focused, _| {
            // Another tab's rename may have taken the field state as focus moved there.
            if !focused && state.renaming_tab == Some(tab) {
                state.commit_tab_rename();
            }
        })
}

/// Whether `id` has its name field open.
pub(in crate::ui) fn renaming(state: &AppState, id: TabId) -> bool {
    state.renaming_tab == Some(id)
}

/// Whether `tab` shows its title, so its name field goes in place of the title. A split's
/// folded pane unfolds while it is renamed.
pub(in crate::ui) fn inline(state: &AppState, tab: &Tab) -> bool {
    if state.horizontal_tabs() {
        crate::ui::horizontal_tabs::full_tab(state, tab.section())
    } else {
        tab.section() != TabSection::Favourite
    }
}

/// The card holding the name field of a tab that shows only its icon, under that tab.
pub(super) fn card(state: &AppState, cx: &mut Cx<AppState>, theme: &Theme) -> Option<El> {
    let id = state.renaming_tab?;
    let tab = state.browser.tab(id)?;
    if inline(state, tab) {
        return None;
    }
    let anchor = if state.horizontal_tabs() {
        crate::ui::horizontal_tabs::key(id)
    } else {
        format!("favourite-{}", id.raw())
    };
    let anchor = cx.window_layout(&anchor)?;
    let window = cx.layout_size("window")?;
    let width = CARD_WIDTH.min((window[0] - 2.0 * EDGE).max(0.0));
    let x =
        (anchor[0] + (anchor[2] - width) / 2.0).clamp(EDGE, (window[0] - EDGE - width).max(EDGE));
    let y = anchor[1] + anchor[3] + GAP;
    Some(block_pointer(
        row()
            .key("tab-name-card")
            .absolute(x, y)
            .w(width)
            .h(theme::ROW_HEIGHT + 2.0 * space::S1)
            .px(space::S3)
            .center_y()
            .radius(radius::LG)
            .continuous_corners()
            .fill(theme.overlay_panel)
            .border(1.0, theme.overlay_border)
            .shadow(8.0, 24.0, theme.overlay_shadow)
            .role("dialog")
            .label("Rename tab")
            .child(field(state, id, theme)),
    ))
}
