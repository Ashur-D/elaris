// SPDX-License-Identifier: GPL-3.0-only

//! Switching, creating, editing and deleting spaces, and the sidebar swipe that pages between
//! them. The window's spaces themselves live in [`crate::browser::Browser`].

use elaris_core::appearance::AccentColor;
use elaris_session::spaces::{MAX_SPACES, SpaceId};
use elaris_ui::{TextEdit, Tx, WheelEvent};

use super::AppState;
use super::space_swipe::{Outcome, SpaceSwipe, Step};
use crate::platform::haptics::{self, Haptic};
use crate::ui::theme;

/// The popover that creates a space or edits one.
pub(crate) struct SpaceEditor {
    /// The space being edited, or `None` while creating one.
    pub(crate) target: Option<SpaceId>,
    pub(crate) name: TextEdit,
    pub(crate) color: Option<String>,
    pub(crate) icon: Option<String>,
    /// The provider the space searches with, by key, or `None` to follow the browser's.
    pub(crate) engine: Option<String>,
    /// The colour and icon choices are showing.
    pub(crate) look_open: bool,
    /// Delete was pressed and awaits its confirmation.
    pub(crate) confirm_delete: bool,
    pub(crate) error: Option<String>,
}

/// What the window keeps about spaces besides the spaces themselves.
#[derive(Default)]
pub(crate) struct SpaceUi {
    pub(crate) editor: Option<SpaceEditor>,
    swipe: SpaceSwipe,
    /// Pages the tab list is drawn shifted toward the next space while a swipe is under way.
    pub(crate) position: f32,
    /// The swipe passed the point where releasing commits, which has given its haptic.
    armed: bool,
    /// The ring at the edge is full, which has given its haptic.
    filled: bool,
    /// The space just left, drawn beside the new one while the strip settles onto it.
    pub(crate) trail: Option<SpaceId>,
    /// The side of the page the last swipe pulled a neighbour in from, `1` for the next space
    /// and `-1` for the previous, or `0` before any. The neighbour stays drawn, out of sight,
    /// while the page settles.
    pub(crate) ghost: isize,
}

impl SpaceUi {
    pub(crate) fn swiping(&self) -> bool {
        self.swipe.active()
    }

    /// How far the tab list is pulled past the last space, in points, for a sidebar `width`
    /// wide: what the new-space feedback at the edge follows.
    pub(crate) fn pulled_past_last(&self, at_last: bool, width: f32) -> f32 {
        if at_last && self.position > 0.0 {
            self.position * width
        } else {
            0.0
        }
    }

    /// Draws the tab list as if a swipe were this far along, for screenshots.
    #[cfg(test)]
    pub(crate) fn set_position_for_capture(&mut self, position: f32) {
        self.position = position;
        self.ghost = position.signum() as isize;
    }
}

impl AppState {
    /// Whether the page that makes a space is open.
    pub(crate) fn making_space(&self) -> bool {
        self.spaces_ui
            .editor
            .as_ref()
            .is_some_and(|editor| editor.target.is_none())
    }

    /// Whether this window offers spaces: private windows keep none.
    pub(crate) fn has_spaces(&self) -> bool {
        !self.browser.private && !self.is_mini()
    }

    /// Puts `id` on screen and gives the page focus, arriving from the side it lies on.
    pub(crate) fn switch_space(&mut self, id: SpaceId, tx: &mut Tx) {
        self.switch_space_from(id, tx);
    }

    /// Puts `id` on screen. The strip of pages was drawn shifted by `position` and is now centred
    /// on `id`, so it carries on from where the swipe let go and the old page leaves beside it.
    fn switch_space_from(&mut self, id: SpaceId, tx: &mut Tx) {
        let left = self.browser.active_space();
        if !self.browser.focus_space(id) {
            return;
        }
        self.spaces_ui.trail = Some(left).filter(|left| *left != id);
        self.spaces_ui.ghost = 0;
        self.spaces_ui.position = 0.0;
        self.spaces_ui.armed = false;
        self.close_space_editor();
        tx.animated();
        tx.motion(theme::SPACE_SETTLE);
        tx.focus(crate::ui::viewport::focus_key(&self.browser), false);
    }

    /// Puts the space `offset` places from the one on screen on screen, if there is one.
    pub(crate) fn switch_space_beside(&mut self, offset: isize, tx: &mut Tx) {
        if let Some(id) = self.neighbour_space(offset) {
            self.switch_space(id, tx);
        }
    }

