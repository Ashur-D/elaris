// SPDX-License-Identifier: GPL-3.0-only

use std::cell::{Cell, RefCell};

use elaris_core::settings::Settings;
use elaris_ui::{
    App, ColorScheme, Cx, El, NativePopover, OverlayHandle, OverlayInput, OverlayOptions,
    OverlaySpec,
};

use crate::app::AppState;
use crate::tab::TabId;
use crate::ui::permission_prompt::popover::{self, Answer, Request};
use crate::ui::theme;

#[derive(Clone, PartialEq)]
struct Shown {
    window: u64,
    tab: TabId,
    request: Request,
    settings: Settings,
    anchor: NativePopover,
    armed: bool,
    generation: u64,
}

struct Host {
    handle: OverlayHandle<Option<Shown>>,
    shown: Option<Shown>,
    generation: u64,
    answered: bool,
}

thread_local! {
    static HOST: RefCell<Option<Host>> = const { RefCell::new(None) };
    static ANSWER: Cell<Option<(u64, Answer)>> = const { Cell::new(None) };
}

pub(crate) fn install(app: &mut App<AppState>) {
    let spec = OverlaySpec::new("Elaris site prompt", (popover::WIDTH, 104.), view)
        .options(OverlayOptions {
            input: OverlayInput::All,
            popover: Some(NativePopover::new([0.; 4])),
            ..OverlayOptions::default()
        })
        .fit_content_height();
    HOST.replace(Some(Host {
        handle: app.overlay(spec, None),
        shown: None,
        generation: 0,
        answered: false,
    }));
}

fn view(shown: &Option<Shown>, cx: &mut Cx<Option<Shown>>) -> El {
    let Some(shown) = shown else {
        return elaris_ui::el();
    };
    let theme = theme::for_settings(&shown.settings, cx.system_dark());
    let generation = shown.generation;
    popover::content(
        &shown.request,
        &theme,
        shown.armed,
        move |_: &mut Option<Shown>, choice| {
            answer(generation, choice);
        },
    )
}

fn answer(generation: u64, choice: Answer) {
    if ANSWER
        .get()
        .is_none_or(|(previous, _)| previous < generation)
    {
        ANSWER.set(Some((generation, choice)));
        crate::engine::wake_all_windows();
    }
}

pub(crate) fn poll(state: &mut AppState, clock: f64) -> bool {
    HOST.with_borrow_mut(|host| {
        let Some(host) = host else { return false };
        let owner = host
            .shown
            .as_ref()
            .is_some_and(|s| s.window == state.window_id);
        let current = popover::current(state);
        let same = owner
            && host.shown.as_ref().is_some_and(|s| {
                current
                    .as_ref()
                    .is_some_and(|(tab, request)| *tab == s.tab && *request == s.request)
            });
        if owner && !same {
            host.hide();
        }
        let Some((tab, request)) = current else {
            return false;
        };
        if same {
            if host.answered {
                return true;
            }
            if let Some((generation, choice)) = ANSWER.take()
                && generation == host.generation
                && (choice == Answer::Dismiss || request.armed(state, tab))
            {
                request.reply(state, tab, choice);
                host.answered = true;
                host.handle.hide();
                return true;
            }
        }
        let anchored = popover::needs_anchor(state);
        if !anchored || state.site_permissions_open {
            if same {
                host.hide();
            }
            return anchored;
        }
        if !same && !state.browser.window_focused() {
            return true;
        }
        let Some(anchor) = state.site_controls_anchor else {
            return true;
        };
        if !same {
            host.generation += 1;
            host.answered = false;
            popover::rearm(state, clock);
        }
        let scheme = match state.browser.interface_dark() {
            Some(true) => ColorScheme::Dark,
            Some(false) => ColorScheme::Light,
            None => ColorScheme::System,
        };
        let mut anchor = NativePopover::new(anchor).scheme(scheme);
        if let Some(number) =
            crate::app::native_window(state.window_id).and_then(|w| w.window_number())
        {
            anchor = anchor.owner_window_number(number);
        }
        let next = Shown {
            window: state.window_id,
            tab,
            armed: request.armed(state, tab),
            request,
            settings: state.settings.clone(),
            anchor,
            generation: host.generation,
        };
        host.show(next);
        true
    })
}

impl Host {
    fn show(&mut self, next: Shown) {
        if self.shown.as_ref() == Some(&next) {
            return;
        }
        let generation = next.generation;
        let first = self
            .shown
            .as_ref()
            .is_none_or(|s| s.generation != generation);
        if first || self.shown.as_ref().is_some_and(|s| s.anchor != next.anchor) {
            self.handle.set_popover(Some(next.anchor));
        }
        self.shown = Some(next.clone());
        self.handle.update(move |shown, tx| {
            AppState::apply_interface_font(tx, &next.settings.font);
            *shown = Some(next);
        });
        if first {
            self.handle.show();
            self.handle
                .after_hidden(move |_, _| answer(generation, Answer::Dismiss));
        }
    }

    fn hide(&mut self) {
        self.shown = None;
        self.handle.hide();
    }
}
