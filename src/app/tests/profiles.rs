// SPDX-License-Identifier: GPL-3.0-only

//! Windows follow the settings and permissions of their own profile and no other.

use super::*;
use crate::profiles::ProfileShared;
use elaris_core::permissions::{PermissionKind, PermissionState};

const ORIGIN: &str = "https://example.test";

#[test]
fn windows_of_one_profile_follow_its_settings() {
    let profile = ProfileShared::detached();
    let mut first = AppState::new_in(&profile, None);
    let mut second = AppState::new_in(&profile, None);
    assert!(!second.sync_shared_settings());
    let confirm = !first.settings.confirm_quit;
    first.set_confirm_quit(confirm);
    assert!(second.sync_shared_settings());
    assert_eq!(second.settings.confirm_quit, confirm);
}

#[test]
fn windows_of_another_profile_do_not_follow_them() {
    let mut first = AppState::new_in(&ProfileShared::detached(), None);
    let mut other = AppState::new_in(&ProfileShared::detached(), None);
    let original = other.settings.confirm_quit;
    first.set_confirm_quit(!first.settings.confirm_quit);
    assert!(!other.sync_shared_settings());
    assert_eq!(other.settings.confirm_quit, original);
}

#[test]
fn permission_decisions_stay_inside_their_profile() {
    let profile = ProfileShared::detached();
    let mut first = AppState::new_in(&profile, None);
    let mut same = AppState::new_in(&profile, None);
    let mut other = AppState::new_in(&ProfileShared::detached(), None);

    first.save_permission_choice(
        ORIGIN.into(),
        PermissionKind::Camera,
        PermissionState::Block,
    );
    other.save_permission_choice(
        ORIGIN.into(),
        PermissionKind::Camera,
        PermissionState::Allow,
    );

    assert!(same.sync_shared_permissions());
    assert_eq!(
        same.permission_store.state(ORIGIN, PermissionKind::Camera),
        PermissionState::Block
    );
    assert!(!first.sync_shared_permissions());
    assert_eq!(
        first.permission_store.state(ORIGIN, PermissionKind::Camera),
        PermissionState::Block
    );
    assert_eq!(
        other.permission_store.state(ORIGIN, PermissionKind::Camera),
        PermissionState::Allow
    );
}

/// A window of `profile` whose storage is the profile's own directory.
fn window_with_storage(
    profile: &std::sync::Arc<ProfileShared>,
    root: &std::path::Path,
    url: &str,
) -> (
    AppState,
    std::sync::Arc<crate::storage::Storage>,
    elaris_core::paths::Paths,
) {
    let paths = elaris_core::paths::Paths::for_profile_root(root);
    paths.create_directories().unwrap();
    let storage = std::sync::Arc::new(crate::storage::Storage::open(paths.clone()).unwrap());
    let mut state = AppState::new_in(profile, Some(url));
    state.storage = Some(std::sync::Arc::clone(&storage));
    (state, storage, paths)
}

fn saved_urls(paths: &elaris_core::paths::Paths) -> Vec<String> {
    let raw = std::fs::read_to_string(&paths.session_file).unwrap_or_default();
    let file: serde_json::Value = serde_json::from_str(&raw).unwrap_or_default();
    file["windows"]
        .as_array()
        .into_iter()
        .flatten()
        .flat_map(|window| window["tabs"].as_array().into_iter().flatten())
        .filter_map(|tab| tab["url"].as_str().map(str::to_owned))
        .collect()
}

#[test]
fn a_profile_saves_only_its_own_windows() {
    let root = tempfile::tempdir().unwrap();
    let (first_profile, second_profile) = (ProfileShared::detached(), ProfileShared::detached());
    let (mut first, first_storage, first_paths) = window_with_storage(
        &first_profile,
        &root.path().join("first"),
        "https://first.example/",
    );
    let (mut second, second_storage, second_paths) = window_with_storage(
        &second_profile,
        &root.path().join("second"),
        "https://second.example/",
    );
    first.persist_session_if_changed();
    second.persist_session_if_changed();
    first_storage.flush_on_close().unwrap();
    second_storage.flush_on_close().unwrap();

    assert_eq!(saved_urls(&first_paths), ["https://first.example/"]);
    assert_eq!(saved_urls(&second_paths), ["https://second.example/"]);
}
