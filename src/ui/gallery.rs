// SPDX-License-Identifier: GPL-3.0-only

//! Component gallery: the real browser controls on one sheet, without browser chrome or the web engine.
//!
//! Built into debug builds and tests only. Open it with `./elaris run --ui --gallery` (add `./elaris hot` for live
//! edits), then hover, press and Tab through the controls to see their states. `./elaris shots` captures it in light
//! and dark at three sizes, plus hover and keyboard-focus states, for comparison.
//!
//! Add a component by writing a function that returns a [`section`] and listing it in [`view`]. Take every colour,
//! size and font from `theme` and the kit, as the browser's own pages do.
use crate::app::AppState;
use crate::ui::{
    components::{controls, widgets},
    icons, theme,
};
use elaris_ui::{Cx, El, ScrollSpec, col, icon, row, text};
use elaris_ui_kit::{Button, ButtonVariant, Switch};

pub(crate) const SEARCH: &str = "gallery-search";
/// Keys of controls a capture can hover or focus to show those states.
pub(crate) const PRIMARY_BUTTON: &str = "gallery-save";
pub(crate) const SECONDARY_BUTTON: &str = "gallery-cancel";

/// Whether this process was asked to show the gallery instead of the browser.
#[cfg(debug_assertions)]
pub(crate) fn requested() -> bool {
    static REQUESTED: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *REQUESTED.get_or_init(|| std::env::var_os("ELARIS_GALLERY").is_some_and(|value| value != "0"))
}

pub(crate) fn view(state: &AppState, cx: &mut Cx<AppState>) -> El {
    let t = &theme::for_settings(&state.settings, cx.system_dark());
    // Narrow windows stack each row's control under its label, as the settings pages do.
    let compact = cx.window_size().0 < theme::PAGE_CONTENT_WIDTH;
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
        .child(search(state, t))
        .child(buttons(t, compact))
        .child(switches(t, compact))
        .child(selection(t))
        .child(long_content(t))
        .child(feedback(t))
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
        .child(
            col()
                .key("gallery-scroll")
                .w_full()
                .max_w(theme::PAGE_CONTENT_WIDTH)
                .h_full()
                .min_h(0.0)
                .scroll(ScrollSpec {
                    stick_bottom: false,
                })
                .child(sheet),
        )
}

/// A page section holding labelled rows, so every state of one control sits together.
fn section(key: &str, title: &str, t: &theme::Theme, rows: impl IntoIterator<Item = El>) -> El {
    widgets::section(key, title, t, widgets::rows(t, rows))
}

/// A row with a caption on the left and the control in a given state on the right, stacked when `compact`.
fn state_row(t: &theme::Theme, compact: bool, caption: &str, control: El) -> El {
    let layout = if compact {
        col().gap(theme::PAGE_ROW_GAP)
    } else {
        row().center_y().justify_between()
    };
    layout
        .w_full()
        .child(text(caption).color(t.text_muted))
        .child(control)
}

fn search(state: &AppState, t: &theme::Theme) -> El {
    let field = widgets::search_editor(t, &state.settings_search, SEARCH, "Find a setting", |s| {
        &mut s.settings_search
    });
    widgets::search_field(
        t,
        field,
        SEARCH,
        "gallery-clear",
        !state.settings_search.text.is_empty(),
        |s, _| s.settings_search.clear(),
    )
}

fn buttons(t: &theme::Theme, compact: bool) -> El {
    let kit = t.kit(t.settings_surface);
    let variants = [
        ("Neutral", ButtonVariant::Neutral),
        ("Submit", ButtonVariant::Submit),
        ("Danger", ButtonVariant::Danger),
        ("Warning", ButtonVariant::Warning),
        ("Outline", ButtonVariant::Outline),
        ("Ghost", ButtonVariant::Ghost),
    ];
    let mut rows = vec![state_row(
        t,
        compact,
        "Common actions",
        widgets::actions([
            Button::new("Save")
                .variant(ButtonVariant::Submit)
                .build(&kit)
                .key(PRIMARY_BUTTON),
            Button::new("Cancel").build(&kit).key(SECONDARY_BUTTON),
            Button::new("Remove")
                .variant(ButtonVariant::Danger)
                .build(&kit),
            Button::new("Restore").disabled(true).build(&kit),
        ]),
    )];
    rows.extend(variants.map(|(name, variant)| {
        state_row(
            t,
            compact,
            name,
            widgets::actions([
                Button::new("Enabled").variant(variant).build(&kit),
                Button::new("Disabled")
                    .variant(variant)
                    .disabled(true)
                    .build(&kit),
            ]),
        )
    }));
    rows.push(state_row(
        t,
        compact,
        "Icon button",
        controls::icon_button(
            "gallery-star",
            "Bookmark",
            &icons::STAR,
            theme::ICON_BUTTON,
            t,
        )
        .focusable(true)
        .on_press(|_: &mut AppState| {}),
    ));
    section("gallery-controls", "Buttons", t, rows)
}

