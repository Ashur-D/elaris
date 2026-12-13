// SPDX-License-Identifier: GPL-3.0-only

//! Process-wide settings, permissions and downloads that every window reads and writes.

#[cfg(not(test))]
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Mutex, OnceLock, RwLock};

use super::AppState;
use crate::storage::Storage;
use elaris_core::permissions::PermissionStore;
use elaris_core::settings::Settings;

static SHARED_SETTINGS: OnceLock<RwLock<Settings>> = OnceLock::new();
static SHARED_PERMISSIONS: OnceLock<RwLock<PermissionStore>> = OnceLock::new();
static SETTINGS_REVISION: AtomicU64 = AtomicU64::new(0);
static PERMISSIONS_REVISION: AtomicU64 = AtomicU64::new(0);
static SAVED_DOWNLOAD_HISTORY: Mutex<Option<String>> = Mutex::new(None);
static DOWNLOAD_HISTORY_WRITE_PENDING: std::sync::atomic::AtomicBool =
    std::sync::atomic::AtomicBool::new(false);
#[cfg(not(test))]
static SHARED_DOWNLOADS: OnceLock<Arc<Mutex<elaris_core::downloads::DownloadList>>> =
    OnceLock::new();

#[cfg(not(test))]
pub(super) fn shared_settings(settings: Settings) -> (Settings, u64) {
    let shared = SHARED_SETTINGS.get_or_init(|| RwLock::new(settings));
    let settings = shared.read().expect("shared settings poisoned");
    (settings.clone(), SETTINGS_REVISION.load(Ordering::Relaxed))
}

#[cfg(not(test))]
pub(super) fn shared_settings_since(revision: u64) -> Option<(Settings, u64)> {
    if SETTINGS_REVISION.load(Ordering::Acquire) == revision {
        return None;
    }
    SHARED_SETTINGS
        .get()
        .expect("shared settings initialized before windows")
        .read()
        .map(|settings| {
            let current = SETTINGS_REVISION.load(Ordering::Relaxed);
            (current != revision).then(|| (settings.clone(), current))
        })
        .expect("shared settings poisoned")
}

#[cfg(target_os = "macos")]
pub(crate) fn quit_confirmation_enabled() -> bool {
    SHARED_SETTINGS
        .get()
        .and_then(|settings| settings.read().ok())
        .is_none_or(|settings| settings.confirm_quit)
}

pub(crate) fn publish_settings(settings: &Settings) {
    let mut shared = SHARED_SETTINGS
        .get_or_init(|| RwLock::new(settings.clone()))
        .write()
        .expect("shared settings poisoned");
    if *shared != *settings {
        *shared = settings.clone();
        SETTINGS_REVISION.fetch_add(1, Ordering::Release);
        drop(shared);
        crate::engine::wake_all_windows();
    }
}

/// The process's download list, seeded once with the history kept from earlier runs.
#[cfg(not(test))]
pub(super) fn shared_downloads() -> Arc<Mutex<elaris_core::downloads::DownloadList>> {
    Arc::clone(SHARED_DOWNLOADS.get_or_init(Default::default))
}

/// Adds persisted entries without replacing downloads started while the storage worker was
/// loading the history. Returns whether a pre-load change needs to be persisted now.
#[cfg(not(test))]
pub(super) fn apply_startup_download_history(
    history: Vec<elaris_core::downloads::Download>,
) -> bool {
    let shared = SHARED_DOWNLOADS.get_or_init(Default::default);
    let mut downloads = shared
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    downloads.prepend_history(history);
    DOWNLOAD_HISTORY_WRITE_PENDING.swap(false, Ordering::AcqRel)
}

/// Saves the download history when the finished, non-private downloads changed.
pub(crate) fn persist_download_history(storage: &Storage, browser: &crate::browser::Browser) {
    if !storage.startup_data_applied() {
        DOWNLOAD_HISTORY_WRITE_PENDING.store(true, Ordering::Release);
        return;
    }
    let encoded = browser.encoded_download_history();
    let mut saved = SAVED_DOWNLOAD_HISTORY
        .lock()
        .expect("download history guard poisoned");
    if saved.as_deref() == Some(encoded.as_str()) {
        return;
    }
    if let Err(error) = storage.save_download_history(encoded.clone()) {
        elaris_core::log::error!("storage", "cannot save download history: {error}");
        return;
    }
    *saved = Some(encoded);
}

#[cfg(not(test))]
pub(super) fn shared_permission_store(permissions: PermissionStore) -> (PermissionStore, u64) {
    let shared = SHARED_PERMISSIONS.get_or_init(|| RwLock::new(permissions));
    let permissions = shared.read().expect("shared permissions poisoned");
    (
        permissions.clone(),
        PERMISSIONS_REVISION.load(Ordering::Relaxed),
    )
}

#[cfg(not(test))]
pub(super) fn shared_permissions_since(revision: u64) -> Option<(PermissionStore, u64)> {
    if PERMISSIONS_REVISION.load(Ordering::Acquire) == revision {
        return None;
    }
    SHARED_PERMISSIONS
        .get()
        .expect("shared permissions initialized before windows")
        .read()
        .map(|permissions| {
            let current = PERMISSIONS_REVISION.load(Ordering::Relaxed);
            (current != revision).then(|| (permissions.clone(), current))
        })
        .expect("shared permissions poisoned")
}

pub(crate) fn publish_permissions(permissions: &PermissionStore) {
    let mut shared = SHARED_PERMISSIONS
        .get_or_init(|| RwLock::new(permissions.clone()))
        .write()
        .expect("shared permissions poisoned");
    if *shared != *permissions {
        *shared = permissions.clone();
        PERMISSIONS_REVISION.fetch_add(1, Ordering::Release);
        drop(shared);
        crate::engine::wake_all_windows();
    }
}

impl AppState {
    pub(crate) fn sync_shared_settings(&mut self) -> bool {
        #[cfg(not(test))]
        {
            let Some((settings, revision)) = shared_settings_since(self.shared_settings_revision)
            else {
                return false;
            };
            self.shared_settings_revision = revision;
            if self.settings == settings {
                return false;
            }
            let previous = self.engine_download_directory();
            self.prepare_chrome(&settings);
            self.settings = settings;
            self.browser
                .set_zoom_preferences(self.settings.page_zoom, &self.settings.site_zoom);
            let current = self.engine_download_directory();
            if previous != current {
                self.browser.set_download_directory(current);
            }
            true
        }
        #[cfg(test)]
        false
    }

    pub(crate) fn sync_shared_permissions(&mut self) -> bool {
        #[cfg(not(test))]
        {
            let Some((permissions, revision)) =
                shared_permissions_since(self.shared_permissions_revision)
            else {
                return false;
            };
            self.shared_permissions_revision = revision;
            if self.permission_store == permissions {
                return false;
            }
            self.permission_store = permissions;
            true
        }
        #[cfg(test)]
        false
    }
}
