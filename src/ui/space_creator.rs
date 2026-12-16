// SPDX-License-Identifier: GPL-3.0-only

//! The page that makes a space: it covers the sidebar, tinted the colour being chosen, with the
//! space's name and icon, the profile it lives in, its theme and the search engine it uses.
//! Pulling past the last space opens it, and so does "New Space" in the dock's menu.

use elaris_core::address::SearchEngine;
use elaris_ui::tok::{space, type_};
use elaris_ui::{Align, El, Transition, col, el, icon, row, text};
use elaris_ui_kit::ButtonVariant;

use super::components::menu::Dropdown;
use super::components::{controls, widgets};
use super::icons;
use super::theme::{self, Theme};
use super::{look_picker, space_look};
use crate::app::AppState;
use elaris_session::spaces::Space;

const KEY: &str = "space-creator";

/// The page over the sidebar, while a space is being made.
pub(super) fn view(state: &AppState, theme: &Theme, overlays: &mut Vec<El>) -> Option<El> {
    let editor = state
        .spaces_ui
        .editor
        .as_ref()
        .filter(|_| state.making_space())?;
    let reduced = state.reduced_motion();
    let spaces = state.browser.spaces();
    let name = editor.name.text.trim();
    let preview = Space {
        id: spaces.next_id()?,
        name: if name.is_empty() {
            "New Space".into()
        } else {
            name.into()
        },
        color: editor.color.clone(),
        icon: editor.icon.clone(),
        search_engine: None,
    };
    let look = space_look::look_of(&preview, spaces.len());
    let accent = theme::accent_color(look.accent);
    let ready = !name.is_empty();
    // What a row inside a card has: the sidebar less the page's and the card's padding.
    let room = state.sidebar.width
        - 2.0 * (theme::SPACE_CREATOR_PADDING + theme::SPACE_CREATOR_ROW_PADDING);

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
        .on_submit(|state: &mut AppState, tx| state.save_space_editor(tx))
        .autofocus(),
    );
    let badge = el()
        .key("space-creator-look")
        .role("button")
        .label("Choose an icon and colour")
        .help("Choose an icon and colour")
        .focusable(true)
        .size(theme::SPACE_CREATOR_BADGE, theme::SPACE_CREATOR_BADGE)
        .radius(theme::SPACE_CREATOR_ROW_RADIUS)
        .fill(accent.alpha(theme::SPACE_TINT_TOP))
        .border(1.0, accent.alpha(theme::SPACE_DIM_OPACITY))
        .center()
        .focus_ring(theme::FOCUS_WIDTH, 1.0, theme.focus)
        .hover(theme.hover)
        .press(theme.press)
        .on_press(AppState::toggle_space_look)
        .child(icon(look.icon.unwrap_or(&icons::PLUS), theme::ICON).color(theme.text));
    let name_row = row()
        .w_full()
        .center_y()
        .gap(space::S2)
        .child(badge)
        .child(col().grow(1.0).min_w(0.0).child(field));

    let profile = state
        .window_profile_info()
        .map_or("Default", |profile| profile.name.as_str());
    let profile_row = card(theme).child(
        row()
            .w_full()
            .center_y()
            .gap(space::S2)
            .child(icon(&icons::PERSON, theme::ICON).color(theme.text_muted))
            .child(title("Profile", theme))
            .child(el().grow(1.0))
            .child(chip(profile, theme))
            .child(info(
                "Spaces in a window share its profile's cookies and sign-ins. \
                     Make another profile to keep sites apart.",
                theme,
            )),
    );

    let theme_row = {
        let open = editor.look_open;
        let header = row()
            .key("space-creator-theme")
            .role("button")
            .label("Theme")
            .focusable(true)
            .w_full()
            .h(theme::SPACE_CREATOR_ROW_HEIGHT)
            .center_y()
            .gap(space::S2)
            .focus_ring(theme::FOCUS_WIDTH, 1.0, theme.focus)
            .on_press(AppState::toggle_space_look)
            .child(icon(&icons::PALETTE, theme::ICON).color(theme::accent_color(look.accent)))
            .child(title("Theme", theme))
            .child(el().grow(1.0))
            .child(
                icon(
                    if open {
                        &icons::CHEVRON_UP
                    } else {
                        &icons::CHEVRON_DOWN
                    },
                    theme::ICON,
                )
                .color(theme.text_muted),
            );
        let mut card = card(theme).child(header);
        if open {
            card = card.child(look_picker::pickers(
                look_picker::Subject {
                    prefix: "space-look",
                    label: &preview.name,
                    accent: look.accent,
                    icon: look.icon,
                    room: Some(room),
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
            ));
        }
        card
    };

    let engine_row = card(theme)
        .child(
            row()
                .w_full()
                .center_y()
                .gap(space::S2)
                .child(icon(&icons::SEARCH, theme::ICON).color(theme.text_muted))
                .child(title("Search engine", theme))
                .child(el().grow(1.0))
                .child(info(
                    "Searches typed in the address bar while this space is open use this engine.",
                    theme,
                )),
        )
        .child(engine_picker(state, theme, room, false, overlays));

    let create = controls::editor_submit("Create Space")
        .on_press_tx(AppState::save_space_editor)
        .build(&theme.kit(theme.window))
        .key("space-save")
        .w_full()
        .opacity(if ready { 1.0 } else { theme.disabled_opacity });
    let cancel = controls::editor_cancel()
        .variant(ButtonVariant::Ghost)
        .on_press(AppState::close_space_editor)
        .build(&theme.kit(theme.window))
        .key("space-cancel")
        .w_full();

    let page = col()
        .key(KEY)
        .role("dialog")
        .label("Create a Space")
        .absolute(0.0, 0.0)
        .w_full()
        .h_full()
        .px(theme::SPACE_CREATOR_PADDING - space::S1)
        .pt(theme::HEADER_HEIGHT + theme::SPACE_CREATOR_PADDING)
        // The sidebar's bottom row stays below it, with the dock still in reach.
        .pb(theme::ICON_BUTTON + 2.0 * theme::SIDEBAR_FOOT_PADDING + theme::SPACE_CREATOR_GAP)
        .gap(theme::SPACE_CREATOR_GAP)
        .on_escape(|state: &mut AppState, _| state.dismiss_space_editor())
        .transition(if reduced {
            Transition::opacity()
        } else {
            Transition::asymmetric(
                Transition::offset(theme::SPACE_CREATOR_ARRIVAL, 0.0)
                    .combined(Transition::opacity()),
                Transition::opacity(),
            )
        });
    // On a short window the sections scroll, with the buttons kept in reach below them.
    let sections = col()
        .key("space-creator-sections")
        .px(space::S1)
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .gap(theme::SPACE_CREATOR_GAP)
        .scroll(elaris_ui::ScrollSpec {
            stick_bottom: false,
        })
        .child(cards(theme, preview.id, &look))
        .child(
            text("Create a Space")
                .role("heading")
                .font(theme::SPACE_CREATOR_TITLE)
                .color(theme.text)
                .align(Align::Center)
                .w_full(),
        )
        .child(name_row)
        .child(theme_row)
        .child(engine_row)
        .child(profile_row);
    let actions = col()
        .w_full()
        .px(space::S1)
        .gap(space::S1)
        .child(create)
        .child(cancel);
    Some(page.child(sections).child(actions))
}

