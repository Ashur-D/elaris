// SPDX-License-Identifier: GPL-3.0-only

//! Whether this build lets a user have more than the default profile. The engine library answers
//! when it starts: shipped builds are told no, and nothing the user sets can change the answer.
//! Without an engine, which is every UI-only build, it stays closed.
//!
//! Profile creation checks this where profiles are made, and the interface checks it only to hide
//! what would be refused.

use std::sync::atomic::{AtomicBool, Ordering};

static ADDITIONAL_PROFILES: AtomicBool = AtomicBool::new(false);

/// Records what the engine library admits. Only the runtime calls this, once it has started.
#[cfg(feature = "ladybird-bridge")]
pub(crate) fn record(admitted: bool) {
    ADDITIONAL_PROFILES.store(admitted, Ordering::Release);
}

/// Whether profiles beyond the default one may be created and opened.
pub(crate) fn additional_profiles() -> bool {
    ADDITIONAL_PROFILES.load(Ordering::Acquire)
}

/// Sets what the build admits for as long as the guard lives. Tests that depend on the answer take
/// turns, since it is process-wide. Nothing outside tests can call this.
#[cfg(test)]
pub(crate) fn set_for_test(admitted: bool) -> impl Drop {
    static TURN: std::sync::Mutex<()> = std::sync::Mutex::new(());
    struct Restore(#[allow(dead_code)] std::sync::MutexGuard<'static, ()>);
    impl Drop for Restore {
        fn drop(&mut self) {
            ADDITIONAL_PROFILES.store(false, Ordering::Release);
        }
    }
    let turn = TURN
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    ADDITIONAL_PROFILES.store(admitted, Ordering::Release);
    Restore(turn)
}
