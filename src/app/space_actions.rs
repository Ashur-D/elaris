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
    /// Which way the last switch went, for the tabs arriving from that side: positive from the
    /// right.
    pub(crate) arrival: isize,
}

impl SpaceUi {
    pub(crate) fn swiping(&self) -> bool {
        self.swipe.active()
    }

    /// Draws the tab list as if a swipe were this far along, for screenshots.
    #[cfg(test)]
    pub(crate) fn set_position_for_capture(&mut self, position: f32) {
        self.position = position;
    }
}

impl AppState {
    /// Whether this window offers spaces: private windows keep none.
    pub(crate) fn has_spaces(&self) -> bool {
        !self.browser.private && !self.is_mini()
    }

    /// Puts `id` on screen and gives the page focus, arriving from the side it lies on.
    pub(crate) fn switch_space(&mut self, id: SpaceId, tx: &mut Tx) {
        let spaces = self.browser.spaces();
        let direction = match (
            spaces.index_of(self.browser.active_space()),
            spaces.index_of(id),
        ) {
            (Some(from), Some(to)) => (to as isize - from as isize).signum(),
            _ => 0,
        };
        if !self.browser.focus_space(id) {
            return;
        }
        self.spaces_ui.arrival = direction;
        self.spaces_ui.position = 0.0;
        self.spaces_ui.armed = false;
        self.close_space_editor();
        tx.animated();
        tx.motion(theme::SPACE_SETTLE);
        tx.focus(crate::ui::viewport::focus_key(&self.browser), false);
    }

    /// Puts the space `offset` places from the one on screen on screen, if there is one.
    pub(crate) fn switch_space_beside(&mut self, offset: isize, tx: &mut Tx) {
        if let Some(id) = self
            .browser
            .spaces()
            .neighbour(self.browser.active_space(), offset)
        {
            self.switch_space(id, tx);
        }
    }

    /// Handles a wheel over the sidebar: a sideways trackpad swipe pages between spaces. Whether
    /// the sidebar took the event.
    pub(crate) fn space_swipe(&mut self, wheel: &WheelEvent, width: f32, tx: &mut Tx) -> bool {
        if !self.has_spaces() || self.browser.spaces().len() < 2 {
            return false;
        }
        let spaces = self.browser.spaces();
        let at = spaces.index_of(self.browser.active_space()).unwrap_or(0);
        let (before, after) = (at > 0, at + 1 < spaces.len());
        match self.spaces_ui.swipe.wheel(wheel, width, before, after) {
            Step::Pass => false,
            Step::Swallow => true,
            Step::Track { position } => {
                let armed = position.abs() > 0.5;
                if armed != self.spaces_ui.armed {
                    self.spaces_ui.armed = armed;
                    haptics::play(Haptic::Snap);
                }
                self.spaces_ui.position = position;
                tx.instant();
                true
            }
            Step::End(outcome) => {
                self.spaces_ui.position = 0.0;
                self.spaces_ui.armed = false;
                match outcome {
                    Outcome::Stay => {
                        tx.animated();
                        tx.motion(theme::SPACE_SETTLE);
                    }
                    Outcome::Switch(offset) => self.switch_space_beside(offset, tx),
                }
                true
            }
        }
    }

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
        self.spaces_ui.editor = Some(SpaceEditor {
            target: existing.as_ref().map(|space| space.id),
            name: TextEdit::new(existing.as_ref().map_or("", |space| space.name.as_str())),
            color,
            icon: existing.and_then(|space| space.icon),
            confirm_delete: false,
            error: None,
        });
    }

    pub(crate) fn close_space_editor(&mut self) {
        self.spaces_ui.editor = None;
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
        let (target, color, icon) = (editor.target, editor.color.clone(), editor.icon.clone());
        match target {
            Some(id) => {
                self.browser.rename_space(id, &name);
                self.browser.set_space_look(id, color, icon);
                self.close_space_editor();
            }
            None => match self.browser.create_space(&name, color, icon) {
                Some(id) => self.switch_space(id, tx),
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
            self.spaces_ui.arrival = 0;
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
