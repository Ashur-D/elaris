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
    /// Every profile, the default first. Empty when profiles are not open or cannot be read.
    pub(crate) fn profile_list(&self) -> Vec<ProfileInfo> {
        profiles::opened()
            .and_then(|host| host.list().ok())
            .unwrap_or_default()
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
    }

    /// Renames `id` to the profile name field's text.
    pub(crate) fn rename_profile(&mut self, id: ProfileId) {
        let name = self.profile_name.text.trim().to_owned();
        let result = profiles::opened()
            .ok_or_else(|| "profiles are not open".to_owned())
            .and_then(|host| host.rename(id, &name).map_err(|error| error.to_string()));
        self.finish_profile_operation(result, true);
    }

    /// Deletes `id` once nothing holds it. A profile with an open window says so and stays.
    pub(crate) fn delete_profile(&mut self, id: ProfileId) {
        let result = profiles::opened()
            .ok_or_else(|| "profiles are not open".to_owned())
            .and_then(|host| host.delete(id).map_err(|error| error.to_string()));
        self.finish_profile_operation(result, false);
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
