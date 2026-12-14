// SPDX-License-Identifier: GPL-3.0-only

//! The passkey step a tab is showing, and what the user has typed into it.

use elaris::engine_api::{PasskeyPrompt, PasskeyStep};
use elaris_ui::TextEdit;

/// A step of a site's passkey ceremony that waits for the user.
pub(crate) struct PasskeyState {
    pub(crate) prompt: PasskeyPrompt,
    pub(crate) pin: TextEdit,
    /// The new PIN typed a second time, for a step that asks for a new one.
    pub(crate) pin_again: TextEdit,
    /// The user answered this step. Its controls rest until the ceremony goes on or ends.
    pub(crate) answered: bool,
}

impl PasskeyState {
    fn new(prompt: PasskeyPrompt) -> Self {
        Self {
            prompt,
            pin: TextEdit::default().secure(),
            pin_again: TextEdit::default().secure(),
            answered: false,
        }
    }

    /// Applies what the engine reports: a step replaces the one before it, but an update to the
    /// same step (a phone's progress) keeps what the user has typed.
    pub(crate) fn apply(state: &mut Option<Self>, prompt: Option<PasskeyPrompt>) {
        *state = match (state.take(), prompt) {
            (Some(mut current), Some(prompt)) if current.prompt.request_id == prompt.request_id => {
                current.prompt = prompt;
                Some(current)
            }
            (_, prompt) => prompt.map(Self::new),
        };
    }

    /// Whether the PIN the user typed can be sent: long enough, and typed twice alike when new.
    /// The engine counts the PIN's code points in Unicode Normalization Form C and has the last
    /// word on it.
    pub(crate) fn can_submit_pin(&self) -> bool {
        let PasskeyStep::Pin { reason, shortest } = self.prompt.step else {
            return false;
        };
        !self.answered
            && self.pin.text.chars().count() >= shortest
            && (!reason.is_new() || self.pin.text == self.pin_again.text)
    }

    /// The typed PIN. The fields are replaced, which wipes what they held.
    pub(crate) fn take_pin(&mut self) -> String {
        let pin = self.pin.text.clone();
        self.pin = TextEdit::default().secure();
        self.pin_again = TextEdit::default().secure();
        pin
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn prompt(request_id: u64, json_step: &str) -> PasskeyPrompt {
        PasskeyPrompt::parse(
            request_id,
            &format!(r#"{{"rp_id":"example.com",{json_step}}}"#),
        )
        .expect("a step")
    }

    fn pin(request_id: u64, reason: &str) -> PasskeyPrompt {
        prompt(
            request_id,
            &format!(r#""step":"pin","reason":"{reason}","shortest":4"#),
        )
    }

    fn typed(state: &mut PasskeyState, pin: &str, again: &str) {
        state.pin.replace_text(pin.to_owned());
        state.pin_again.replace_text(again.to_owned());
    }

    #[test]
    fn a_new_step_replaces_the_one_before_and_clears_what_was_typed() {
        let mut state = None;
        PasskeyState::apply(&mut state, Some(pin(1, "security_key_required")));
        typed(state.as_mut().unwrap(), "1234", "");
        PasskeyState::apply(&mut state, Some(pin(2, "security_key_wrong")));
        let state = state.expect("step");
        assert_eq!(state.prompt.request_id, 2);
        assert!(state.pin.text.is_empty());
    }

    #[test]
    fn an_update_to_the_same_step_keeps_what_was_typed() {
        let mut state = None;
        PasskeyState::apply(&mut state, Some(pin(1, "security_key_required")));
        typed(state.as_mut().unwrap(), "1234", "");
        state.as_mut().unwrap().answered = true;
        PasskeyState::apply(&mut state, Some(pin(1, "security_key_required")));
        let state = state.expect("step");
        assert_eq!(state.pin.text, "1234");
        assert!(state.answered);
    }

    #[test]
    fn no_step_takes_the_prompt_away() {
        let mut state = None;
        PasskeyState::apply(&mut state, Some(pin(1, "security_key_required")));
        PasskeyState::apply(&mut state, None);
        assert!(state.is_none());
    }

    #[test]
    fn a_pin_needs_its_length_and_once_answered_no_more() {
        let mut state = None;
        PasskeyState::apply(&mut state, Some(pin(1, "browser_pin_required")));
        let state = state.as_mut().unwrap();
        typed(state, "123", "");
        assert!(!state.can_submit_pin());
        typed(state, "1234", "");
        assert!(state.can_submit_pin());
        state.answered = true;
        assert!(!state.can_submit_pin());
    }

    #[test]
    fn a_new_pin_must_be_typed_twice_alike() {
        let mut state = None;
        PasskeyState::apply(&mut state, Some(pin(1, "new_browser_pin")));
        let state = state.as_mut().unwrap();
        typed(state, "123456", "12345");
        assert!(!state.can_submit_pin());
        typed(state, "123456", "123456");
        assert!(state.can_submit_pin());
    }

    #[test]
    fn taking_the_pin_leaves_the_fields_empty() {
        let mut state = None;
        PasskeyState::apply(&mut state, Some(pin(1, "new_browser_pin")));
        let state = state.as_mut().unwrap();
        typed(state, "123456", "123456");
        assert_eq!(state.take_pin(), "123456");
        assert!(state.pin.text.is_empty() && state.pin_again.text.is_empty());
    }
}
