// SPDX-License-Identifier: GPL-3.0-only

use super::AppState;
use elaris_ui::{Tx, WindowGeometry};

#[derive(Default)]
pub(super) struct PageFullscreen {
    window_fullscreen: bool,
    phase: Phase,
}

#[derive(Default)]
enum Phase {
    #[default]
    Idle,
    InFullscreenWindow,
    OwnsWindowFullscreen,
    // The compositor has yet to confirm our request to leave fullscreen.
    RestoringWindow,
}

impl AppState {
    pub(crate) fn on_window_geometry(&mut self, geometry: WindowGeometry, _: &mut Tx) -> bool {
        self.fullscreen.observe_window(geometry.full_screen);
        false
    }
}

impl PageFullscreen {
    fn observe_window(&mut self, fullscreen: bool) {
        self.window_fullscreen = fullscreen;
        if !fullscreen && matches!(self.phase, Phase::RestoringWindow) {
            self.phase = Phase::Idle;
        }
    }

    pub(super) fn update_page(&mut self, fullscreen: bool) -> Option<bool> {
        use Phase::*;

        match (&self.phase, fullscreen) {
            (Idle, true) if self.window_fullscreen => {
                self.phase = InFullscreenWindow;
                None
            }
            (Idle | RestoringWindow, true) => {
                self.phase = OwnsWindowFullscreen;
                Some(true)
            }
            (InFullscreenWindow, false) => {
                self.phase = Idle;
                None
            }
            (OwnsWindowFullscreen, false) => {
                self.phase = if self.window_fullscreen {
                    RestoringWindow
                } else {
                    Idle
                };
                // Send the exit even if the compositor hasn't confirmed our enter request yet.
                Some(false)
            }
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn page_fullscreen_preserves_an_already_fullscreen_window() {
        let mut state = PageFullscreen::default();
        state.observe_window(true);
        assert_eq!(state.update_page(true), None);
        assert_eq!(state.update_page(false), None);
    }

    #[test]
    fn page_fullscreen_restores_a_window_it_took_fullscreen() {
        let mut state = PageFullscreen::default();
        assert_eq!(state.update_page(true), Some(true));
        state.observe_window(true);
        assert_eq!(state.update_page(true), None);
        assert_eq!(state.update_page(false), Some(false));
        state.observe_window(false);
        assert_eq!(state.update_page(false), None);
    }

    #[test]
    fn page_fullscreen_does_not_wait_for_the_compositor_to_confirm_entry() {
        let mut state = PageFullscreen::default();
        assert_eq!(state.update_page(true), Some(true));
        assert_eq!(state.update_page(false), Some(false));
    }

    #[test]
    fn page_fullscreen_can_reenter_before_the_compositor_confirms_exit() {
        let mut state = PageFullscreen::default();
        assert_eq!(state.update_page(true), Some(true));
        state.observe_window(true);
        assert_eq!(state.update_page(false), Some(false));
        assert_eq!(state.update_page(true), Some(true));
        state.observe_window(false);
        state.observe_window(true);
        assert_eq!(state.update_page(false), Some(false));
    }
}
