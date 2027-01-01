// SPDX-License-Identifier: GPL-3.0-only

use super::AppState;
use crate::browser::Polled;
use elaris_core::context::ProfileId;
use elaris_ui::{FileDialogOptions, LiveRegion, Tx};
use std::path::{Path, PathBuf};

impl AppState {
    /// Rune presents one file dialog per window. Only claim a request when we can show it.
    pub(super) fn poll_download_prompts(&mut self, polled: &mut Polled, tx: &mut Tx) {
        if polled.download_path_rejected {
            let message = "Could not save to that location";
            self.toasts.show(tx, message);
            tx.announce(message, LiveRegion::Polite);
        }
        // A window that already approved can receive a request while another picker is busy.
        #[cfg(target_os = "linux")]
        if super::quit::restarting() && self.browser.choosing_download_path() {
            super::quit::cancel_for_download(self, tx);
        }
        if self.download_dialog_open || tx.file_dialog_busy() {
            return;
        }
        let Some((owner, filename, reply)) = self.browser.take_download_prompt() else {
            return;
        };
        polled.changed = true;
        self.choose_download_path(owner, filename, tx, move |_, destination, _| {
            reply.send(destination);
        });
    }

    pub(crate) fn choose_download_path(
        &mut self,
        owner: ProfileId,
        filename: String,
        tx: &mut Tx,
        answer: impl FnOnce(&mut Self, Option<PathBuf>, &mut Tx) + 'static,
    ) {
        if self.download_dialog_open {
            return;
        }
        // This window may already have approved while another waits on beforeunload.
        #[cfg(target_os = "linux")]
        if super::quit::restarting() {
            super::quit::cancel_for_download(self, tx);
        }
        self.download_dialog_open = true;
        let directory = self
            .download_directory_with(&self.settings_of(owner))
            .unwrap_or_else(|| self.default_download_directory.clone());
        let options = FileDialogOptions {
            title: "Save As".into(),
            directory: Some(directory),
            file_name: Some(
                Path::new(&filename)
                    .file_name()
                    .and_then(|name| name.to_str())
                    .unwrap_or("download")
                    .to_owned(),
            ),
            add_to_recent: !self.browser.private,
            ..Default::default()
        };
        tx.save_file(options, move |state: &mut Self, result, tx| {
            state.download_dialog_open = false;
            let destination = result.unwrap_or_else(|_| {
                let message = "Could not open the Save dialog";
                state.toasts.show(tx, message);
                tx.announce(message, LiveRegion::Polite);
                None
            });
            answer(state, destination, tx);
            tx.wake_after(std::time::Duration::ZERO);
        });
    }
}
