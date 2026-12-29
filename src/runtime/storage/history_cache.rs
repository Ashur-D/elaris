// SPDX-License-Identifier: GPL-3.0-only

//! The history snapshot shared with the app, and the helpers that refresh it.

use std::collections::{HashMap, HashSet};
use std::sync::{Arc, Mutex, OnceLock, RwLock};

use elaris_core::downloads::DownloadId;
use elaris_core::history::{Entry, History};
use elaris_core::search::lowercase_into;

use super::history::{HistoryEvent, HistoryListRevision};

const HISTORY_CACHE_LIMIT: usize = 100;
pub(super) const HISTORY_SEARCH_CACHE_LIMIT: usize = 32;

#[derive(Default)]
pub(super) struct HistorySnapshot {
    pub(super) frequent: Vec<Entry>,
    pub(super) searches: HashMap<String, Vec<Entry>>,
    pub(super) stale_searches: HashSet<String>,
    pub(super) search_revision: u64,
    pub(super) list_revision: HistoryListRevision,
    pub(super) last_clear: Option<u64>,
}

pub(super) enum SearchResults {
    Interim(usize),
    Complete,
}

impl HistorySnapshot {
    pub(super) fn narrow_search(&self, query: &str, results: SearchResults) -> Option<Vec<Entry>> {
        let needle = query.to_lowercase();
        let limit = match results {
            SearchResults::Interim(limit) => limit,
            SearchResults::Complete => {
                // SQLite LIKE stops at NUL and rejects patterns over 50,000 bytes.
                // Escaping can double the length, plus the two surrounding wildcards.
                // Some SQLite versions also read U+FFFE and U+FFFF as U+FFFD.
                if needle.contains(['\0', '\u{FFFD}', '\u{FFFE}', '\u{FFFF}'])
                    || needle.len() > (50_000 - 2) / 2
                {
                    return None;
                }
                HISTORY_CACHE_LIMIT
            }
        };
        let mut scratch = String::new();
        let (_, entries) = self
            .searches
            .iter()
            .filter(|(earlier, entries)| {
                // A full page may omit matches. Compare folded strings because appending
                // a letter can change how the preceding one lowercases (Greek sigma).
                if matches!(results, SearchResults::Complete)
                    && (entries.len() >= HISTORY_CACHE_LIMIT
                        || self.stale_searches.contains(*earlier))
                {
                    return false;
                }
                needle.starts_with(lowercase_into(earlier, &mut scratch))
            })
            .max_by_key(|(earlier, _)| earlier.len())?;
        let mut matches = |text: &str| {
            let text = text.split_once('\0').map_or(text, |(before, _)| before);
            lowercase_into(text, &mut scratch).contains(&needle)
        };
        Some(
            entries
                .iter()
                .filter(|entry| matches(&entry.url) || matches(&entry.title))
                .take(limit)
                .cloned()
                .collect(),
        )
    }
}

pub(super) type Notify = Arc<dyn Fn() + Send + Sync>;

#[derive(Default)]
pub(super) struct SharedHistory {
    pub(super) snapshot: RwLock<HistorySnapshot>,
    pub(super) notify: OnceLock<Notify>,
    pub(super) page_revisions: Mutex<HashMap<u64, u64>>,
    pub(super) active_windows: Mutex<std::collections::HashSet<u64>>,
    pub(super) history_events: Mutex<Vec<HistoryEvent>>,
    /// Downloads whose clear reached the disk. Kept while the profile is open, so neither a save
    /// queued with an older list nor launch data applied late can bring them back. One the engine
    /// resumes leaves it.
    pub(super) cleared_downloads: Mutex<HashSet<DownloadId>>,
}

pub(super) fn publish_history(shared: &SharedHistory, event: HistoryEvent) {
    shared
        .history_events
        .lock()
        .expect("history events lock poisoned")
        .push(event);
    notify(shared);
}

pub(super) fn refresh_history(history: &History, shared: &SharedHistory) {
    let frequent = history
        .frequent(HISTORY_CACHE_LIMIT)
        .unwrap_or_else(|error| {
            elaris_core::log::warn!("storage", "cannot read frequent history: {error}");
            Vec::new()
        });
    {
        let mut snapshot = shared
            .snapshot
            .write()
            .expect("history snapshot lock poisoned");
        snapshot.frequent = frequent;
        snapshot.stale_searches = snapshot.searches.keys().cloned().collect();
        snapshot.search_revision = snapshot.search_revision.wrapping_add(1);
        snapshot.list_revision.entries = snapshot.list_revision.entries.wrapping_add(1);
    }
    notify(shared);
}