    /// The space `offset` places from the one on screen, if there is one.
    pub(crate) fn neighbour_space(&self, offset: isize) -> Option<SpaceId> {
        (offset != 0)
            .then(|| {
                self.browser
                    .spaces()
                    .neighbour(self.browser.active_space(), offset)
            })
            .flatten()
    }

    /// Handles a wheel over the sidebar: a sideways trackpad swipe pages between spaces. Whether
    /// the sidebar took the event.
    pub(crate) fn space_swipe(&mut self, wheel: &WheelEvent, width: f32, tx: &mut Tx) -> bool {
        if !self.has_spaces() {
            return false;
        }
        let spaces = self.browser.spaces();
        let at = spaces.index_of(self.browser.active_space()).unwrap_or(0);
        let (before, after) = (at > 0, at + 1 < spaces.len());
        let step = self.spaces_ui.swipe.wheel(wheel, width, before, after);
        // ELARIS_LOG=ui=trace shows every delta the sidebar is offered and what it made of it.
        elaris_core::log::trace!(
            "ui",
            "space swipe {:?} {:?} dx {:.1} dy {:.1} precise {} notch {} touch {} momentum {} -> {step:?}",
            wheel.phase,
            wheel.mods,
            wheel.dx,
            wheel.dy,
            wheel.precise,
            wheel.notch,
            wheel.touch,
            wheel.momentum,
        );
        match step {
            Step::Pass => false,
            Step::Swallow => true,
            Step::Track { position } => {
                let armed = position.abs() > 0.5;
                if armed != self.spaces_ui.armed {
                    self.spaces_ui.armed = armed;
                    haptics::play(Haptic::Snap);
                }
                self.spaces_ui.position = position;
                // The ring filling is a threshold of its own, which the fingers feel.
                let at_last = at + 1 == spaces.len();
                let filled = self.spaces_ui.pulled_past_last(at_last, width)
                    >= crate::app::space_swipe::NEW_FILL;
                if filled && !self.spaces_ui.filled {
                    haptics::play(Haptic::Tap);
                }
                self.spaces_ui.filled = filled;
                self.spaces_ui.ghost = if position == 0.0 {
                    self.spaces_ui.ghost
                } else {
                    position.signum() as isize
                };
                // No `tx.instant()`: it would win a frame that also holds the lift, and snap it.
                // The strip follows the fingers on its own instant `offset_motion`.
                true
            }
            Step::End(outcome) => {
                self.spaces_ui.position = 0.0;
                self.spaces_ui.armed = false;
                self.spaces_ui.filled = false;
                match outcome {
                    Outcome::Stay => {
                        tx.animated();
                        tx.motion(theme::SPACE_SETTLE);
                    }
                    Outcome::NewSpace => {
                        tx.animated();
                        tx.motion(theme::SPACE_SETTLE);
                        self.open_space_editor(None, tx);
                    }
                    Outcome::Switch(offset) => {
                        if let Some(id) = self.neighbour_space(offset) {
                            self.switch_space_from(id, tx);
                        }
                    }
                }
                true
            }
        }
    }

    pub(crate) const SPACE_SEARCH_ENGINE_PICKER: &str = "space-search-engine";

    /// Opens the editor to create a space, or to edit `target`.
    pub(crate) fn open_space_editor(&mut self, target: Option<SpaceId>, tx: &mut Tx) {
        if !self.has_spaces() {
            return;
        }
        let existing = target.and_then(|id| self.browser.spaces().get(id).cloned());
        let creating = existing.is_none();
        if creating && !self.browser.spaces().can_create() {
            self.toasts
                .show(tx, format!("A window holds up to {MAX_SPACES} spaces"));
            return;
        }
        let palette = AccentColor::ALL;
        let color = match &existing {
            Some(space) => space.color.clone(),
            None => Some(
                palette[self.browser.spaces().len() % palette.len()]
                    .config_key()
                    .into(),
            ),
        };
        self.close_space_editor();
        self.spaces_ui.editor = Some(SpaceEditor {
            target: existing.as_ref().map(|space| space.id),
            name: TextEdit::new(existing.as_ref().map_or("", |space| space.name.as_str())),
            color,
            engine: existing
                .as_ref()
                .and_then(|space| space.search_engine.clone()),
            icon: existing.and_then(|space| space.icon),
            look_open: false,
            confirm_delete: false,
            error: None,
        });
    }

