// SPDX-License-Identifier: GPL-3.0-only

use std::sync::{Arc, mpsc};
use std::time::Duration;

use super::*;
use elaris_bookmark_import::Node;

fn start_import(state: &mut AppState) -> mpsc::Receiver<()> {
    let (wake, events) = mpsc::channel();
    state.bookmark_import.set_waker(Arc::new(move || {
        let _ = wake.send(());
    }));
    let destination = state.import_destination();
    state.bookmark_import.start("Zen", false, destination, || {
        let mut data = Loaded {
            name: "Zen".into(),
            ..Default::default()
        };
        data.bookmarks.bar.push(Node {
            title: "Imported".into(),
            url: Some("https://imported.test/".into()),
            ..Default::default()
        });
        data.tabs
            .push(OpenTab::new("https://tab.test/", "Tab", TabKind::Regular, "").unwrap());
        Ok(data)
    });
    events
}

#[test]
fn quit_waits_for_a_closed_windows_import_before_the_writer_lock() {
    let _registry = crate::app::tests::session_registry_guard();
    let dir = tempfile::tempdir().unwrap();
    let paths = crate::storage::Paths::for_profile_root(dir.path());
    let storage = Arc::new(Storage::open(paths.clone()).unwrap());
    let mut importing = AppState::new(None);
    let list = importing.bookmarks.shared_list();
    list.apply_startup(storage.take_bookmarks().unwrap());
    importing.storage = Some(storage);
    let mut last_window = AppState::new_in(&crate::profiles::ProfileShared::detached(), None);
    let mut tx = Tx::default();
    let events = start_import(&mut importing);
    events.recv_timeout(Duration::from_secs(5)).unwrap();
    // Drop the initiating window before its worker can even take a snapshot.
    let tree = list.lock();
    assert!(importing.poll_bookmark_import(&mut tx));
    drop(importing);
    SAVES.with_borrow(|jobs| assert!(jobs.iter().any(|job| !job.is_finished())));
    drop(tree);
    crate::app::shut_down(&mut last_window, &mut tx);
    SAVES.with_borrow(|jobs| assert!(jobs.is_empty()));
    let saved = std::fs::read_to_string(&paths.bookmarks_file).unwrap();
    assert!(saved.contains("https://imported.test/"));
    assert_eq!(saved, list.lock().encode_toml());
    assert_eq!(last_window.bookmarks().links().count(), 0);
}

#[test]
fn quit_keeps_accepted_tabs_in_each_windows_session_without_advancing_reads() {
    let _registry = crate::app::tests::session_registry_guard();
    let dir = tempfile::tempdir().unwrap();
    let paths = crate::storage::Paths::for_profile_root(dir.path());
    let storage = Arc::new(Storage::open(paths.clone()).unwrap());
    let mut windows: Vec<_> = ["first", "second", "switched", "profile", "reading"]
        .into_iter()
        .map(|name| {
            let mut state = AppState::new(Some(&format!("https://{name}.test/")));
            state.storage = Some(storage.clone());
            state
        })
        .collect();
    windows[0]
        .bookmarks
        .shared_list()
        .apply_startup(storage.take_bookmarks().unwrap());
    let (engine, fake) = crate::engine::Engine::fake();
    windows[0].browser.connect(engine);
    let mut tx = Tx::default();
    for (index, state) in windows.iter_mut().enumerate() {
        let events = start_import(state);
        events.recv_timeout(Duration::from_secs(5)).unwrap();
        if index != 4 {
            assert!(state.poll_bookmark_import(&mut tx));
        }
    }
    let switched = &mut windows[2];
    let profile = switched.window_profile();
    let space = switched
        .browser
        .create_space("Work", None, None, profile)
        .unwrap();
    assert!(switched.browser.focus_space(space));
    let changed = &mut windows[3].browser;
    let other = crate::profiles::other_profile_id();
    changed.add_profile(other, None);
    changed.set_space_profile(changed.active_space(), other);
    assert_eq!(changed.active_profile(), other);
    for state in &mut windows {
        crate::app::shut_down(state, &mut tx);
    }
    assert!(windows[4].bookmark_import.work.take().is_some());
    assert!(!fake.commands.try_iter().any(|command| matches!(command,
        crate::engine::Command::View(_, crate::engine::ViewCommand::Load(url)) if url == "https://tab.test/"
    )));
    let saved = elaris_session::read(&std::fs::read(paths.session_file).unwrap()).unwrap();
    assert!(saved.restore_on_launch);
    assert_eq!(saved.windows.len(), windows.len());
    let mut imported: Vec<_> = saved
        .windows
        .iter()
        .filter(|session| {
            session
                .tabs
                .iter()
                .any(|tab| tab.url == "https://tab.test/")
        })
        .map(|session| session.tabs[0].url.as_str())
        .collect();
    imported.sort_unstable();
    assert_eq!(imported, ["https://first.test/", "https://second.test/"]);
}