fn switches(t: &theme::Theme, compact: bool) -> El {
    let kit = widgets::switch_kit(&t.kit(t.settings_surface));
    let rows = [("Off", false), ("On", true)].map(|(caption, on)| {
        state_row(
            t,
            compact,
            caption,
            Switch::new(on).standard().label(caption).build(&kit),
        )
    });
    section("gallery-switches", "Switches", t, rows)
}

fn selection(t: &theme::Theme) -> El {
    let rows = [("History", &icons::HISTORY), ("Bookmarks", &icons::STAR)]
        .into_iter()
        .enumerate()
        .map(|(i, (label, glyph))| {
            // The first row is selected; hover the other to see its highlight.
            controls::result_row(t, i == 0, theme::ROW_RADIUS)
                .h(theme::ROW_HEIGHT)
                .px(theme::ROW_PADDING)
                .gap(theme::ROW_GAP)
                .child(icon(glyph, theme::ICON).color(t.icon))
                .child(text(label).color(t.text))
        });
    widgets::section(
        "gallery-results",
        "Selection",
        t,
        col().w_full().children(rows),
    )
}

/// Text that does not fit: a name too long for its row, and an address with no break opportunity.
fn long_content(t: &theme::Theme) -> El {
    let rows = [
        "A very long page title that keeps going well past the end of the row it was given",
        "https://example.com/an/address/with/no/spaces/at/all/that/cannot/wrap/anywhere/useful/at/this/width",
    ]
    .map(|label| {
        controls::result_row(t, false, theme::ROW_RADIUS)
            .h(theme::ROW_HEIGHT)
            .px(theme::ROW_PADDING)
            .gap(theme::ROW_GAP)
            .child(icon(&icons::HISTORY, theme::ICON).color(t.icon))
            .child(text(label).color(t.text).truncate().w_full())
    });
    widgets::section(
        "gallery-long",
        "Long content",
        t,
        col().w_full().children(rows),
    )
}

/// Controls that animate on use. Honours the reduced-motion setting like the rest of the browser.
fn feedback(t: &theme::Theme) -> El {
    let kit = t.kit(t.settings_surface);
    section(
        "gallery-feedback",
        "Feedback",
        t,
        [state_row(
            t,
            false,
            "Toast",
            Button::new("Show toast")
                .build(&kit)
                .on_press_tx(|state: &mut AppState, tx| {
                    state.toasts.show(tx, "Saved to your downloads");
                }),
        )],
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clearing_search_restores_keyboard_focus() {
        for dark in [false, true] {
            let mut state = AppState::new(None);
            state.settings_search.insert("tabs");
            let mut runtime =
                elaris_ui::Runtime::new(state, view, (480., 720.), elaris_ui::Env::new(dark, 1.));
            runtime.set_system_reduced_motion(true);
            // The scrolling sheet settles over a few frames before its controls sit where they will stay.
            for _ in 0..3 {
                runtime.frame(0.016);
            }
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

    /// Every key a capture relies on must exist, or its hover and focus shots would silently show nothing.
    #[test]
    fn capture_targets_exist_at_every_size() {
        for size in [(1280., 860.), (640., 860.), (480., 720.)] {
            let mut runtime = elaris_ui::Runtime::new(
                AppState::new(None),
                view,
                size,
                elaris_ui::Env::new(false, 1.),
            );
            runtime.set_system_reduced_motion(true);
            for _ in 0..3 {
                runtime.frame(0.016);
            }
            for key in [SEARCH, PRIMARY_BUTTON, SECONDARY_BUTTON, "gallery-star"] {
                assert!(
                    runtime.presented(key).is_some(),
                    "{key} missing at {size:?}"
                );
            }
        }
    }
}
