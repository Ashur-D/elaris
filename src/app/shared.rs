// SPDX-License-Identifier: GPL-3.0-only

//! Copies a profile's shared settings and permissions into the window that belongs to it.

use super::AppState;

impl AppState {
    /// Unit tests edit a window's settings directly, so they do not follow the profile's copy.
    pub(crate) fn sync_shared_settings(&mut self) -> bool {
        if cfg!(test) {
            return false;
        }
        {
            let Some((settings, revision)) =
                self.shared.settings_since(self.shared_settings_revision)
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
    }

    pub(crate) fn sync_shared_permissions(&mut self) -> bool {
        if cfg!(test) {
            return false;
        }
        {
            let Some((permissions, revision)) = self
                .shared
                .permissions_since(self.shared_permissions_revision)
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
    }
}
