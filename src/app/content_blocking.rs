// SPDX-License-Identifier: GPL-3.0-only

//! User-authored content-blocker subscriptions and rules.

use std::path::Path;
use std::sync::mpsc::{Receiver, TryRecvError};

use crate::shields::Job;
use crate::tab::TabId;
use elaris_core::context::ProfileId;
use elaris_ui::{FileDialogOptions, TextEdit, Tx};

use super::AppState;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Dialog {
    Subscription,
    CustomRules,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Edit {
    Editor,
    /// How many elements of the tab the change hides.
    Hide(TabId, u32),
    Restore(TabId),
    Undo,
}

pub(super) struct FilterSave {
    owner: ProfileId,
    edit: Edit,
    original: String,
    filters: String,
    reply: Receiver<Result<(), String>>,
}

impl AppState {
    pub(crate) fn open_content_blocker_subscription(&mut self) {
        self.content_blocking_url = TextEdit::default();
        self.content_blocking_error = None;
        self.content_blocking_dialog = Some(Dialog::Subscription);
    }

    pub(crate) fn open_custom_content_blocker_rules(&mut self) {
        self.custom_filter_validation.cancel();
        self.filter_editor_original = Some(self.settings.content_blocking.custom_filters.clone());
        self.custom_content_blocker_filters =
            TextEdit::new(self.settings.content_blocking.custom_filters.clone());
        self.content_blocking_error = None;
        self.content_blocking_dialog = Some(Dialog::CustomRules);
    }

    pub(crate) fn close_content_blocking_dialog(&mut self) {
        self.custom_filter_validation.cancel();
        self.filter_editor_original = None;
        self.content_blocking_dialog = None;
        self.content_blocking_error = None;
    }

    pub(crate) fn add_content_blocker_subscription(&mut self, _tx: &mut Tx) {
        let url = self.content_blocking_url.text.trim();
        if url.contains('\0')
            || elaris_core::permissions::PermissionStore::origin(url).is_none()
            || url.chars().any(char::is_whitespace)
        {
            self.content_blocking_error =
                Some("Enter a valid HTTP or HTTPS filter URL.".to_owned());
            return;
        }
        if self.browser.private || !self.shared.shields.submit(Job::Subscribe(url.to_owned())) {
            self.content_blocking_error = Some(
                "Filter subscriptions require a regular browser window with Shields available."
                    .into(),
            );
            return;
        }
        self.content_blocking_dialog = None;
        self.content_blocking_error = None;
    }

    pub(crate) fn open_content_blocker_file(&mut self, tx: &mut Tx) {
        let options = FileDialogOptions {
            title: "Choose Filter List".to_owned(),
            ..Default::default()
        };
        tx.open_file(
            options,
            self.profile_dialog(|state: &mut AppState, result, tx| match result {
                Ok(Some(path)) => {
                    state.filter_file_import.request(path, load_filter_file);
                }
                Ok(None) => {}
                Err(error) => state
                    .toasts
                    .show(tx, format!("Could not open the filter list: {error}")),
            }),
        );
    }

    pub(crate) fn poll_filter_file_import(&mut self, tx: &mut Tx) -> bool {
        let Some(result) = self.filter_file_import.take() else {
            return false;
        };
        match result {
            Ok((name, contents)) => {
                if self.browser.private || !self.shared.shields.submit(Job::Import(name, contents))
                {
                    self.toasts.show(tx, "Could not import the filter list");
                }
            }
            Err(error) => self.toasts.show(tx, error),
        }
        true
    }

    pub(crate) fn custom_filters_changed(&mut self, _tx: &mut Tx) {
        self.custom_filter_validation.cancel();
        self.content_blocking_error = None;
    }

    pub(crate) fn save_custom_content_blocker_rules(&mut self, _tx: &mut Tx) {
        if self.element_pending() {
            return;
        }
        let filters = self.custom_content_blocker_filters.text.clone();
        if filters.len() > elaris_core::settings::MAX_CUSTOM_CONTENT_BLOCKER_FILTERS_BYTES {
            self.content_blocking_error = Some("Custom filters must not exceed 4 MiB.".to_owned());
            return;
        }
        if filters.contains('\0') {
            self.content_blocking_error =
                Some("Custom filters cannot contain a NUL character.".to_owned());
            return;
        }
        let added = self.element_review().map(|review| review.added());
        self.custom_filter_validation
            .request(filters, move |filters| {
                let result = if let Some(added) = added {
                    elaris_core::shields::prepare_rules(&filters).and_then(|prepared| {
                        let applies =
                            |rule: &String| prepared.rules.lines().any(|line| line == rule);
                        if added.iter().all(applies) {
                            Ok(())
                        } else {
                            Err("The selected element filter could not be applied.".into())
                        }
                    })
                } else {
                    elaris_core::settings::validate_content_blocker_rules(&filters)
                };
                (filters, result)
            });
    }

    pub(crate) fn remove_custom_content_blocker_list(&mut self, identifier: String, tx: &mut Tx) {
        if self.browser.private || !self.shared.shields.submit(Job::Remove(identifier)) {
            self.toasts.show(tx, "Could not remove the filter list");
        }
    }

    pub(crate) fn update_custom_content_blocker_list(&mut self, identifier: String, tx: &mut Tx) {
        if self.browser.private || !self.shared.shields.submit(Job::Update(identifier)) {
            self.toasts.show(tx, "Could not update the filter list");
        }
    }

    pub(crate) fn poll_content_blocker_results(
        &mut self,
        polled: &crate::browser::Polled,
        tx: &mut Tx,
    ) -> bool {
        let mut changed = self.poll_shields(tx) | self.poll_filter_save(tx);
        if polled.engine_restarted {
            self.sync_engine_content_blocking();
        }
        for error in &polled.content_blocker_rules_errors {
            self.toasts
                .show(tx, format!("Custom filters were not applied: {error}"));
            changed = true;
        }
        if let Some((filters, result)) = self.custom_filter_validation.take()
            && self.content_blocking_dialog == Some(Dialog::CustomRules)
        {
            match result {
                Ok(())
                    if self
                        .element_review()
                        .is_some_and(|review| !review.restoring) =>
                {
                    self.recheck_element();
                }
                Ok(()) => self.commit_custom_content_blocker_rules(filters, tx),
                Err(error) => {
                    self.content_blocking_error = Some(format!("Invalid filter rule: {error}"));
                }
            }
            changed = true;
        }
        changed
    }

    pub(super) fn commit_custom_content_blocker_rules(&mut self, filters: String, tx: &mut Tx) {
        let (owner, edit, original) = if let Some(review) = self.element_review() {
            let Some(tab) = self
                .browser
                .active_tab()
                .filter(|tab| self.picking_element(tab.id()))
            else {
                self.cancel_shields_picker();
                return;
            };
            let edit = if review.restoring {
                Edit::Restore(tab.id())
            } else {
                Edit::Hide(tab.id(), review.hides())
            };
            (tab.profile(), edit, review.original.clone())
        } else if let Some(original) = &self.filter_editor_original {
            (self.window_profile(), Edit::Editor, original.clone())
        } else {
            return;
        };
        if original == filters {
            if !matches!(edit, Edit::Hide(..)) {
                self.cancel_shields_picker();
                self.close_content_blocking_dialog();
            } else {
                self.resume_shields_picker(tx);
                self.toasts.show(tx, "This filter already exists");
            }
            return;
        }
        self.write_filters(owner, edit, original, filters, tx);
    }

    fn write_filters(
        &mut self,
        owner: ProfileId,
        edit: Edit,
        original: String,
        filters: String,
        tx: &mut Tx,
    ) {
        let private = self.browser.private;
        let result = if self.filter_save.is_some() || private && edit == Edit::Editor {
            Err("Custom filters cannot be changed right now.".into())
        } else if private {
            self.shared
                .shields
                .replace_private_filters(&original, &filters)
                .map(|()| None)
        } else if self.settings_of(owner).content_blocking.custom_filters != original {
            Err("Filters changed. Review the current rules before trying again.".into())
        } else {
            self.profile_storage(owner)
                .ok_or_else(|| "Configuration storage is unavailable.".to_owned())
                .and_then(|storage| storage.replace_filters(original.clone(), filters.clone()))
                .map(Some)
        };
        match edit {
            Edit::Hide(..) => self.resume_shields_picker(tx),
            Edit::Restore(_) => {
                self.dismiss_element_picker(tx);
            }
            Edit::Editor | Edit::Undo => {}
        }
        match result {
            Ok(reply) => {
                self.filter_undo = match edit {
                    Edit::Hide(id, _) | Edit::Restore(id) => Some((id, None)),
                    _ => None,
                };
                if let Some(reply) = reply {
                    self.filter_save = Some(FilterSave {
                        owner,
                        edit,
                        original,
                        filters,
                        reply,
                    });
                } else {
                    self.filters_written(owner, edit, original, filters, tx);
                }
            }
            Err(error) => self.filter_write_error(edit, error, tx),
        }
    }

    fn filter_write_error(&mut self, edit: Edit, error: String, tx: &mut Tx) {
        if edit == Edit::Editor && self.filter_editor_original.is_some() {
            self.content_blocking_error = Some(error);
        } else {
            let message = if edit == Edit::Undo {
                "Couldn’t undo the filter change"
            } else {
                "Couldn’t save the element filter"
            };
            self.toasts
                .show(tx, crate::toast::Toast::new(message).detail(error));
        }
    }

    fn poll_filter_save(&mut self, tx: &mut Tx) -> bool {
        let Some(pending) = &self.filter_save else {
            return false;
        };
        let result = match pending.reply.try_recv() {
            Err(TryRecvError::Empty) => return false,
            Err(TryRecvError::Disconnected) => Err("Configuration storage stopped.".into()),
            Ok(result) => result,
        };
        self.filters_saved(result, tx);
        true
    }

    /// Waits for a filter save that a closing window started. Only that window knows of it, so it
    /// has to pass the filters on to the profile's other windows.
    pub(super) fn finish_filter_save(&mut self, tx: &mut Tx) {
        if let Some(pending) = &self.filter_save {
            let result = pending.reply.recv();
            let result = result.unwrap_or_else(|_| Err("Configuration storage stopped.".into()));
            self.filters_saved(result, tx);
        }
    }

    fn filters_saved(&mut self, result: Result<(), String>, tx: &mut Tx) {
        let Some(FilterSave {
            owner,
            edit,
            original,
            filters,
            ..
        }) = self.filter_save.take()
        else {
            return;
        };
        if let Err(error) = result {
            self.filter_undo = None;
            self.filter_write_error(edit, error, tx);
            return;
        }
        self.sync_shared_settings();
        let current = self.as_profile(owner, |state| {
            let active = &mut state.settings.content_blocking.custom_filters;
            if *active != original && *active != filters {
                return false;
            }
            active.clone_from(&filters);
            state.shared.publish_settings(&state.settings);
            true
        });
        if current != Some(true) {
            self.filter_undo = None;
            self.toasts
                .show(tx, "Filters changed again. Check the saved rules.");
            return;
        }
        self.filters_changed_in(owner);
        self.filters_written(owner, edit, original, filters, tx);
    }

    /// Reports a finished filter change, with an undo for the ones the element picker makes.
    fn filters_written(
        &mut self,
        owner: ProfileId,
        edit: Edit,
        original: String,
        filters: String,
        tx: &mut Tx,
    ) {
        let message = match edit {
            Edit::Editor => {
                if owner == self.window_profile()
                    && self.filter_editor_original.as_ref() == Some(&original)
                {
                    if self.custom_content_blocker_filters.text == filters {
                        self.close_content_blocking_dialog();
                    } else {
                        self.filter_editor_original = Some(filters);
                    }
                }
                self.toasts.show(tx, "Custom filters saved");
                return;
            }
            Edit::Undo => {
                self.toasts.show(tx, "Filter change undone");
                return;
            }
            Edit::Hide(_, 1) => "Element hidden".to_owned(),
            Edit::Hide(_, count) => format!("{count} elements hidden"),
            Edit::Restore(_) => "Element filter removed".to_owned(),
        };
        let toast = self.toasts.show_with_id(
            tx,
            crate::toast::Toast::new(message).action("Undo", move |state, tx| {
                state.filter_undo = None;
                state.write_filters(owner, Edit::Undo, filters, original, tx);
            }),
        );
        if let Some((_, id)) = &mut self.filter_undo {
            *id = Some(toast);
        }
    }

    /// Applies the saved filters of `profile` to its pages here.
    fn filters_changed_in(&mut self, profile: ProfileId) {
        if let Ok(Some(owner)) = self.other_services(profile) {
            super::shields::configure(&owner);
            self.send_shields_policy_of(profile);
        } else {
            self.sync_engine_content_blocking();
        }
    }
}

fn read_filter_file(path: &Path) -> Result<String, String> {
    let metadata =
        std::fs::metadata(path).map_err(|error| format!("Could not read filter list: {error}"))?;
    if metadata.len() > elaris_core::settings::MAX_CONTENT_BLOCKER_LIST_BYTES {
        return Err("Filter lists must not exceed 64 MiB".to_owned());
    }
    let contents = std::fs::read_to_string(path)
        .map_err(|error| format!("Could not read filter list as UTF-8: {error}"))?;
    if contents.len() as u64 > elaris_core::settings::MAX_CONTENT_BLOCKER_LIST_BYTES {
        return Err("Filter lists must not exceed 64 MiB".to_owned());
    }
    if contents.contains('\0') {
        return Err("Filter lists cannot contain a NUL character".to_owned());
    }
    Ok(contents)
}

fn load_filter_file(path: std::path::PathBuf) -> Result<(String, String), String> {
    let name = path
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .filter(|name| !name.is_empty())
        .unwrap_or_else(|| "Custom filter list".to_owned());
    let contents = read_filter_file(&path)?;
    elaris_core::settings::validate_content_blocker_rules(&contents)
        .map_err(|error| format!("Invalid filter list: {error}"))?;
    Ok((name, contents))
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::sync::atomic::{AtomicU64, Ordering};

    use super::*;

    static NEXT_TEST_FILE: AtomicU64 = AtomicU64::new(0);

    fn test_file(contents: &[u8]) -> std::path::PathBuf {
        let path = std::env::temp_dir().join(format!(
            "elaris-filter-{}-{}.txt",
            std::process::id(),
            NEXT_TEST_FILE.fetch_add(1, Ordering::Relaxed)
        ));
        fs::write(&path, contents).expect("write filter fixture");
        path
    }

    #[test]
    fn filter_file_load_preserves_name_and_contents() {
        let path = test_file(b"||ads.example^");
        let expected_name = path
            .file_name()
            .expect("test file name")
            .to_string_lossy()
            .into_owned();
        let result = load_filter_file(path.clone()).expect("load filter fixture");
        let _ = fs::remove_file(path);
        assert_eq!(result.0, expected_name);
        assert_eq!(result.1, "||ads.example^");
    }

    #[test]
    fn filter_file_load_rejects_nul_bytes() {
        let path = test_file(b"||ads.example^\0");
        let result = load_filter_file(path.clone());
        let _ = fs::remove_file(path);
        assert!(result.is_err(), "NUL bytes must not reach the engine");
    }

    #[test]
    fn filter_file_load_rejects_unsupported_rules() {
        let path = test_file(b"||ads.example^\n||broken.example^$unknownoption");
        let result = load_filter_file(path.clone());
        let _ = fs::remove_file(path);
        let error = result.expect_err("unsupported rules must not be imported");
        assert!(error.starts_with("Invalid filter list: Line 2:"), "{error}");
    }
}
