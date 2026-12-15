// SPDX-License-Identifier: GPL-3.0-only

//! Profiles: each has its own history, bookmarks, downloads, settings and website data, and a
//! window belongs to one of them for as long as it lives. Shown only in a build that admits more
//! than the default profile, and refused by the profile host in any other.

use elaris_core::appearance::AccentColor;
use elaris_core::context::ProfileId;
use elaris_core::profiles::{ProfileInfo, ProfileState};
use elaris_ui::tok::{space, type_};
use elaris_ui::{El, col, el, icon, row, text};
use elaris_ui_kit::{Button, ButtonVariant};

use crate::app::AppState;
use crate::ui::components::widgets::{actions, setting_with, text_field};
use crate::ui::internal::PageContext;
use crate::ui::profile_look;
use crate::ui::theme;

use super::entry::Entry;
use super::row::marked;
use super::section;

pub(super) static PROFILES: Entry = Entry::new(
    "profiles",
    "Profiles",
    "Separate history, bookmarks, downloads, settings and website data. Passkeys and system credentials are shared by every profile.",
)
.keywords(&["accounts", "people", "users", "switch", "work", "personal"])
.when(available);

/// Whether this build admits profiles beyond the default one.
pub(super) fn available(_: &AppState) -> bool {
    crate::admission::additional_profiles()
}

pub(super) fn section_if_available(cx: &mut PageContext) -> Option<El> {
    available(cx.state).then(|| profiles(cx))
}

fn profiles(cx: &mut PageContext) -> El {
    let name = text_field(
        cx.theme,
        &cx.state.profile_name,
        "profile-name",
        "Profile name",
        "Name for a new profile, or to rename one to",
        |state| &mut state.profile_name,
        |state, _| state.create_profile(),
    );
    let create = Button::new("New Profile")
        .variant(ButtonVariant::Neutral)
        .on_press(AppState::create_profile)
        .build(&cx.kit);
    let mut rows = vec![marked(
        cx,
        PROFILES.key(),
        setting_with(
            cx,
            PROFILES.title,
            description(cx, PROFILES.description),
            actions([]),
        ),
    )];
    rows.push(
        row()
            .key("profile-create")
            .w_full()
            .gap(space::S2)
            .center_y()
            .child(row().grow(1.0).min_w(0.0).child(name))
            .child(create),
    );
    if let Some(error) = cx.state.profile_error.clone() {
        rows.push(
            text(error)
                .key("profile-error")
                .font(type_::BODY)
                .color(cx.theme.danger)
                .wrap(),
        );
    }
    let current = cx.state.window_profile();
    for profile in cx.state.profile_list().to_vec() {
        rows.push(profile_row(cx, &profile, profile.id == current));
    }
    section("Profiles", cx.theme, rows)
}

fn description(cx: &PageContext, copy: &str) -> El {
    text(copy.to_owned())
        .font(type_::BODY)
        .color(cx.theme.text_muted)
        .wrap()
}

fn profile_row(cx: &PageContext, profile: &ProfileInfo, current: bool) -> El {
    let id = profile.id;
    let mut notes = Vec::new();
    if id == ProfileId::DEFAULT {
        notes.push("Default");
    }
    if current {
        notes.push("This window");
    }
    if profile.state != ProfileState::Active {
        notes.push("Not ready");
    }
    let open = Button::new("Open Window")
        .variant(ButtonVariant::Neutral)
        .on_press(move |state: &mut AppState| state.switch_to_profile(id))
        .build(&cx.kit);
    let rename = Button::new("Rename")
        .variant(ButtonVariant::GhostMuted)
        .on_press(move |state: &mut AppState| state.rename_profile(id))
        .build(&cx.kit);
    let mut buttons = vec![open, rename];
    if id != ProfileId::DEFAULT && !current {
        buttons.push(
            Button::new("Delete…")
                .variant(ButtonVariant::GhostMuted)
                .on_press(move |state: &mut AppState| state.ask_delete_profile(id))
                .build(&cx.kit),
        );
    }
    let mut column = col()
        .key(format!("profile-{}", id.raw()))
        .w_full()
        .gap(space::S2)
        .child(
            row()
                .w_full()
                .gap(theme::MENU_ICON_GAP)
                .center_y()
                .child(profile_look::badge(
                    profile,
                    cx.state.profile_has_windows(id),
                    cx.theme,
                ))
                .child(
                    setting_with(
                        cx,
                        &profile.name,
                        description(cx, &notes.join(" · ")),
                        actions(buttons),
                    )
                    .grow(1.0),
                ),
        )
        .child(look_pickers(cx, profile));
    if cx.state.profile_delete_confirm == Some(id) {
        column = column.child(delete_confirmation(cx, profile));
    }
    column
}

