// SPDX-License-Identifier: GPL-3.0-only

//! The leading mark: favicon, page glyph, spinner, or a sleep indicator. Sleeping tabs use a
//! greyscale favicon when available; favourites always keep theirs in colour. The speaker button
//! sits beside the mark.

use elaris_ui::{El, el, icon, row};

use crate::app::AppState;
use crate::tab::{Tab, TabSection};
use crate::ui::components::controls::icon_button_frame;
use crate::ui::icons;
use crate::ui::theme::{self, Theme};

pub(in crate::ui) fn tab_icon(
    state: &AppState,
    tab: &Tab,
    active: bool,
    size: f32,
    theme: &Theme,
) -> El {
    let color = if active { theme.text } else { theme.text_muted };
    if looks_asleep(tab) {
        if let Some(favicon) = tab.sleeping_favicon() {
            return el().size(size, size).center().pixels(favicon);
        }
        return icon(&icons::BED, size).color(color).label("Hibernated");
    }
    if tab.loading {
        let mark = icon(&icons::LOADING, size).color(color).label("Loading");
        return if state.reduced_motion() {
            mark
        } else {
            mark.looping(elaris_ui::LoopSpec::rotation(theme::LOADING_PERIOD))
        };
    }
    if let Some(favicon) = &tab.favicon {
        return el().size(size, size).center().pixels(favicon);
    }
    let glyph = crate::ui::internal::page_icon(tab.internal.as_ref());
    icon(glyph, size).color(color)
}

pub(super) fn audio_label(tab: &Tab) -> Option<&'static str> {
    if tab.muted {
        Some("Unmute tab")
    } else {
        tab.playing_audio.then_some("Mute tab")
    }
}

/// `leading`, followed by a speaker button while the tab plays sound or is muted. Pressing it mutes
/// or unmutes the tab.
pub(in crate::ui) fn with_audio(leading: El, tab: &Tab, active: bool, theme: &Theme) -> El {
    let Some(label) = audio_label(tab) else {
        return leading;
    };
    let id = tab.id();
    let glyph = if tab.muted {
        &icons::MUTED
    } else {
        &icons::AUTOPLAY
    };
    let color = if active { theme.text } else { theme.text_muted };
    let button = icon_button_frame(
        &format!("audio-{}", id.raw()),
        label,
        theme::AUDIO_BUTTON,
        theme,
    )
    .hover(theme.hover)
    .child(icon(glyph, theme::AUDIO_ICON).color(color))
    .on_press(move |state: &mut AppState| state.browser.toggle_muted(id));
    row()
        .center_y()
        .gap(theme::AUDIO_GAP)
        .child(leading)
        .child(button)
}

/// Fades a sleeping tab, so the tabs still holding memory stand out.
pub(in crate::ui) fn dim_if_asleep(element: El, tab: &Tab) -> El {
    if looks_asleep(tab) {
        element.opacity(theme::ASLEEP_OPACITY)
    } else {
        element
    }
}

/// Whether the tab shows that it sleeps. Favourites never do: people find them by their icons.
fn looks_asleep(tab: &Tab) -> bool {
    tab.asleep && tab.section() != TabSection::Favourite
}

#[cfg(test)]
mod tests {
    use elaris_ui::{Env, Runtime};

    use super::*;
    use crate::engine::TabUpdate;

    fn favicon() -> TabUpdate {
        TabUpdate::Favicon(Some(elaris::engine_api::Favicon {
            width: 1,
            height: 1,
            rgba: vec![255, 0, 0, 255],
        }))
    }

    #[test]
    fn favourites_keep_their_favicon_at_full_strength_while_asleep_or_unloaded() {
        let mut state = AppState::new(Some("https://active.example/"));
        let [asleep, unloaded, regular] = [
            "https://asleep.example/",
            "https://unloaded.example/",
            "https://regular.example/",
        ]
        .map(|url| state.browser.open_tab(url).unwrap());
        for (index, tab) in [asleep, unloaded].into_iter().enumerate() {
            state
                .browser
                .move_tab_to(tab, TabSection::Favourite, index)
                .unwrap();
        }
        // Pinned before its favicon arrived, so its pinned page saved none.
        state.browser.tab_mut(unloaded).unwrap().update(favicon());
        state.browser.reset_to_pinned_page(unloaded, true).unwrap();
        for tab in [asleep, regular] {
            let tab = state.browser.tab_mut(tab).unwrap();
            tab.update(favicon());
            tab.asleep = true;
        }
        for tab in [asleep, unloaded] {
            let tab = state.browser.tab(tab).unwrap();
            assert!(tab.asleep && tab.favicon.is_some());
            assert!(!looks_asleep(tab));
        }
        assert!(looks_asleep(state.browser.tab(regular).unwrap()));

        let mut runtime = Runtime::new(state, crate::ui::view, (1000.0, 640.0), Env::default());
        runtime.set_system_reduced_motion(true);
        runtime.frame(0.0);
        runtime.frame(0.5);
        for tab in [asleep, unloaded] {
            let (_, opacity) = runtime
                .presented(&format!("favourite-{}", tab.raw()))
                .unwrap();
            assert_eq!(opacity, 1.0);
            let icon = runtime
                .elements()
                .into_iter()
                .find(|element| element.key == Some(format!("favourite-icon-{}", tab.raw())))
                .unwrap();
            assert_ne!(icon.label.as_deref(), Some("Hibernated"));
        }
        let (_, opacity) = runtime
            .presented(&format!("tab-{}", regular.raw()))
            .unwrap();
        assert_eq!(opacity, theme::ASLEEP_OPACITY);
    }

    #[test]
    fn a_sleeping_tab_is_composited_apart_only_under_the_pointer() {
        let mut state = AppState::new(Some("https://active.example/"));
        let active = state.browser.active_tab().unwrap().id();
        let tabs = (0..8)
            .map(|index| {
                let id = state
                    .browser
                    .open_tab(&format!("https://site-{index}.example/"))
                    .unwrap();
                let tab = state.browser.tab_mut(id).unwrap();
                tab.update(favicon());
                // Some titles fit their row and some are cut.
                tab.update(TabUpdate::Title(
                    "Weekly planning ".repeat(1 + index % 2 * 6),
                ));
                id
            })
            .collect::<Vec<_>>();
        state.browser.activate_tab(active);
        let mut window = Runtime::new(state, crate::ui::view, (1000.0, 640.0), Env::new(true, 2.0));
        window.set_system_reduced_motion(true);
        let layers = |window: &mut Runtime<AppState>| {
            for _ in 0..30 {
                window.frame(1.0 / 60.0);
            }
            window
                .instances
                .iter()
                .filter(|draw| draw.kind() == Some(elaris_ui::render::Kind::Layer))
                .count()
        };
        let awake = layers(&mut window);
        window.update(|state, _| {
            for &tab in &tabs {
                state.browser.tab_mut(tab).unwrap().asleep = true;
            }
        });
        assert_eq!(layers(&mut window), awake, "sleeping tabs at rest");
        for tab in &tabs {
            let ([x, y, w, h], opacity) = window.presented(&format!("tab-{}", tab.raw())).unwrap();
            assert_eq!(opacity, theme::ASLEEP_OPACITY);
            window.pointer_move(x + w / 2.0, y + h / 2.0);
            assert_eq!(layers(&mut window), awake + 1, "only the row with a fill");
        }
        window.pointer_leave();
        assert_eq!(layers(&mut window), awake);
    }
}
