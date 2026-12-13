// SPDX-License-Identifier: GPL-3.0-only

//! The steps of a site's passkey ceremony, drawn as the prompt card over the page: which passkey
//! or authenticator to use, the touch of a security key (or a phone's QR code), a PIN, or a
//! message. The engine decides the steps; this only shows one and sends the user's answer.

mod copy;
mod qr;

use elaris::engine_api::{PasskeyAnswer, PasskeyPrompt, PasskeyStep, PhoneState, PinReason};
use elaris_ui::tok::space;
use elaris_ui::{El, Key, Tx, col, row, text};
use elaris_ui_kit::{Button, ButtonVariant, TextInput};

use crate::app::AppState;
use crate::engine::ViewCommand;
use crate::passkey::PasskeyState;
use crate::tab::{Tab, TabId};
use crate::ui::icons;
use crate::ui::permission_prompt::PromptKind;
use crate::ui::prompt_card::{Mark, PromptCard};
use crate::ui::theme::{self, Theme};

/// The PIN field's key, so a PIN step can take the keyboard as it comes up.
const PIN_FIELD: &str = "passkey-pin";

/// What a step is drawn from: the tab and step it answers, and whether its controls take presses.
struct Step<'a> {
    tab: TabId,
    prompt: &'a PasskeyPrompt,
    passkey: &'a PasskeyState,
    theme: &'a Theme,
    kit: elaris_ui_kit::Kit,
    interactive: bool,
}

pub(super) fn view(state: &AppState, tab: &Tab, theme: &Theme, origin: [f32; 2]) -> Option<El> {
    let passkey = tab.passkey.as_ref()?;
    let prompt = &passkey.prompt;
    let step = Step {
        tab: tab.id(),
        prompt,
        passkey,
        theme,
        kit: theme.kit(theme.overlay_panel),
        interactive: state
            .page_guards
            .armed(tab.id(), PromptKind::Passkey, prompt.request_id)
            && !passkey.answered,
    };
    let site = prompt.rp_id.as_str();
    let card =
        PromptCard::new("passkey", "Passkey", theme, origin).mark(Mark::Tile(&icons::PASSKEY));
    let card = match &prompt.step {
        PasskeyStep::Choice { choice, options } => step.choice(card, site, *choice, options),
        PasskeyStep::SecurityKey { qr_code, phone, .. } => {
            step.security_key(card, site, qr_code.as_ref(), *phone)
        }
        PasskeyStep::Pin { reason, shortest } => step.pin(card, site, *reason, *shortest),
        PasskeyStep::Message { message } => step.message(card, site, *message),
    };
    let (tab, request_id) = (step.tab, prompt.request_id);
    Some(
        card.build()
            .on_key(move |state: &mut AppState, event, tx: &mut Tx| {
                let leaves = event.key == Key::Escape;
                if leaves {
                    answer(state, tx, tab, request_id, PasskeyAnswer::Cancel);
                }
                leaves
            }),
    )
}

/// Gives the keyboard to the PIN field when a step that has one comes up.
pub(super) fn take_keyboard(tab: &Tab, tx: &mut Tx) {
    if matches!(
        tab.passkey.as_ref().map(|passkey| &passkey.prompt.step),
        Some(PasskeyStep::Pin { .. })
    ) {
        tx.focus(PIN_FIELD, true);
    }
}