/// Says what deleting removes, and what it does not, before it can happen.
fn delete_confirmation(cx: &PageContext, profile: &ProfileInfo) -> El {
    let id = profile.id;
    col()
        .key("profile-delete-confirm")
        .w_full()
        .gap(space::S2)
        .child(
            text(format!(
                "Delete “{}”? Its history, bookmarks, cookies, site data, saved tabs and \
                 settings are removed and cannot be recovered. Files you downloaded stay \
                 where they are. Passkeys and system credentials are not part of a profile.",
                profile.name
            ))
            .font(type_::BODY)
            .color(cx.theme.text)
            .wrap(),
        )
        .child(actions([
            Button::new("Delete Profile")
                .variant(ButtonVariant::Neutral)
                .on_press(move |state: &mut AppState| state.delete_profile(id))
                .build(&cx.kit),
            Button::new("Cancel")
                .variant(ButtonVariant::GhostMuted)
                .on_press(AppState::cancel_delete_profile)
                .build(&cx.kit),
        ]))
}

/// The colour and icon choices for one profile. Each is a radio group, so a keyboard reaches
/// them and assistive technology reads which is chosen.
fn look_pickers(cx: &PageContext, profile: &ProfileInfo) -> El {
    let id = profile.id;
    let look = profile_look::look_of(profile);
    let theme = cx.theme;
    let mut colours = row()
        .key(format!("profile-{}-colours", id.raw()))
        .role("radiogroup")
        .label(format!("{} colour", profile.name))
        .gap(theme::MENU_ICON_GAP)
        .center_y();
    for (index, accent) in AccentColor::ALL.into_iter().enumerate() {
        let chosen = look.accent == accent;
        let mut swatch = el()
            .key(format!(
                "profile-{}-colour-{}",
                id.raw(),
                accent.config_key()
            ))
            .role("radio")
            .label(accent.label())
            .checked(chosen)
            .position_in_set(index + 1, AccentColor::ALL.len())
            .size(theme::ICON_BUTTON, theme::ICON_BUTTON)
            .radius(theme::ICON_BUTTON / 2.0)
            .center()
            .focus_ring(theme::FOCUS_WIDTH, 1.0, theme.focus)
            .hover(theme.hover)
            .press(theme.press)
            .on_press(move |state: &mut AppState| {
                let icon = state.profile_icon_token(id);
                state.set_profile_look(id, Some(accent.config_key()), icon.as_deref());
            })
            .child(
                el().size(theme::ICON, theme::ICON)
                    .radius(theme::ICON / 2.0)
                    .fill(theme::accent_color(accent))
                    .a11y_hidden(),
            );
        if chosen {
            swatch = swatch.border(2.0, theme.accent);
        }
        colours = colours.child(swatch);
    }
    let mut icons = row()
        .key(format!("profile-{}-icons", id.raw()))
        .role("radiogroup")
        .label(format!("{} icon", profile.name))
        .gap(theme::MENU_ICON_GAP)
        .center_y();
    for (index, (token, label, glyph)) in profile_look::ICONS.into_iter().enumerate() {
        let chosen = std::ptr::eq(look.icon, glyph);
        let mut choice = el()
            .key(format!("profile-{}-icon-{token}", id.raw()))
            .role("radio")
            .label(label)
            .checked(chosen)
            .position_in_set(index + 1, profile_look::ICONS.len())
            .size(theme::ICON_BUTTON, theme::ICON_BUTTON)
            .radius(theme::ICON_BUTTON_RADIUS)
            .center()
            .focus_ring(theme::FOCUS_WIDTH, 1.0, theme.focus)
            .hover(theme.hover)
            .press(theme.press)
            .on_press(move |state: &mut AppState| {
                let color = state.profile_color_token(id);
                state.set_profile_look(id, color.as_deref(), Some(token));
            })
            .child(icon(glyph, theme::ICON).color(theme.icon).a11y_hidden());
        if chosen {
            choice = choice.border(2.0, theme.accent);
        }
        icons = icons.child(choice);
    }
    row()
        .w_full()
        .gap(space::S2)
        .center_y()
        .child(colours)
        .child(icons)
}