#[test]
fn closing_the_last_window_keeps_accepted_tabs_before_views_are_cleared() {
    let _registry = crate::app::tests::session_registry_guard();
    let dir = tempfile::tempdir().unwrap();
    let paths = crate::storage::Paths::for_profile_root(dir.path());
    let storage = Arc::new(Storage::open(paths.clone()).unwrap());
    let mut state = AppState::new(Some("https://existing.test/"));
    let list = state.bookmarks.shared_list();
    list.apply_startup(storage.take_bookmarks().unwrap());
    state.storage = Some(storage);
    let mut tx = Tx::default();
    let events = start_import(&mut state);
    events.recv_timeout(Duration::from_secs(5)).unwrap();
    let tree = list.lock();
    assert!(state.poll_bookmark_import(&mut tx));
    crate::app::window_closed(&mut state, &mut tx);
    drop(tree);
    crate::app::shut_down(&mut state, &mut tx);
    let saved = elaris_session::read(&std::fs::read(paths.session_file).unwrap()).unwrap();
    assert_eq!(saved.windows.len(), 1);
    let urls: Vec<_> = saved.windows[0]
        .tabs
        .iter()
        .map(|tab| tab.url.as_str())
        .collect();
    assert_eq!(urls, ["https://existing.test/", "https://tab.test/"]);
}

#[test]
fn failed_export_does_not_cancel_a_pending_import_or_lose_its_tabs() {
    let dir = tempfile::tempdir().unwrap();
    let mut ui = elaris_ui::Runtime::new(
        AppState::new(None),
        crate::ui::view,
        (960.0, 640.0),
        elaris_ui::Env::default(),
    );
    let events = start_import(&mut ui.state);
    let mut tx = Tx::default();
    events.recv_timeout(Duration::from_secs(5)).unwrap();
    ui.state.poll_bookmark_import(&mut tx);
    ui.update(AppState::export_bookmarks);
    ui.resolve_file_dialog(Some(dir.path().join("missing/export.html")))
        .unwrap();
    ui.frame(0.0);

    assert!(
        ui.state
            .toasts
            .shown
            .last()
            .unwrap()
            .toast
            .message
            .contains("Couldn't save")
    );
    assert_eq!(ui.state.bookmark_import.running.as_deref(), Some("Zen"));
    assert!(ui.state.bookmark_import.status.is_none());
    events.recv_timeout(Duration::from_secs(5)).unwrap();
    ui.state.poll_bookmark_import(&mut tx);
    let status = ui.state.bookmark_import.status.as_ref().unwrap();
    assert!(!status.failed && !status.from_file);
    assert!(status.message.contains("1 tab and 1 bookmark"));
    assert!(
        ui.state
            .browser
            .tabs()
            .iter()
            .any(|t| t.url == "https://tab.test/")
    );
}

#[test]
fn switching_spaces_during_import_keeps_bookmarks_without_moving_focus_or_tabs() {
    let mut state = AppState::new(None);
    let profile = state.window_profile();
    let other = state
        .browser
        .create_space("Work", None, None, profile)
        .unwrap();
    let events = start_import(&mut state);
    let mut tx = Tx::default();
    events.recv_timeout(Duration::from_secs(5)).unwrap();
    state.poll_bookmark_import(&mut tx);
    assert!(state.browser.focus_space(other));
    events.recv_timeout(Duration::from_secs(5)).unwrap();
    state.poll_bookmark_import(&mut tx);

    assert_eq!(state.browser.active_space(), other);
    assert_eq!(state.bookmarks().links().count(), 1);
    assert!(
        !state
            .browser
            .tabs()
            .iter()
            .any(|t| t.url == "https://tab.test/")
    );
    let status = state.bookmark_import.status.as_ref().unwrap();
    assert!(status.partial && !status.failed);
    assert!(status.message.contains("1 bookmark"));
    assert!(status.message.contains("space changed"));
}