impl Step<'_> {
    fn choice<'a>(
        &self,
        card: PromptCard<'a>,
        site: &str,
        kind: elaris::engine_api::ChoiceKind,
        options: &[String],
    ) -> PromptCard<'a> {
        if options.is_empty() {
            return card
                .title(copy::no_passkey_title(site))
                .detail(copy::no_passkey_detail())
                .child(self.actions([self.button(
                    copy::OK,
                    ButtonVariant::Neutral,
                    PasskeyAnswer::Cancel,
                )]));
        }
        let theme = self.theme;
        let mut list = col().w_full().gap(space::S1);
        for (index, option) in options.iter().enumerate() {
            let is_last = index + 1 == options.len();
            let icon = if kind.creates_passkey() || kind.is_other_ways() {
                if index == 0 {
                    &icons::PASSKEY
                } else {
                    &icons::SECURITY_KEY
                }
            } else if kind.ends_with_security_key() && is_last {
                &icons::SECURITY_KEY
            } else {
                &icons::PERSON
            };
            // A security key is another way to sign in than the accounts above it.
            if icon.name == icons::SECURITY_KEY.name
                && !kind.creates_passkey()
                && !kind.is_other_ways()
                && index > 0
            {
                list = list.child(col().w_full().h(1.0).fill(theme.separator));
            }
            let (tab, request_id) = (self.tab, self.prompt.request_id);
            list = list.child(
                Button::new(option.as_str())
                    .icon(icon)
                    .variant(ButtonVariant::Ghost)
                    .disabled(!self.interactive)
                    .on_press_tx(move |state: &mut AppState, tx: &mut Tx| {
                        answer(state, tx, tab, request_id, PasskeyAnswer::Choose(index));
                    })
                    .build(&self.kit),
            );
        }
        card.title(copy::action_title(kind.creates_passkey(), site))
            .detail(copy::choice_detail(kind))
            .child(
                list.max_h(theme::PASSKEY_LIST_MAX_HEIGHT)
                    .scroll(elaris_ui::ScrollSpec {
                        stick_bottom: false,
                    }),
            )
            .child(self.actions([self.button(
                copy::CANCEL,
                ButtonVariant::Neutral,
                PasskeyAnswer::Cancel,
            )]))
    }

    fn security_key<'a>(
        &self,
        card: PromptCard<'a>,
        site: &str,
        qr_code: Option<&elaris::engine_api::QrCode>,
        phone: Option<PhoneState>,
    ) -> PromptCard<'a> {
        let PasskeyStep::SecurityKey { action, .. } = self.prompt.step else {
            unreachable!("a security key step is drawn from its own step");
        };
        let theme = self.theme;
        let status = phone.and_then(copy::phone_status);
        let cue = match (qr_code, status) {
            // A phone that scanned the code has no more use for it, and no other phone can use it.
            (Some(code), None) => qr::view(code),
            (Some(_), Some(status)) => text(status)
                .font(elaris_ui::tok::type_::LABEL)
                .color(theme.text_muted)
                .wrap(),
            (None, _) => {
                elaris_ui::icon(&icons::SECURITY_KEY, theme::PASSKEY_TOUCH_ICON).color(theme.accent)
            }
        };
        card.title(copy::action_title(
            action == elaris::engine_api::SecurityKeyAction::CreatePasskey,
            site,
        ))
        .detail(copy::security_key_detail(qr_code.is_some()))
        .child(row().w_full().justify_center().child(cue))
        .child(self.actions([self.button(
            copy::CANCEL,
            ButtonVariant::Neutral,
            PasskeyAnswer::Cancel,
        )]))
    }

    fn pin<'a>(
        &self,
        card: PromptCard<'a>,
        site: &str,
        reason: PinReason,
        shortest: usize,
    ) -> PromptCard<'a> {
        let copy = copy::pin(reason, site, shortest);
        let theme = self.theme;
        let id = self.tab;
        let field =
            |edit: &elaris_ui::TextEdit, key: &'static str, label: &'static str, again: bool| {
                let input = TextInput::new(edit)
                    .secure()
                    .placeholder(label)
                    .label(label)
                    .width(None)
                    .invalid(copy.retry.is_some() && !again)
                    // Typing is not a click a page could time under the pointer, so the field
                    // takes the keyboard as soon as the step shows.
                    .disabled(self.passkey.answered)
                    .on_edit(move |state: &mut AppState| {
                        let passkey =
                            passkey_mut(state, id).expect("a shown PIN field belongs to its step");
                        if again {
                            &mut passkey.pin_again
                        } else {
                            &mut passkey.pin
                        }
                    })
                    .on_submit(move |state: &mut AppState, tx: &mut Tx| submit_pin(state, tx, id))
                    .build(&self.kit);
                input.key(key)
            };
        let mut card = card.title(copy.title).detail(copy.detail).child(field(
            &self.passkey.pin,
            PIN_FIELD,
            copy.field,
            false,
        ));
        if reason.is_new() {
            card = card.child(field(
                &self.passkey.pin_again,
                "passkey-pin-again",
                copy.field_again,
                true,
            ));
        }
        if let Some(retry) = copy.retry {
            card = card.child(
                text(retry)
                    .font(elaris_ui::tok::type_::LABEL)
                    .color(theme.danger)
                    .wrap(),
            );
        }
        let submit = Button::new(copy::CONTINUE)
            .variant(ButtonVariant::Submit)
            .disabled(!self.interactive || !self.passkey.can_submit_pin())
            .on_press_tx(move |state: &mut AppState, tx: &mut Tx| submit_pin(state, tx, id))
            .build(&self.kit);
        card.child(self.actions([
            self.button(copy::CANCEL, ButtonVariant::Neutral, PasskeyAnswer::Cancel),
            submit,
        ]))
    }

    fn message<'a>(
        &self,
        card: PromptCard<'a>,
        site: &str,
        message: elaris::engine_api::PasskeyMessage,
    ) -> PromptCard<'a> {
        let (title, detail) = copy::message(message, site);
        let card = card.title(title);
        let card = match detail {
            Some(detail) => card.detail(detail),
            None => card,
        };
        card.child(self.actions([self.button(
            copy::OK,
            ButtonVariant::Neutral,
            PasskeyAnswer::Cancel,
        )]))
    }

    /// A button that sends `answer` when pressed.
    fn button(
        &self,
        label: &'static str,
        variant: ButtonVariant,
        answer_with: PasskeyAnswer,
    ) -> El {
        let (tab, request_id) = (self.tab, self.prompt.request_id);
        Button::new(label)
            .variant(variant)
            .disabled(!self.interactive)
            .on_press_tx(move |state: &mut AppState, tx: &mut Tx| {
                answer(state, tx, tab, request_id, answer_with.clone());
            })
            .build(&self.kit)
    }

    fn actions<const N: usize>(&self, buttons: [El; N]) -> El {
        buttons
            .into_iter()
            .fold(row().w_full().gap(space::S2), |row, button| {
                row.child(button.grow(1.0))
            })
    }
}