    /// Shows or hides the colour and icon choices in the editor.
    pub(crate) fn toggle_space_look(&mut self) {
        if let Some(editor) = self.spaces_ui.editor.as_mut() {
            editor.look_open = !editor.look_open;
        }
    }

    /// Picks the provider the space being made or edited searches with.
    pub(crate) fn pick_space_engine(&mut self, engine: Option<String>) {
        if let Some(editor) = self.spaces_ui.editor.as_mut() {
            editor.engine = engine;
        }
    }

    pub(crate) fn close_space_editor(&mut self) {
        self.open_dropdown
            .take_if(|key| *key == Self::SPACE_SEARCH_ENGINE_PICKER);
        self.spaces_ui.editor = None;
    }

    pub(crate) fn dismiss_space_editor(&mut self) {
        // Escape on the trigger still reaches the editor, not the sibling menu panel.
        if self
            .open_dropdown
            .take_if(|key| *key == Self::SPACE_SEARCH_ENGINE_PICKER)
            .is_none()
        {
            self.close_space_editor();
        }
    }

    /// Creates the space, or saves the edit, and closes the editor. A new space comes on
    /// screen.
    pub(crate) fn save_space_editor(&mut self, tx: &mut Tx) {
        let Some(editor) = self.spaces_ui.editor.as_mut() else {
            return;
        };
        let name = editor.name.text.trim().to_owned();
        if name.is_empty() {
            editor.error = Some("Enter a space name.".into());
            return;
        }
        let (target, color, icon, engine) = (
            editor.target,
            editor.color.clone(),
            editor.icon.clone(),
            editor.engine.clone(),
        );
        match target {
            Some(id) => {
                self.browser.rename_space(id, &name);
                self.browser.set_space_look(id, color, icon);
                self.browser.set_space_search_engine(id, engine);
                self.close_space_editor();
            }
            None => match self.browser.create_space(&name, color, icon) {
                Some(id) => {
                    self.browser.set_space_search_engine(id, engine);
                    self.switch_space(id, tx);
                }
                None => {
                    if let Some(editor) = self.spaces_ui.editor.as_mut() {
                        editor.error = Some(format!("A window holds up to {MAX_SPACES} spaces."));
                    }
                }
            },
        }
    }

    /// Asks to delete the space being edited. Its tabs move to the space beside it.
    pub(crate) fn ask_delete_space(&mut self) {
        if let Some(editor) = self.spaces_ui.editor.as_mut() {
            editor.confirm_delete = true;
        }
    }

    pub(crate) fn cancel_delete_space(&mut self) {
        if let Some(editor) = self.spaces_ui.editor.as_mut() {
            editor.confirm_delete = false;
        }
    }

    pub(crate) fn delete_space_confirmed(&mut self, tx: &mut Tx) {
        let Some(target) = self
            .spaces_ui
            .editor
            .as_ref()
            .and_then(|editor| editor.target)
        else {
            return;
        };
        self.close_space_editor();
        if self.browser.delete_space(target).is_some() {
            self.spaces_ui.trail = None;
            tx.animated();
            tx.motion(theme::SPACE_SETTLE);
            tx.focus(crate::ui::viewport::focus_key(&self.browser), false);
        }
    }

    /// Moves a space `step` places in the dock, which does nothing at either end.
    pub(crate) fn move_space(&mut self, id: SpaceId, step: isize, tx: &mut Tx) {
        let Some(to) = self
            .browser
            .spaces()
            .index_of(id)
            .and_then(|at| at.checked_add_signed(step))
            .filter(|to| *to < self.browser.spaces().len())
        else {
            return;
        };
        self.browser.move_space(id, to);
        tx.animated();
        tx.motion(theme::SPACE_SETTLE);
    }

    /// Moves a tab to `space`, as the tab's menu asks.
    pub(crate) fn move_tab_to_space(
        &mut self,
        tab: crate::tab::TabId,
        space: SpaceId,
        tx: &mut Tx,
    ) {
        if self.browser.move_tab_to_space(tab, space) {
            tx.animated();
            tx.motion(theme::TAB_REORDER_MOTION);
        }
    }
}
