// SPDX-License-Identifier: GPL-3.0-only

use std::sync::Arc;

use elaris_core::bookmarks::{Bookmarks, Error};

use super::{BOOKMARKS_LOADING, BookmarkList};
use crate::storage::Storage;

impl BookmarkList {
    /// Prepare without blocking reads or edits. Only a replacement of the live
    /// tree (an edit, reload or another import) requires a new merge.
    pub(in crate::app) fn import<T>(
        &self,
        storage: Option<&Storage>,
        merge: impl Fn(&mut Bookmarks) -> Result<T, Error>,
    ) -> Result<T, String> {
        if storage.is_some() && !self.ready.load(std::sync::atomic::Ordering::Acquire) {
            return Err(BOOKMARKS_LOADING.to_owned());
        }
        loop {
            let base = Arc::clone(&self.current());
            let mut updated = (*base).clone();
            let summary = match merge(&mut updated) {
                Ok(summary) => summary,
                Err(error) => {
                    drop(base);
                    crate::engine::wake_all_windows();
                    return Err(error.to_string());
                }
            };
            let encoded = storage.map(|_| updated.encode_toml());
            let writer = self.writer();
            if !Arc::ptr_eq(&base, &self.current()) {
                self.finish_commit(writer, storage, false);
                continue;
            }
            drop(base);
            let saved = match (storage, encoded) {
                (Some(storage), Some(encoded)) => storage.save_bookmarks(encoded),
                _ => Ok(()),
            };
            if saved.is_ok() {
                *self.current() = Arc::new(updated);
            }
            self.finish_commit(writer, storage, saved.is_ok());
            return saved.map(|()| summary);
        }
    }