fn passkey_mut(state: &mut AppState, tab: TabId) -> Option<&mut PasskeyState> {
    state.browser.page_mut(tab)?.passkey.as_mut()
}

fn submit_pin(state: &mut AppState, tx: &mut Tx, tab: TabId) {
    let Some(passkey) = passkey_mut(state, tab).filter(|passkey| passkey.can_submit_pin()) else {
        return;
    };
    let request_id = passkey.prompt.request_id;
    let pin = passkey.take_pin();
    answer(state, tx, tab, request_id, PasskeyAnswer::Pin(pin));
}

/// Sends the user's answer to the step it was for. The step rests until the ceremony goes on, and
/// a step the user leaves hands the keyboard back to the page.
fn answer(state: &mut AppState, tx: &mut Tx, tab: TabId, request_id: u64, answer: PasskeyAnswer) {
    let Some(passkey) =
        passkey_mut(state, tab).filter(|passkey| passkey.prompt.request_id == request_id)
    else {
        return;
    };
    passkey.answered = true;
    let leaves = answer == PasskeyAnswer::Cancel;
    state
        .browser
        .send(tab, ViewCommand::ReplyToPasskey { request_id, answer });
    if leaves {
        tx.focus(crate::ui::viewport::focus_key(&state.browser), false);
    }
}
