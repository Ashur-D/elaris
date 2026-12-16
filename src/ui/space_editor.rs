// SPDX-License-Identifier: GPL-3.0-only

//! The popover that creates a space or edits one: its badge and name, colour and icon, and, for
//! an existing space, deleting it. It opens above the dock on Liquid Glass where the system has
//! it, and on a frosted panel elsewhere.

use elaris_ui::tok::{space, type_};
use elaris_ui::{Align, Cx, El, Side, col, el, row, text};
use elaris_ui_kit::{Button, ButtonVariant};

use super::components::frosted::Frosted;
use super::components::{surface, widgets};
use super::sidebar::spaces::{self, DOCK};
use super::theme::{self, Theme};
use super::{look_picker, space_look};
use crate::app::AppState;

const KEY: &str = "space-editor";

pub(super) fn view(state: &AppState, cx: &mut Cx<AppState>, theme: &Theme, overlays: &mut Vec<El>) {
    let Some(editor) = &state.spaces_ui.editor else {
        return;
    };
    let reduced = state.reduced_motion();
    let spaces = state.browser.spaces();
    let existing = editor.target.and_then(|id| spaces.get(id));
    if existing.is_none() {
        // A new space has a page of its own, over the sidebar.
        return;
    }
    let kit = theme.kit(theme.overlay_panel);
    let name = editor.name.text.trim();
    let ordinal = existing
        .and_then(|space| spaces.index_of(space.id))
        .unwrap_or(spaces.len());
    let preview = elaris_session::spaces::Space {
        id: editor.target.unwrap_or_default(),
        name: if name.is_empty() {
            "New Space".into()
        } else {
            name.into()
        },
        color: editor.color.clone(),
        icon: editor.icon.clone(),
        search_engine: None,
    };
    let field = widgets::field_frame(
        theme,
        widgets::search_editor(theme, &editor.name, "space-name", "Space name", |state| {
            &mut state
                .spaces_ui
                .editor
                .as_mut()
                .expect("the field is only built while the editor is open")
                .name
        })
        .on_input_change(|state: &mut AppState, _| {
            if let Some(editor) = state.spaces_ui.editor.as_mut() {
                editor.error = None;
            }
        })
        .on_submit(|state: &mut AppState, tx| state.save_space_editor(tx))
        .autofocus(),
    );
    let hero = row()
        .w_full()
        .center_y()
        .gap(space::S3)
        .child(space_look::badge(
            &preview,
            ordinal,
            true,
            reduced,
            theme::ICON_BUTTON * 1.5,
        ))
        .child(col().grow(1.0).min_w(0.0).child(field));
    let look = space_look::look_of(&preview, ordinal);
    let pickers = look_picker::pickers(
        look_picker::Subject {
            prefix: "space-look",
            label: &preview.name,
            accent: look.accent,
            icon: look.icon,
            room: None,
        },
        theme,
        reduced,
        |state, token| {
            if let Some(editor) = state.spaces_ui.editor.as_mut() {
                editor.color = Some(token.into());
            }
        },
        |state, token| {
            if let Some(editor) = state.spaces_ui.editor.as_mut() {
                editor.icon = Some(token.into());
            }
        },
    );
    let glass = theme::glass(&state.settings) && !cx.system_reduced_transparency();
    let platform_popup = cfg!(elaris_ui = "macos") && glass && elaris_ui::popup_menu_supported();
    let mut picker_overlays = Vec::new();
    let mut body = col()
        .w_full()
        .gap(theme::SPACE_EDITOR_GAP)
        .child(editor_header(theme, &kit, !editor.confirm_delete))
        .child(hero)
        .child(pickers)
        .child(super::space_creator::engine_picker(
            state,
            theme,
            theme::SPACE_EDITOR_WIDTH - 2.0 * theme::SPACE_EDITOR_PADDING,
            platform_popup,
            &mut picker_overlays,
        ));
    if let Some(error) = &editor.error {
        body = body.child(
            text(error.clone())
                .role("alert")
                .font(type_::LABEL)
                .color(theme.danger)
                .wrap(),
        );
    }
    let cancel = Button::new("Cancel")
        .variant(ButtonVariant::Neutral)
        .on_press(AppState::close_space_editor)
        .build(&kit);
    let actions = match existing {
        Some(space) if editor.confirm_delete => {
            let moved = state.browser.space_tab_count(space.id);
            let heir = spaces
                .neighbour(space.id, -1)
                .or_else(|| spaces.neighbour(space.id, 1))
                .and_then(|id| spaces.get(id))
                .map_or("another space", |space| space.name.as_str());
            body = body.child(
                text(match moved {
                    0 => format!("Delete \u{201c}{}\u{201d}?", space.name),
                    1 => format!(
                        "Delete \u{201c}{}\u{201d}? Its tab moves to \u{201c}{heir}\u{201d}.",
                        space.name
                    ),
                    n => format!(
                        "Delete \u{201c}{}\u{201d}? Its {n} tabs move to \u{201c}{heir}\u{201d}.",
                        space.name
                    ),
                })
                .font(type_::BODY)
                .color(theme.text)
                .wrap()
                .w_full(),
            );
            row()
                .w_full()
                .justify_end()
                .gap(space::S2)
                .child(
                    Button::new("Keep")
                        .variant(ButtonVariant::Neutral)
                        .on_press(AppState::cancel_delete_space)
                        .build(&kit),
                )
                .child(
                    Button::new("Delete")
                        .variant(ButtonVariant::Danger)
                        .on_press_tx(AppState::delete_space_confirmed)
                        .build(&kit)
                        .key("space-delete-confirm"),
                )
        }
        Some(space) => {
            let mut actions = row().w_full().center_y().gap(space::S2);
            if spaces.len() > 1 {
                actions = actions.child(
                    Button::new("Delete")
                        .variant(ButtonVariant::Ghost)
                        .on_press(AppState::ask_delete_space)
                        .build(&kit)
                        .key("space-delete"),
                );
            }
            let at = spaces.index_of(space.id).unwrap_or(0);
            actions = actions
                .child(mover(
                    theme,
                    space.id,
                    at > 0,
                    -1,
                    &super::icons::BACK,
                    "Move earlier",
                ))
                .child(mover(
                    theme,
                    space.id,
                    at + 1 < spaces.len(),
                    1,
                    &super::icons::FORWARD,
                    "Move later",
                ));
            actions
                .child(el().grow(1.0))
                .child(cancel)
                .child(save_button(&kit, "Save"))
        }
        None => row()
            .w_full()
            .justify_end()
            .gap(space::S2)
            .child(cancel)
            .child(save_button(&kit, "Create")),
    };
    let anchor = editor
        .target
        .map_or_else(|| DOCK.to_owned(), spaces::tab_key);
    let panel = surface::popover(
        widgets::block_pointer(col()),
        theme::SPACE_EDITOR_RADIUS,
        theme.overlay_panel,
        theme,
    )
    .key(KEY)
    .role("dialog")
    .label("Edit space")
    .w(theme::SPACE_EDITOR_WIDTH)
    .padding(theme::SPACE_EDITOR_PADDING)
    .gap(theme::SPACE_EDITOR_GAP)
    .liquid_glass(glass, theme.overlay_glass, theme::OMNIBOX_BACKDROP_BLUR)
    .transition(theme::overlay_reveal(reduced))
    .token_motion(if reduced {
        elaris_ui::Spring::NONE
    } else {
        theme::OMNIBOX_MOTION
    })
    .on_escape(|state: &mut AppState, _| state.dismiss_space_editor())
    .child(body)
    .child(actions);
    let panel = theme::native_glass_panel(
        cx,
        glass && picker_overlays.is_empty(),
        "space-editor-glass",
        theme::SPACE_EDITOR_RADIUS,
        panel,
    );
    overlays.push(
        el().key("space-editor-dismiss")
            .absolute(0.0, 0.0)
            .w_full()
            .h_full()
            .on_press(AppState::close_space_editor),
    );
    overlays.push(panel.anchored_fit(
        if cx.window_layout(&anchor).is_some() {
            anchor
        } else {
            DOCK.to_owned()
        },
        Side::Top,
        Align::Center,
        theme::SPACE_EDITOR_ANCHOR_GAP,
    ));
    // A child drawn into the same window must cover both its owner and the owner's dismiss area.
    overlays.extend(picker_overlays);
}

