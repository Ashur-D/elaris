// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use crate::storage::{Paths, Storage};
use elaris_session::SessionTab;
use elaris_ui::Mods;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

static NEXT_STORAGE_STRESS: AtomicU64 = AtomicU64::new(1);

mod dividers;
mod folder_restore;
mod last_closed_window;
mod pane_drag;
mod restore;
mod space_restore;
mod split_preview;
mod split_restore;
mod window_saves;

fn closed_window_storage(label: &str) -> (std::path::PathBuf, Paths, Arc<Storage>) {
    let id = NEXT_STORAGE_STRESS.fetch_add(1, Ordering::Relaxed);
    let root = std::env::temp_dir().join(format!(
        "elaris-closed-poll-{label}-{}-{id}",
        std::process::id()
    ));
    let paths = Paths {
        application_dir: root.clone(),
        profile_dir: root.join("profile"),
        history_file: root.join("history.sqlite"),
        session_file: root.join("session.json"),
        download_history_file: root.join("downloads.json"),
        bookmarks_file: root.join("bookmarks.toml"),
        passport_file: root.join("passport.json"),
        config_file: root.join("config.toml"),
    };
    let storage = Arc::new(Storage::open(paths.clone()).expect("open storage"));
    (root, paths, storage)
}

fn window_with_tabs(storage: &Arc<Storage>, prefix: &str) -> AppState {
    let mut state = AppState::new(Some(&format!("https://{prefix}-a.example/")));
    state.storage = Some(Arc::clone(storage));
    state
        .browser
        .open_tab(&format!("https://{prefix}-b.example/"))
        .expect("open second tab");
    state.persist_session_if_changed();
    state
}

/// Drops a window's registry entry without writing, so one test's windows never reach the next.
fn forget_registered(id: u64) {
    crate::profiles::ProfileShared::for_test_window()
        .sessions()
        .remove(id);
}

fn restored_urls(paths: &Paths) -> (bool, Vec<String>) {
    let raw = std::fs::read_to_string(&paths.session_file).expect("read session file");
    let file: serde_json::Value = serde_json::from_str(&raw).expect("parse session file");
    let urls = file["windows"]
        .as_array()
        .expect("windows array")
        .iter()
        .flat_map(|window| window["tabs"].as_array().expect("tabs array"))
        .map(|tab| tab["url"].as_str().expect("tab url").to_owned())
        .collect();
    (file["restore_on_launch"] == true, urls)
}

fn registry_has(id: u64) -> bool {
    registered_session_is_empty(id).is_some()
}

fn registered_session_is_empty(id: u64) -> Option<bool> {
    crate::profiles::ProfileShared::for_test_window()
        .sessions()
        .get(id)
        .map(|session| session.tabs.is_empty())
}

fn assert_no_zero_tab_window(file: &serde_json::Value, raw: &str) {
    let windows = file["windows"].as_array().expect("windows array");
    assert!(
        windows
            .iter()
            .all(|w| !w["tabs"].as_array().expect("tabs array").is_empty()),
        "{raw}"
    );
}

/// Registers `id` as an open window, the way `queue_browser_window` does for a real one.
fn register_test_window(id: u64) {
    let app = elaris_ui::App::new(crate::app_spec(AppState::new_window, false))
        .init(AppState::new_window);
    let window = elaris_ui::open_window(elaris_ui::WindowSpec::from_app(
        format!("session-test-{id}"),
        app,
    ));
    crate::app::register_window(id, window);
}