/// Three cards fanned out, as the page's emblem.
fn cards(theme: &Theme, id: elaris_session::spaces::SpaceId, look: &space_look::Look) -> El {
    let accent = theme::accent_color(look.accent);
    let card = |at: usize, glyph: &'static elaris_ui::Icon| {
        let lift = if at == 1 {
            -theme::SPACE_CREATOR_LIFT
        } else {
            0.0
        };
        let turn = (at as f32 - 1.0) * theme::SPACE_CREATOR_FAN;
        el().key(format!("space-creator-card-{at}"))
            .absolute(
                at as f32 * theme::SPACE_CREATOR_CARD_STEP,
                theme::SPACE_CREATOR_LIFT + lift,
            )
            .size(theme::SPACE_CREATOR_CARD_W, theme::SPACE_CREATOR_CARD_H)
            .radius(theme::SPACE_CREATOR_CARD_RADIUS)
            .fill(if at == 1 {
                theme.text.mix(accent, theme::SPACE_TINT_TOP)
            } else {
                theme.text
            })
            .shadow(
                theme::SPACE_EDGE_SHADOW_Y,
                theme::SPACE_EDGE_SHADOW_BLUR,
                theme.overlay_shadow,
            )
            .rotate(turn)
            .center()
            .child(icon(glyph, theme::SPACE_CREATOR_CARD_GLYPH).color(theme.window))
    };
    let width = 2.0 * theme::SPACE_CREATOR_CARD_STEP + theme::SPACE_CREATOR_CARD_W;
    let height = theme::SPACE_CREATOR_CARD_H + theme::SPACE_CREATOR_LIFT * 2.0;
    row().w_full().justify_center().child(
        el().w(width)
            .h(height)
            .inert()
            .a11y_hidden()
            .child(card(0, &icons::FOLDER))
            .child(card(2, &icons::STAR))
            .child(
                card(1, look.icon.unwrap_or(&icons::PERSON))
                    .matched(super::sidebar::spaces::creation_match(id)),
            ),
    )
}

