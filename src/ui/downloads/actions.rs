// SPDX-License-Identifier: GPL-3.0-only

use crate::app::AppState;
use crate::ui::components::controls;
use crate::ui::icons;
use crate::ui::theme::{self, Theme};
use elaris_core::downloads::{Download, DownloadId, Status};
use elaris_ui::{El, Icon, Tx, row};

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Action {
    Open,
    Reveal,
    Pause,
    Resume,
    Retry,
    Cancel,
    Remove,
}

impl Action {
    pub(super) fn primary(download: &Download) -> Option<Self> {
        match download.status {
            Status::Completed if download.destination.is_some() => Some(Self::Open),
            Status::Paused => Some(Self::Resume),
            _ if download.can_retry() => Some(Self::Retry),
            _ => None,
        }
    }

    pub(super) fn dismiss(download: &Download) -> Self {
        if download.status.is_active() {
            Self::Cancel
        } else {
            Self::Remove
        }
    }

    pub(super) fn run(self, state: &mut AppState, id: DownloadId, tx: &mut Tx) {
        let result = match self {
            Self::Open => state.browser.open_download(id),
            Self::Reveal => state.browser.reveal_download(id),
            Self::Pause => state.browser.pause_download(id),
            Self::Resume => state.browser.resume_download(id),
            Self::Retry if state.settings.ask_download_location => {
                let owner = state.browser.downloads_owner();
                state.browser.download(id).map(|download| {
                    state.choose_download_path(
                        owner,
                        download.filename,
                        tx,
                        move |state, path, tx| {
                            if path.is_some()
                                && state.browser.downloads_owner() == owner
                                && state.browser.retry_download_to(id, path).is_err()
                            {
                                Self::Retry.show_error(state, tx);
                            }
                        },
                    );
                })
            }
            Self::Retry => state.browser.retry_download(id).map(drop),
            Self::Cancel => state.browser.cancel_download(id),
            Self::Remove => super::panel::remove(state, id, tx),
        };
        if result.is_err() {
            self.show_error(state, tx);
        }
    }

    fn show_error(self, state: &mut AppState, tx: &mut Tx) {
        let message = match self {
            Self::Open => "Could not open the file",
            Self::Reveal => "Could not show the file in its folder",
            Self::Pause => "Could not pause the download",
            Self::Resume => "Could not resume the download",
            Self::Retry => "Could not retry the download",
            Self::Cancel => "Could not cancel the download",
            Self::Remove => "Could not remove the download from the list",
        };
        state.toasts.show(tx, message);
        tx.announce(message, elaris_ui::LiveRegion::Polite);
    }

    fn offered(download: &Download) -> impl Iterator<Item = Self> {
        let first = if download.can_pause() {
            Some(Self::Pause)
        } else {
            Self::primary(download)
        };
        let reveal = (first == Some(Self::Open)).then_some(Self::Reveal);
        [first, reveal, Some(Self::dismiss(download))]
            .into_iter()
            .flatten()
    }

    fn face(self) -> (&'static str, &'static Icon) {
        match self {
            Self::Open => ("Open file", &icons::OPEN),
            Self::Reveal => ("Reveal in file manager", &icons::FOLDER),
            Self::Pause => ("Pause download", &icons::PAUSE),
            Self::Resume => ("Resume download", &icons::RESUME),
            Self::Retry => ("Retry download", &icons::RELOAD),
            Self::Cancel => ("Cancel download", &icons::CLOSE),
            Self::Remove => ("Remove from list", &icons::CLOSE),
        }
    }

    fn key(self, scope: &str, id: DownloadId) -> String {
        format!("{scope}-action-{}-{}", id.get(), self.face().0)
    }

    pub(super) fn has_panel_button(download: &Download, key: &str) -> bool {
        Self::offered(download).any(|action| action.key("download", download.id) == key)
    }

    fn button(self, state: &AppState, id: DownloadId, theme: &Theme, scope: &str) -> El {
        let (label, glyph) = self.face();
        let key = self.key(scope, id);
        let button = controls::icon_button_style(&key, label, glyph, theme::DOWNLOAD_ACTION, theme)
            .on_press_tx(move |state: &mut AppState, tx| self.run(state, id, tx));
        hoverable(button, state, key, theme)
    }
}

pub(super) fn buttons(state: &AppState, download: &Download, theme: &Theme, scope: &str) -> El {
    row()
        .key(format!("{scope}-actions-{}", download.id.get()))
        .gap(2.0)
        .children(
            Action::offered(download).map(|action| action.button(state, download.id, theme, scope)),
        )
}

/// Paints a button's hover from state so the panel's glass copy shows it too.
fn hoverable(element: El, state: &AppState, key: String, theme: &Theme) -> El {
    let element = if state.downloads_shelf.hovered_button.as_deref() == Some(key.as_str()) {
        element.fill(theme.hover)
    } else {
        element
    };
    element.on_hover_change(move |state: &mut AppState, inside, tx| {
        let slot = &mut state.downloads_shelf.hovered_button;
        if inside {
            *slot = Some(key.clone());
        } else if slot.as_deref() == Some(key.as_str()) {
            *slot = None;
        } else {
            return;
        }
        tx.animated();
    })
}
