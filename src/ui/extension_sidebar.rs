// SPDX-License-Identifier: GPL-3.0-only

use elaris_ui::tok::{space, type_};
use elaris_ui::{Cursor, El, Phase, col, el, row, text};

use crate::app::AppState;
use crate::ui::components::controls::floating_icon_button;
use crate::ui::theme::Theme;
use crate::ui::{icons, peek, viewport};

pub(super) const PAGE: &str = "extension-sidebar-page";

pub(super) fn view(state: &AppState, theme: &Theme, window_width: f32) -> Option<El> {
    let panel = state
        .browser
        .extension_sidebar
        .as_ref()
        .filter(|p| p.visible)?;
    let id = panel.page.id();
    let available = window_width
        - if state.sidebar.collapsed {
            0.0
        } else {
            state.sidebar.width
        };
    let limit = (available * 0.6).max(180.0);
    let width = panel.width.clamp(180.0, limit);
    let content = peek::page_input(id, PAGE)
        .label(panel.name.clone())
        .on_screen_layout(move |state: &mut AppState, rect| {
            state.browser.layout_extension_sidebar(id, rect);
        });
    let content = if panel.page.page_covered {
        content.inert().a11y_hidden()
    } else {
        viewport::page_hover(
            viewport::page_surface(content, &panel.page.surface),
            &panel.page,
            theme,
        )
    };
    let close = floating_icon_button(
        "extension-sidebar-close",
        "Close extension sidebar",
        &icons::CLOSE,
        28.0,
        theme,
    )
    .on_press_tx(|state: &mut AppState, tx| {
        if state.browser.close_extension_sidebar() {
            tx.focus(viewport::page_focus_key(&state.browser), false);
        }
    });
    let header = row()
        .w_full()
        .h(40.0)
        .px(space::S2)
        .gap(space::S2)
        .center_y()
        .child(
            text(&panel.name)
                .font(type_::LABEL)
                .color(theme.text)
                .min_w(0.0)
                .grow(1.0)
                .truncate(),
        )
        .child(close);
    let handle = el()
        .key("extension-sidebar-resize")
        .absolute(-4.0, 0.0)
        .w(8.0)
        .h_full()
        .cursor(Cursor::ResizeColumn)
        .label("Resize extension sidebar")
        .on_drag(move |state: &mut AppState, drag, tx| {
            tx.instant();
            match drag.phase {
                Phase::Down => drag.data = width,
                Phase::Move | Phase::Up => {
                    let target = if drag.cancelled() {
                        drag.data
                    } else {
                        drag.data - drag.dx
                    };
                    state
                        .browser
                        .resize_extension_sidebar(target.clamp(180.0, limit));
                }
            }
        });
    Some(
        col()
            .key("extension-sidebar")
            .w(width)
            .h_full()
            .min_h(0.0)
            .fill(theme.overlay_panel)
            .border(1.0, theme.overlay_border)
            .child(header)
            .child(content.h(0.0).grow(1.0).min_h(0.0))
            .child(handle),
    )
}
