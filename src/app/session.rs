// SPDX-License-Identifier: GPL-3.0-only

use crate::browser::Browser;
use crate::browser::folders::{Node, SavedFolder};
use crate::browser::split::Split;
use crate::storage::{self, PinnedPage, Session, SessionTab};
use crate::tab::{TabId, TabSection};
use elaris_core::session::Restore;
use std::sync::Arc;

impl super::AppState {
    /// Runs `operation` on the active tab, if there is one.
    pub(crate) fn with_active_tab(&mut self, operation: impl FnOnce(&mut Browser, TabId)) {
        if let Some(tab) = self.browser.active_tab().map(|tab| tab.id()) {
            operation(&mut self.browser, tab);
        }
    }

    /// Why the address or active page failed.
    pub(crate) fn status(&self) -> Option<&str> {
        self.address_error
            .as_deref()
            .or_else(|| self.browser.active_tab()?.error.as_deref())
    }

    pub(super) fn restore_session(&mut self, session: &Session) {
        crate::startup_perf::measure_once("session_restoration", || {
            self.restore_session_inner(session)
        });
    }

    fn restore_session_inner(&mut self, session: &Session) {
        let skip_blank = self.horizontal_tabs() && !self.settings.open_tab_on_startup;
        let restored = session
            .restore_tabs(Restore::All { skip_blank }, |tab, deferred, section| {
                self.restore_tab(tab, deferred, section)
            });
        let active = restored
            .get(session.active_tab)
            .copied()
            .flatten()
            .or_else(|| restored.iter().find_map(|tab| *tab));
        self.browser.split = session
            .split
            .as_ref()
            .and_then(|saved| saved.restore(&restored));
        self.restore_parked_splits(session.parked_splits.iter(), &restored);
        self.restore_folders(&session.folders, &restored, true);
        self.browser.trim_splits();
        if session.blank {
            self.browser.show_no_tab();
            return;
        }
        if let Some(active) = active {
            self.browser.activate_tab(active);
        }
    }

    pub(super) fn restore_persistent_tabs(&mut self, session: &Session) {
        crate::startup_perf::measure_once("session_restoration", || {
            self.restore_persistent_tabs_inner(session)
        });
    }

    fn restore_persistent_tabs_inner(&mut self, session: &Session) {
        let restored = session.restore_tabs(Restore::Persistent, |tab, deferred, section| {
            self.restore_tab(tab, deferred, section)
        });
        self.browser.clear_active_tab();
        // A blank window shows no tab, so even the split that was on screen waits parked.
        self.restore_parked_splits(
            session.split.iter().chain(&session.parked_splits),
            &restored,
        );
        self.restore_folders(&session.folders, &restored, false);
        self.browser.trim_splits();
    }

    /// Puts the `restored` tabs, by session index, back in their saved folders.
    fn restore_folders(
        &mut self,
        saved: &[storage::SessionFolder],
        restored: &[Option<TabId>],
        keep_regular: bool,
    ) {
        let saved: Vec<SavedFolder> = saved
            .iter()
            .map(|folder| SavedFolder {
                name: folder.name.clone(),
                collapsed: folder.collapsed,
                parent: folder.parent,
                pinned: folder.pinned,
                slot: folder.slot,
                tabs: folder
                    .tabs
                    .iter()
                    .filter_map(|index| restored.get(*index).copied().flatten())
                    .collect(),
            })
            .collect();
        self.browser.restore_folders(&saved, keep_regular);
    }

