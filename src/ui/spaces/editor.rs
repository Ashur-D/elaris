// SPDX-License-Identifier: GPL-3.0-only

use elaris_session::spaces::Space;
use elaris_ui::tok::{space, type_};
use elaris_ui::{Align, El, ScrollSpec, TextStyle, col, el, row, text};
use elaris_ui_kit::{Button, ButtonVariant, Kit};

use super::fields;
use crate::app::AppState;
use crate::ui::components::widgets;
use crate::ui::theme::{self, Theme};

const PANEL_WIDTH: f32 = 304.0;
const FIELD_WIDTH: f32 = PANEL_WIDTH - 2.0 * theme::DIALOG_ACTION_INSET;

pub(super) fn field_height(state: &AppState) -> f32 {
    if !state.making_space() && crate::ui::window::size(state)[1] < 408.0 {
        theme::ACTION_HEIGHT
    } else {
        theme::FIELD_HEIGHT + space::S1
    }
}

pub(in crate::ui) fn view(state: &AppState, theme: &Theme) -> Option<El> {
    let editor = state.spaces_ui.editor.as_ref()?;
    let spaces = state.browser.spaces();
    let creating = state.making_space();
    let mut menus = Vec::new();
    let title = if editor.confirm_delete {
        "Delete Space?"
    } else if creating {
        "New Space"
    } else {
        "Edit Space"
    };
    let kit = theme.dialog_kit();
    let well = theme.dialog_well();
    let height = field_height(state);
    let compact = height == theme::ACTION_HEIGHT && !editor.confirm_delete;
    let action_height = height.min(theme::FIELD_HEIGHT);
    let empty = editor.name.text.is_empty();
    let name = fields::name(theme, editor)
        .placeholder("Space Name...", theme.text_muted.alpha(0.65))
        .font(TextStyle::new(15.0, 400.0))
        .align(if empty { Align::Start } else { Align::Center })
        .align_y(Align::Center)
        .caret(theme.accent, theme.selection)
        .h(height)
        .pl(if empty { 84.0 } else { space::S3 })
        .pr(space::S3)
        .radius(height / 2.0)
        .fill(well)
        .on_input_change(|state: &mut AppState, _| {
            if let Some(editor) = state.spaces_ui.editor.as_mut() {
                editor.error = None;
            }
        });
    let mut name_row = row().key("space-name-row").w_full().child(name);
    if creating && let Some(id) = spaces.next_id() {
        name_row = name_row.matched(crate::ui::sidebar::spaces::creation_match(id));
    }
    let mut body = col()
        .key("space-sections")
        .w_full()
        .shrink()
        .min_h(0.0)
        .scroll(ScrollSpec::default())
        .gap(if compact { space::S2 } else { space::S3 })
        .pt(if compact { 0.0 } else { space::S2 })
        .child(
            text(title)
                .role("heading")
                .font(theme::DIALOG_TITLE)
                .align(Align::Center)
                .color(theme.text)
                .w_full(),
        );
    if !editor.confirm_delete {
        body = body
            .child(name_row)
            .child(symbol_picker(editor.icon.as_deref(), theme));
    }
    if let Some(id) = editor.target {
        body = body.child(edit_options(
            state,
            theme,
            spaces.get(id)?,
            &kit,
            &mut menus,
        ));
    } else {
        body = body.child(pickers(state, theme, &mut menus));
    }
    body = body.children(editor.error.as_ref().map(|error| {
        text(error.clone())
            .role("alert")
            .wrap()
            .w_full()
            .px(14.0)
            .mt(space::S2)
            .color(theme.danger)
    }));
    let action = |button: Button, key| {
        button
            .build(&kit)
            .key(key)
            .h(action_height)
            .radius(action_height / 2.0)
    };
    let (cancel, submit, key) = if editor.confirm_delete {
        (
            Button::new("Keep").on_press(AppState::cancel_delete_space),
            Button::new("Delete")
                .variant(ButtonVariant::Danger)
                .on_press_tx(AppState::delete_space_confirmed),
            "space-delete-confirm",
        )
    } else {
        (
            Button::new("Discard").on_press(AppState::close_space_editor),
            Button::new(if creating { "Create" } else { "Save" })
                .variant(ButtonVariant::Submit)
                .on_press_tx(AppState::save_space_editor),
            "space-save",
        )
    };
    let actions =
        widgets::dialog_actions(&kit, [action(cancel, "space-cancel"), action(submit, key)]);
    let panel = widgets::block_pointer(col())
        .key(if creating {
            "space-creator"
        } else {
            "space-editor"
        })
        .w_full()
        .max_w(PANEL_WIDTH)
        .shrink()
        .min_h(0.0)
        .pt(theme::DIALOG_ACTION_INSET)
        .radius(theme::DIALOG_ACTION_INSET + action_height / 2.0)
        .continuous_corners()
        .fill(theme.overlay_panel)
        .border(1.0, theme.overlay_border)
        .transition(theme::overlay_reveal(state.reduced_motion()))
        .child(body.px(theme::DIALOG_ACTION_INSET))
        .child(actions);
    Some(
        col()
            .key("space-editor-layer")
            .role("dialog")
            .label(title)
            .modal(false, AppState::dismiss_space_editor)
            .absolute(0.0, 0.0)
            .w_full()
            .h_full()
            .padding(space::S3)
            .center()
            .child(
                el().key("space-editor-dismiss")
                    .absolute(0.0, 0.0)
                    .w_full()
                    .h_full()
                    .fill(kit.c.scrim)
                    .a11y_hidden()
                    .on_press(AppState::close_space_editor),
            )
            .child(kit.elevate(panel, &kit.elevation.overlay))
            .children(menus),
    )
}

