// SPDX-License-Identifier: GPL-3.0-only

use elaris::ladybird::{ExtensionPermissions, InstalledExtension};
use elaris_ui::tok::{space, type_};
use elaris_ui::{El, col, icon, row, text};
use elaris_ui_kit::{Button, ButtonVariant, IconButton, IconButtonVariant};

use super::{PageContext, hint, identity, note};
use crate::app::AppState;
use crate::ui::components::rule::hairline;
use crate::ui::{
    components::widgets,
    icons,
    theme::{self, Theme},
};

pub(super) fn view(cx: &mut PageContext, list: &[InstalledExtension]) -> El {
    if list.is_empty() {
        return widgets::surface(cx.theme)
            .padding(theme::PAGE_SECTION_GAP)
            .center()
            .gap(space::S3)
            .child(widgets::message(
                &icons::EXTENSION,
                "No extensions installed",
                "Browse Firefox Add-ons or install a trusted file.",
                cx.theme,
            ))
            .child(
                row().center().child(
                    Button::new("Discover extensions")
                        .variant(ButtonVariant::Submit)
                        .on_press(AppState::discover_extensions)
                        .build(&cx.kit)
                        .key("extensions-browse"),
                ),
            );
    }
    col()
        .w_full()
        .gap(theme::PAGE_ROW_GAP)
        .children(list.iter().map(|item| card(cx, item)))
        .child(hint(
            cx.theme,
            "Extensions are off in private windows by default. Open an extension’s details to allow it.",
        ).px(theme::PAGE_ROW_GAP))
}

fn card(cx: &mut PageContext, item: &InstalledExtension) -> El {
    let shown = cx.state.extensions_page.expanded.contains(&item.id);
    let mut controls = row().center_y().gap(space::S2);
    if !item.removal_pending {
        if item.can_review {
            let id = item.id.clone();
            controls = controls.child(
                Button::new("Review")
                    .variant(ButtonVariant::Submit)
                    .on_press(move |state: &mut AppState| state.review_extension(&id))
                    .build(&cx.kit)
                    .key(format!("extension-review-{}", item.id)),
            );
        }
        if item.enabled || cx.state.is_extension_pinned(&item.id) {
            controls = controls.child(pin(cx, item));
        }
        let id = item.id.clone();
        let enabled = item.enabled;
        controls = controls.child(cx.switch(
            &format!("extension-enabled-{id}"),
            &format!("Turn {} on or off", item.name),
            move |_| enabled,
            move |state, next, _| state.set_extension_enabled(&id, next),
        ));
    }
    let id = item.id.clone();
    let label = if shown {
        "Hide details"
    } else {
        "Show details"
    };
    let chevron = if shown {
        &icons::CHEVRON_UP
    } else {
        &icons::CHEVRON_DOWN
    };
    let toggle = move |state: &mut AppState| state.toggle_extension_permissions(&id);
    let disclosure = if cx.compact {
        Button::new("Details")
            .icon(chevron)
            .variant(ButtonVariant::GhostMuted)
            .expanded(shown)
            .on_press(toggle)
            .build(&cx.kit)
    } else {
        IconButton::new(chevron)
            .variant(IconButtonVariant::GhostMuted)
            .label(format!("{label} for {}", item.name))
            .help(label)
            .expanded(shown)
            .on_press(toggle)
            .build(&cx.kit)
    }
    .key(format!("extension-permissions-{}", item.id));
    let version = format!("Version {}", item.version);
    let title = identity(cx, &item.id, &item.name, &version);
    let heading = if cx.compact {
        col()
            .w_full()
            .gap(space::S3)
            .child(row().w_full().child(title))
            .child(
                row()
                    .w_full()
                    .center_y()
                    .justify_between()
                    .flex_wrap()
                    .child(disclosure)
                    .child(controls),
            )
    } else {
        row()
            .w_full()
            .center_y()
            .gap(space::S2)
            .child(title)
            .child(controls.child(disclosure))
    };
    let mut card = widgets::surface(cx.theme)
        .key(format!("extension-{}", item.id))
        .child(
            col()
                .padding(theme::PAGE_ROW_GAP)
                .gap(space::S3)
                .child(heading)
                .children(status(item).map(|message| hint(cx.theme, message))),
        );
    if shown {
        card = card
            .child(widgets::separator(cx.theme))
            .child(details(cx, item));
    }
    card
}

