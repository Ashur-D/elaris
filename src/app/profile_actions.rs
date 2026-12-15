// SPDX-License-Identifier: GPL-3.0-only

//! Creating, renaming, deleting and opening windows of profiles, from Settings.
//!
//! Every operation goes through the process's profiles, which refuse what this build does not
//! admit. The interface hides these controls in such a build, but hiding is not what stops them.

use elaris_core::context::ProfileId;
use elaris_core::profiles::ProfileInfo;

use super::AppState;
use crate::profiles;

impl AppState {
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

    /// Brings a window of `id` forward, or opens one when it has none. No window changes
    /// profile: a window keeps the identity it was made with.
    pub(crate) fn switch_to_profile(&mut self, id: ProfileId) {
        if super::focus_window_of(id) {
            self.profile_error = None;
        } else {
            self.open_profile_window(id);
        }
    }

    /// The stored colour of `id`, so changing its icon keeps it.
    pub(crate) fn profile_color_token(&self, id: ProfileId) -> Option<String> {
        self.profile_directory
            .iter()
            .find(|profile| profile.id == id)
            .and_then(|profile| profile.color.clone())
    }

    /// The stored icon of `id`, so changing its colour keeps it.
    pub(crate) fn profile_icon_token(&self, id: ProfileId) -> Option<String> {
        self.profile_directory
            .iter()
            .find(|profile| profile.id == id)
            .and_then(|profile| profile.icon.clone())
    }

    /// Sets the colour and icon `id` is shown with, in every window.
    pub(crate) fn set_profile_look(
        &mut self,
        id: ProfileId,
        color: Option<&str>,
        icon: Option<&str>,
    ) {
        let result = profiles::opened()
            .ok_or_else(|| "profiles are not open".to_owned())
            .and_then(|host| {
                host.set_appearance(id, color, icon)
                    .map_err(|error| error.to_string())
            });
        self.finish_profile_operation(result, false);
        self.sync_profile_directory();
    }

    /// The profile this window belongs to for life.
    pub(crate) fn window_profile(&self) -> ProfileId {
        self.engine_owner().profile
    }

    /// Makes a profile named by the profile name field, then clears the field.
    pub(crate) fn create_profile(&mut self) {
        let name = self.profile_name.text.trim().to_owned();
        let result = profiles::opened()
            .ok_or_else(|| "profiles are not open".to_owned())
            .and_then(|host| host.create(&name).map_err(|error| error.to_string()));
        self.finish_profile_operation(result.map(|_| ()), true);
        self.sync_profile_directory();
    }

    /// Renames `id` to the profile name field's text.
    pub(crate) fn rename_profile(&mut self, id: ProfileId) {
        let name = self.profile_name.text.trim().to_owned();
        let result = profiles::opened()
            .ok_or_else(|| "profiles are not open".to_owned())
            .and_then(|host| host.rename(id, &name).map_err(|error| error.to_string()));
        self.finish_profile_operation(result, true);
        self.sync_profile_directory();
    }

    /// Asks to delete `id`: the settings page then says what goes and waits for confirmation.
    pub(crate) fn ask_delete_profile(&mut self, id: ProfileId) {
        self.profile_error = None;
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
        self.finish_profile_operation(result, false);
        self.sync_profile_directory();
    }

    /// Opens a window of `id`, whose settings, history and website data are its own.
    pub(crate) fn open_profile_window(&mut self, id: ProfileId) {
        let result = crate::open_browser_window_for_profile(id);
        self.finish_profile_operation(result, false);
    }

    fn finish_profile_operation(&mut self, result: Result<(), String>, clear_name: bool) {
        match result {
            Ok(()) => {
                self.profile_error = None;
                if clear_name {
                    self.profile_name.clear();
                }
            }
            Err(error) => self.profile_error = Some(error),
        }
    }
}
