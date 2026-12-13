// SPDX-License-Identifier: GPL-3.0-only

//! The leading mark: favicon, page glyph, spinner, or a sleep indicator. Sleeping tabs use a
//! greyscale favicon when available. The speaker button sits beside the mark.

use elaris_ui::{El, el, icon, row};

use crate::app::AppState;
use crate::tab::Tab;
use crate::ui::components::controls::icon_button_frame;
use crate::ui::icons;
use crate::ui::theme::{self, Theme};
use elaris_session::internal::{InternalPage, InternalRoute};

pub(in crate::ui) fn tab_icon(
    state: &AppState,
    tab: &Tab,
    active: bool,
    size: f32,
    theme: &Theme,
) -> El {
    let color = if active { theme.text } else { theme.text_muted };
    if tab.asleep {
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
    let glyph = match tab.internal {
        Some(InternalRoute::Page(InternalPage::History)) => &icons::HISTORY,
        Some(InternalRoute::Page(InternalPage::TaskManager)) => &icons::ACTIVITY,
        Some(InternalRoute::Page(InternalPage::Bookmarks)) => &icons::STAR,
        _ => &icons::PAGE,
    };
    icon(glyph, size).color(color)
}

/// `leading`, followed by a speaker button while the tab plays sound or is muted. Pressing it mutes
/// or unmutes the tab.
pub(in crate::ui) fn with_audio(leading: El, tab: &Tab, active: bool, theme: &Theme) -> El {
    if !tab.playing_audio && !tab.muted {
        return leading;
    }
    let id = tab.id();
    let (glyph, label) = if tab.muted {
        (&icons::MUTED, "Unmute tab")
    } else {
        (&icons::AUTOPLAY, "Mute tab")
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
    if tab.asleep {
        element.opacity(theme::ASLEEP_OPACITY)
    } else {
        element
    }
}
