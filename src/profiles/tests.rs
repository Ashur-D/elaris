// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use elaris_core::permissions::{PermissionKind, PermissionState};
use elaris_core::settings::Settings;

fn host_in(dir: &std::path::Path) -> Profiles {
    Profiles::open(Paths::for_profile_root(dir)).unwrap()
}

#[test]
fn profiles_hold_their_own_settings_permissions_and_downloads() {
    let dir = tempfile::tempdir().unwrap();
    let profiles = host_in(dir.path());
    let other = profiles.registry().create("Other").unwrap();
    let first = profiles.services(ProfileId::DEFAULT).unwrap();
    let second = profiles.services(other).unwrap();
    assert!(!Arc::ptr_eq(first.shared(), second.shared()));
    assert_ne!(first.paths(), second.paths());

    let (mut settings, revision) = first.shared().settings(Settings::default());
    settings.confirm_quit = !settings.confirm_quit;
    first.shared().publish_settings(&settings);
    assert!(first.shared().settings_since(revision).is_some());
    let (untouched, _) = second.shared().settings(Settings::default());
    assert_eq!(untouched, Settings::default());
    assert!(second.shared().settings_since(0).is_none());

    // The same origin carries opposite decisions in each profile.
    let origin = "https://example.test";
    let (mut blocked, _) = first.shared().permissions(Default::default());
    blocked.set(origin, PermissionKind::Camera, PermissionState::Block);
    first.shared().publish_permissions(&blocked);
    let (allowed_store, _) = second.shared().permissions(Default::default());
    assert_eq!(
        allowed_store.state(origin, PermissionKind::Camera),
        PermissionState::Ask
    );
    assert!(!Arc::ptr_eq(
        &first.shared().downloads(),
        &second.shared().downloads()
    ));
}

#[test]
fn services_are_shared_while_held_and_released_afterwards() {
    let dir = tempfile::tempdir().unwrap();
    let profiles = host_in(dir.path());
    let id = profiles.registry().create("Transient").unwrap();
    let first = profiles.services(id).unwrap();
    assert!(Arc::ptr_eq(&first, &profiles.services(id).unwrap()));
    assert_eq!(
        profiles.registry().delete(id).unwrap_err().kind(),
        io::ErrorKind::WouldBlock
    );
    drop(first);
    profiles.registry().delete(id).unwrap();
    assert!(
        profiles.services(id).is_err(),
        "no fallback to another profile"
    );
}

#[test]
fn a_fenced_or_unknown_profile_never_opens() {
    let dir = tempfile::tempdir().unwrap();
    let profiles = host_in(dir.path());
    let held = profiles.registry().create("Held").unwrap();
    let lease = profiles.registry().acquire(held).unwrap();
    let _ = profiles.registry().delete(held);
    assert!(profiles.services(held).is_err());
    drop(lease);
    let gone = profiles.registry().create("Gone").unwrap();
    profiles.registry().delete(gone).unwrap();
    assert!(profiles.services(gone).is_err());
}

#[test]
fn a_build_that_does_not_admit_profiles_creates_none() {
    let dir = tempfile::tempdir().unwrap();
    let profiles = host_in(dir.path());
    let _closed = crate::admission::set_for_test(false);
    let error = profiles.create("Other").unwrap_err();
    assert_eq!(error.kind(), io::ErrorKind::PermissionDenied);
    assert_eq!(profiles.list().unwrap().len(), 1, "only the default exists");
}

#[test]
fn profiles_are_created_renamed_and_deleted_while_another_stays_live() {
    let dir = tempfile::tempdir().unwrap();
    let profiles = host_in(dir.path());
    let _open = crate::admission::set_for_test(true);
    let work = profiles.create("Work").unwrap();
    let home = profiles.create("Home").unwrap();
    profiles.rename(work, "Office").unwrap();
    let names: Vec<_> = profiles
        .list()
        .unwrap()
        .into_iter()
        .map(|p| p.name)
        .collect();
    assert!(names.contains(&"Office".to_owned()) && names.contains(&"Home".to_owned()));

    let live = profiles.services(home).unwrap();
    let held = profiles.services(work).unwrap();
    // A profile someone holds cannot be deleted from under them.
    assert!(profiles.delete(work).is_err());
    drop(held);
    profiles.delete(work).unwrap();
    assert!(
        profiles.services(work).is_err(),
        "a deleted profile never loads again"
    );
    assert_eq!(live.id(), home, "the other profile kept running");
    assert!(profiles.delete(ProfileId::DEFAULT).is_err());
}