fn symbol_picker(current: Option<&str>, theme: &Theme) -> El {
    let selected = super::symbol(current);
    let mut choices = row()
        .key("space-icons")
        .w_full()
        .center()
        .gap(space::S1 / 2.0)
        .role("radiogroup")
        .label("Space icon")
        .focus_group()
        .directional_focus();
    let symbols = super::SYMBOLS
        .iter()
        .map(|&(token, label, glyph)| (Some(token), label, Some(glyph)));
    for (index, (token, label, glyph)) in std::iter::once((None, "No icon", None))
        .chain(symbols)
        .enumerate()
    {
        let chosen = match (selected, glyph) {
            (Some(a), Some(b)) => std::ptr::eq(a, b),
            (None, None) => true,
            _ => false,
        };
        let color = if chosen { theme.text } else { theme.icon };
        let mark = glyph.map_or_else(
            || super::dot(theme::ICON, color),
            |glyph| elaris_ui::icon(glyph, theme::ICON).color(color),
        );
        choices = choices.child(
            el().key(format!("space-icon-{}", token.unwrap_or("none")))
                .role("radio")
                .label(label)
                .help(label)
                .checked(chosen)
                .focus_selected(chosen)
                .position_in_set(index + 1, super::SYMBOLS.len() + 1)
                .focusable(true)
                .size(theme::ICON_BUTTON, theme::ICON_BUTTON)
                .radius(theme::ICON_BUTTON / 2.0)
                .focus_ring(theme::FOCUS_WIDTH, 1.0, theme.focus)
                .fill(if chosen {
                    theme.press
                } else {
                    elaris_ui::Color::TRANSPARENT
                })
                .hover(theme.hover)
                .press(theme.press)
                .center()
                .child(mark.inert().a11y_hidden())
                .on_press(move |state: &mut AppState| {
                    if let Some(editor) = state.spaces_ui.editor.as_mut() {
                        editor.icon = token.map(str::to_owned);
                    }
                }),
        );
    }
    choices
}

/// The profile and search engine fields, the same whether the space is being made or edited.
fn pickers(state: &AppState, theme: &Theme, menus: &mut Vec<El>) -> El {
    let native = crate::ui::components::menu::native_menus();
    col()
        .w_full()
        .gap(space::S2)
        .child(fields::profile_picker(
            state,
            theme,
            FIELD_WIDTH,
            native,
            menus,
        ))
        .child(fields::engine_picker(
            state,
            theme,
            FIELD_WIDTH,
            native,
            menus,
        ))
}

fn edit_options(
    state: &AppState,
    theme: &Theme,
    space: &Space,
    kit: &Kit,
    menus: &mut Vec<El>,
) -> El {
    let spaces = state.browser.spaces();
    if state
        .spaces_ui
        .editor
        .as_ref()
        .is_some_and(|editor| editor.confirm_delete)
    {
        let moved = state.browser.space_tab_count(space.id);
        let heir = spaces
            .neighbour(space.id, -1)
            .or_else(|| spaces.neighbour(space.id, 1))
            .and_then(|id| spaces.get(id))
            .map_or("another space", |space| space.name.as_str());
        return col().w_full().px(14.0).child(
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
    }
    let mut options = pickers(state, theme, menus);
    let mut manage = row().w_full().gap(space::S2);
    if state.can_add_space() {
        manage = manage.child(
            Button::new("New Space…")
                .on_press_tx(|state: &mut AppState, tx| state.open_space_editor(None, tx))
                .build(kit)
                .key("space-new")
                .w(0.0)
                .grow(1.0),
        );
    }
    if spaces.len() > 1 {
        let id = space.id;
        let mover = |label, step| {
            Button::new(label)
                .disabled(spaces.neighbour(id, step).is_none())
                .on_press_tx(move |state: &mut AppState, tx| state.move_space(id, step, tx))
                .build(kit)
                .key(format!("space-move-{step}"))
                .w(0.0)
                .grow(1.0)
        };
        options = options.child(
            row()
                .w_full()
                .gap(space::S2)
                .child(mover("Move earlier", -1))
                .child(mover("Move later", 1)),
        );
        manage = manage.child(
            Button::new("Delete")
                .variant(ButtonVariant::Danger)
                .on_press(AppState::ask_delete_space)
                .build(kit)
                .key("space-delete")
                .w(0.0)
                .grow(1.0),
        );
    }
    options.child(manage)
}
