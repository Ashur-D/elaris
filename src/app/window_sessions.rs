// SPDX-License-Identifier: GPL-3.0-only

//! Serialize session mutations with enqueueing, so a delayed writer cannot publish stale state.

use crate::storage::Storage;
use elaris_session::Session;
use elaris_session::WindowSessions;
use std::sync::{LazyLock, Mutex, MutexGuard};

pub(super) fn sessions() -> MutexGuard<'static, WindowSessions> {
    static WINDOWS: LazyLock<Mutex<WindowSessions>> = LazyLock::new(Mutex::default);
    WINDOWS
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

fn persist(storage: &Storage, change: impl FnOnce(&mut WindowSessions)) {
    let mut windows = sessions();
    change(&mut windows);
    if let Err(error) = storage.save_sessions_for_launch(windows.snapshot(), true) {
        elaris_core::log::error!("storage", "cannot save window sessions: {error}");
    }
}

pub(super) fn seed_window_session(id: u64, session: Session) {
    sessions().seed(id, session);
}

pub(super) fn store_window_session(id: u64, session: Session, storage: &Storage) {
    persist(storage, |windows| windows.store(id, session));
}

pub(super) fn remove_window_session(id: u64, storage: &Storage) {
    persist(storage, |windows| windows.remove(id));
}

pub(super) fn save_closed_final_session(id: u64, storage: &Storage) {
    persist(storage, |windows| windows.close_final(id));
}
