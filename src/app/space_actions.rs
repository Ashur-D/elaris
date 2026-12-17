// SPDX-License-Identifier: GPL-3.0-only

//! Switching, creating, editing and deleting spaces, and the sidebar swipe that pages between
//! them. The window's spaces themselves live in [`crate::browser::Browser`].

use elaris_core::appearance::AccentColor;
use elaris_session::spaces::{MAX_SPACES, SpaceId};
use elaris_ui::{Animated, TextEdit, Tx, WheelEvent};
use std::time::{Duration, Instant};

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
    /// A gesture replaced a swipe but bubbled to list scrolling, so it needs a commit.
    pub(super) settle_pending: bool,
    /// Pages the tab list is drawn shifted toward the next space while a swipe is under way.
    pub(crate) position: f32,
    /// The swipe passed the point where releasing commits, which has given its haptic.
    armed: bool,
    /// Number of resistance marks already crossed on this pull.
    pull_mark: usize,
    pub(crate) edge: SpaceEdge,
    /// The space just left, drawn beside the new one while the strip settles onto it.
    pub(crate) trail: Option<SpaceId>,
    /// The side of the page the last swipe pulled a neighbour in from, `1` for the next space
    /// and `-1` for the previous, or `0` before any. The neighbour stays drawn, out of sight,
    /// while the page settles.
    pub(crate) ghost: isize,
}

/// Pull is measured in points. The drop separates only once a lift will commit.
#[derive(Default)]
pub(crate) struct SpaceEdge {
    pub(crate) pull: f32,
    pub(crate) drop: f32,
    ready: bool,
    pop: Option<Animated<f32>>,
    recoil: Option<Animated<f32>>,
}

impl SpaceEdge {
    fn release(&mut self, now: f64, reduced: bool) {
        if reduced || self.pull <= 0.0 {
            *self = Self::default();
            return;
        }
        let mut recoil = Animated::new(self.pull);
        recoil.animate_to(0.0, theme::SPACE_SETTLE, now);
        self.recoil = Some(recoil);
        self.pop = None;
        self.ready = false;
    }

    fn advance(&mut self, now: f64, reduced: bool) -> bool {
        if let Some(recoil) = &self.recoil {
            if reduced || recoil.is_settled(now) {
                *self = Self::default();
            } else {
                self.pull = recoil.sample(now);
            }
            return true;
        }
        if let Some(pop) = &self.pop {
            if reduced || pop.is_settled(now) {
                self.drop = pop.target();
                self.pop = None;
            } else {
                self.drop = pop.sample(now);
            }
            return true;
        }
        false
    }
}

impl SpaceUi {
    pub(crate) fn swiping(&self) -> bool {
        self.swipe.active()
    }

    fn reset_tracking(&mut self) {
        self.position = 0.0;
        self.armed = false;
        self.pull_mark = 0;
    }

    /// Closer ticks as tension builds. Skip intermediate ticks on a fast pull and
    /// require a deliberate retreat before the same mark can fire again.
    fn pull_feedback(&mut self, pull: f32) -> Option<Haptic> {
        const MARKS: [f32; 3] = [0.34, 0.62, 0.84];
        const RESET_GAP: f32 = 0.09;
        let progress = pull / super::space_swipe::NEW_FILL;
        let crossed = MARKS.partition_point(|&mark| progress >= mark);
        if crossed > self.pull_mark {
            self.pull_mark = crossed;
            return Some(Haptic::Tick);
        }
        while self.pull_mark > 0 && progress < MARKS[self.pull_mark - 1] - RESET_GAP {
            self.pull_mark -= 1;
        }
        None
    }

    /// Focus loss can drop the lift event. Never commit a cancelled gesture.
    pub(super) fn cancel_swipe(&mut self) {
        self.edge = SpaceEdge::default();
        self.swipe = SpaceSwipe::default();
        self.reset_tracking();
    }

