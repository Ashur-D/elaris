// SPDX-License-Identifier: GPL-3.0-only

//! The profile switcher at the foot of the sidebar: the window's own profile, and a menu of the
//! others. Choosing one brings that profile's window forward, or opens one; no window ever
//! changes profile. Opening the menu only reads the cached directory.

use elaris_ui::tok::type_;
use elaris_ui::{Align, El, Side, row, text};

use super::super::components::controls::keyboard_reachable;
use super::super::components::menu::{Menu, MenuItem};
use super::super::{icons, profile_look};
use crate::app::AppState;
use crate::ui::theme::{self, Theme};

pub(super) fn view(state: &AppState, theme: &Theme, overlays: &mut Vec<El>) -> Option<El> {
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
        .child(profile_look::badge(
            own,
            false,
            theme,
            state.reduced_motion(),
        ))
        .child(
            text(if state.browser.private {
                format!("Private · {}", own.name)
            } else {
                own.name.clone()
            })
            .font(type_::LABEL)
            .color(theme.text)
            .min_w(0.0)
            .max_w(
                (state.sidebar.width
                    - (theme::ICON_BUTTON + theme::ICON + 6.0 * theme::MENU_ICON_GAP))
                    .max(0.0),
            )
            .single_line()
            .truncate()
            .a11y_hidden(),
        )
        .child(
            elaris_ui::icon(&icons::CHEVRON_UP, theme::ICON)
                .color(theme.text_muted)
                .a11y_hidden(),
        )
        .on_press_tx(|state: &mut AppState, tx| {
            state.dismiss_context_menu();
            state.profile_menu = !state.profile_menu;
            if state.profile_menu
                && let Some(index) = state
                    .profile_list()
                    .iter()
                    .position(|profile| profile.id == state.window_profile())
            {
                tx.focus_when_shown(format!("profile-menu-item{index}"), true);
            }
        });
    let mut menu = Menu::new("profile-menu")
        .trigger(trigger)
        .open(open)
        .min_width(theme::MENU_MIN_WIDTH + theme::ICON_BUTTON)
        .placement(Side::Top, Align::Start)
        .focus_return("profile-switcher")
        .on_close(|state: &mut AppState| state.profile_menu = false);
    for profile in state.profile_list() {
        let id = profile.id;
        menu = menu.item(
            MenuItem::new(profile.name.clone())
                .lead(profile_look::badge(
                    profile,
                    id != own.id && state.profile_has_windows(id),
                    theme,
                    state.reduced_motion(),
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
            MenuItem::new("New Profile…")
                .icon(&icons::PLUS)
                .on_select_tx(|state: &mut AppState, tx| {
                    state.edit_profile("profile-switcher", None);
                    tx.focus_when_shown("profile-name", false);
                }),
        )
        .item(
            MenuItem::new("Manage Profiles")
                .icon(&icons::SETTINGS)
                .on_select_tx(|state: &mut AppState, tx| {
                    state.profile_menu = false;
                    crate::app::open_settings(state, tx);
                    state.open_setting("settings-general", "setting-profiles".into(), tx);
                }),
        );
    let trigger = menu.build(state, theme, overlays);
    Some(crate::ui::profile_editor::attach(
        state,
        theme,
        overlays,
        "profile-switcher",
        trigger,
    ))
}
