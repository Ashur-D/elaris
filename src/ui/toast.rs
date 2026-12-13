// SPDX-License-Identifier: GPL-3.0-only

//! The toast stack, over the window's bottom edge. Toasts slide up and pile behind the newest,
//! peeking out above it. Hovering the stack spreads them into a column; leaving it gathers them
//! back.

use elaris_ui::tok::type_;
use elaris_ui::{El, Spring, Transition, el, icon, row, text};

use crate::app::AppState;
use crate::tab::TabId;
use crate::toast::Shown;
use crate::ui::theme::{self, Theme};

/// How many toasts the collapsed stack shows; older ones sit hidden behind the deepest of these.
const COLLAPSED_SHOWN: usize = 3;

/// The stack for the toasts on screen, or `None` when there are none.
pub(crate) fn view(
    state: &AppState,
    theme: &Theme,
    window_width: f32,
    reduced_motion: bool,
) -> Option<El> {
    let toasts = &state.toasts;
    let count = toasts.shown.len();
    if count == 0 {
        return None;
    }
    let spring = if reduced_motion {
        Spring::NONE
    } else {
        theme::TOAST_STACK
    };
    let max_width = (window_width - theme::TOAST_INSET * 2.0).max(0.0);
    let width = toasts
        .shown
        .iter()
        .map(|shown| toast_width(shown, max_width))
        .fold(theme::TOAST_WIDTH, f32::max);
    let mut stack = el()
        .key("toasts")
        .w(width)
        .h(stack_height(count, toasts.held()))
        .pin(
            Some((window_width - width) / 2.0),
            None,
            None,
            Some(theme::TOAST_INSET),
        )
        .token_motion(spring)
        .on_hover_change(|state: &mut AppState, hovered, tx| {
            state.toasts.hover(hovered, tx.clock());
            tx.animated();
        })
        .on_focus_within_change(|state: &mut AppState, focused, tx| {
            state.toasts.focus(focused, tx.clock());
            tx.animated();
        });
    // Oldest first, so the newest draws on top.
    for (index, shown) in toasts.shown.iter().enumerate() {
        let depth = count - 1 - index;
        // A toast whose tab has closed since turns into a plain notice.
        let target = shown
            .toast
            .switch_to
            .filter(|tab| state.browser.tab(*tab).is_some());
        let held = toasts.held();
        stack = stack.child(card(shown, target, depth, held, theme, reduced_motion));
    }
    Some(stack)
}

/// Estimates the message's single-line width so long notices can grow beyond the default width.
fn toast_width(shown: &Shown, max_width: f32) -> f32 {
    let toast = &shown.toast;
    let message_width = toast.message.chars().count() as f32 * type_::BODY.size * 0.55;
    let detail_width = toast.detail.as_ref().map_or(0.0, |detail| {
        detail.chars().count() as f32 * type_::LABEL.size * 0.55 + theme::TOAST_GAP
    });
    let action_width = toast.action.as_ref().map_or(0.0, |action| {
        action.label.chars().count() as f32 * type_::LABEL.size * 0.6 + 24.0 + theme::TOAST_GAP
    });
    let icon_width = if toast.icon.is_some() {
        theme::TOAST_ICON + theme::TOAST_GAP
    } else {
        0.0
    };
    (message_width + detail_width + action_width + icon_width + theme::TOAST_PAD_X * 2.0)
        .max(theme::TOAST_WIDTH)
        .min(max_width)
}

/// The stack's height: a column of toasts when hovered, else the newest with the rest peeking.
fn stack_height(count: usize, hovered: bool) -> f32 {
    let shown = count.min(COLLAPSED_SHOWN) as f32;
    if hovered {
        count as f32 * theme::TOAST_HEIGHT + (count - 1) as f32 * theme::TOAST_GAP
    } else {
        theme::TOAST_HEIGHT + (shown - 1.0) * theme::TOAST_PEEK
    }
}

/// Where a toast sits by its depth (0 is the newest): its height above the stack's bottom, its
/// scale and its opacity. A hovered stack spreads them out at full size; a collapsed one stacks
/// them, fading out those deeper than it shows so they never pile up on the deepest.
fn placement(depth: usize, hovered: bool) -> (f32, f32, f32) {
    if hovered {
        return (
            depth as f32 * (theme::TOAST_HEIGHT + theme::TOAST_GAP),
            1.0,
            1.0,
        );
    }
    let step = depth.min(COLLAPSED_SHOWN - 1) as f32;
    let opacity = if depth < COLLAPSED_SHOWN {
        1.0 - step * theme::TOAST_STACK_FADE
    } else {
        0.0
    };
    (
        step * theme::TOAST_PEEK,
        1.0 - step * theme::TOAST_STACK_SHRINK,
        opacity,
    )
}

