// SPDX-License-Identifier: GPL-3.0-only

//! The leading mark: favicon, page glyph, spinner, or a sleep indicator. Sleeping tabs use a
//! greyscale favicon when available; favourites always keep theirs in colour. The speaker button
//! sits beside the mark.

use std::hash::{Hash, Hasher};

use elaris_ui::{El, Icon, Pixels, el, icon, row};

use crate::app::AppState;
use crate::tab::{Tab, TabId, TabSection};
use crate::ui::components::controls::icon_button_frame;
use crate::ui::icons;
use crate::ui::theme::{self, Theme};

/// What a tab's leading mark shows.
pub(super) enum Mark<'a> {
    Picture(&'a Pixels),
    Sleeping,
    Loading { spins: bool },
    Page(&'static Icon),
}

impl<'a> Mark<'a> {
    pub(super) fn of(state: &AppState, tab: &'a Tab) -> Self {
        if looks_asleep(tab) {
            return tab.sleeping_favicon().map_or(Self::Sleeping, Self::Picture);
        }
        if tab.loading {
            let spins = !state.reduced_motion();
            return Self::Loading { spins };
        }
        match &tab.favicon {
            Some(favicon) => Self::Picture(favicon),
            None => Self::Page(crate::ui::internal::page_icon(tab.internal.as_ref())),
        }
    }

    pub(super) fn show(&self, active: bool, size: f32, theme: &Theme) -> El {
        let glyph = |glyph| icon(glyph, size).color(ink(active, theme));
        match *self {
            Self::Picture(favicon) => el().size(size, size).center().pixels(favicon),
            Self::Sleeping => glyph(&icons::BED).label("Hibernated"),
            Self::Loading { spins } => {
                let mark = glyph(&icons::LOADING).label("Loading");
                if spins {
                    mark.looping(elaris_ui::LoopSpec::rotation(theme::LOADING_PERIOD))
                } else {
                    mark
                }
            }
            Self::Page(page) => glyph(page),
        }
    }
}

/// Two marks hash alike when they show the same: a picture is told by its handle, and a glyph by
/// its address.
impl Hash for Mark<'_> {
    fn hash<H: Hasher>(&self, state: &mut H) {
        std::mem::discriminant(self).hash(state);
        match *self {
            Self::Picture(favicon) => favicon.signature().hash(state),
            Self::Sleeping => {}
            Self::Loading { spins } => spins.hash(state),
            Self::Page(glyph) => std::ptr::hash(glyph, state),
        }
    }
}

fn ink(active: bool, theme: &Theme) -> elaris_ui::Color {
    if active { theme.text } else { theme.text_muted }
}

pub(in crate::ui) fn tab_icon(
    state: &AppState,
    tab: &Tab,
    active: bool,
    size: f32,
    theme: &Theme,
) -> El {
    Mark::of(state, tab).show(active, size, theme)
}

/// The speaker button of a tab that plays sound or is muted.
#[derive(Clone, Copy, Hash)]
pub(in crate::ui) enum Speaker {
    Playing,
    Muted,
}

impl Speaker {
    pub(in crate::ui) fn of(tab: &Tab) -> Option<Self> {
        if tab.muted {
            Some(Self::Muted)
        } else {
            tab.playing_audio.then_some(Self::Playing)
        }
    }

    pub(super) fn label(self) -> &'static str {
        match self {
            Self::Muted => "Unmute tab",
            Self::Playing => "Mute tab",
        }
    }

    /// Pressing it mutes or unmutes tab `id`.
    fn button(self, id: TabId, active: bool, theme: &Theme) -> El {
        let glyph = match self {
            Self::Muted => &icons::MUTED,
            Self::Playing => &icons::AUTOPLAY,
        };
        icon_button_frame(
            &format!("audio-{}", id.raw()),
            self.label(),
            theme::AUDIO_BUTTON,
            theme,
        )
        .hover(theme.hover)
        .child(icon(glyph, theme::AUDIO_ICON).color(ink(active, theme)))
        .on_press(move |state: &mut AppState| state.browser.toggle_muted(id))
    }
}

/// `leading`, followed by the button of tab `id`'s `speaker`.
pub(in crate::ui) fn with_audio(
    leading: El,
    speaker: Option<Speaker>,
    id: TabId,
    active: bool,
    theme: &Theme,
) -> El {
    let Some(speaker) = speaker else {
        return leading;
    };
    row()
        .center_y()
        .gap(theme::AUDIO_GAP)
        .child(leading)
        .child(speaker.button(id, active, theme))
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
pub(super) fn looks_asleep(tab: &Tab) -> bool {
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