/// Keep creation separate from the existing space’s controls. A single row containing
/// New, Delete, two movers, Cancel and Save would overflow the popover.
fn editor_header(theme: &Theme, kit: &elaris_ui_kit::Kit, can_create: bool) -> El {
    let heading = row().w_full().center_y().child(
        text("Edit space")
            .role("heading")
            .font(type_::TITLE)
            .color(theme.text_muted),
    );
    if !can_create {
        return heading;
    }
    heading.child(el().grow(1.0)).child(
        Button::new("New Space…")
            .variant(ButtonVariant::Ghost)
            .on_press_tx(|state: &mut AppState, tx| {
                state.close_space_editor();
                state.open_space_editor(None, tx);
            })
            .build(kit)
            .key("space-new"),
    )
}

fn save_button(kit: &elaris_ui_kit::Kit, label: &'static str) -> El {
    Button::new(label)
        .variant(ButtonVariant::Submit)
        .shortcut("\u{21b5}")
        .show_shortcut()
        .on_press_tx(AppState::save_space_editor)
        .build(kit)
        .key("space-save")
}

/// A button that moves a space one place earlier or later in the dock, dim at either end.
fn mover(
    theme: &Theme,
    id: elaris_session::spaces::SpaceId,
    possible: bool,
    step: isize,
    glyph: &'static elaris_ui::Icon,
    label: &'static str,
) -> El {
    el().key(format!("space-move-{step}"))
        .role("button")
        .label(label)
        .help(label)
        .focusable(true)
        .size(theme::ICON_BUTTON, theme::ICON_BUTTON)
        .radius(theme::ICON_BUTTON_RADIUS)
        .center()
        .focus_ring(theme::FOCUS_WIDTH, 1.0, theme.focus)
        .hover(theme.hover)
        .press(theme.press)
        .on_press_tx(move |state: &mut AppState, tx| state.move_space(id, step, tx))
        .child(elaris_ui::icon(glyph, theme::ICON).color(theme.icon))
        .opacity(if possible {
            1.0
        } else {
            theme.disabled_opacity
        })
}