pub(super) fn update_search_cache(
    history: Option<&History>,
    shared: &SharedHistory,
    query: String,
) {
    let narrowed = {
        let snapshot = shared
            .snapshot
            .read()
            .expect("history snapshot lock poisoned");
        if snapshot.searches.contains_key(&query) && !snapshot.stale_searches.contains(&query) {
            return;
        }
        snapshot.narrow_search(&query, SearchResults::Complete)
    };
    let matches = if let Some(matches) = narrowed {
        matches
    } else if let Some(history) = history {
        match history.search(&query, HISTORY_CACHE_LIMIT) {
            Ok(matches) => matches,
            // Left as it was, so the next request for this query searches again.
            Err(error) => {
                elaris_core::log::warn!("storage", "cannot search history: {error}");
                return;
            }
        }
    } else {
        Vec::new()
    };
    let mut snapshot = shared
        .snapshot
        .write()
        .expect("history snapshot lock poisoned");
    // Evict at insertion, so queued searches cannot overfill the cache. Keep the longest
    // useful prefixes for suggestions while the next search is still pending.
    if snapshot.searches.len() >= HISTORY_SEARCH_CACHE_LIMIT
        && !snapshot.searches.contains_key(&query)
        && let Some(evicted) = snapshot
            .searches
            .keys()
            .min_by_key(|earlier| {
                let prefix = query
                    .get(..earlier.len())
                    .is_some_and(|head| head.eq_ignore_ascii_case(earlier));
                (prefix, earlier.len())
            })
            .cloned()
    {
        snapshot.searches.remove(&evicted);
        snapshot.stale_searches.remove(&evicted);
    }
    snapshot.stale_searches.remove(&query);
    snapshot.searches.insert(query, matches);
    snapshot.search_revision = snapshot.search_revision.wrapping_add(1);
    drop(snapshot);
    notify(shared);
}

pub(super) fn notify(shared: &SharedHistory) {
    if let Some(notify) = shared.notify.get() {
        notify();
    }
}

#[cfg(test)]
mod tests {
    use super::{
        HISTORY_CACHE_LIMIT, HistorySnapshot, SearchResults, SharedHistory, update_search_cache,
    };
    use crate::storage::{HistoryMutation, Paths, Storage, tests::TempDir};
    use elaris_core::history::{Entry, History};
    use elaris_core::paths::Platform;

    #[test]
    fn narrowing_keeps_mixed_case_urls_and_titles_separate_and_in_order() {
        let entries = [
            ("https://a.example/BOOK", "First"),
            ("https://b.example/boo", "K"),
            ("https://c.example/", "BooK"),
            ("https://d.example/", "bOoKmArK"),
        ]
        .map(|(url, title)| Entry {
            url: url.into(),
            title: title.into(),
            last_visited: 1,
            visit_count: 1,
        });
        let mut snapshot = HistorySnapshot::default();
        snapshot.searches.insert("BOo".into(), entries.to_vec());
        let [url, _, unicode, title] = entries;
        assert_eq!(
            snapshot.narrow_search("boOk", SearchResults::Complete),
            Some(vec![url, unicode, title])
        );
    }