#[test]
fn switching_profiles_after_save_keeps_the_commit_but_does_not_restore_tabs() {
    let dir = tempfile::tempdir().unwrap();
    let profiles =
        crate::profiles::Profiles::open(crate::storage::Paths::for_profile_root(dir.path()))
            .unwrap();
    let home = profiles.services(ProfileId::DEFAULT).unwrap();
    let other = profiles.create("Work").unwrap();
    let work = profiles.services(other).unwrap();
    for services in [&home, &work] {
        services
            .shared()
            .bookmarks(true)
            .apply_startup(services.storage().take_bookmarks().unwrap());
    }
    let mut state = AppState::new_in(home.shared(), None);
    state.storage = Some(Arc::clone(home.storage()));
    state._profile = Some(home.clone());
    state.adopt_window_profile();
    state.browser.add_profile(other, None);
    state.represented.insert(other, work.clone());
    let original = state.browser.active_space();
    let space = state
        .browser
        .create_space("Work", None, None, other)
        .unwrap();
    let events = start_import(&mut state);
    let mut tx = Tx::default();
    events.recv_timeout(Duration::from_secs(5)).unwrap();
    state.poll_bookmark_import(&mut tx);
    events.recv_timeout(Duration::from_secs(5)).unwrap();
    state.browser.focus_space(space);
    state.follow_space_profile();
    assert_eq!(state.window_profile(), other);
    state.poll_bookmark_import(&mut tx);
    let status = state.bookmark_import.status.as_ref().unwrap();
    assert!(status.partial && !status.failed);
    assert!(!status.message.contains("Zen"));
    assert!(
        !state
            .browser
            .tabs()
            .iter()
            .any(|t| t.url == "https://tab.test/")
    );
    assert_eq!(state.bookmarks().links().count(), 0);
    assert_eq!(home.shared().bookmarks(true).lock().links().count(), 1);
    let saved = std::fs::read_to_string(home.storage().bookmarks_path()).unwrap();
    assert!(saved.contains("https://imported.test/"));

    // A repeat only encounters duplicates. Its unrestored tabs are not a partial success.
    state.browser.focus_space(original);
    state.follow_space_profile();
    let events = start_import(&mut state);
    events.recv_timeout(Duration::from_secs(5)).unwrap();
    state.poll_bookmark_import(&mut tx);
    events.recv_timeout(Duration::from_secs(5)).unwrap();
    state.browser.focus_space(space);
    state.follow_space_profile();
    state.poll_bookmark_import(&mut tx);
    let status = state.bookmark_import.status.as_ref().unwrap();
    assert!(status.failed && !status.partial);
    assert!(!status.message.contains("Some items were imported"));
    assert_eq!(home.shared().bookmarks(true).lock().links().count(), 1);
}

#[test]
fn an_external_edit_during_import_keeps_the_live_tree_and_still_restores_tabs() {
    let dir = tempfile::tempdir().unwrap();
    let paths = crate::storage::Paths::for_profile_root(dir.path());
    let storage = Arc::new(Storage::open(paths.clone()).unwrap());
    let mut state = AppState::new(None);
    state
        .bookmarks
        .shared_list()
        .apply_startup(storage.take_bookmarks().unwrap());
    state.storage = Some(storage);
    let events = start_import(&mut state);
    let edited = "[[bar]]\ntitle = 'Editor'\nurl = 'https://editor.test/'\n";
    std::fs::write(&paths.bookmarks_file, edited).unwrap();
    let mut tx = Tx::default();
    events.recv_timeout(Duration::from_secs(5)).unwrap();
    state.poll_bookmark_import(&mut tx);
    assert!(state.bookmark_import.running.is_some());
    assert!(
        !state
            .browser
            .tabs()
            .iter()
            .any(|t| t.url == "https://tab.test/")
    );
    events.recv_timeout(Duration::from_secs(5)).unwrap();
    state.poll_bookmark_import(&mut tx);
    let status = state.bookmark_import.status.as_ref().unwrap();
    assert!(status.partial && !status.failed);
    assert!(status.message.contains("changed on disk"));
    assert!(
        state
            .browser
            .tabs()
            .iter()
            .any(|t| t.url == "https://tab.test/")
    );
    assert_eq!(state.bookmarks().links().count(), 0);
    assert_eq!(
        std::fs::read_to_string(&paths.bookmarks_file).unwrap(),
        edited
    );
    state.reload_bookmark_file(&mut tx);
    assert_eq!(state.bookmarks().bar()[0].title, "Editor");
}
