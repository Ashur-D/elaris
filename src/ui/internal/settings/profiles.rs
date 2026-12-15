// SPDX-License-Identifier: GPL-3.0-only

//! Profiles: each has its own history, bookmarks, downloads, settings and website data, and a
//! window belongs to one of them for as long as it lives. Shown only in a build that admits more
//! than the default profile, and refused by the profile host in any other.

use elaris_core::profiles::{ProfileInfo, ProfileState};
use elaris_ui::El;
use elaris_ui::text;
use elaris_ui::tok::type_;
use elaris_ui_kit::{Button, ButtonVariant};

use crate::app::AppState;
use crate::ui::components::widgets::{actions, setting_with, text_field};
use crate::ui::internal::PageContext;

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
            actions([name, create]),
        ),
    )];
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
    for profile in cx.state.profile_list() {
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
    if id == elaris_core::context::ProfileId::DEFAULT {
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
        .on_press(move |state: &mut AppState| state.open_profile_window(id))
        .build(&cx.kit);
    let rename = Button::new("Rename")
        .variant(ButtonVariant::GhostMuted)
        .on_press(move |state: &mut AppState| state.rename_profile(id))
        .build(&cx.kit);
    let mut buttons = vec![open, rename];
    if id != elaris_core::context::ProfileId::DEFAULT && !current {
        buttons.push(
            Button::new("Delete")
                .variant(ButtonVariant::GhostMuted)
                .on_press(move |state: &mut AppState| state.delete_profile(id))
                .build(&cx.kit),
        );
    }
    setting_with(
        cx,
        &profile.name,
        description(cx, &notes.join(" · ")),
        actions(buttons),
    )
    .key(format!("profile-{}", id.raw()))
}