fn card(
    shown: &Shown,
    target: Option<TabId>,
    depth: usize,
    held: bool,
    theme: &Theme,
    reduced_motion: bool,
) -> El {
    let id = shown.id;
    let toast = &shown.toast;
    // An action such as Undo never fades out behind newer notices: it waits under the deepest
    // toast shown, where Tab still reaches it.
    let resting = if toast.action.is_some() && !held {
        depth.min(COLLAPSED_SHOWN - 1)
    } else {
        depth
    };
    let (lift, scale, opacity) = placement(resting, held);
    // Tab skips the other toasts a collapsed stack hides; focusing one spreads the stack.
    let reachable = held || resting < COLLAPSED_SHOWN;

    let mut body = row()
        .w_full()
        .h_full()
        .center_y()
        .px(theme::TOAST_PAD_X)
        .gap(theme::TOAST_GAP);
    if let Some(glyph) = toast.icon {
        body = body.child(icon(glyph, theme::TOAST_ICON).color(theme.icon));
    }
    body = body.child(
        text(toast.message.clone())
            .font(type_::BODY)
            .color(theme.text)
            .single_line()
            .truncate(),
    );
    if let Some(detail) = &toast.detail {
        body = body.child(
            text(detail.clone())
                .font(type_::LABEL)
                .color(theme.text_muted)
                .single_line()
                .truncate()
                .grow(1.0)
                .min_w(0.0),
        );
    }
    if let Some(action) = &toast.action {
        body = body.child(el().grow(1.0)).child(
            text(action.label)
                .font(type_::LABEL)
                .color(theme.accent)
                .px(10.0)
                .py(4.0)
                .radius(theme::TOAST_RADIUS)
                .hover(theme.hover)
                .press(theme.press)
                .role("button")
                .label(action.label)
                .focusable(reachable)
                .keyboard_focus_only()
                .press_on_return()
                .focus_ring(theme::FOCUS_WIDTH, 1.0, theme.focus)
                .on_press_tx(move |state: &mut AppState, tx| {
                    crate::toast::Toasts::run_action(state, id, tx);
                }),
        );
    }

    el().key(format!("toast-{id}"))
        .pin(Some(0.0), None, Some(0.0), Some(lift))
        .h(theme::TOAST_HEIGHT)
        .scale(scale)
        // Shrink toward the top edge, so each older toast peeks out by exactly its lift.
        .origin(0.5, 0.0)
        .opacity(opacity)
        .radius(theme::TOAST_RADIUS)
        .continuous_corners()
        .fill(theme.overlay_panel)
        .border(theme::OMNIBOX_BORDER_WIDTH, theme.overlay_border)
        .shadow(
            theme::TOAST_SHADOW_Y,
            theme::TOAST_SHADOW_BLUR,
            theme.overlay_shadow,
        )
        .role(if target.is_some() { "button" } else { "status" })
        .label(toast.message.clone())
        .help(if target.is_some() {
            "Switch to tab"
        } else {
            "Dismiss"
        })
        .press(theme.press)
        .focusable(target.is_some() && reachable)
        .keyboard_focus_only()
        .press_on_return()
        .focus_ring(theme::FOCUS_WIDTH, 1.0, theme.focus)
        .on_press_tx(move |state: &mut AppState, tx| {
            if state.toasts.dismiss(id)
                && let Some(tab) = target
                && state.browser.tab(tab).is_some()
            {
                state.activate(tab);
                tx.focus(crate::ui::viewport::page_focus_key(&state.browser), false);
            }
            tx.animated();
        })
        .transition(presence(reduced_motion))
        .token_motion(if reduced_motion {
            Spring::NONE
        } else {
            theme::TOAST_STACK
        })
        .child(body)
}

/// Rising in from below and shrinking away, with the toast's springs. Reduced motion shows and
/// hides it at once.
fn presence(reduced_motion: bool) -> Transition {
    if reduced_motion {
        return Transition::none();
    }
    Transition::offset(0.0, theme::TOAST_RISE)
        .combined(Transition::scale(theme::TOAST_SCALE))
        .springs(theme::TOAST_PRESENCE)
}

#[cfg(test)]
mod tests {
    use elaris_core::appearance::AccentColor;
    use elaris_ui::Tx;

    use super::*;

    #[test]
    fn shows_a_stack_only_while_toasts_are_up() {
        let theme = theme::palette(false, false, 100, AccentColor::default());
        let mut state = AppState::new(None);
        assert!(view(&state, &theme, 800.0, false).is_none());

        let toast = crate::toast::Toast::new("Copied address").detail("https://example.com");
        state.toasts.show(&mut Tx::default(), toast);
        state.toasts.show(&mut Tx::default(), "No address to copy");
        assert!(view(&state, &theme, 800.0, false).is_some());
        assert!(view(&state, &theme, 800.0, true).is_some());
    }

    #[test]
    fn collapsed_stack_peeks_and_hover_spreads_it() {
        assert_eq!(placement(0, false), (0.0, 1.0, 1.0));
        // Deeper toasts sit higher, smaller and dimmer; those past the deepest shown fade out.
        let deeper = placement(1, false);
        assert!(deeper.0 > 0.0 && deeper.1 < 1.0 && deeper.2 < 1.0);
        assert_eq!(placement(7, false).0, placement(2, false).0);
        assert_eq!(placement(7, false).2, 0.0);

        assert_eq!(placement(1, true).1, 1.0);
        assert!(placement(1, true).0 > placement(1, false).0);
        assert!(stack_height(4, true) > stack_height(4, false));
        assert_eq!(stack_height(1, false), theme::TOAST_HEIGHT);
    }
}
