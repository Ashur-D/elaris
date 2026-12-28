// SPDX-License-Identifier: GPL-3.0-only

//! macOS integration: AppKit windows, the native menu bar, the drag overlay, and the Dock tag.

#[cfg(elaris_ui = "macos")]
pub(crate) mod customize;
pub(crate) mod default_browser;
pub(crate) mod desktop_drag;
pub(crate) mod dia;
pub(crate) mod dock_tag;
pub(crate) mod drag_overlay;
#[cfg(elaris_ui = "macos")]
pub(crate) mod folder_style;
pub(crate) mod haptics;
pub(crate) mod menu;
#[cfg(elaris_ui = "macos")]
pub(crate) mod site_controls;
#[cfg(elaris_ui = "macos")]
pub(crate) mod site_prompt;
#[cfg(elaris_ui = "macos")]
pub(crate) mod space_icons;
#[cfg(elaris_ui = "macos")]
pub(crate) mod startup_overlay;
pub(crate) mod titlebar;
pub(crate) mod trackpad;
pub(crate) mod window;
pub(crate) mod window_capture;

#[derive(Clone, Default, PartialEq)]
struct Appearance {
    settings: elaris_core::settings::Settings,
    mix: Option<elaris_session::spaces::SpaceTheme>,
}

impl Appearance {
    fn from_window(state: &crate::app::AppState) -> Self {
        Self {
            settings: state.drawn_settings(),
            mix: state.color_mix(),
        }
    }

    fn palette(&self, system_dark: bool) -> crate::ui::theme::Theme {
        use crate::ui::theme;
        match self.mix {
            Some(mix) => theme::for_mix(&self.settings, mix, system_dark),
            None => theme::for_settings(&self.settings, system_dark),
        }
    }
}

#[cfg(elaris_ui = "macos")]
fn popover(state: &crate::app::AppState, anchor: [f32; 4]) -> elaris_ui::NativePopover {
    use elaris_ui::{ColorScheme, NativePopover};

    let dark = state.color_mix().map_or_else(
        || state.browser.interface_dark(),
        |mix| match mix.mode {
            elaris_session::spaces::ThemeMode::Light => Some(false),
            elaris_session::spaces::ThemeMode::Dark => Some(true),
            elaris_session::spaces::ThemeMode::Auto => None,
        },
    );
    let scheme = match dark {
        Some(true) => ColorScheme::Dark,
        Some(false) => ColorScheme::Light,
        None => ColorScheme::System,
    };
    NativePopover {
        owner_window_number: crate::app::native_window(state.window_id)
            .and_then(|window| window.window_number()),
        scheme,
        ..NativePopover::new(anchor)
    }
}
