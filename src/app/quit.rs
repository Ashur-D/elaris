// SPDX-License-Identifier: GPL-3.0-only

use super::AppState;
use elaris_ui::Tx;
use std::cell::RefCell;
use std::collections::HashSet;

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Action {
    Quit,
    #[cfg(all(target_os = "linux", feature = "linux-updates"))]
    Restart,
}

struct Pending {
    action: Action,
    windows: HashSet<u64>,
}

thread_local! {
    static PENDING: RefCell<Option<Pending>> = const { RefCell::new(None) };
}

impl AppState {
    pub(crate) fn quit_shortcut(&mut self, tx: &mut Tx) {
        if !pending() && self.toasts.confirm_quit_shortcut(tx) {
            begin(Action::Quit, Some((self, tx)));
        }
    }

    fn check_quit(&mut self, tx: &mut Tx) {
        if waiting_for(self.window_id) {
            self.quit_confirmation = false;
            self.request_window_unload(true, tx);
        }
    }
}

pub(crate) fn pending() -> bool {
    PENDING.with_borrow(Option::is_some)
}

fn waiting_for(id: u64) -> bool {
    PENDING.with_borrow(|pending| pending.as_ref().is_some_and(|p| p.windows.contains(&id)))
}

pub(crate) fn begin(action: Action, current: Option<(&mut AppState, &mut Tx)>) {
    if pending() {
        return;
    }
    let mut handles = super::registry::app_handles();
    let mut windows: HashSet<_> = handles.keys().copied().collect();
    if let Some((state, _)) = &current {
        windows.insert(state.window_id);
        handles.remove(&state.window_id);
    }
    if windows.is_empty() {
        return;
    }
    PENDING.set(Some(Pending { action, windows }));
    if let Some((state, tx)) = current {
        state.check_quit(tx);
    }
    for handle in handles.into_values() {
        handle.update(AppState::check_quit);
    }
}

pub(super) fn approved(state: &mut AppState, tx: &mut Tx) {
    #[cfg(all(target_os = "linux", feature = "linux-updates"))]
    if PENDING.with_borrow(|pending| {
        pending
            .as_ref()
            .is_some_and(|p| p.action == Action::Restart)
    }) && !state.update_can_restart(tx)
    {
        cancel();
        return;
    }
    let finished = PENDING.with_borrow_mut(|pending| {
        let request = pending.as_mut()?;
        if request.windows.remove(&state.window_id) && request.windows.is_empty() {
            pending.take().map(|p| p.action)
        } else {
            None
        }
    });
    match finished {
        Some(Action::Quit) => {
            #[cfg(target_os = "macos")]
            crate::platform::macos::menu::quit_confirmed();
            tx.quit();
        }
        #[cfg(all(target_os = "linux", feature = "linux-updates"))]
        Some(Action::Restart) if super::linux_updates::approve_restart() => tx.quit(),
        _ => {}
    }
}

pub(super) fn window_closed(id: u64) {
    if waiting_for(id) {
        cancel();
    }
}

pub(super) fn cancel() {
    #[cfg(target_os = "macos")]
    if pending() {
        crate::platform::macos::menu::quit_cancelled();
    }
    PENDING.set(None);
}