/// The dropdown of providers, led by "Default" for following the browser's own choice.
pub(super) fn engine_picker(
    state: &AppState,
    theme: &Theme,
    width: f32,
    platform_popup: bool,
    overlays: &mut Vec<El>,
) -> El {
    let settings = &state.settings;
    let custom = &settings.custom_search_engines;
    let current = state
        .spaces_ui
        .editor
        .as_ref()
        .and_then(|editor| editor.engine.clone());
    let mut options = vec![(
        None,
        format!(
            "Default ({})",
            settings.search_engine_label(settings.search_engine)
        ),
    )];
    options.extend(SearchEngine::all(custom).map(|engine| {
        (
            Some(engine.config_key(custom).to_owned()),
            settings.search_engine_label(engine).to_owned(),
        )
    }));
    let picker = Dropdown::new(AppState::SPACE_SEARCH_ENGINE_PICKER, "Search engine")
        .width(width)
        .options(options)
        .current(current)
        .on_choose(AppState::pick_space_engine);
    if platform_popup {
        picker.build_platform_popup(state, theme)
    } else {
        picker.build(state, theme, overlays)
    }
}

/// A rounded well that groups one setting's controls.
fn card(theme: &Theme) -> El {
    col()
        .w_full()
        .px(theme::SPACE_CREATOR_ROW_PADDING)
        .py(theme::SPACE_CREATOR_ROW_PADDING / 2.0)
        .gap(space::S2)
        .radius(theme::SPACE_CREATOR_ROW_RADIUS)
        .fill(theme.hover)
}

fn title(label: &'static str, theme: &Theme) -> El {
    text(label).font(type_::TITLE).color(theme.text)
}

/// The profile's name in a pill, as a read-only value.
fn chip(label: &str, theme: &Theme) -> El {
    row()
        .px(space::S2)
        .h(theme::SPACE_CREATOR_CHIP_HEIGHT)
        .center_y()
        .gap(space::S1)
        .radius(theme::SPACE_CREATOR_CHIP_HEIGHT / 2.0)
        .fill(theme.press)
        .shrink()
        .min_w(0.0)
        .child(
            text(label.to_owned())
                .font(type_::LABEL)
                .color(theme.text)
                .truncate(),
        )
}

/// A small "i" whose help explains the setting beside it.
fn info(help: &'static str, theme: &Theme) -> El {
    el().role("img")
        .label(help)
        .help(help)
        .child(icon(&icons::INFO, theme::ICON).color(theme.text_muted))
}

#[cfg(test)]
mod tests {
    use super::*;
    use elaris_ui::{Cx, Env, PopupEntry, Runtime};

    fn platform_picker(state: &AppState, _: &mut Cx<AppState>) -> El {
        if state.spaces_ui.editor.is_none() {
            return el();
        }
        engine_picker(
            state,
            &theme::for_settings(&state.settings, false),
            250.0,
            true,
            &mut Vec::new(),
        )
    }

    #[test]
    fn the_platform_engine_picker_queues_at_the_field_and_ignores_results_after_close() {
        let state = AppState::new(Some("elaris://newtab"));
        let mut window = Runtime::new(state, platform_picker, (400.0, 300.0), Env::default());
        let first = window.state.browser.active_space();
        window.update(|state, tx| state.open_space_editor(Some(first), tx));
        window.frame(0.0);
        let open = |window: &mut Runtime<AppState>| {
            let (x, y) = window.find("space-search-engine-field").unwrap();
            window.pointer_down(x, y);
            window.pointer_up(x, y);
            window.frame(0.016);
            let menu = window
                .popup_menu()
                .expect("AppKit receives a platform popup request");
            assert!(matches!(&menu.entries()[0], PopupEntry::Item(item) if item.is_checked()));
            assert_eq!(
                window.state.open_dropdown,
                Some(AppState::SPACE_SEARCH_ENGINE_PICKER)
            );
            assert!(window.presented("space-search-engine-menu").is_none());
        };
        open(&mut window);
        window.resolve_popup(None).unwrap();
        window.frame(0.016);
        assert!(window.state.open_dropdown.is_none());
        assert!(window.state.spaces_ui.editor.is_some());

        open(&mut window);
        window.resolve_popup(Some("1")).unwrap();
        window.frame(0.016);
        assert!(
            window
                .state
                .spaces_ui
                .editor
                .as_ref()
                .unwrap()
                .engine
                .is_some()
        );

        // Restore the default to open once more, then replace the editor before the host replies.
        window.update(|state, _| state.pick_space_engine(None));
        window.frame(0.016);
        open(&mut window);
        window.update(|state, tx| {
            state.close_space_editor();
            state.open_space_editor(Some(first), tx);
            // New owner, same stable key, before the first platform answer is processed.
            state.open_keyed_dropdown(AppState::SPACE_SEARCH_ENGINE_PICKER);
        });
        window.resolve_popup(Some("1")).unwrap();
        window.frame(0.016);
        assert!(
            window
                .state
                .spaces_ui
                .editor
                .as_ref()
                .unwrap()
                .engine
                .is_none()
        );
        assert_eq!(
            window.state.open_dropdown,
            Some(AppState::SPACE_SEARCH_ENGINE_PICKER)
        );
    }
}
