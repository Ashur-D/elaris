// SPDX-License-Identifier: GPL-3.0-only

use super::{
    profile_look,
    theme::{self, Theme},
};
use crate::app::AppState;
use elaris_core::{
    appearance::AccentColor,
    context::ProfileId,
    profiles::{ProfileInfo, ProfileState},
};
use elaris_ui::{
    El, col, el, icon, row, text,
    tok::{space, type_},
};
use elaris_ui_kit::{Button, ButtonVariant};

pub(super) fn attach(
    state: &AppState,
    theme: &Theme,
    overlays: &mut Vec<El>,
    anchor: &str,
    trigger: El,
) -> El {
    use super::components::menu::Popover;
    use elaris_ui::{Align, Side};
    if state.profile_editor.as_deref() != Some(anchor) {
        return trigger;
    }
    let kit = theme.kit(theme.overlay_panel);
    let creating = state.profile_target.is_none();
    let name = state.profile_name.text.trim();
    let preview = ProfileInfo {
        id: state.profile_target.unwrap_or(ProfileId::DEFAULT),
        name: if name.is_empty() {
            "New Profile".into()
        } else {
            name.into()
        },
        state: ProfileState::Active,
        color: state.profile_color.clone(),
        icon: state.profile_icon.clone(),
    };
    let field = super::components::widgets::search_editor(
        theme,
        &state.profile_name,
        "profile-name",
        "Profile name",
        |state| &mut state.profile_name,
    )
    .on_input_change(|state: &mut AppState, _| state.profile_error = None)
    .on_submit(|state: &mut AppState, _| state.save_profile())
    .autofocus();
    let field = super::components::widgets::field_frame(theme, field);
    let body = col()
        .w((theme::ICON_BUTTON + space::S2) * profile_look::ICONS.len() as f32 - space::S2)
        .gap(space::S3)
        .py(space::S2)
        .child(
            row()
                .w_full()
                .center_y()
                .gap(space::S3)
                .child(profile_look::disc(
                    &preview,
                    false,
                    theme,
                    state.reduced_motion(),
                    theme::ICON_BUTTON * 1.5,
                ))
                .child(
                    text(preview.name.clone())
                        .font(type_::TITLE)
                        .color(theme.text)
                        .single_line()
                        .truncate()
                        .min_w(0.0),
                ),
        )
        .child(field)
        .children(state.profile_error.as_ref().map(|e| {
            text(e.clone())
                .role("alert")
                .font(type_::LABEL)
                .color(theme.danger)
                .wrap()
        }))
        .child(look_pickers(state, theme, &preview))
        .child(
            row()
                .w_full()
                .justify_end()
                .gap(space::S2)
                .child(
                    Button::new("Cancel")
                        .variant(ButtonVariant::GhostMuted)
                        .on_press(AppState::close_profile_editor)
                        .build(&kit),
                )
                .child(
                    Button::new(if creating { "Create" } else { "Save" })
                        .variant(ButtonVariant::Submit)
                        .on_press(AppState::save_profile)
                        .build(&kit)
                        .key("profile-save"),
                ),
        );
    let align = if anchor == "profile-switcher" && !state.sidebar_on_right() {
        Align::Start
    } else {
        Align::End
    };
    Popover::new("profile-editor")
        .trigger(trigger)
        .focus_return(anchor)
        .placement(Side::Top, align)
        .title(if creating {
            "New Profile"
        } else {
            "Edit Profile"
        })
        .open(true)
        .on_close_anywhere(AppState::close_profile_editor)
        .child(body)
        .build(state, theme, overlays)
}

fn look_pickers(state: &AppState, theme: &Theme, profile: &ProfileInfo) -> El {
    let id = profile.id;
    let look = profile_look::look_of(profile);

    let mut colours = row()
        .key(format!("profile-{}-colours", id.raw()))
        .focus_group()
        .directional_focus()
        .role("radiogroup")
        .label(format!("{} colour", profile.name))
        .gap(space::S2)
        .center_y();
    for (index, accent) in AccentColor::ALL.into_iter().enumerate() {
        let chosen = look.accent == accent;
        let mut swatch = el()
            .key(format!(
                "profile-{}-colour-{}",
                id.raw(),
                accent.config_key()
            ))
            .focusable(true)
            .role("radio")
            .label(accent.label())
            .help(accent.label())
            .checked(chosen)
            .focus_selected(chosen)
            .position_in_set(index + 1, AccentColor::ALL.len())
            .size(theme::ICON_BUTTON, theme::ICON_BUTTON)
            .radius(theme::ICON_BUTTON / 2.0)
            .center()
            .focus_ring(theme::FOCUS_WIDTH, 1.0, theme.focus)
            .hover(theme.hover)
            .press(theme.press)
            .on_press(move |state: &mut AppState| {
                state.profile_color = Some(accent.config_key().into());
            })
            .child(
                el().key(format!("selected-{chosen}"))
                    .transition(theme::glyph_morph(state.reduced_motion()))
                    .animated_changes()
                    .size(theme::ICON, theme::ICON)
                    .radius(theme::ICON / 2.0)
                    .fill(theme::accent_color(accent))
                    .a11y_hidden(),
            );
        if chosen {
            swatch = swatch.border(2.0, theme::accent_color(accent));
        }
        colours = colours.child(swatch);
    }
    let mut icons = row()
        .key(format!("profile-{}-icons", id.raw()))
        .focus_group()
        .directional_focus()
        .role("radiogroup")
        .label(format!("{} icon", profile.name))
        .gap(space::S2)
        .center_y();
    for (index, (token, label, glyph)) in profile_look::ICONS.into_iter().enumerate() {
        let chosen = std::ptr::eq(look.icon, glyph);
        let mut choice = el()
            .key(format!("profile-{}-icon-{token}", id.raw()))
            .focusable(true)
            .role("radio")
            .label(label)
            .help(label)
            .checked(chosen)
            .focus_selected(chosen)
            .position_in_set(index + 1, profile_look::ICONS.len())
            .size(theme::ICON_BUTTON, theme::ICON_BUTTON)
            .radius(theme::ICON_BUTTON_RADIUS)
            .center()
            .focus_ring(theme::FOCUS_WIDTH, 1.0, theme.focus)
            .hover(theme.hover)
            .press(theme.press)
            .on_press(move |state: &mut AppState| {
                state.profile_icon = Some(token.into());
            })
            .child(
                icon(glyph, theme::ICON)
                    .key(format!("selected-{chosen}"))
                    .transition(theme::glyph_morph(state.reduced_motion()))
                    .animated_changes()
                    .color(if chosen { theme.text } else { theme.icon })
                    .a11y_hidden(),
            );
        if chosen {
            choice = choice.fill(theme.press);
        }
        icons = icons.child(choice);
    }
    col().w_full().gap(space::S2).child(colours).child(icons)
}