fn pin(cx: &PageContext, item: &InstalledExtension) -> El {
    let horizontal = cx.state.horizontal_tabs();
    let pinned = !item.enabled
        || if horizontal {
            cx.state.is_extension_pinned(&item.id)
        } else {
            cx.state.settings.pinned_extensions.in_address_bar(&item.id)
        };
    let label = if pinned {
        "Unpin"
    } else if horizontal {
        "Pin to toolbar"
    } else {
        "Pin to address bar"
    };
    let id = item.id.clone();
    let name = item.name.clone();
    IconButton::new(if pinned {
        &icons::PIN_FILLED
    } else {
        &icons::PIN
    })
    .variant(if pinned {
        IconButtonVariant::Neutral
    } else {
        IconButtonVariant::GhostMuted
    })
    .label(label)
    .help(label)
    .pressed(pinned)
    .on_press(move |state: &mut AppState| {
        if pinned {
            state.set_extension_pinned(&id, false);
        } else {
            state.set_address_pin(&id, &name, true);
        }
    })
    .build(&cx.kit)
    .key(format!("extension-pin-{}", item.id))
}

fn status(item: &InstalledExtension) -> Option<&str> {
    if item.removal_pending {
        Some("Removal will finish when Elaris restarts.")
    } else if item.can_review {
        item.load_error.as_deref()
    } else if item.update_pending {
        Some("Restart Elaris to finish updating.")
    } else if item.enabled && !item.loaded {
        Some("This extension couldn’t start.")
    } else {
        None
    }
}

fn details(cx: &mut PageContext, item: &InstalledExtension) -> El {
    let theme = cx.theme;
    let groups = match item.permissions.as_deref() {
        None => vec![note("Permissions couldn’t be read.", theme)],
        Some([]) => vec![note("This extension requests no permissions.", theme)],
        Some(groups) => groups
            .iter()
            .map(|group| permission_group(group, theme))
            .collect(),
    };
    let permissions = col()
        .w_full()
        .gap(space::S3)
        .child(
            text("Permissions")
                .font(theme::PAGE_SECTION_TITLE)
                .color(theme.text),
        )
        .children(groups);
    let mut body = col()
        .w_full()
        .padding(theme::PAGE_ROW_GAP)
        .gap(theme::PAGE_ROW_GAP)
        .key(format!("extension-permissions-list-{}", item.id))
        .children((!item.removal_pending).then(|| private_access(cx, item)))
        .children((!item.removal_pending).then(|| hairline(theme.separator)))
        .child(permissions);
    if !item.removal_pending {
        let mut actions = row().w_full().center_y().justify_between();
        if item.has_options && item.enabled && !item.can_review {
            let id = item.id.clone();
            actions = actions.child(
                Button::new("Options")
                    .icon(&icons::SETTINGS)
                    .on_press(move |state: &mut AppState| state.open_extension_options(&id))
                    .build(&cx.kit)
                    .key(format!("extension-options-{}", item.id)),
            );
        }
        let id = item.id.clone();
        let danger = theme.danger;
        body = body.child(hairline(theme.separator)).child(
            actions.child(
                Button::new("Remove")
                    .variant(ButtonVariant::Ghost)
                    .label_with(move |style, _| text("Remove").font(style).color(danger))
                    .on_press(move |state: &mut AppState| state.remove_extension(&id))
                    .build(&cx.kit)
                    .key(format!("extension-remove-{}", item.id)),
            ),
        );
    }
    body
}

fn private_access(cx: &mut PageContext, item: &InstalledExtension) -> El {
    if item.private_browsing_refused {
        return hint(cx.theme, "This extension can’t run in private windows.");
    }
    let id = item.id.clone();
    let allowed = item.private_browsing_allowed;
    let switch = cx.switch(
        &format!("extension-private-{id}"),
        &format!("Allow {} in private windows", item.name),
        move |_| allowed,
        move |state, next, _| state.set_extension_private_browsing_allowed(&id, next),
    );
    widgets::inline_preference(
        cx,
        "Allow in private windows",
        "This extension may see and change what you do in private windows.",
        switch,
    )
}

fn permission_group(group: &ExtensionPermissions, theme: &Theme) -> El {
    col()
        .w_full()
        .gap(space::S2)
        .child(
            text(group.heading.clone())
                .font(type_::TITLE)
                .color(theme.text)
                .wrap(),
        )
        .children(group.lines.iter().map(|line| {
            row()
                .w_full()
                .gap(space::S2)
                .child(
                    icon(&icons::CHECK, theme::ICON)
                        .color(theme.text_muted)
                        .a11y_hidden(),
                )
                .child(col().grow(1.0).min_w(0.0).child(note(line, theme)))
        }))
}
