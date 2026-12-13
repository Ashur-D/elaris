// SPDX-License-Identifier: GPL-3.0-only

//! Test-only component sheet. Render the real controls without browser chrome.
use crate::app::AppState;
use crate::ui::{
    components::{controls, widgets},
    icons, theme,
};
use elaris_ui::{Cx, El, col, icon, row, text};
use elaris_ui_kit::{Button, ButtonVariant, Switch};

pub(super) const SEARCH: &str = "gallery-search";

pub(super) fn view(state: &AppState, cx: &mut Cx<AppState>) -> El {
    let t = &theme::for_settings(&state.settings, cx.system_dark());
    let kit = t.kit(t.settings_surface);
    let field = widgets::search_editor(t, &state.settings_search, SEARCH, "Find a setting", |s| {
        &mut s.settings_search
    });
    let search = widgets::search_field(
        t,
        field,
        SEARCH,
        "gallery-clear",
        !state.settings_search.text.is_empty(),
        |s, _| s.settings_search.clear(),
    );
    let actions = widgets::actions([
        Button::new("Save")
            .variant(ButtonVariant::Submit)
            .build(&kit),
        Button::new("Cancel").build(&kit),
        Button::new("Remove")
            .variant(ButtonVariant::Danger)
            .build(&kit),
        Button::new("Restore").disabled(true).build(&kit),
        controls::icon_button(
            "gallery-star",
            "Bookmark",
            &icons::STAR,
            theme::ICON_BUTTON,
            t,
        )
        .focusable(true)
        .on_press(|_: &mut AppState| {}),
    ]);
    let switches = widgets::actions([false, true].map(|on| {
        Switch::new(on)
            .standard()
            .label(if on { "Enabled" } else { "Off" })
            .build(&widgets::switch_kit(&kit))
    }));
    let results = col().w_full().children(
        [("History", &icons::HISTORY), ("Bookmarks", &icons::STAR)]
            .into_iter()
            .enumerate()
            .map(|(i, (label, glyph))| {
                controls::result_row(t, i == 0, theme::ROW_RADIUS)
                    .h(theme::ROW_HEIGHT)
                    .px(theme::ROW_PADDING)
                    .gap(theme::ROW_GAP)
                    .child(icon(glyph, theme::ICON).color(t.icon))
                    .child(text(label).color(t.text))
            }),
    );
    let compact = cx.window_size().0 < theme::PAGE_CONTENT_WIDTH;
    let controls = if compact {
        col().gap(theme::PAGE_ROW_GAP)
    } else {
        row().center_y().justify_between()
    };
    let sheet = col()
        .w_full()
        .max_w(theme::PAGE_CONTENT_WIDTH)
        .padding(theme::PAGE_SECTION_GAP)
        .gap(theme::PAGE_SECTION_GAP)
        .child(
            text("Browser controls")
                .font(theme::PAGE_TITLE)
                .color(t.text)
                .role("heading"),
        )
        .child(search)
        .child(widgets::section(
            "gallery-controls",
            "Actions and switches",
            t,
            widgets::rows(t, [controls.w_full().child(actions).child(switches)]),
        ))
        .child(widgets::section("gallery-results", "Selection", t, results))
        .child(widgets::message(
            &icons::DOWNLOAD,
            "No downloads yet",
            "Files you download appear here.",
            t,
        ));
    row()
        .w_full()
        .h_full()
        .justify_center()
        .fill(t.internal_page)
        .child(sheet)
}

#[test]
fn clearing_search_restores_keyboard_focus() {
    for dark in [false, true] {
        let mut state = AppState::new(None);
        state.settings_search.insert("tabs");
        let mut runtime =
            elaris_ui::Runtime::new(state, view, (480., 720.), elaris_ui::Env::new(dark, 1.));
        runtime.set_system_reduced_motion(true);
        runtime.frame(0.);
        let [x, y, w, h] = runtime
            .elements()
            .into_iter()
            .find(|e| e.key.as_deref() == Some("gallery-clear"))
            .unwrap()
            .rect;
        let (x, y) = (x + w / 2., y + h / 2.);
        runtime.pointer_move(x, y);
        runtime.pointer_down(x, y);
        runtime.pointer_up(x, y);
        runtime.frame(0.016);
        assert!(runtime.state.settings_search.text.is_empty());
        assert!(
            runtime
                .elements()
                .iter()
                .any(|e| e.key.as_deref() == Some(SEARCH) && e.focused)
        );
    }
}
