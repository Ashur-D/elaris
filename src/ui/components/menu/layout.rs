// SPDX-License-Identifier: GPL-3.0-only

//! The registered browser layout presets shared by the sidebar and horizontal bar menus.

use elaris_core::settings::visible_layouts;
use elaris_ui::Tx;

use crate::app::AppState;

use super::{Menu, MenuItem};
use crate::ui::theme;

pub(crate) fn layout_presets(state: &AppState, menu: Menu, close: fn(&mut AppState)) -> Menu {
    let items = visible_layouts()
        .map(|preset| {
            let id = preset.id;
            MenuItem::new(preset.label)
                .checked(state.layout_preset() == Some(id))
                .on_select_tx(move |state: &mut AppState, tx: &mut Tx| {
                    state.open_menu_submenu = None;
                    close(state);
                    state.set_layout_preset(id);
                    tx.animated();
                    tx.motion(theme::SIDEBAR_TOGGLE);
                })
        })
        .collect::<Vec<_>>();
    menu.submenu("Browser Layout", items)
}
