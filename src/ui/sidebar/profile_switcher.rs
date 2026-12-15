// SPDX-License-Identifier: GPL-3.0-only

//! The profile switcher at the foot of the sidebar: the window's own profile, and a menu of the
//! others. Choosing one brings that profile's window forward, or opens one; no window ever
//! changes profile. Shown only where the build admits more than the default profile, and built
//! from the profile list already read, so opening it starts no profile.

use elaris_ui::tok::type_;
use elaris_ui::{Align, El, Side, row, text};

use super::super::components::controls::keyboard_reachable;
use super::super::components::menu::{Menu, MenuItem};
use super::super::profile_look;
use crate::app::AppState;
use crate::ui::theme::{self, Theme};

pub(super) fn view(state: &AppState, theme: &Theme, overlays: &mut Vec<El>) -> Option<El> {
    if !crate::admission::additional_profiles() {
        return None;
    }
    let own = state.window_profile_info()?;
    let open = state.profile_menu;
    let trigger = keyboard_reachable(row())
        .key("profile-switcher")
        .h(theme::ICON_BUTTON)
        .min_w(0.0)
        .px(theme::MENU_ICON_GAP)
        .gap(theme::MENU_ICON_GAP)
        .center_y()
        .radius(theme::ICON_BUTTON_RADIUS)
        .hover(theme.hover)
        .press(theme.press)
        .focus_ring(theme::FOCUS_WIDTH, 1.0, theme.focus)
        .role("button")
        .expanded(open)
        .label(format!("Profile: {}", own.name))
        .help("Switch profile")
        .child(profile_look::badge(own, false, theme))
        .child(
            text(own.name.clone())
                .font(type_::LABEL)
                .color(theme.text_muted)
                .single_line()
                .truncate()
                .a11y_hidden(),
        )
        .on_press(|state: &mut AppState| {
            state.dismiss_context_menu();
            state.profile_menu = !state.profile_menu;
        });
    let mut menu = Menu::new("profile-menu")
        .trigger(trigger)
        .open(open)
        .placement(Side::Top, Align::Start)
        .focus_return("profile-switcher")
        .on_close(|state: &mut AppState| state.profile_menu = false);
    for profile in state.profile_list() {
        let id = profile.id;
        menu = menu.item(
            MenuItem::new(profile.name.clone())
                .lead(profile_look::badge(
                    profile,
                    state.profile_has_windows(id),
                    theme,
                ))
                .checked(id == own.id)
                .on_select(move |state: &mut AppState| {
                    state.profile_menu = false;
                    state.switch_to_profile(id);
                }),
        );
    }
    menu = menu
        .separator()
        .item(
            MenuItem::new("New Profile…").on_select_tx(|state: &mut AppState, tx| {
                state.profile_menu = false;
                crate::app::open_settings(state, tx);
            }),
        )
        .item(
            MenuItem::new("Manage Profiles").on_select_tx(|state: &mut AppState, tx| {
                state.profile_menu = false;
                crate::app::open_settings(state, tx);
            }),
        );
    Some(menu.build(state, theme, overlays))
}
