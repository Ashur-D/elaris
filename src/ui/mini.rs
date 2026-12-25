// SPDX-License-Identifier: GPL-3.0-only

//! The mini window: one page under a slim header with its address and a reload button.

use elaris_core::settings::ToolbarItem;
use elaris_ui::tok::type_;
use elaris_ui::{Cx, El, row, text};

use super::sidebar::header;
use super::theme::{self, Theme};
use super::{page_dialog, peek, permission_prompt, viewport};
use crate::app::AppState;
use crate::omnibox::compact_address;

pub(super) fn view(
    state: &AppState,
    cx: &mut Cx<AppState>,
    theme: &Theme,
    reduced_motion: bool,
) -> El {
    let mut overlays = Vec::new();

    let fullscreen = state.browser.fullscreen_tab().is_some();
    let page = viewport::view(state, cx, theme, &mut overlays, reduced_motion);
    let window_size = cx
        .layout_size("window")
        .unwrap_or([theme::MINI_WINDOW_MIN_SIZE.0, theme::MINI_WINDOW_MIN_SIZE.1]);
    // The viewport reserves the header band on both platforms.
    let mut window = super::window::surface(state, theme, cx.env().scale).child(page);
    if !fullscreen {
        window = window.child(toolbar(state, theme, cx));
    }
    window = peek::with_layer(window, state, theme, reduced_motion);
    if state.browser.peek.is_none() {
        super::window::page_overlays(state, theme, reduced_motion, window_size[0], &mut overlays);
    }
    viewport::menu::view(state, theme, &mut overlays, window_size[1]);
    header::reload_menu(state, theme, &mut overlays, window_size[1]);
    overlays.extend(super::toast::view(
        state,
        theme,
        window_size[0],
        reduced_motion,
    ));
    overlays.extend(permission_prompt::view(
        state,
        theme,
        viewport::page_origin(state),
    ));
    super::form_picker::view(state, theme, &mut overlays, reduced_motion, window_size[1]);
    page_dialog::view(state, theme, &mut overlays);
    super::window::root(window, overlays, reduced_motion)
}

/// Window controls, the page's address and reload.
fn toolbar(state: &AppState, theme: &Theme, _cx: &mut Cx<AppState>) -> El {
    let site = state
        .browser
        .active_tab()
        .map(|tab| compact_address(&tab.url))
        .unwrap_or_default();
    let mut bar = row()
        .key("mini-header")
        .absolute(0.0, 0.0)
        .h(theme::HEADER_HEIGHT)
        .pr(theme::SIDEBAR_PADDING)
        .gap(theme::NAV_GAP)
        .center_y()
        .w_full()
        .window_drag();
    #[cfg(elaris_ui = "linux")]
    {
        bar = bar.raise().pl(theme::SIDEBAR_PADDING);
    }
    #[cfg(not(elaris_ui = "linux"))]
    {
        bar = bar.child(header::window_controls(_cx.titlebar_inset(), theme));
    }
    bar = bar
        .child(
            text(site)
                .key("mini-site")
                .min_w(0.0)
                .font(type_::LABEL)
                .color(theme.text_muted)
                .single_line()
                .truncate()
                .grow(1.0)
                .label("Site"),
        )
        .child(header::navigation_button(state, theme, ToolbarItem::Reload));
    #[cfg(elaris_ui = "linux")]
    {
        bar = bar.children(header::linux_window_controls(state, theme));
    }
    bar
}
