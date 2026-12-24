// SPDX-License-Identifier: GPL-3.0-only

//! Applies launch data after the storage worker finishes loading nonessential profile files.

use super::AppState;

impl AppState {
    pub(crate) fn check_for_upgrade(&self, window: elaris_ui::AppHandle<Self>) {
        if self.setup.is_some() || self.browser.private || !self.browser.engine_ready() {
            return;
        }
        if let Some(storage) = &self.storage {
            let profile = self.window_profile();
            storage.record_launch(env!("ELARIS_BUILD_VERSION"), move || {
                window.update(move |state, tx| {
                    if state.window_profile() == profile && !state.browser.private {
                        state.open_release_notes(tx);
                    }
                });
            });
        }
    }

    pub(super) fn open_release_notes(&mut self, tx: &mut elaris_ui::Tx) {
        let url = concat!(
            "https://www.elarisbrowser.com/changelog#v",
            env!("ELARIS_BUILD_VERSION")
        );
        let existing = self
            .browser
            .tabs()
            .iter()
            .find(|tab| tab.url == url)
            .map(crate::tab::Tab::id);
        if let Some(tab) = existing {
            self.activate(tab);
        } else if self.open_tab_in_front(url).is_err() {
            return;
        }
        self.omnibox.close();
        self.focus_after_navigation(tx);
    }

    pub(crate) fn poll_startup_data(&mut self) -> bool {
        #[cfg(not(test))]
        {
            let Some(storage) = self.storage.clone() else {
                return false;
            };
            let Some(data) = storage.take_startup_data() else {
                return false;
            };

            let downloads = std::sync::Arc::unwrap_or_clone(data.download_history);
            let persist_downloads = self.shared.apply_startup_download_history(downloads);
            self.bookmarks.shared_list().apply_startup(data.bookmarks);
            self.passport.apply_startup(data.passport);
            storage.mark_startup_data_applied();
            if persist_downloads {
                self.shared
                    .persist_download_history(&storage, &self.browser);
            }
            true
        }
        #[cfg(test)]
        false
    }
}