    /// Parks each saved split among its `restored` tabs, by session index.
    fn restore_parked_splits<'a>(
        &mut self,
        saved: impl Iterator<Item = &'a storage::SessionSplit>,
        restored: &[Option<TabId>],
    ) {
        for split in saved.filter_map(|saved| saved.restore(restored)) {
            // A tab belongs to one split; a session that says otherwise keeps the first.
            if !split
                .tabs()
                .any(|tab| self.browser.splits().any(|kept| kept.contains(tab)))
            {
                self.browser.parked_splits.push(split);
            }
        }
    }

    /// Restores a saved tab into `section`. Favourites and pinned tabs keep their pinned page,
    /// and open on it instead when the settings ask.
    fn restore_tab(
        &mut self,
        tab: &SessionTab,
        deferred: bool,
        section: TabSection,
    ) -> Option<TabId> {
        let pinned = (section != TabSection::Regular).then(|| {
            tab.pinned_page.clone().unwrap_or_else(|| PinnedPage {
                url: tab.url.clone(),
                title: tab.title.clone(),
                favicon: tab.favicon.clone(),
            })
        });
        let (url, title, favicon) = match &pinned {
            Some(page) if self.settings.pinned_restore_home => {
                (&page.url, &page.title, &page.favicon)
            }
            _ => (&tab.url, &tab.title, &tab.favicon),
        };
        let favicon = favicon.clone();
        let id = self
            .browser
            .restore_tab_in_section(url, title, deferred, section)
            .ok()?;
        if let Some(restored) = self.browser.tab_mut(id) {
            restored.set_favicon(favicon);
            if pinned.is_some() {
                restored.set_pinned_page(pinned);
            }
        }
        Some(id)
    }

    /// Whether this window must not write its session. A closed window keeps polling while its
    /// host is hidden, but its views are gone and its saved session is already final.
    fn session_persistence_blocked(&self) -> bool {
        self.browser.private
            || self.mini
            || self.pending_detach
            || self.merged_away
            || self.window_was_closed
            || self.tab_transfer_blocks_session()
    }

    pub(crate) fn persist_session_if_changed(&mut self) {
        if self.session_persistence_blocked() {
            return;
        }
        let revision = self.browser.session_revision();
        if revision == self.saved_session_revision {
            return;
        }
        let session = self.session_snapshot();
        if self.last_saved_session.as_ref() != Some(&session) {
            self.queue_session(session);
        } else {
            self.saved_session_revision = revision;
        }
    }

    pub(super) fn persist_session(&mut self) {
        if self.session_persistence_blocked() {
            return;
        }
        let session = self.session_snapshot();
        self.queue_session(session);
    }

    pub(super) fn session_snapshot(&self) -> Session {
        let mut favourites = Vec::new();
        let mut pinned = Vec::new();
        let tabs = self
            .browser
            .tabs()
            .iter()
            .enumerate()
            .map(|(index, tab)| {
                match tab.section() {
                    TabSection::Favourite => favourites.push(index),
                    TabSection::Pinned => pinned.push(index),
                    TabSection::Regular => {}
                }
                if let Some(saved) = self
                    .last_saved_session
                    .as_ref()
                    .and_then(|session| session.tabs.get(index))
                    .filter(|saved| {
                        saved.url == tab.url
                            && saved.title == tab.title
                            && saved.favicon == tab.favicon_data
                            && saved.pinned_page.as_ref() == tab.pinned_page()
                    })
                {
                    return Arc::clone(saved);
                }
                Arc::new(SessionTab {
                    url: tab.url.clone(),
                    title: tab.title.clone(),
                    favicon: tab.favicon_data.clone(),
                    pinned_page: tab.pinned_page().cloned(),
                })
            })
            .collect();
        let active_tab = self
            .browser
            .active_tab()
            .and_then(|active| {
                self.browser
                    .tabs()
                    .iter()
                    .position(|tab| tab.id() == active.id())
            })
            .unwrap_or_default();
        let mut session = Session::new_with_sections(tabs, active_tab, favourites, pinned);
        session.blank = self.browser.active_tab().is_none() && !session.tabs.is_empty();
        // Share one index for all relationships. A flat window needs no map.
        let indices = std::cell::LazyCell::new(|| {
            self.browser
                .tabs()
                .iter()
                .enumerate()
                .map(|(index, tab)| (tab.id(), index))
                .collect::<std::collections::HashMap<_, _>>()
        });
        let tab_index = |id| indices.get(&id).copied();
        let save_split = |split: &Split| storage::SessionSplit::capture(split, tab_index);
        session.split = self.browser.split.as_ref().and_then(save_split);
        session.parked_splits = self
            .browser
            .parked_splits
            .iter()
            .filter_map(save_split)
            .collect();
        session.folders = self.saved_folders(tab_index);
        session
    }

    /// The window's folders in sidebar order, so each parent comes before its folders.
    fn saved_folders(
        &self,
        tab_index: impl Fn(TabId) -> Option<usize>,
    ) -> Vec<storage::SessionFolder> {
        let folders = self.browser.folders();

        folders
            .iter()
            .map(|folder| {
                let parent = self.browser.parent_of(Node::Folder(folder.id));
                let siblings = match parent.and_then(|parent| self.browser.folder(parent)) {
                    Some(parent) => parent.children.as_slice(),
                    None => self.browser.section_root(folder.section),
                };
                storage::SessionFolder {
                    name: folder.name.clone(),
                    collapsed: folder.collapsed,
                    tabs: folder
                        .children
                        .iter()
                        .filter_map(|node| match node {
                            Node::Tab(tab) => tab_index(*tab),
                            Node::Folder(_) => None,
                        })
                        .collect(),
                    parent: parent
                        .and_then(|parent| folders.iter().position(|other| other.id == parent)),
                    pinned: Some(folder.section == TabSection::Pinned),
                    slot: siblings
                        .iter()
                        .position(|node| *node == Node::Folder(folder.id)),
                }
            })
            .collect()
    }

    fn queue_session(&mut self, session: Session) {
        if let Some(storage) = &self.storage {
            super::store_window_session(self.window_id, session.clone(), storage);
            self.last_saved_session = Some(session);
        }
        self.saved_session_revision = self.browser.session_revision();
    }

    /// The active tab's title, when it differs from what the window shows.
    pub(super) fn new_window_title(&mut self) -> Option<String> {
        let title = self
            .browser
            .active_tab()
            .map_or("", |tab| tab.title.as_str());
        (self.window_title.as_deref() != Some(title)).then(|| {
            self.window_title = Some(title.to_owned());
            title.to_owned()
        })
    }
}