    #[test]
    fn complete_prefix_matches_sqlite_order_and_literal_substrings() {
        let temp = TempDir::new();
        let history = History::open(&temp.0.join("history.sqlite")).unwrap();
        history
            .import([
                ("https://a.example/", r"École%_\ notes", 50, 3),
                (r"https://b.example/école%_\", "Other", 20, 5),
                ("https://c.example/", r"École%_\", 30, 5),
                ("https://d.example/", "École\0école%_\\", 40, 7),
                ("https://e.example/", "École%a", 10, 3),
            ])
            .unwrap();
        let shared = SharedHistory::default();
        update_search_cache(Some(&history), &shared, "ÉCO".into());
        for query in [
            "école",
            "école%",
            "école%_",
            r"école%_\",
            "écoleX",
            "écoleXY",
        ] {
            let expected = history.search(query, HISTORY_CACHE_LIMIT).unwrap();
            let snapshot = shared.snapshot.read().unwrap();
            assert_eq!(
                snapshot
                    .narrow_search(query, SearchResults::Complete)
                    .unwrap(),
                expected
            );
            drop(snapshot);
            update_search_cache(Some(&history), &shared, query.into());
            assert_eq!(shared.snapshot.read().unwrap().searches[query], expected);
        }
        let oversized = format!("école{}", "%".repeat(25_000));
        update_search_cache(Some(&history), &shared, oversized.clone());
        assert!(
            !shared
                .snapshot
                .read()
                .unwrap()
                .searches
                .contains_key(&oversized)
        );
    }

    #[test]
    fn characters_sqlite_may_conflate_skip_the_complete_prefix() {
        let temp = TempDir::new();
        let history = History::open(&temp.0.join("history.sqlite")).unwrap();
        history
            .import([
                ("https://a.example/", "t\u{FFFD}", 30, 1),
                ("https://b.example/", "t\u{FFFE}", 20, 1),
                ("https://c.example/", "t\u{FFFF}", 10, 1),
            ])
            .unwrap();
        let shared = SharedHistory::default();
        update_search_cache(Some(&history), &shared, "t".into());
        for query in ["t\u{FFFD}", "t\u{FFFE}", "t\u{FFFF}"] {
            let snapshot = shared.snapshot.read().unwrap();
            let narrowed = snapshot.narrow_search(query, SearchResults::Complete);
            drop(snapshot);
            update_search_cache(Some(&history), &shared, query.into());
            let expected = history.search(query, HISTORY_CACHE_LIMIT).unwrap();
            assert_eq!(shared.snapshot.read().unwrap().searches[query], expected);
            assert!(narrowed.is_none());
        }
    }

    #[test]
    fn incomplete_or_differently_folded_prefix_cannot_hide_matches() {
        let temp = TempDir::new();
        let history = History::open(&temp.0.join("history.sqlite")).unwrap();
        let urls: Vec<_> = (0..HISTORY_CACHE_LIMIT)
            .map(|n| format!("https://example.org/{n}"))
            .collect();
        history
            .import(urls.iter().map(|url| (url.as_str(), "common", 10, 2)))
            .unwrap();
        history
            .record_visit("https://other.org/", "commonplace ΟΣΑ")
            .unwrap();
        let shared = SharedHistory::default();
        for (prefix, query) in [("common", "commonplace"), ("ΟΣ", "ΟΣΑ")] {
            update_search_cache(Some(&history), &shared, prefix.into());
            update_search_cache(Some(&history), &shared, query.into());
            assert_eq!(
                shared.snapshot.read().unwrap().searches[query][0].url,
                "https://other.org/"
            );
        }
    }

    #[test]
    fn history_searches_refresh_on_demand_after_visits_and_titles() {
        let temp = TempDir::new();
        let paths = Paths::resolve_with(
            Platform::MacOs,
            Some(&temp.0),
            None,
            None,
            None,
            None,
            false,
        )
        .unwrap();
        paths.create_directories().unwrap();
        let storage = Storage::open(paths).unwrap();
        let history = storage.history();
        history
            .record_visit("https://example.com/", "Before")
            .unwrap();
        history.request_search("example").unwrap();
        history.request_search("unused").unwrap();
        storage.flush_on_close().unwrap();

        history
            .update_title("https://example.com/", "After")
            .unwrap();
        storage.flush_on_close().unwrap();
        {
            let snapshot = history.shared.snapshot.read().unwrap();
            assert_eq!(snapshot.searches["example"][0].title, "Before");
            assert!(snapshot.stale_searches.contains("example"));
            assert!(snapshot.stale_searches.contains("unused"));
        }
        assert!(!history.has_search("example"));
        assert_eq!(history.search("example", 10)[0].title, "Before");
        storage.flush_on_close().unwrap();
        assert!(history.has_search("example"));
        assert_eq!(history.search("example", 10)[0].title, "After");
        assert!(!history.has_search("unused"));

        // A request behind a visit must observe that visit, even if the cache is still fresh now.
        history
            .record_visit("https://example.org/", "Another")
            .unwrap();
        history.request_search("example.org").unwrap();
        history.request_search("example").unwrap();
        storage.flush_on_close().unwrap();
        assert_eq!(history.search("example.org", 10).len(), 1);
        assert_eq!(history.search("example", 10).len(), 2);

        history
            .mutate(
                1,
                HistoryMutation::Remove(vec!["https://example.org/".into()]),
            )
            .unwrap();
        storage.flush_on_close().unwrap();
        assert!(history.search("example", 10).is_empty());
        storage.flush_on_close().unwrap();
        assert_eq!(history.search("example", 10).len(), 1);

        history.mutate(1, HistoryMutation::Clear).unwrap();
        storage.flush_on_close().unwrap();
        assert!(history.search("example", 10).is_empty());
        assert!(history.search("examples", 10).is_empty());
    }

    #[test]
    fn interim_history_results_fold_non_ascii_case_like_the_database() {
        let temp = TempDir::new();
        let paths = Paths::resolve_with(
            Platform::MacOs,
            Some(&temp.0),
            None,
            None,
            None,
            None,
            false,
        )
        .unwrap();
        paths.create_directories().unwrap();
        let storage = Storage::open(paths).unwrap();
        let history = storage.history();
        history
            .record_visit("https://example.com/", "École")
            .unwrap();
        history.request_search("é").unwrap();
        storage.flush_on_close().unwrap();
        assert_eq!(history.search("école", 10).len(), 1);
        history.request_search("école").unwrap();
        storage.flush_on_close().unwrap();
        assert_eq!(history.search("école", 10).len(), 1);
    }

    #[test]
    fn a_failed_history_search_is_not_cached_as_an_empty_result() {
        let temp = TempDir::new();
        let path = temp.0.join("history.sqlite");
        let history = elaris_core::history::History::open(&path).unwrap();
        rusqlite::Connection::open(&path)
            .unwrap()
            .execute_batch("DROP TABLE history")
            .unwrap();
        let shared = super::SharedHistory::default();
        super::update_search_cache(Some(&history), &shared, "example".into());
        assert!(
            !shared
                .snapshot
                .read()
                .unwrap()
                .searches
                .contains_key("example")
        );
    }
}
