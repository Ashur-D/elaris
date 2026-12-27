// SPDX-License-Identifier: GPL-3.0-only

use std::sync::Arc;

use elaris_core::bookmarks::{Bookmarks, Error};

use super::{BOOKMARKS_LOADING, BookmarkList};
use crate::storage::Storage;

impl BookmarkList {
    /// Prepare without excluding readers or writers. If a window edited, reloaded,
    /// or filled in an icon in the meantime, merge again into its newer snapshot.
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
            let summary = merge(&mut updated).map_err(|error| error.to_string())?;
            let encoded = storage.map(|_| updated.encode_toml());
            let writer = self.writer();
            let current = Arc::clone(&self.current());
            // Checking details can detach a shared snapshot without changing a field.
            if !Arc::ptr_eq(&base, &current) && base != current {
                continue;
            }
            if let (Some(storage), Some(encoded)) = (storage, encoded)
                && let Err(error) = storage.save_bookmarks(encoded)
            {
                drop(writer);
                // Other windows may have queued details while the save was pending.
                crate::engine::wake_all_windows();
                return Err(error);
            }
            *self.current() = Arc::new(updated);
            drop(writer);
            self.changed();
            return Ok(summary);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use elaris_core::bookmarks::BookmarkId;

    #[test]
    fn readers_and_fetched_details_do_not_wait_for_an_import_save() {
        use crate::app::AppState;
        use crate::browser::{Fetched, Polled};
        use elaris_ui::Tx;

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
                title: Some("Fetched".into()),
                favicon: None,
            }],
            ..Default::default()
        };
        let mut tx = Tx::default();
        result.changed = true;
        assert!(!state.poll_bookmark_details(&result, &mut tx));
        result.fetched[0].title = Some("Later".into());
        result.fetched[0].favicon = elaris_core::bookmarks::Favicon::new(1, 1, &[7; 4]);
        for _ in 0..10 {
            assert!(!state.poll_bookmark_details(&result, &mut tx));
        }
        assert_eq!(state.bookmarks.pending_details.len(), 1);
        assert!(state.bookmarks().get(id).unwrap().title.is_empty());
        drop(writer);
        assert!(state.poll_bookmark_details(&Polled::default(), &mut tx));
        assert_eq!(state.bookmarks().get(id).unwrap().title, "Fetched");
        assert_eq!(
            state.bookmarks().get(id).unwrap().favicon,
            result.fetched[0].favicon
        );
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
