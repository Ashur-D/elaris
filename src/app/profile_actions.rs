// SPDX-License-Identifier: GPL-3.0-only

//! Creating, renaming, deleting and opening windows of profiles, from Settings.
//!
//! Every operation goes through the process's profiles.

use elaris_core::context::ProfileId;
use elaris_core::profiles::ProfileInfo;
use elaris_core::settings::ProfileSwitchMode;
use elaris_ui::{Tx, WindowHandle};
use std::time::{Duration, Instant};

use super::AppState;
use crate::profiles;

pub(super) enum ProfileSwitch {
    Approved(ProfileId),
    WaitingForWindow(WindowHandle, Instant),
}

impl AppState {
    pub(crate) fn profile_dialog(
        &self,
        action: impl FnOnce(&mut Self, elaris_ui::FileDialogResult, &mut Tx) + 'static,
    ) -> impl FnOnce(&mut Self, elaris_ui::FileDialogResult, &mut Tx) + 'static {
        let owner = self.window_profile();
        move |state, result, tx| {
            if state.window_profile() == owner {
                action(state, result, tx);
            }
        }
    }

    /// Every profile, the default first, as last read. Empty when profiles are not open.
    pub(crate) fn profile_list(&self) -> &[ProfileInfo] {
        &self.profile_directory
    }

    /// Reads the profiles again when any window changed them. Cheap when nothing did.
    pub(crate) fn sync_profile_directory(&mut self) -> bool {
        let revision = profiles::directory_revision();
        if revision == self.profile_directory_revision && !self.profile_directory.is_empty() {
            return false;
        }
        self.profile_directory_revision = revision;
        let Some(listed) = profiles::opened().and_then(|host| host.list().ok()) else {
            return false;
        };
        let changed = listed != self.profile_directory;
        if changed {
            let present = |id| listed.iter().any(|profile| profile.id == id);
            self.profile_actions_menu = self.profile_actions_menu.filter(|id| present(*id));
            self.profile_delete_confirm = self.profile_delete_confirm.filter(|id| present(*id));
            if self.profile_editor && self.profile_target.is_some_and(|id| !present(id)) {
                self.close_profile_editor();
                self.profile_error = Some("This profile was removed in another window.".into());
            }
        }
        self.profile_directory = listed;
        changed
    }

    /// The registry's record of this window's own profile.
    pub(crate) fn window_profile_info(&self) -> Option<&ProfileInfo> {
        let own = self.window_profile();
        self.profile_directory
            .iter()
            .find(|profile| profile.id == own)
    }

    /// Whether `id` has an ordinary window open now.
    pub(crate) fn profile_has_windows(&self, id: ProfileId) -> bool {
        super::open_windows_of(id) > 0
    }

    pub(crate) fn switch_to_profile(&mut self, id: ProfileId, tx: &mut Tx) {
        if id == self.window_profile()
            || self.profile_switch.is_some()
            || !self.closing_tabs.is_empty()
        {
            return;
        }
        self.profile_error = None;
        if self.settings.profile_switch_mode == ProfileSwitchMode::NewWindow
            || self.browser.private
            || self.mini
        {
            match self.prepare_profile(id, None) {
                Ok(next) => {
                    let (window, _) = crate::queue_browser_window(next, None);
                    if self.settings.close_previous_window && !self.browser.private && !self.mini {
                        self.profile_switch =
                            Some(ProfileSwitch::WaitingForWindow(window, Instant::now()));
                    }
                }
                Err(error) => self.profile_switch_failed(error, tx),
            }
        } else if !self.session_persistence_blocked() {
            let tabs = self
                .browser
                .tabs()
                .iter()
                .map(crate::tab::Tab::id)
                .collect();
            self.begin_close(tabs, super::tabs::CloseAction::SwitchProfile(id));
        }
    }

    /// Profiles can be switched where Settings, which shows `profile_error`, is not on screen.
    fn profile_switch_failed(&mut self, error: String, tx: &mut Tx) {
        self.toasts.show(tx, error.as_str());
        self.profile_error = Some(error);
    }

    fn prepare_profile(&self, id: ProfileId, reuse: Option<u64>) -> Result<Self, String> {
        let host = profiles::opened().ok_or("Profiles are unavailable.")?;
        self.prepare_profile_in(host, id, reuse)
    }

    pub(super) fn prepare_profile_in(
        &self,
        host: &profiles::Profiles,
        id: ProfileId,
        reuse: Option<u64>,
    ) -> Result<Self, String> {
        let lease = host
            .registry()
            .acquire(id)
            .map_err(|error| error.to_string())?;
        let services = host
            .services(lease.id())
            .map_err(|error| error.to_string())?;
        if reuse.is_some() {
            if self.session_persistence_blocked()
                || super::transfer::in_progress()
                || self.browser.has_unfinished_downloads()
            {
                return Err(
                    "Finish active transfers before switching profiles in this window.".into(),
                );
            }
            let storage = self
                .storage
                .as_ref()
                .ok_or("Cannot save the current profile.")?;
            let session = self.session_snapshot();
            let mut windows = self.shared.sessions();
            let mut staged = windows.clone();
            staged.store(self.window_id, session);
            if super::open_windows_of(self.window_profile()) > 1 {
                staged.remove(self.window_id);
            } else {
                staged.close_final(self.window_id);
            }
            storage.commit_merged_session(staged.snapshot())?;
            *windows = staged;
        }
        Ok(Self::profile_window(services, reuse))
    }

    pub(super) fn poll_profile_switch(&mut self, tx: &mut Tx) -> bool {
        match self.profile_switch.take() {
            None => return false,
            Some(ProfileSwitch::WaitingForWindow(window, started)) => {
                if window.is_ready() {
                    self.confirm_window_close(tx);
                } else if started.elapsed() < Duration::from_secs(10) {
                    self.profile_switch = Some(ProfileSwitch::WaitingForWindow(window, started));
                    tx.wake_after(Duration::from_millis(50));
                    return false;
                } else {
                    self.profile_error = Some("The new window did not become ready.".into());
                }
            }
            Some(ProfileSwitch::Approved(id)) => {
                match self.prepare_profile(id, Some(self.window_id)) {
                    Ok(next) => self.install_profile(next, tx),
                    Err(error) => self.profile_switch_failed(error, tx),
                }
            }
        }
        true
    }

    pub(super) fn install_profile(&mut self, mut next: Self, tx: &mut Tx) {
        self.filter_file_import.cancel();
        super::detach::closing(self);
        super::cross_window_drag::clear(self.window_id);
        self.release_bookmark_fetches();
        if let Some(storage) = &self.storage {
            storage.history().forget_window(self.window_id);
        }
        next.dropdown_generation = self.dropdown_generation.wrapping_add(1);
        next.browser.inherit_window_display(&self.browser);
        let waker = self.window_waker.take();
        self.browser.close_window_views();
        *self = next;
        self.sync_profile_directory();
        if let Some(waker) = waker {
            super::lifecycle::start_profile_workers(self, waker);
        }
        crate::restore_additional_windows(self);
        let focus = if self.omnibox.open {
            "omnibox-input"
        } else {
            crate::ui::viewport::focus_key(&self.browser)
        };
        tx.focus_when_shown(focus, false);
    }

    pub(crate) fn window_profile(&self) -> ProfileId {
        self.engine_owner().profile
    }

    pub(crate) fn edit_profile(&mut self, profile: Option<ProfileInfo>) {
        self.profile_picker_open = profile.is_some();
        self.profile_actions_menu = None;
        self.profile_delete_confirm = None;
        self.profile_error = None;
        self.profile_target = profile.as_ref().map(|p| p.id);
        self.profile_name = elaris_ui::TextEdit::new(profile.as_ref().map_or("", |p| &p.name));
        self.profile_color = profile.as_ref().and_then(|p| p.color.clone());
        self.profile_icon = profile.and_then(|p| p.icon);
        if self.profile_target.is_none() {
            let palette = elaris_core::appearance::AccentColor::ALL;
            self.profile_color = Some(
                palette[self.profile_directory.len() % palette.len()]
                    .config_key()
                    .into(),
            );
        }
        self.profile_editor = true;
    }

    pub(crate) fn close_profile_editor(&mut self) {
        self.profile_editor = false;
        self.profile_error = None;
        self.profile_name.clear();
    }

    pub(crate) fn save_profile(&mut self) {
        let name = self.profile_name.text.trim();
        if name.is_empty() {
            self.profile_error = Some("Enter a profile name.".into());
            return;
        }
        let result = profiles::opened()
            .ok_or_else(|| "Profiles are unavailable.".to_owned())
            .and_then(|host| {
                host.save_details(
                    self.profile_target,
                    name,
                    self.profile_color.as_deref(),
                    self.profile_icon.as_deref(),
                )
                .map_err(|error| error.to_string())
            });
        if result.is_ok() {
            self.close_profile_editor();
        }
        self.profile_error = result.err();
        self.sync_profile_directory();
    }

    /// Asks to delete `id`: the settings page then says what goes and waits for confirmation.
    pub(crate) fn ask_delete_profile(&mut self, id: ProfileId) {
        self.profile_error = None;
        self.profile_actions_menu = None;
        self.profile_delete_confirm = Some(id);
    }

    pub(crate) fn cancel_delete_profile(&mut self) {
        self.profile_delete_confirm = None;
    }

    /// Deletes `id` once nothing holds it. A profile with an open window says so and stays.
    pub(crate) fn delete_profile(&mut self, id: ProfileId) {
        self.profile_delete_confirm = None;
        let result = profiles::opened()
            .ok_or_else(|| "profiles are not open".to_owned())
            .and_then(|host| host.delete(id).map_err(|error| error.to_string()));
        self.profile_error = result.err();
        self.sync_profile_directory();
    }
}