    /// Wake even if the fingers stop moving during the hold.
    pub(super) fn poll_edge(
        &mut self,
        now: Instant,
        clock: f64,
        reduced: bool,
        tx: &mut Tx,
    ) -> bool {
        if self.swiping() {
            let remaining = self.swipe.hold_remaining(now);
            if let Some(delay) = remaining.filter(|d| !d.is_zero()) {
                tx.wake_after(delay);
            }
            let ready = remaining == Some(Duration::ZERO);
            if self.edge.ready != ready {
                self.edge.ready = ready;
                if ready {
                    haptics::play(Haptic::Tap);
                }
                let mut pop = Animated::new(self.edge.drop);
                pop.animate_to(f32::from(ready), theme::SPACE_DROP_POP, clock);
                self.edge.pop = Some(pop);
            }
        }
        let changed = self.edge.advance(clock, reduced);
        if self.edge.recoil.is_some() || self.edge.pop.is_some() {
            tx.wake_after(Duration::ZERO);
        }
        changed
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
        if self.spaces_ui.swiping() {
            self.spaces_ui.cancel_swipe();
        }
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
        let was_swiping = self.spaces_ui.swiping();
        // Input can queue for a frame. Measure the fingers, not the callbacks draining it.
        let at_event = tx.input_time().unwrap_or_else(std::time::Instant::now);
        let step = self
            .spaces_ui
            .swipe
            .wheel_at(wheel, at_event, width, before, after);
        // A new gesture can replace a swipe without the previous lift reaching us.
        if was_swiping && !self.spaces_ui.swiping() {
            self.spaces_ui
                .edge
                .release(tx.clock(), self.reduced_motion());
            if self.spaces_ui.edge.recoil.is_some() {
                tx.wake_after(Duration::ZERO);
            }
            self.spaces_ui.reset_tracking();
            if step == Step::Pass {
                // A declined wheel does not rebuild the view. Let the list scroll and
                // have the same frame's poll settle the displaced strip.
                self.spaces_ui.settle_pending = true;
                tx.request_poll();
            }
        }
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
                let pull = if after {
                    0.0
                } else {
                    position.max(0.0) * width
                };
                if self.spaces_ui.edge.recoil.is_some() || pull == 0.0 {
                    self.spaces_ui.edge = SpaceEdge::default();
                }
                self.spaces_ui.edge.pull = pull;
                self.spaces_ui
                    .poll_edge(at_event, tx.clock(), self.reduced_motion(), tx);
                if let Some(feedback) = self.spaces_ui.pull_feedback(pull) {
                    haptics::play(feedback);
                }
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

#[cfg(test)]
mod tests {
    use super::*;
    use elaris_ui::{Env, GesturePhase, Runtime};

    #[test]
    fn pull_ticks_resist_jitter_and_leave_confirmation_to_the_hold() {
        let mut ui = SpaceUi::default();
        let mut pull = |fraction| ui.pull_feedback(fraction * crate::app::space_swipe::NEW_FILL);
        for mark in [0.35, 0.63, 0.85] {
            assert_eq!(pull(mark), Some(Haptic::Tick));
            assert_eq!(pull(mark - 0.04), None);
            assert_eq!(pull(mark), None);
        }
        assert_eq!(pull(1.0), None);
        assert_eq!(pull(0.99), None);
        assert_eq!(pull(1.1), None);
        assert_eq!(pull(0.0), None);
        assert_eq!(pull(1.2), Some(Haptic::Tick));
        ui.reset_tracking();
        assert_eq!(ui.pull_feedback(10.0), Some(Haptic::Tick));
    }

    #[test]
    fn held_edge_pops_without_another_wheel_event_and_release_opens_the_creator() {
        for reduced in [false, true] {
            let mut state = AppState::new(Some("elaris://history"));
            let mut tx = Tx::default();
            let start = Instant::now() - Duration::from_secs(2);
            let ui = &mut state.spaces_ui;
            let Step::Track { position } =
                ui.swipe
                    .wheel_at(&begin(-400.0, 0.0), start, 260.0, false, false)
            else {
                panic!("expected a pull");
            };
            ui.edge.pull = position * 260.0;
            let held = start + Duration::from_millis(100);
            ui.poll_edge(held - Duration::from_millis(1), 0.099, reduced, &mut tx);
            assert!(!ui.edge.ready);
            assert_eq!(ui.edge.drop, 0.0);
            ui.poll_edge(held, 0.1, reduced, &mut tx);
            assert!(ui.edge.ready);
            if reduced {
                assert_eq!(ui.edge.drop, 1.0);
            }
            ui.poll_edge(held + Duration::from_secs(1), 1.1, reduced, &mut tx);
            assert_eq!(ui.edge.drop, 1.0);
            let end = begin(0.0, 0.0).phase(GesturePhase::Ended);
            assert!(state.space_swipe(&end, 260.0, &mut tx));
            assert!(state.making_space());
            state.spaces_ui.edge.advance(2.1, reduced);
            assert_eq!(state.spaces_ui.edge.pull, 0.0);
            assert_eq!(state.spaces_ui.edge.drop, 0.0);
        }
    }

    #[test]
    fn backing_off_the_edge_cancels_the_drop_and_creation() {
        let mut ui = SpaceUi::default();
        let start = Instant::now();
        ui.swipe
            .wheel_at(&begin(-400.0, 0.0), start, 260.0, false, false);
        let held = start + Duration::from_millis(150);
        let mut tx = Tx::default();
        ui.poll_edge(held, 0.15, true, &mut tx);
        assert!(ui.edge.ready);
        let retreat = begin(180.0, 0.0).phase(GesturePhase::Moved);
        ui.swipe.wheel_at(&retreat, held, 260.0, false, false);
        ui.poll_edge(held, 0.16, true, &mut tx);
        assert!(!ui.edge.ready);
        assert_eq!(ui.edge.drop, 0.0);
        let end = begin(0.0, 0.0).phase(GesturePhase::Ended);
        assert_eq!(
            ui.swipe.wheel_at(&end, held, 260.0, false, false),
            Step::End(Outcome::Stay)
        );
    }

    fn begin(dx: f32, dy: f32) -> WheelEvent {
        WheelEvent::new(dx, dy)
            .at(100.0, 300.0)
            .precise(true)
            .phase(GesturePhase::Began)
    }

    fn interrupted_swipe(interrupt: fn(&mut Runtime<AppState>)) {
        for reduced in [false, true] {
            let mut state = AppState::new(Some("elaris://history"));
            state.settings.glass_enabled = false;
            let first = state.browser.active_space();
            state.browser.create_space("Work", None, None).unwrap();
            state.browser.focus_space(first);
            let mut window = Runtime::new(state, crate::ui::view, (1080.0, 720.0), Env::default());
            window.poll = Some(crate::app::poll);
            window.set_system_reduced_motion(reduced);
            let key = format!("space-page-{}", first.raw());
            for _ in 0..10 {
                window.frame(0.016);
            }
            let ([home, ..], _) = window.presented(&key).unwrap();
            window.wheel_event(begin(-80.0, 0.0));
            window.frame(0.016);
            let ([shifted, ..], _) = window.presented(&key).unwrap();
            assert!(
                shifted < home - 30.0,
                "shifted {shifted}, home {home}, position {}",
                window.state.spaces_ui.position
            );
            interrupt(&mut window);
            window.frame(0.016);
            if !reduced {
                window.frame(1.0);
            }
            assert!(!window.state.spaces_ui.swiping());
            assert_eq!(window.state.spaces_ui.position, 0.0);
            assert!(!window.state.spaces_ui.settle_pending);
            let ([resting, ..], _) = window.presented(&key).unwrap();
            assert!(
                (resting - home).abs() < 0.5,
                "resting {resting}, home {home}"
            );
            assert_eq!(window.state.browser.active_space(), first);
        }
    }

    #[test]
    fn interrupted_swipe_on_focus_loss_settles_without_switching() {
        interrupted_swipe(|window| {
            window.update(|state, tx| crate::app::on_window_focus(state, false, tx));
        });
    }

    #[test]
    fn interrupted_swipe_on_new_vertical_gesture_returns_to_rest() {
        interrupted_swipe(|window| window.wheel_event(begin(0.0, 12.0)));
    }
}
