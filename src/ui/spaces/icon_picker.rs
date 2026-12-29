// SPDX-License-Identifier: GPL-3.0-only

use elaris_ui::{Align, El, Side, Tx, col, el, icon, row, tok::space};

use crate::app::AppState;
use crate::ui::components::menu::Popover;
use crate::ui::icons;
use crate::ui::theme::{self, Theme};

const BUTTON: &str = "space-icon-button";
const COLUMNS: usize = 7;
const CELL: f32 = 44.0;
const GAP: f32 = space::S2;
pub(crate) const INSET: f32 = 20.0;
const COUNT: usize = super::SYMBOLS.len() + 1;

#[cfg(elaris_ui = "macos")]
pub(crate) fn size() -> (f32, f32) {
    let span = |n: usize| (CELL + GAP) * n as f32 - GAP + 2.0 * INSET;
    (span(COLUMNS), span(COUNT.div_ceil(COLUMNS)))
}

pub(crate) fn key(token: Option<&str>) -> String {
    format!("space-icon-{}", token.unwrap_or("none"))
}

fn close(state: &mut AppState) {
    state
        .open_dropdown
        .take_if(|key| *key == AppState::SPACE_ICON_PICKER);
}

fn open(state: &mut AppState, tx: &mut Tx) {
    if state.open_dropdown == Some(AppState::SPACE_ICON_PICKER) {
        close(state);
        return;
    }
    let _generation = state.open_keyed_dropdown(AppState::SPACE_ICON_PICKER);
    #[cfg(elaris_ui = "macos")]
    if crate::platform::macos::space_icons::claim(state.window_id, _generation) {
        return;
    }
    let selected = state
        .spaces_ui
        .editor
        .as_ref()
        .and_then(|editor| editor.icon.as_deref());
    tx.focus_when_shown(key(selected), false);
}

pub(super) fn button(
    state: &AppState,
    theme: &Theme,
    selected: Option<&str>,
    size: f32,
    menus: &mut Vec<El>,
) -> El {
    let showing = state.open_dropdown == Some(AppState::SPACE_ICON_PICKER);
    let mark = super::symbol(selected).unwrap_or(&icons::IMAGES);
    let button = el()
        .key(BUTTON)
        .role("button")
        .label("Choose space icon")
        .help("Choose space icon")
        .expanded(showing)
        .focusable(true)
        .press_on_return()
        .focus_ring(theme::FOCUS_WIDTH, space::S1, theme.focus)
        .size(size, size)
        .radius(size / 2.0)
        .fill(
            theme
                .overlay_panel
                .mix(theme.text, if theme.dark { 0.03 } else { 0.09 }),
        )
        .border(1.0, theme.overlay_border)
        .hover(theme.hover)
        .press(theme.press)
        .center()
        .on_press_tx(open)
        .child(
            icon(mark, size * 0.56)
                .color(theme.text_muted)
                .inert()
                .a11y_hidden(),
        );
    #[cfg(elaris_ui = "macos")]
    if crate::platform::macos::space_icons::installed() {
        return if showing {
            button.child(crate::platform::macos::space_icons::anchor(size))
        } else {
            button
        };
    }
    let picker = Popover::new(AppState::SPACE_ICON_PICKER)
        .label("Space icon")
        .placement(Side::Bottom, Align::Center)
        .trigger(button)
        .focus_return(BUTTON)
        .open(showing)
        .on_close_anywhere(close);
    let picker = if showing {
        let grid = panel(selected, theme, |state: &mut AppState, choice| {
            state.pick_space_icon(choice);
            close(state);
        });
        let padding = INSET - theme::MENU_INSET;
        picker.child(grid.px(padding - theme::MENU_ROW_PADDING).py(padding))
    } else {
        picker
    };
    picker.build(state, theme, menus)
}

pub(crate) fn panel<S: 'static>(
    selected: Option<&str>,
    theme: &Theme,
    choose: impl Fn(&mut S, Option<&'static str>) + Copy + 'static,
) -> El {
    let choices = std::iter::once((None, "No icon", None)).chain(
        super::SYMBOLS
            .iter()
            .map(|&(token, name, glyph)| (Some(token), name, Some(glyph))),
    );
    let mut grid = col()
        .key("space-icons")
        .role("radiogroup")
        .label("Space icon")
        .focus_group()
        .directional_focus()
        .gap(GAP);
    let mut cells = choices.enumerate().map(|(index, (token, label, glyph))| {
        let active = selected == token;
        let ink = if active { theme.text } else { theme.icon };
        let mark = glyph.map_or_else(
            || super::dot(theme::ICON, ink),
            |glyph| icon(glyph, space::S6).color(ink),
        );
        el().key(key(token))
            .role("radio")
            .label(label)
            .help(label)
            .checked(active)
            .focus_selected(active)
            .position_in_set(index + 1, COUNT)
            .focusable(true)
            .press_on_return()
            .size(CELL, CELL)
            .radius(CELL / 2.0)
            .focus_ring(theme::FOCUS_WIDTH, 1.0, theme.focus)
            .fill(if active { theme.press } else { theme.hover })
            .hover(theme.hover)
            .press(theme.press)
            .center()
            .child(mark.inert().a11y_hidden())
            .on_press(move |state| choose(state, token))
    });
    for _ in 0..COUNT.div_ceil(COLUMNS) {
        grid = grid.child(row().gap(GAP).children(cells.by_ref().take(COLUMNS)));
    }
    grid
}