    fn finish_commit(
        &self,
        writer: std::sync::MutexGuard<'_, ()>,
        storage: Option<&Storage>,
        mut changed: bool,
    ) {
        loop {
            let mut departing = self.departing();
            if departing.is_empty() {
                drop(writer);
                break;
            }
            let pending = std::mem::take(&mut *departing);
            drop(departing);
            changed |= self.fill_details(&pending, storage, true) == Some(true);
        }
        if changed {
            self.changed();
        } else {
            // A failed save also unblocks pending details and user edits.
            crate::engine::wake_all_windows();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::AppState;
    use crate::browser::{Fetched, Polled};
    use elaris_core::bookmarks::BookmarkId;
    use elaris_ui::Tx;
    use std::time::Duration;

    fn fetched_title(state: &AppState, url: &str) -> Polled {
        Polled {
            fetched: vec![Fetched {
                profile: state.window_profile(),
                url: url.into(),
                title: Some("Fetched".into()),
                favicon: None,
            }],
            ..Default::default()
        }
    }

    #[test]
    fn details_arriving_during_import_preparation_do_not_restart_the_merge() {
        let mut state = AppState::new(None);
        let url = "https://example.org/";
        let id = state
            .bookmarks()
            .add_link(BookmarkId::BAR, "", url, 1)
            .unwrap();
        let list = state.bookmarks.shared_list();
        let details = fetched_title(&state, url);
        let window = std::cell::RefCell::new(&mut state);
        list.import(None, |tree| {
            let mut state = window.borrow_mut();
            assert!(!state.poll_bookmark_details(&details, &mut Tx::default()));
            assert!(state.bookmarks.pending_details.contains_key(url));
            tree.add_link(BookmarkId::OTHER, "Imported", "https://imported.test/", 2)
        })
        .unwrap();
        assert!(state.poll_bookmark_details(&Polled::default(), &mut Tx::default()));
        assert_eq!(state.bookmarks().get(id).unwrap().title, "Fetched");
        assert_eq!(state.bookmarks().links().count(), 2);
    }

    #[test]
    fn slow_storage_holds_one_details_snapshot_and_releases_it_before_waking() {
        let dir = tempfile::tempdir().unwrap();
        let paths = crate::storage::Paths::for_profile_root(dir.path());
        let storage = Arc::new(Storage::open(paths.clone()).unwrap());
        let mut state = AppState::new(None);
        let list = state.bookmarks.shared_list();
        list.apply_startup(storage.take_bookmarks().unwrap());
        storage.flush_on_close().unwrap();
        state.storage = Some(storage.clone());
        let first = "https://first.test/";
        let second = "https://second.test/";
        for url in [first, second] {
            state
                .bookmarks()
                .add_link(BookmarkId::BAR, "", url, 1)
                .unwrap();
        }

        // Hold the worker in the explicit save's notification until both polls finish.
        let (wake, events) = std::sync::mpsc::sync_channel(0);
        storage.set_notify(Arc::new(move || {
            let owners = Arc::strong_count(&list.current());
            let _ = wake.send(owners);
        }));
        let encoded = state.bookmarks().encode_toml();
        storage.save_bookmarks(encoded).unwrap();
        let mut tx = Tx::default();
        assert!(state.poll_bookmark_details(&fetched_title(&state, first), &mut tx));
        assert!(!state.poll_bookmark_details(&fetched_title(&state, second), &mut tx));
        assert!(state.bookmarks.pending_details.contains_key(second));
        assert_eq!(storage.queue_metrics().queued, 1);
        let timeout = Duration::from_secs(5);
        events.recv_timeout(timeout).unwrap();
        assert_eq!(events.recv_timeout(timeout).unwrap(), 1);
        assert!(state.poll_bookmark_details(&Polled::default(), &mut tx));
        assert_eq!(events.recv_timeout(timeout).unwrap(), 1);
        storage.flush_on_close().unwrap();
        let saved = std::fs::read_to_string(paths.bookmarks_file).unwrap();
        assert_eq!(saved, state.bookmarks().encode_toml());
        assert!(
            state
                .bookmarks()
                .links()
                .all(|link| link.title == "Fetched")
        );
    }

    #[test]
    fn readers_and_fetched_details_do_not_wait_for_an_import_save() {
        let mut state = AppState::new(None);
        let url = "https://example.org/";
        let id = state
            .bookmarks()
            .add_link(BookmarkId::BAR, "", url, 1)
            .unwrap();
        let list = state.bookmarks.shared_list();
        let writer = list.writer();
        let mut result = Polled {
            fetched: vec![Fetched {
                profile: state.window_profile(),
                url: url.into(),
                title: Some(format!(" {url} ")),
                favicon: elaris_core::bookmarks::Favicon::new(1, 1, &[7; 4]),
            }],
            ..Default::default()
        };
        let mut tx = Tx::default();
        result.changed = true;
        assert!(!state.poll_bookmark_details(&result, &mut tx));
        let first_icon = result.fetched[0].favicon.take();
        result.fetched[0].title = Some("Fetched".into());
        assert!(!state.poll_bookmark_details(&result, &mut tx));
        result.fetched[0].title = Some("Later".into());
        result.fetched[0].favicon = elaris_core::bookmarks::Favicon::new(1, 1, &[8; 4]);
        for _ in 0..10 {
            assert!(!state.poll_bookmark_details(&result, &mut tx));
        }
        assert_eq!(state.bookmarks.pending_details.len(), 1);
        assert!(state.bookmarks().get(id).unwrap().title.is_empty());
        drop(writer);
        assert!(state.poll_bookmark_details(&Polled::default(), &mut tx));
        assert_eq!(state.bookmarks().get(id).unwrap().title, "Fetched");
        assert_eq!(state.bookmarks().get(id).unwrap().favicon, first_icon);
    }

    #[test]
    fn leaving_during_a_commit_hands_details_to_the_original_profile_even_on_failure() {
        use std::sync::{Mutex, mpsc};
        use std::time::Instant;

        for conflict in [false, true] {
            let dir = tempfile::tempdir().unwrap();
            let profiles = crate::profiles::Profiles::open(
                crate::storage::Paths::for_profile_root(dir.path()),
            )
            .unwrap();
            let home = profiles
                .services(elaris_core::context::ProfileId::DEFAULT)
                .unwrap();
            let work = profiles.services(profiles.create("Work").unwrap()).unwrap();
            let storage = home.storage();
            let mut state = AppState::new_in(home.shared(), None);
            let list = state.bookmarks.shared_list();
            list.apply_startup(storage.take_bookmarks().unwrap());
            state.storage = Some(storage.clone());
            state._profile = Some(home.clone());
            state.adopt_window_profile();
            state.browser.add_profile(work.id(), None);
            state.represented.insert(work.id(), work.clone());
            let space = state
                .browser
                .create_space("Work", None, None, work.id())
                .unwrap();
            let url = "https://original.test/";
            list.lock().add_link(BookmarkId::BAR, "", url, 1).unwrap();
            list.fetched_pages().insert(url.into(), state.window_id);
            let mut other = AppState::new_in(home.shared(), None);
            let (engine, _fake) = crate::engine::Engine::fake();
            other.browser.connect(engine);
            other.bookmarks.sidebar_menu = true;
            storage.flush_on_close().unwrap();

            // Pause the storage worker after the first save has been acknowledged.
            let timeout = Duration::from_secs(5);
            let (release, wait) = mpsc::channel();
            let wait = Mutex::new(Some(wait));
            storage.set_notify(Arc::new(move || {
                if let Some(wait) = wait.lock().unwrap().take() {
                    let _ = wait.recv_timeout(timeout);
                }
            }));
            storage.save_bookmarks(list.lock().encode_toml()).unwrap();
            let edited = "[[bar]]\ntitle = 'External'\nurl = 'https://editor.test/'\n";
            if conflict {
                std::fs::write(storage.bookmarks_path(), edited).unwrap();
            }
            std::thread::scope(|scope| {
                let job = scope.spawn(|| {
                    list.import(Some(storage), |tree| {
                        tree.add_link(BookmarkId::OTHER, "Imported", "https://imported.test/", 2)
                    })
                });
                let deadline = Instant::now() + timeout;
                while storage.queue_metrics().queued == 0 {
                    assert!(Instant::now() < deadline);
                    std::thread::yield_now();
                }
                let mut completed = fetched_title(&state, url);
                completed.fetched[0].favicon = elaris_core::bookmarks::Favicon::new(1, 1, &[7; 4]);
                assert!(!state.poll_bookmark_details(&completed, &mut Tx::default()));
                state.browser.focus_space(space);
                state.follow_space_profile();
                assert_eq!(state.window_profile(), work.id());
                assert!(list.departing().contains_key(url));
                assert!(state.bookmarks.pending_details.is_empty());
                other.poll_bookmark_details(&Polled::default(), &mut Tx::default());
                assert!(!other.browser.fetching());
                release.send(()).unwrap();
                assert_eq!(job.join().unwrap().is_err(), conflict);
                storage.flush_on_close().unwrap();
            });
            assert!(list.departing().is_empty());
            assert_eq!(list.fetched_pages().get(url), Some(&state.window_id));
            other.poll_bookmark_details(&Polled::default(), &mut Tx::default());
            assert!(!other.browser.fetching());
            assert_eq!(state.bookmarks().links().count(), 0);
            assert_eq!(list.lock().bar()[0].title, "Fetched");
            let saved = std::fs::read_to_string(storage.bookmarks_path()).unwrap();
            if conflict {
                assert_eq!(saved, edited);
                assert_eq!(list.lock().links().count(), 1);
            } else {
                assert_eq!(saved, list.lock().encode_toml());
                assert_eq!(list.lock().links().count(), 2);
            }
        }
    }

    #[test]
    fn visible_bookmarks_fetch_only_fields_still_missing_after_pending_details() {
        let mut state = AppState::new(None);
        let (engine, _fake) = crate::engine::Engine::fake();
        state.browser.connect(engine);
        state.bookmarks.sidebar_menu = true;
        let list = state.bookmarks.shared_list();
        let writer = list.writer();
        let icon = elaris_core::bookmarks::Favicon::new(1, 1, &[7; 4]);
        let mut batch = Polled::default();
        for (url, title, has_icon, pending_icon) in [
            ("https://title.test/", "", true, false),
            ("https://icon.test/", "Mine", false, true),
            ("https://both.test/", "", false, true),
            ("https://missing.test/", "", false, false),
        ] {
            let mut tree = list.lock();
            tree.add_link(BookmarkId::BAR, title, url, 1).unwrap();
            if has_icon {
                tree.fill_details(url, None, icon.as_ref());
            }
            batch.fetched.push(Fetched {
                profile: state.window_profile(),
                url: url.into(),
                title: title.is_empty().then(|| "Fetched".into()),
                favicon: if pending_icon { icon.clone() } else { None },
            });
        }
        assert!(!state.poll_bookmark_details(&batch, &mut Tx::default()));
        assert_eq!(
            state.browser.fetch_urls().collect::<Vec<_>>(),
            ["https://missing.test/"]
        );
        drop(writer);
    }

    #[test]
    fn a_tab_can_complete_an_active_fetch_while_the_window_is_leaving() {
        let url = "https://tab.test/";
        let mut state = AppState::new(Some(url));
        let list = state.bookmarks.shared_list();
        list.lock().add_link(BookmarkId::BAR, "", url, 1).unwrap();
        let mut other = AppState::new(None);
        other.bookmarks = crate::app::bookmarks::BookmarksState::with_list(list.clone());
        for window in [&mut state, &mut other] {
            let (engine, _fake) = crate::engine::Engine::fake();
            window.browser.connect(engine);
            window.bookmarks.sidebar_menu = true;
        }
        let mut tx = Tx::default();
        state.poll_bookmark_details(&Polled::default(), &mut tx);
        assert_eq!(state.browser.fetch_urls().next(), Some(url));
        let writer = list.writer();
        let tab = state.browser.active_tab().unwrap().id();
        let page = state.browser.tab_mut(tab).unwrap();
        page.loading = false;
        page.title = "From tab".into();
        state.browser.restore_favicon(tab, 1, 1, vec![9; 4]);
        state.poll_bookmark_details(
            &Polled {
                changed: true,
                ..Default::default()
            },
            &mut tx,
        );
        assert!(state.bookmarks.pending_details.contains_key(url));
        state.release_bookmark_fetches();
        state.browser.cancel_fetches();
        other.poll_bookmark_details(&Polled::default(), &mut tx);
        assert!(!other.browser.fetching());
        list.finish_commit(writer, None, false);
        assert!(!list.fetched_pages().contains_key(url));
        assert!(!list.lock().bar()[0].missing_details());
        other.poll_bookmark_details(&Polled::default(), &mut tx);
        assert!(!other.browser.fetching());
    }

    #[test]
    fn a_window_leaving_with_partial_details_wakes_another_to_fetch_the_rest() {
        use std::sync::atomic::{AtomicUsize, Ordering};

        let url = "https://tab.test/";
        for (saved_title, fills_title) in [("Known", false), ("", true)] {
            let profile = crate::profiles::ProfileShared::detached();
            let mut state = AppState::new_in(&profile, Some(url));
            let mut other = AppState::new_in(&profile, None);
            let list = state.bookmarks.shared_list();
            list.lock()
                .add_link(BookmarkId::BAR, saved_title, url, 1)
                .unwrap();
            for window in [&mut state, &mut other] {
                let (engine, _fake) = crate::engine::Engine::fake();
                window.browser.connect(engine);
                window.bookmarks.sidebar_menu = true;
            }
            let mut tx = Tx::default();
            state.poll_bookmark_details(&Polled::default(), &mut tx);
            assert_eq!(state.browser.fetch_urls().next(), Some(url));

            // The tab's title arrives during a commit, before the fetch finds an icon.
            let writer = list.writer();
            let tab = state.browser.active_tab().unwrap().id();
            let page = state.browser.tab_mut(tab).unwrap();
            page.loading = false;
            page.title = "Known".into();
            state.poll_bookmark_details(
                &Polled {
                    changed: true,
                    ..Default::default()
                },
                &mut tx,
            );
            assert!(state.bookmarks.pending_details[url].favicon.is_none());
            drop(writer);
            other.poll_bookmark_details(&Polled::default(), &mut tx);
            assert!(!other.browser.fetching());

            // Wakers are process-wide, so count only wakes sent from this test's thread.
            let wakes = Arc::new(AtomicUsize::new(0));
            let (count, thread) = (Arc::clone(&wakes), std::thread::current().id());
            crate::engine::register_window_waker(
                other.window_id,
                Arc::new(move || {
                    if std::thread::current().id() == thread {
                        count.fetch_add(1, Ordering::SeqCst);
                    }
                }),
            );
            let revision = list.revision();
            state.release_bookmark_fetches();
            state.browser.cancel_fetches();
            crate::engine::unregister_window_waker(other.window_id);

            assert_eq!(wakes.load(Ordering::SeqCst), 1, "saved as {saved_title:?}");
            assert_eq!(list.revision() != revision, fills_title);
            assert_eq!(list.lock().bar()[0].title, "Known");
            other.poll_bookmark_details(&Polled::default(), &mut tx);
            assert_eq!(other.browser.fetch_urls().next(), Some(url));
        }
    }

    #[test]
    fn a_pending_tab_title_does_not_release_a_completed_fetch_on_close() {
        let url = "https://example.org/";
        let mut state = AppState::new(Some(url));
        let list = state.bookmarks.shared_list();
        let id = list.lock().add_link(BookmarkId::BAR, "", url, 1).unwrap();
        let mut tx = Tx::default();
        list.fetched_pages().insert(url.into(), state.window_id);
        assert!(state.poll_bookmark_details(&fetched_title(&state, url), &mut tx));
        let writer = list.writer();
        let tab = state.browser.active_tab().unwrap().id();
        let page = state.browser.tab_mut(tab).unwrap();
        page.loading = false;
        page.title = "Fetched".into();
        assert!(!state.poll_bookmark_details(
            &Polled {
                changed: true,
                ..Default::default()
            },
            &mut tx
        ));
        assert!(state.bookmarks.pending_details.contains_key(url));
        assert!(state.browser.fetch_urls().next().is_none());
        state.release_bookmark_fetches();
        list.finish_commit(writer, None, false);
        assert_eq!(list.fetched_pages().get(url), Some(&state.window_id));
        assert!(list.lock().get(id).unwrap().favicon.is_none());

        let mut other = AppState::new(None);
        other.bookmarks = crate::app::bookmarks::BookmarksState::with_list(list);
        let (engine, _fake) = crate::engine::Engine::fake();
        other.browser.connect(engine);
        other.bookmarks.sidebar_menu = true;
        other.poll_bookmark_details(&Polled::default(), &mut tx);
        assert!(!other.browser.fetching());
    }

    #[test]
    fn shutdown_flushes_deferred_tab_details_after_the_first_batch() {
        let _registry = crate::app::tests::session_registry_guard();
        let dir = tempfile::tempdir().unwrap();
        let paths = crate::storage::Paths::for_profile_root(dir.path());
        let storage = Arc::new(Storage::open(paths.clone()).unwrap());
        let first = "https://first.test/";
        let second = "https://second.test/";
        let mut state = AppState::new(Some(second));
        let list = state.bookmarks.shared_list();
        list.apply_startup(storage.take_bookmarks().unwrap());
        state.storage = Some(storage);
        for url in [first, second] {
            state
                .bookmarks()
                .add_link(BookmarkId::BAR, "", url, 1)
                .unwrap();
        }
        let mut tx = Tx::default();
        assert!(state.poll_bookmark_details(&fetched_title(&state, first), &mut tx));
        // Keep the first snapshot shared even if the storage worker finishes early.
        let snapshot = Arc::clone(&list.current());
        let tab = state.browser.active_tab().unwrap().id();
        state.browser.tab_mut(tab).unwrap().title = "From tab".into();
        state.browser.restore_favicon(tab, 1, 1, vec![9; 4]);
        assert!(!state.poll_bookmark_details(
            &Polled {
                changed: true,
                ..Default::default()
            },
            &mut tx
        ));
        assert!(state.bookmarks.pending_details.contains_key(second));
        crate::app::shut_down(&mut state, &mut tx);

        assert!(snapshot.bar()[1].title.is_empty());
        let saved = std::fs::read_to_string(paths.bookmarks_file).unwrap();
        let tree = Bookmarks::decode_toml(&saved, None).unwrap();
        assert_eq!(tree.bar()[0].title, "Fetched");
        assert_eq!(tree.bar()[1].title, "From tab");
        assert!(tree.bar()[1].favicon.is_some());
    }

    #[test]
    fn edits_and_reload_report_a_busy_import_and_keep_the_draft_for_retry() {
        use crate::app::bookmarks::{BOOKMARKS_BUSY, BookmarkEditorOrigin};

        let dir = tempfile::tempdir().unwrap();
        let paths = crate::storage::Paths::for_profile_root(dir.path());
        let storage = Arc::new(Storage::open(paths).unwrap());
        let mut state = AppState::new(Some("https://new.test/"));
        let list = state.bookmarks.shared_list();
        list.apply_startup(storage.take_bookmarks().unwrap());
        state.storage = Some(storage);
        let id = list
            .lock()
            .add_link(BookmarkId::BAR, "Old", "https://old.test/", 1)
            .unwrap();
        let mut tx = Tx::default();
        state.poll_bookmarks();
        std::thread::scope(|scope| {
            let (ready, locked) = std::sync::mpsc::channel();
            let (release, done) = std::sync::mpsc::channel();
            let list = list.clone();
            scope.spawn(move || {
                let _writer = list.writer();
                ready.send(()).unwrap();
                let _ = done.recv_timeout(Duration::from_secs(5));
            });
            locked.recv().unwrap();
            state.bookmark_active_tab_with_toast(&mut tx);
            assert_eq!(
                state.toasts.shown.last().unwrap().toast.message,
                BOOKMARKS_BUSY
            );
            assert_eq!(state.bookmarks().links().count(), 1);
            state.toasts.shown.clear();
            state.bookmarks.error = None;
            state.edit_bookmark(id, BookmarkEditorOrigin::Page);
            state
                .bookmarks
                .editor
                .as_mut()
                .unwrap()
                .title
                .replace_text("Draft");
            state.save_bookmark_editor();
            assert_eq!(state.bookmarks.error.as_deref(), Some(BOOKMARKS_BUSY));
            state.remove_bookmark_with_toast(id, &mut tx);
            assert_eq!(
                state.toasts.shown.last().unwrap().toast.message,
                BOOKMARKS_BUSY
            );
            state.bookmarks.error = None;
            state.reload_bookmark_file(&mut tx);
            assert_eq!(state.bookmarks.error.as_deref(), Some(BOOKMARKS_BUSY));
            assert_eq!(state.bookmarks().get(id).unwrap().title, "Old");
            assert_eq!(state.bookmarks.editor.as_ref().unwrap().title.text, "Draft");
            assert!(!state.poll_bookmarks());
            assert_eq!(state.bookmarks.error.as_deref(), Some(BOOKMARKS_BUSY));
            release.send(()).unwrap();
        });
        assert!(state.poll_bookmarks());
        assert!(state.bookmarks.error.is_none());
        assert!(!state.poll_bookmarks());
        state.save_bookmark_editor();
        assert!(state.bookmarks.error.is_none());
        assert!(state.bookmarks.editor.is_none());
        state.reload_bookmark_file(&mut tx);
        assert_eq!(state.bookmarks().bar()[0].title, "Draft");
    }

    #[test]
    fn import_retries_when_a_window_edits_during_the_merge() {
        let dir = tempfile::tempdir().unwrap();
        let paths = crate::storage::Paths::for_profile_root(dir.path());
        let storage = Storage::open(paths.clone()).unwrap();
        let list = BookmarkList::default();
        list.apply_startup(storage.take_bookmarks().unwrap());
        let added = list
            .import(Some(&storage), |bookmarks| {
                if bookmarks.bar().is_empty() {
                    list.change(Some(&storage), |current| {
                        current.add_link(BookmarkId::BAR, "Manual", "https://manual.test/", 1)
                    })
                    .unwrap();
                }
                bookmarks.add_link(BookmarkId::OTHER, "Imported", "https://imported.test/", 2)
            })
            .unwrap();
        let saved = std::fs::read_to_string(paths.bookmarks_file).unwrap();
        let live = list.lock();
        assert_eq!(live.bar()[0].title, "Manual");
        assert_eq!(live.get(added).unwrap().title, "Imported");
        assert_eq!(live.encode_toml(), saved);
    }
}
