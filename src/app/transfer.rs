// SPDX-License-Identifier: GPL-3.0-only

//! Coordinates a live tab handoff across independently polled Rune windows. A handoff carries
//! one tab, or every tab of a split, which arrives as the same split.

use std::cell::RefCell;

use elaris_ui::Tx;

use super::{AppState, WINDOW_REGISTRY};
use crate::browser::{Browser, folders::Node, split::Split};
use crate::tab::{FolderId, TabId, TabSection};
use elaris_session::{PinnedPage, Session};

thread_local! {
    static TRANSFER: RefCell<Option<Transfer>> = const { RefCell::new(None) };
}

struct Transfer {
    source: u64,
    destination: u64,
    /// One tab, or a whole split's tabs in pane order.
    tabs: Vec<TabId>,
    section: TabSection,
    index: usize,
    /// The exact root entry slot the drop named, which an index cannot tell apart beside an
    /// empty folder. None places by `index` alone.
    slot: Option<usize>,
    /// The profile that owns the source window. Tabs never move to a window of another profile.
    profile: std::sync::Arc<crate::profiles::ProfileShared>,
    phase: Phase,
}

enum Phase {
    Requested {
        runtime: Box<Browser>,
        internal: bool,
    },
    Prepared,
    InTransit(Box<InTransit>),
    Cancelled(Box<InTransit>),
    Committed(Box<Session>),
}

struct InTransit {
    browser: Browser,
    source_session: Session,
    /// Where each moved tab sat in the source, by index within its section.
    origins: Vec<Origin>,
    active: Option<TabId>,
    split: Option<Split>,
    /// The parked split the tabs left, to put back if the move fails.
    parked: Option<Split>,
    /// The split a group move carries, rebuilt in the destination.
    group: Option<Split>,
    /// The pane the group shows as focused: the active tab when it is one, else the one used last.
    focus: Option<TabId>,
}

struct Origin {
    tab: TabId,
    section: TabSection,
    index: usize,
    /// Its place in the source's last-used order, which picks a split's lead pane.
    recent: Option<usize>,
    deferred_load: bool,
    pinned_page: Option<PinnedPage>,
    /// The folder it left (none at the root) and its entry slot there, so a failed transfer
    /// puts it back exactly, even beside an empty folder. None for favourites.
    place: Option<(Option<FolderId>, usize)>,
}

impl Transfer {
    fn involves(&self, id: u64) -> bool {
        self.source == id || self.destination == id
    }
}

pub(super) fn in_progress() -> bool {
    TRANSFER.with_borrow(Option::is_some)
}

/// The tabs a drag of `tab` carries to another window: its whole split when the drag holds the
/// split's row, else `tab` alone.
pub(super) fn moving_tabs(browser: &Browser, tab: TabId, grouped: bool) -> Vec<TabId> {
    if grouped {
        browser.split_members(tab)
    } else {
        vec![tab]
    }
}

/// The pane slots a released `card` stands for, open picker slots included: its split's panes
/// while the split holds exactly the card's tabs, else the card's lone tab.
pub(super) fn card_slots(browser: &Browser, card: &[TabId]) -> Vec<Option<TabId>> {
    if card.len() <= 1 {
        return card.iter().copied().map(Some).collect();
    }
    browser
        .splits()
        .find(|split| split.tabs().eq(card.iter().copied()))
        .map_or_else(Vec::new, |split| split.panes().to_vec())
}

/// The tabs to move for a drag released as `slots`: [`moving_tabs`], in pane order, while the
/// split still has exactly those slots. None once the split changed after release, such as a
/// config reload lowering the pane limit, so the whole move cancels instead of leaving a pane
/// behind or closing an open picker.
pub(super) fn released_tabs(
    browser: &Browser,
    tab: TabId,
    slots: &[Option<TabId>],
) -> Option<Vec<TabId>> {
    let card: Vec<TabId> = slots.iter().flatten().copied().collect();
    let unchanged = card.len() <= 1
        || browser
            .splits()
            .any(|split| split.contains(tab) && split.panes() == slots);
    (unchanged && browser.carries(tab, &card)).then(|| moving_tabs(browser, tab, card.len() > 1))
}

/// Gathers `tabs` right after the first of them. Each landed by index alone, which beside a
/// folder can put a later tab before an earlier one.
fn keep_together(
    browser: &mut Browser,
    tabs: &[TabId],
    section: TabSection,
) -> Result<(), crate::browser::Error> {
    let parent = browser.parent_of(Node::Tab(tabs[0]));
    let entries = match parent {
        Some(folder) => browser
            .folder(folder)
            .map_or(&[][..], |found| &found.children[..]),
        None => browser.section_root(section),
    };
    let slot = entries
        .iter()
        .take_while(|node| **node != Node::Tab(tabs[0]))
        .filter(|node| !matches!(node, Node::Tab(tab) if tabs.contains(tab)))
        .count();
    browser.place_tabs_at(tabs, section, parent, slot)
}

/// Whether every one of `tabs` is an internal page, or `None` when one of them is missing.
fn all_internal(browser: &Browser, tabs: &[TabId]) -> Option<bool> {
    tabs.iter()
        .map(|tab| browser.tab(*tab).map(crate::tab::Tab::is_internal))
        .try_fold(true, |all, internal| Some(internal? && all))
}

impl AppState {
    /// Requests a transfer while the source still owns the tabs. Only one handoff is in flight.
    /// The tabs land at `index` in `section`, or at root entry `slot` when it is known.
    pub(crate) fn request_tab_transfer(
        &self,
        tabs: Vec<TabId>,
        destination: u64,
        section: TabSection,
        index: usize,
        slot: Option<usize>,
    ) -> bool {
        let Some(internal) = all_internal(&self.browser, &tabs) else {
            return false;
        };
        if tabs.is_empty() || self.window_id == destination || !self.workers_started {
            return false;
        }
        let registered = WINDOW_REGISTRY.get().is_some_and(|registry| {
            let registry = registry
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            [self.window_id, destination].into_iter().all(|id| {
                registry
                    .get(&id)
                    .is_some_and(elaris_ui::WindowHandle::is_ready)
            })
        });
        if !registered {
            return false;
        }
        let accepted = TRANSFER.with_borrow_mut(|pending| {
            if pending.is_some() {
                return false;
            }
            *pending = Some(Transfer {
                source: self.window_id,
                destination,
                tabs,
                section,
                index,
                slot,
                profile: std::sync::Arc::clone(&self.shared),
                phase: Phase::Requested {
                    runtime: Box::new(self.browser.transfer_buffer()),
                    internal,
                },
            });
            true
        });
        if accepted {
            crate::engine::wake_all_windows();
        }
        accepted
    }

    pub(super) fn tab_transfer_blocks_session(&self) -> bool {
        TRANSFER.with_borrow(|pending| {
            pending.as_ref().is_some_and(|transfer| {
                transfer.involves(self.window_id)
                    && matches!(transfer.phase, Phase::InTransit(_) | Phase::Cancelled(_))
            })
        })
    }

    pub(crate) fn cancel_tab_transfer(&mut self) -> bool {
        let changed = TRANSFER.with_borrow_mut(|pending| {
            let Some(mut transfer) = pending.take() else {
                return false;
            };
            if !transfer.involves(self.window_id) {
                *pending = Some(transfer);
                return false;
            }
            if matches!(transfer.phase, Phase::Committed(_)) {
                *pending = Some(transfer);
                return false;
            }
            if let Phase::InTransit(mut moved) | Phase::Cancelled(mut moved) = transfer.phase {
                if self.window_id == transfer.source {
                    moved.restore(self);
                } else {
                    transfer.phase = Phase::Cancelled(moved);
                    *pending = Some(transfer);
                }
            }
            true
        });
        if changed {
            super::cross_window_drag::clear(self.window_id);
            crate::engine::wake_all_windows();
        }
        changed
    }

    pub(super) fn closing_tab_transfer(&mut self) {
        self.cancel_tab_transfer();
        TRANSFER.with_borrow_mut(|pending| {
            if pending.as_ref().is_some_and(|transfer| {
                transfer.source == self.window_id && matches!(transfer.phase, Phase::Committed(_))
            }) {
                pending.take();
                self.merged_away =
                    self.browser.tabs().is_empty() && self.browser.folders().is_empty();
            }
        });
    }

    pub(super) fn advance_tab_transfer(&mut self, tx: &mut Tx) -> bool {
        let preparing_source = TRANSFER.with_borrow(|pending| {
            pending.as_ref().is_some_and(|transfer| {
                transfer.source == self.window_id && matches!(transfer.phase, Phase::Prepared)
            })
        });
        if preparing_source {
            self.persist_session_if_changed();
        }
        let progressed = TRANSFER.with_borrow_mut(|pending| {
            let Some(mut transfer) = pending.take() else {
                return false;
            };
            let id = self.window_id;
            transfer.phase = match transfer.phase {
                Phase::Requested { runtime, internal } if id == transfer.destination => {
                    if !self.workers_started
                        || !std::sync::Arc::ptr_eq(&transfer.profile, &self.shared)
                        || transfer.tabs.iter().any(|tab| {
                            self.browser
                                .prepare_transfer(
                                    *tab,
                                    transfer.section,
                                    transfer.index,
                                    &runtime,
                                    internal,
                                )
                                .is_err()
                        })
                    {
                        super::cross_window_drag::clear(id);
                        return true;
                    }
                    Phase::Prepared
                }
                Phase::Prepared if id == transfer.source => {
                    let Some(moved) = InTransit::extract(self, &transfer.tabs) else {
                        super::cross_window_drag::clear(id);
                        return true;
                    };
                    Phase::InTransit(Box::new(moved))
                }
                Phase::InTransit(mut moved) if id == transfer.destination => {
                    match moved.commit(
                        self,
                        transfer.source,
                        &transfer.tabs,
                        transfer.section,
                        transfer.index,
                        transfer.slot,
                    ) {
                        Ok(()) => {
                            super::detach::committed(self, &transfer.tabs);
                            super::cross_window_drag::finish(self, &transfer.tabs, true, tx);
                            if let Some(window) = WINDOW_REGISTRY.get().and_then(|registry| {
                                registry
                                    .lock()
                                    .unwrap_or_else(std::sync::PoisonError::into_inner)
                                    .get(&id)
                                    .cloned()
                            }) {
                                window.focus();
                            }
                            tx.focus_when_shown(
                                crate::ui::viewport::focus_key(&self.browser),
                                false,
                            );
                            Phase::Committed(Box::new(moved.source_session))
                        }
                        Err(error) => {
                            super::cross_window_drag::finish(self, &transfer.tabs, false, tx);
                            elaris_core::log::warn!("browser", "tab transfer failed: {error}");
                            Phase::Cancelled(moved)
                        }
                    }
                }
                Phase::Committed(session) if id == transfer.source => {
                    self.last_saved_session = Some(*session);
                    self.saved_session_revision = self.browser.session_revision();
                    self.tab_drag.cancel();
                    if self.browser.tabs().is_empty()
                        && self.browser.folders().is_empty()
                        && WINDOW_REGISTRY.get().is_some_and(|registry| {
                            registry
                                .lock()
                                .unwrap_or_else(std::sync::PoisonError::into_inner)
                                .get(&transfer.destination)
                                .is_some_and(elaris_ui::WindowHandle::is_ready)
                        })
                    {
                        self.merged_away = true;
                        tx.close_window();
                    }

                    return true;
                }
                Phase::InTransit(mut moved) if id == transfer.source => {
                    moved.source_session = self.session_snapshot();
                    transfer.phase = Phase::InTransit(moved);
                    *pending = Some(transfer);
                    return false;
                }
                Phase::Cancelled(mut moved) if id == transfer.source => {
                    moved.restore(self);
                    return true;
                }
                phase => {
                    transfer.phase = phase;
                    *pending = Some(transfer);
                    return false;
                }
            };
            *pending = Some(transfer);
            true
        });
        if progressed {
            crate::engine::wake_all_windows();
        }
        progressed
    }

    pub(super) fn persist_transfer(
        &mut self,
        source: u64,
        source_session: &Session,
    ) -> Result<(), String> {
        // Both windows belong to the same browsing mode. Private handoffs are memory-only.
        if self.browser.private {
            return Ok(());
        }
        let Some(storage) = &self.storage else {
            return Ok(());
        };
        let destination_session = self.session_snapshot();
        let mut registry = self.shared.sessions();
        let updated =
            registry.transferred(source, source_session, self.window_id, &destination_session);
        let snapshot = updated.snapshot();
        if source_session.is_empty() {
            storage.commit_merged_session(snapshot)?;
        } else {
            storage.save_sessions_for_launch(snapshot, true)?;
        }
        *registry = updated;
        self.last_saved_session = Some(destination_session);
        self.saved_session_revision = self.browser.session_revision();
        Ok(())
    }
}

impl InTransit {
    /// Takes `tabs` out of the source. A group must be exactly one split's tabs in pane order.
    fn extract(source: &mut AppState, tabs: &[TabId]) -> Option<Self> {
        let mut origins = tabs
            .iter()
            .map(|&id| {
                let tab = source.browser.tab(id)?;
                let section = tab.section();
                let index = source
                    .browser
                    .section_tabs(section)
                    .position(|tab| tab.id() == id)?;
                let parent = tab.folder();
                let place = (section != TabSection::Favourite)
                    .then(|| {
                        let entries = match parent {
                            Some(folder) => &source.browser.folder(folder)?.children[..],
                            None => source.browser.section_root(section),
                        };
                        entries
                            .iter()
                            .position(|node| *node == Node::Tab(id))
                            .map(|slot| (parent, slot))
                    })
                    .flatten();
                Some(Origin {
                    tab: id,
                    section,
                    index,
                    recent: source.browser.selection.recent_index(id),
                    deferred_load: tab.engine.deferred_load,
                    pinned_page: tab.pinned_page().cloned(),
                    place,
                })
            })
            .collect::<Option<Vec<_>>>()?;
        // Restoring in index order puts each tab back before the ones that followed it.
        origins.sort_by_key(|origin| origin.index);
        let group = match tabs {
            [_] => None,
            _ => Some(
                source
                    .browser
                    .splits()
                    .find(|split| split.tabs().eq(tabs.iter().copied()))
                    .copied()?,
            ),
        };
        let active = source.browser.active_tab().map(crate::tab::Tab::id);
        let focus = group.and_then(|group| {
            active.filter(|tab| group.contains(*tab)).or_else(|| {
                source
                    .browser
                    .recent_tabs()
                    .into_iter()
                    .find(|tab| group.contains(*tab))
            })
        });
        let mut moved = Self {
            browser: source.browser.transfer_buffer(),
            source_session: source.session_snapshot(),
            origins,
            active,
            split: source.browser.split,
            parked: source
                .browser
                .parked_splits
                .iter()
                .find(|split| tabs.iter().any(|tab| split.contains(*tab)))
                .copied(),
            group,
            focus,
        };
        // The active tab leaves last, so the source never shows another pane of the group.
        let mut order: Vec<_> = moved
            .origins
            .iter()
            .map(|origin| (origin.tab, origin.section))
            .collect();
        order.sort_by_key(|(tab, _)| Some(*tab) == moved.active);
        for (tab, section) in order {
            if move_tab(
                &mut source.browser,
                &mut moved.browser,
                tab,
                section,
                0,
                moved.group.is_none(),
            )
            .is_err()
            {
                moved.restore(source);
                return None;
            }
        }
        moved.source_session = source.session_snapshot();
        Some(moved)
    }

    fn commit(
        &mut self,
        destination: &mut AppState,
        source: u64,
        tabs: &[TabId],
        section: TabSection,
        index: usize,
        slot: Option<usize>,
    ) -> Result<(), String> {
        let active = destination.browser.active_tab().map(crate::tab::Tab::id);
        let split = destination.browser.split;
        let parked = destination.browser.parked_splits.clone();
        if self.group.is_some() {
            // An open split picker would otherwise take the first arriving tab.
            destination.browser.park_split();
        }
        let result = tabs
            .iter()
            .enumerate()
            .try_for_each(|(offset, tab)| {
                move_tab(
                    &mut self.browser,
                    &mut destination.browser,
                    *tab,
                    section,
                    index + offset,
                    self.group.is_none(),
                )
            })
            .and_then(|()| match slot {
                Some(slot) => destination.browser.place_tabs_at(tabs, section, None, slot),
                None if tabs.len() > 1 && section != TabSection::Favourite => {
                    keep_together(&mut destination.browser, tabs, section)
                }
                None => Ok(()),
            })
            .map_err(|error| error.to_string())
            .and_then(|()| {
                let shown = self.group.map(|group| {
                    let shown = self
                        .focus
                        .filter(|tab| group.contains(*tab))
                        .unwrap_or(tabs[0]);
                    destination.browser.receive_split(group, shown);
                    shown
                });
                destination.persist_transfer(source, &self.source_session)?;
                // Pages wake only once the move is saved, so a failed one leaves them asleep.
                if let Some(shown) = shown {
                    destination.browser.activate_tab(shown);
                }
                Ok(())
            });
        if let Err(error) = result {
            // The old selection comes back first, so taking the tabs out never shows one of
            // them, which would wake a sleeping page.
            destination.browser.split = split;
            destination.browser.parked_splits = parked;
            destination.browser.mark_session_changed();
            if let Some(id) = active {
                destination.browser.activate_tab(id);
            } else {
                destination.browser.clear_active_tab();
            }
            for &tab in tabs {
                if destination.browser.tab(tab).is_some()
                    && let Err(error) = move_tab(
                        &mut destination.browser,
                        &mut self.browser,
                        tab,
                        section,
                        0,
                        self.group.is_none(),
                    )
                {
                    elaris_core::log::error!(
                        "browser",
                        "could not put a tab back after a failed transfer: {error:?}"
                    );
                }
            }
            return Err(error);
        }
        Ok(())
    }

    /// Puts every tab still in transit back in the source, with the splits they left.
    fn restore(&mut self, source: &mut AppState) {
        for origin in &self.origins {
            if self.browser.tab(origin.tab).is_none() {
                continue;
            }
            let index = origin
                .index
                .min(source.browser.section_tabs(origin.section).count());
            if let Err(error) = move_tab(
                &mut self.browser,
                &mut source.browser,
                origin.tab,
                origin.section,
                index,
                self.group.is_none(),
            ) {
                elaris_core::log::error!(
                    "browser",
                    "could not restore a tab after a failed transfer: {error:?}"
                );
                continue;
            }
            // Arriving tabs land by index at the root, so each goes back to the exact entry it
            // left: inside its folder, or beside an empty one. A folder gone meanwhile keeps the
            // index placement.
            if let Some((parent, slot)) = origin.place {
                let _ = source
                    .browser
                    .place_tabs_at(&[origin.tab], origin.section, parent, slot);
            }
        }
        let tabs: Vec<TabId> = self.origins.iter().map(|origin| origin.tab).collect();
        if let Some(split) = self
            .split
            .filter(|split| tabs.iter().any(|tab| split.contains(*tab)))
        {
            put_back(&mut source.browser, split, true);
        }
        if let Some(parked) = self.parked {
            put_back(&mut source.browser, parked, false);
        }
        let mut used: Vec<_> = self
            .origins
            .iter()
            .filter_map(|origin| Some((origin.recent?, origin.tab)))
            .collect();
        used.sort_by_key(|(index, _)| *index);
        for (index, tab) in used {
            if source.browser.tab(tab).is_some() {
                source.browser.selection.insert_recent(tab, index);
            }
        }
        if let Some(active) = self.active {
            source.browser.activate_tab(active);
        } else {
            source.browser.clear_active_tab();
        }
        for origin in &self.origins {
            if let Some(tab) = source.browser.tab_mut(origin.tab) {
                tab.engine.deferred_load = origin.deferred_load;
                tab.set_pinned_page(origin.pinned_page.clone());
            }
        }
    }
}

/// Moves `tab` between windows. A single tab is shown where it lands. A split's tabs are not:
/// showing each pane would wake pages the split's own activation or trim may leave asleep.
fn move_tab(
    from: &mut Browser,
    to: &mut Browser,
    tab: TabId,
    section: TabSection,
    index: usize,
    activate: bool,
) -> Result<(), crate::browser::Error> {
    if activate {
        from.transfer_tab(to, tab, section, index)
    } else {
        from.hand_over_tab(to, tab, section, index)
    }
}

/// Puts back the split `saved` that moved tabs left, as the current split or a parked one. It
/// replaces the splits made only of its tabs while they were away, such as the remainder they
/// left or a parked copy, and leaves out tabs that closed or joined an unrelated split.
fn put_back(browser: &mut Browser, saved: Split, current: bool) {
    let within = |split: &Split| split.tabs().all(|tab| saved.contains(tab));
    if browser.split.as_ref().is_some_and(within) {
        browser.split = None;
    }
    browser.parked_splits.retain(|split| !within(split));
    if current {
        browser.park_split();
    }
    let mut original = saved;
    let mut lost = false;
    for pane in &mut original.panes {
        if pane.is_some_and(|tab| {
            browser.tab(tab).is_none() || browser.splits().any(|split| split.contains(tab))
        }) {
            *pane = None;
            lost = true;
        }
    }
    // With every tab back, an open pane picker stays open.
    let restored = if lost {
        original.compacted(None)
    } else {
        Some(original)
    };
    if current {
        browser.split = restored;
    } else {
        browser.parked_splits.extend(restored);
    }
    // The limit can drop while the tabs are away.
    browser.trim_splits();
    browser.mark_session_changed();
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tab::Tab;

    fn request(source: &AppState, destination: &AppState, tabs: &[TabId], index: usize) {
        TRANSFER.with_borrow_mut(|pending| {
            assert!(pending.is_none());
            *pending = Some(Transfer {
                source: source.window_id,
                destination: destination.window_id,
                tabs: tabs.to_vec(),
                section: TabSection::Regular,
                index,
                slot: None,
                profile: std::sync::Arc::clone(&source.shared),
                phase: Phase::Requested {
                    runtime: Box::new(source.browser.transfer_buffer()),
                    internal: false,
                },
            });
        });
    }

    fn split_tabs(splits: &[Split]) -> Vec<Vec<TabId>> {
        splits.iter().map(|split| split.tabs().collect()).collect()
    }

    /// Opens an a|b|c split with a 0.3 ratio in `browser`, with b focused.
    fn three_pane_split(browser: &mut Browser) -> [TabId; 3] {
        browser.split_view_limit = 3;
        let [a, b, c] =
            ["a.example", "b.example", "c.example"].map(|url| browser.open_tab(url).unwrap());
        browser.activate_tab(a);
        browser.place_split(b, 1);
        assert!(browser.add_split_pane(false));
        browser.place_split(c, 2);
        browser.split.as_mut().unwrap().dividers[0] = 0.3;
        browser.activate_tab(b);
        [a, b, c]
    }

    #[test]
    fn a_missing_tab_fails_the_transfer_check_after_a_web_tab() {
        let mut browser = Browser::default();
        let web = browser.open_tab("a.example").unwrap();
        let settings = browser.open_tab("elaris://settings").unwrap();
        let missing = browser.open_tab("gone.example").unwrap();
        browser.close_tab(missing);
        assert_eq!(all_internal(&browser, &[web, missing]), None);
        assert_eq!(all_internal(&browser, &[settings]), Some(true));
        assert_eq!(all_internal(&browser, &[web, settings]), Some(false));
    }

    #[test]
    fn tabs_never_move_to_a_window_of_another_profile() {
        let source = AppState::new_in(
            &crate::profiles::ProfileShared::detached(),
            Some("one.example"),
        );
        let mut destination = AppState::new_in(
            &crate::profiles::ProfileShared::detached(),
            Some("two.example"),
        );
        destination.workers_started = true;
        let tab = source.browser.active_tab().unwrap().id();
        let destination_tabs = destination.browser.tabs().len();
        request(&source, &destination, &[tab], 1);

        let tx = &mut Tx::default();
        assert!(destination.advance_tab_transfer(tx));
        assert!(!in_progress(), "the handoff is abandoned, not advanced");
        assert!(source.browser.tab(tab).is_some());
        assert_eq!(destination.browser.tabs().len(), destination_tabs);
    }

    #[test]
    fn a_split_moves_to_another_window_whole_and_shown() {
        let mut source = AppState::new(Some("keep.example"));
        let mut destination = AppState::new(Some("two.example"));
        destination.workers_started = true;
        destination.browser.split_view_limit = 3;
        let [a, b, c] = three_pane_split(&mut source.browser);
        request(
            &source,
            &destination,
            &moving_tabs(&source.browser, b, true),
            1,
        );

        let tx = &mut Tx::default();
        assert!(destination.advance_tab_transfer(tx));
        assert!(source.advance_tab_transfer(tx));
        assert!(destination.advance_tab_transfer(tx));
        assert!(source.advance_tab_transfer(tx));
        let shown = destination.browser.displayed_split().unwrap();
        assert_eq!(shown.tabs().collect::<Vec<_>>(), [a, b, c]);
        assert_eq!(shown.dividers[0], 0.3);
        assert_eq!(destination.browser.active_tab().unwrap().id(), b);
        assert!(source.browser.split.is_none());
        assert!(source.browser.parked_splits.is_empty());
        assert!(
            [a, b, c]
                .iter()
                .all(|tab| source.browser.tab(*tab).is_none())
        );
        assert_eq!(source.browser.tabs().len(), 1);
    }

    #[test]
    fn a_parked_split_keeps_its_focused_pane_when_it_moves() {
        let mut source = AppState::new(Some("keep.example"));
        let mut destination = AppState::new(Some("two.example"));
        destination.workers_started = true;
        destination.browser.split_view_limit = 3;
        let [a, b, c] = three_pane_split(&mut source.browser);
        source.browser.park_split();
        let other = source.browser.open_tab("d.example").unwrap();
        source.browser.activate_tab(other);
        request(&source, &destination, &[a, b, c], 1);

        let tx = &mut Tx::default();
        assert!(destination.advance_tab_transfer(tx));
        assert!(source.advance_tab_transfer(tx));
        assert!(destination.advance_tab_transfer(tx));
        assert_eq!(destination.browser.active_tab().unwrap().id(), b);
    }

    #[test]
    fn panes_past_the_destination_limit_arrive_as_normal_tabs() {
        let mut source = AppState::new(Some("keep.example"));
        let mut destination = AppState::new(Some("two.example"));
        destination.workers_started = true;
        let other = destination.browser.active_tab().unwrap().id();
        let [a, b, c] = three_pane_split(&mut source.browser);
        request(
            &source,
            &destination,
            &moving_tabs(&source.browser, b, true),
            0,
        );

        let tx = &mut Tx::default();
        assert!(destination.advance_tab_transfer(tx));
        assert!(source.advance_tab_transfer(tx));
        assert!(destination.advance_tab_transfer(tx));
        assert_eq!(destination.browser.visible_tabs(), [Some(a), Some(b)]);
        assert_eq!(destination.browser.active_tab().unwrap().id(), b);
        assert!(!destination.browser.splits().any(|split| split.contains(c)));
        assert_eq!(
            destination
                .browser
                .tabs()
                .iter()
                .map(Tab::id)
                .collect::<Vec<_>>(),
            [a, b, c, other]
        );
    }

    #[test]
    fn a_released_split_moves_only_while_it_still_holds_the_card() {
        let mut browser = Browser::default();
        let [a, b, c] = three_pane_split(&mut browser);
        let slots = card_slots(&browser, &[a, b, c]);
        assert_eq!(released_tabs(&browser, b, &slots), Some(vec![a, b, c]));
        assert_eq!(released_tabs(&browser, c, &[Some(c)]), Some(vec![c]));

        // A config reload lowers the limit after release: c leaves the split.
        browser.set_split_view_limit(2);
        assert_eq!(released_tabs(&browser, a, &slots), None);
    }

    #[test]
    fn a_released_split_that_loses_its_open_picker_stays_put() {
        let mut browser = Browser::default();
        browser.split_view_limit = 3;
        let [a, b] = ["a.example", "b.example"].map(|url| browser.open_tab(url).unwrap());
        browser.activate_tab(a);
        browser.place_split(b, 1);
        assert!(browser.add_split_pane(false));
        let slots = card_slots(&browser, &[a, b]);
        assert_eq!(slots, [Some(a), Some(b), None]);
        assert_eq!(released_tabs(&browser, a, &slots), Some(vec![a, b]));

        // A config reload lowers the limit after release and closes the picker.
        browser.set_split_view_limit(2);
        assert_eq!(released_tabs(&browser, a, &slots), None);
    }

    #[test]
    fn a_released_split_whose_panes_were_reordered_stays_put() {
        let mut browser = Browser::default();
        let [a, b, c] = three_pane_split(&mut browser);
        let slots = card_slots(&browser, &[a, b, c]);
        browser.swap_split_of(a);
        assert_eq!(released_tabs(&browser, a, &slots), None);
    }

    #[test]
    fn a_deferred_pane_past_the_destination_limit_stays_unloaded() {
        let mut source = AppState::new(Some("keep.example"));
        let mut destination = AppState::new(Some("two.example"));
        destination.workers_started = true;
        let [a, b, c] = three_pane_split(&mut source.browser);
        source.browser.tab_mut(c).unwrap().engine.deferred_load = true;
        request(&source, &destination, &[a, b, c], 0);

        let tx = &mut Tx::default();
        assert!(destination.advance_tab_transfer(tx));
        assert!(source.advance_tab_transfer(tx));
        assert!(destination.advance_tab_transfer(tx));
        assert_eq!(destination.browser.visible_tabs(), [Some(a), Some(b)]);
        assert!(destination.browser.tab(c).unwrap().engine.deferred_load);
    }

    #[test]
    fn detaching_a_split_row_opens_a_window_holding_that_split() {
        let mut source = AppState::new(Some("keep.example"));
        // Built as `detach::release` builds it: empty, without the startup New Tab.
        let mut destination = AppState::new_window();
        destination.discard_startup_tab();
        destination.workers_started = true;
        destination.browser.split_view_limit = 3;
        let [a, b, c] = three_pane_split(&mut source.browser);
        request(
            &source,
            &destination,
            &moving_tabs(&source.browser, a, true),
            0,
        );

        let tx = &mut Tx::default();
        assert!(destination.advance_tab_transfer(tx));
        assert!(source.advance_tab_transfer(tx));
        assert!(destination.advance_tab_transfer(tx));
        let shown = destination.browser.displayed_split().unwrap();
        assert_eq!(shown.tabs().collect::<Vec<_>>(), [a, b, c]);
        assert_eq!(shown.dividers[0], 0.3);
        assert_eq!(destination.browser.tabs().len(), 3);
        assert_eq!(destination.browser.active_tab().unwrap().id(), b);
    }

    #[test]
    fn a_failed_split_move_leaves_both_windows_as_they_were() {
        let mut source = AppState::new(Some("keep.example"));
        let mut destination = AppState::new(Some("two.example"));
        destination.workers_started = true;
        destination.browser.split_view_limit = 3;
        let keep = source.browser.active_tab().unwrap().id();
        let [a, b, c] = three_pane_split(&mut source.browser);
        // Only a move that empties the source saves synchronously, so only it can fail here.
        source.browser.close_tab(keep);
        let destination_tabs: Vec<_> = destination.browser.tabs().iter().map(Tab::id).collect();
        let destination_active = destination.browser.active_tab().unwrap().id();
        let data =
            std::env::temp_dir().join(format!("elaris-failed-group-move-{}", std::process::id()));
        let session_file = data.join("session.json");
        let storage = crate::storage::Storage::open(crate::storage::Paths {
            application_dir: data.clone(),
            profile_dir: data.join("profile"),
            history_file: data.join("history.sqlite"),
            session_file: session_file.clone(),
            download_history_file: data.join("downloads.json"),
            bookmarks_file: data.join("bookmarks.toml"),
            passport_file: data.join("passport.json"),
            config_file: data.join("config.toml"),
        })
        .unwrap();
        // An existing directory prevents the worker from atomically replacing the session file.
        std::fs::create_dir(&session_file).unwrap();
        destination.storage = Some(std::sync::Arc::new(storage));
        request(&source, &destination, &[a, b, c], 1);

        let tx = &mut Tx::default();
        assert!(destination.advance_tab_transfer(tx));
        assert!(source.advance_tab_transfer(tx));
        assert!(destination.advance_tab_transfer(tx));
        assert!(source.advance_tab_transfer(tx));
        let shown = source.browser.displayed_split().unwrap();
        assert_eq!(shown.tabs().collect::<Vec<_>>(), [a, b, c]);
        assert_eq!(shown.dividers[0], 0.3);
        assert_eq!(source.browser.active_tab().unwrap().id(), b);
        assert_eq!(
            destination
                .browser
                .tabs()
                .iter()
                .map(Tab::id)
                .collect::<Vec<_>>(),
            destination_tabs
        );
        assert!(destination.browser.split.is_none());
        assert_eq!(
            destination.browser.active_tab().unwrap().id(),
            destination_active
        );
        drop(destination);
        std::fs::remove_dir_all(data).unwrap();
    }

    #[test]
    fn a_failed_split_move_leaves_a_sleeping_pane_asleep() {
        let mut source = AppState::new(Some("keep.example"));
        let mut destination = AppState::new(Some("two.example"));
        destination.workers_started = true;
        destination.browser.split_view_limit = 3;
        let (engine, _fake) = crate::engine::Engine::fake();
        source.browser.connect(engine.clone());
        destination.browser.connect(engine);
        let keep = source.browser.active_tab().unwrap().id();
        let [a, b, c] = three_pane_split(&mut source.browser);
        source.browser.activate_tab(keep);
        source.browser.tab_mut(c).unwrap().asleep = true;
        let data = std::env::temp_dir().join(format!(
            "elaris-failed-sleeping-group-move-{}",
            std::process::id()
        ));
        std::fs::create_dir_all(&data).unwrap();
        let session_file = data.join("session.json");
        // A session that can't be read is never overwritten, so the move can't be saved.
        std::fs::write(&session_file, "not a session").unwrap();
        let storage = crate::storage::Storage::open(crate::storage::Paths {
            application_dir: data.clone(),
            profile_dir: data.join("profile"),
            history_file: data.join("history.sqlite"),
            session_file,
            download_history_file: data.join("downloads.json"),
            bookmarks_file: data.join("bookmarks.toml"),
            passport_file: data.join("passport.json"),
            config_file: data.join("config.toml"),
        })
        .unwrap();
        destination.storage = Some(std::sync::Arc::new(storage));
        request(&source, &destination, &[a, b, c], 1);

        let tx = &mut Tx::default();
        assert!(destination.advance_tab_transfer(tx));
        assert!(source.advance_tab_transfer(tx));
        assert!(destination.advance_tab_transfer(tx));
        assert!(source.advance_tab_transfer(tx));
        assert_eq!(source.browser.active_tab().unwrap().id(), keep);
        assert!(source.browser.tab(c).unwrap().asleep);
        drop(destination);
        std::fs::remove_dir_all(data).unwrap();
    }

    #[test]
    fn a_cancelled_split_move_puts_the_whole_parked_split_back() {
        let mut source = AppState::new(Some("keep.example"));
        let mut destination = AppState::new(Some("two.example"));
        destination.workers_started = true;
        let [a, b, c] = three_pane_split(&mut source.browser);
        source.browser.park_split();
        let other = source.browser.open_tab("d.example").unwrap();
        source.browser.activate_tab(other);
        let recent = source.browser.recent_tabs();
        request(&source, &destination, &[a, b, c], 1);

        let tx = &mut Tx::default();
        assert!(destination.advance_tab_transfer(tx));
        assert!(source.advance_tab_transfer(tx));
        assert!(source.cancel_tab_transfer());
        assert!(source.browser.split.is_none());
        assert_eq!(split_tabs(&source.browser.parked_splits), [vec![a, b, c]]);
        assert_eq!(source.browser.parked_splits[0].dividers[0], 0.3);
        assert_eq!(source.browser.active_tab().unwrap().id(), other);
        // b stays the split's last-used pane, so it still leads the row.
        assert_eq!(source.browser.recent_tabs(), recent);
        assert!(destination.browser.tab(a).is_none());
    }

    #[test]
    fn a_cancelled_split_move_keeps_the_open_pane_picker() {
        let mut source = AppState::new(Some("keep.example"));
        let mut destination = AppState::new(Some("two.example"));
        destination.workers_started = true;
        let browser = &mut source.browser;
        browser.split_view_limit = 3;
        let [a, b] = ["a.example", "b.example"].map(|url| browser.open_tab(url).unwrap());
        browser.activate_tab(a);
        browser.place_split(b, 1);
        assert!(browser.add_split_pane(false));
        request(&source, &destination, &[a, b], 1);

        let tx = &mut Tx::default();
        assert!(destination.advance_tab_transfer(tx));
        assert!(source.advance_tab_transfer(tx));
        assert!(source.cancel_tab_transfer());
        assert_eq!(
            source.browser.split.unwrap().panes(),
            [Some(a), Some(b), None]
        );
    }

    #[test]
    fn a_split_move_keeps_the_open_pane_picker() {
        let mut source = AppState::new(Some("keep.example"));
        let mut destination = AppState::new(Some("two.example"));
        destination.workers_started = true;
        destination.browser.split_view_limit = 3;
        let browser = &mut source.browser;
        browser.split_view_limit = 3;
        let [a, b] = ["a.example", "b.example"].map(|url| browser.open_tab(url).unwrap());
        browser.activate_tab(a);
        browser.place_split(b, 1);
        assert!(browser.add_split_pane(false));
        request(&source, &destination, &[a, b], 1);

        let tx = &mut Tx::default();
        assert!(destination.advance_tab_transfer(tx));
        assert!(source.advance_tab_transfer(tx));
        assert!(destination.advance_tab_transfer(tx));
        assert_eq!(
            destination.browser.displayed_split().unwrap().panes(),
            [Some(a), Some(b), None]
        );
    }

    #[test]
    fn cancelled_handoff_puts_a_whole_parked_split_back() {
        let mut source = AppState::new(Some("one.example"));
        let mut destination = AppState::new(Some("two.example"));
        destination.workers_started = true;
        let browser = &mut source.browser;
        browser.split_view_limit = 3;
        let [a, b, c, other] = ["a.example", "b.example", "c.example", "d.example"]
            .map(|url| browser.open_tab(url).unwrap());
        browser.place_split(a, 0);
        browser.place_split(b, 1);
        assert!(browser.add_split_pane(false));
        browser.place_split(c, 2);
        browser.park_split();
        browser.activate_tab(other);
        request(&source, &destination, &[a], 1);

        let tx = &mut Tx::default();
        assert!(destination.advance_tab_transfer(tx));
        assert!(source.advance_tab_transfer(tx));
        assert!(source.cancel_tab_transfer());
        assert!(source.browser.split.is_none());
        assert_eq!(split_tabs(&source.browser.parked_splits), [vec![a, b, c]]);
        assert_eq!(source.browser.active_tab().unwrap().id(), other);
    }

    #[test]
    fn failed_merge_save_keeps_the_destination_splits() {
        let mut source = AppState::new(Some("one.example"));
        let moved = source.browser.active_tab().unwrap().id();
        let mut destination = AppState::new(Some("two.example"));
        destination.workers_started = true;
        let browser = &mut destination.browser;
        let [a, b, c, d] = ["a.example", "b.example", "c.example", "d.example"]
            .map(|url| browser.open_tab(url).unwrap());
        browser.activate_tab(c);
        browser.place_split(d, 1);
        browser.activate_tab(a);
        browser.place_split(b, 1);
        let before = section_index(&destination, c);
        let data =
            std::env::temp_dir().join(format!("elaris-failed-merge-splits-{}", std::process::id()));
        let session_file = data.join("session.json");
        let storage = crate::storage::Storage::open(crate::storage::Paths {
            application_dir: data.clone(),
            profile_dir: data.join("profile"),
            history_file: data.join("history.sqlite"),
            session_file: session_file.clone(),
            download_history_file: data.join("downloads.json"),
            bookmarks_file: data.join("bookmarks.toml"),
            passport_file: data.join("passport.json"),
            config_file: data.join("config.toml"),
        })
        .unwrap();
        // An existing directory prevents the worker from atomically replacing the session file.
        std::fs::create_dir(&session_file).unwrap();
        destination.storage = Some(std::sync::Arc::new(storage));
        request(&source, &destination, &[moved], before);

        let tx = &mut Tx::default();
        assert!(destination.advance_tab_transfer(tx));
        assert!(source.advance_tab_transfer(tx));
        assert!(destination.advance_tab_transfer(tx));
        assert!(source.advance_tab_transfer(tx));
        assert!(destination.browser.tab(moved).is_none());
        assert_eq!(
            split_tabs(destination.browser.split.as_slice()),
            [vec![a, b]]
        );
        assert_eq!(split_tabs(&destination.browser.parked_splits), [vec![c, d]]);
        assert_eq!(destination.browser.active_tab().unwrap().id(), b);
        drop(destination);
        std::fs::remove_dir_all(data).unwrap();
    }

    fn section_index(state: &AppState, tab: TabId) -> usize {
        state
            .browser
            .section_tabs(TabSection::Regular)
            .position(|candidate| candidate.id() == tab)
            .unwrap()
    }

    #[test]
    fn handoff_keeps_the_old_snapshot_until_both_new_owners_can_be_saved_together() {
        let _registry = crate::app::tests::session_registry_guard();
        let mut source = AppState::new(Some("one.example"));
        let mut destination = AppState::new(Some("two.example"));
        destination.workers_started = true;
        let (engine, fake) = crate::engine::Engine::fake();
        source.browser.connect(engine.clone());
        destination.browser.connect(engine);
        while fake.commands.try_recv().is_ok() {}
        let data =
            std::env::temp_dir().join(format!("elaris-transfer-session-{}", std::process::id()));
        let paths = crate::storage::Paths {
            application_dir: data.clone(),
            profile_dir: data.join("profile"),
            history_file: data.join("history.sqlite"),
            session_file: data.join("session.json"),
            download_history_file: data.join("downloads.json"),
            bookmarks_file: data.join("bookmarks.toml"),
            passport_file: data.join("passport.json"),
            config_file: data.join("config.toml"),
        };
        let storage = std::sync::Arc::new(crate::storage::Storage::open(paths).unwrap());
        source.storage = Some(storage.clone());
        destination.storage = Some(storage.clone());
        source.persist_session();
        destination.persist_session();
        storage.flush_on_close().unwrap();
        let prior = std::fs::read(data.join("session.json")).unwrap();
        let tab = source.browser.active_tab().unwrap().id();
        let surface = source.browser.tab(tab).unwrap().surface.clone();
        request(&source, &destination, &[tab], 1);

        let tx = &mut Tx::default();
        assert!(destination.advance_tab_transfer(tx));
        assert!(source.advance_tab_transfer(tx));
        assert!(source.browser.tab(tab).is_none());
        assert!(destination.browser.tab(tab).is_none());
        source.persist_session_if_changed();
        destination.persist_session_if_changed();
        storage.flush_on_close().unwrap();
        assert_eq!(std::fs::read(data.join("session.json")).unwrap(), prior);

        assert!(destination.advance_tab_transfer(tx));
        assert!(!source.cancel_tab_transfer());
        assert!(in_progress());
        source.closing_tab_transfer();
        assert!(source.merged_away);
        assert!(!in_progress());
        source.persist_session();
        assert_eq!(destination.browser.active_tab().unwrap().id(), tab);
        assert_eq!(destination.browser.tab(tab).unwrap().surface, surface);
        assert!(fake.commands.try_iter().all(|command| !matches!(
            command,
            crate::engine::Command::Open(..) | crate::engine::Command::Close(_)
        )));
        storage.flush_on_close().unwrap();
        let json = std::fs::read_to_string(data.join("session.json")).unwrap();
        assert_eq!(json.matches("one.example").count(), 1);
        let sessions = source.shared.sessions();
        assert!(sessions.get(source.window_id).is_none());
        assert_eq!(
            sessions.get(destination.window_id),
            Some(&destination.session_snapshot())
        );
        drop(sessions);
        super::super::remove_window_session(&source.shared, source.window_id, &storage);
        super::super::remove_window_session(&destination.shared, destination.window_id, &storage);
        storage.flush_on_close().unwrap();
        drop(source);
        drop(destination);
        drop(storage);
        std::fs::remove_dir_all(data).unwrap();
    }

    #[test]
    fn private_tab_handoff_keeps_both_windows_out_of_the_session_registry() {
        let _registry = crate::app::tests::session_registry_guard();
        let mut source = AppState::new(Some("https://example.com/"));
        let mut destination = AppState::new(Some("https://example.org/"));
        source.browser.private = true;
        destination.browser.private = true;
        destination.workers_started = true;
        let data = std::env::temp_dir().join(format!(
            "elaris-private-transfer-{}-{}",
            std::process::id(),
            destination.window_id
        ));
        let storage = crate::storage::Storage::open(crate::storage::Paths {
            application_dir: data.clone(),
            profile_dir: data.join("profile"),
            history_file: data.join("history.sqlite"),
            session_file: data.join("session.json"),
            download_history_file: data.join("downloads.json"),
            bookmarks_file: data.join("bookmarks.toml"),
            passport_file: data.join("passport.json"),
            config_file: data.join("config.toml"),
        })
        .unwrap();
        destination.storage = Some(std::sync::Arc::new(storage));
        let tab = source.browser.active_tab().unwrap().id();
        request(&source, &destination, &[tab], 1);
        let tx = &mut Tx::default();
        assert!(destination.advance_tab_transfer(tx));
        assert!(source.advance_tab_transfer(tx));
        assert!(destination.advance_tab_transfer(tx));
        assert!(source.advance_tab_transfer(tx));
        assert_eq!(destination.browser.active_tab().unwrap().id(), tab);

        destination
            .storage
            .as_ref()
            .unwrap()
            .flush_on_close()
            .unwrap();
        assert!(!data.join("session.json").exists());
        {
            let registry = destination.shared.sessions();
            assert!(registry.get(source.window_id).is_none());
            assert!(registry.get(destination.window_id).is_none());
        }
        drop(destination);
        std::fs::remove_dir_all(data).unwrap();
    }

    #[test]
    fn failed_merge_save_restores_tab_and_leaves_source_open() {
        let _registry = crate::app::tests::session_registry_guard();
        let mut source = AppState::new(Some("one.example"));
        let moved = source.browser.active_tab().unwrap().id();
        let moved_surface = source.browser.tab(moved).unwrap().surface.clone();
        let previous = source.session_snapshot();
        let mut destination = AppState::new(Some("two.example"));
        destination.workers_started = true;
        let data = std::env::temp_dir().join(format!("elaris-failed-merge-{}", std::process::id()));
        let session_file = data.join("session.json");
        let storage = crate::storage::Storage::open(crate::storage::Paths {
            application_dir: data.clone(),
            profile_dir: data.join("profile"),
            history_file: data.join("history.sqlite"),
            session_file: session_file.clone(),
            download_history_file: session_file.with_file_name("downloads.json"),
            bookmarks_file: data.join("bookmarks.toml"),
            passport_file: session_file.with_file_name("passport.json"),
            config_file: data.join("config.toml"),
        })
        .unwrap();
        // An existing directory prevents the worker from atomically replacing the session file.
        std::fs::create_dir(&session_file).unwrap();
        destination.storage = Some(std::sync::Arc::new(storage));
        request(&source, &destination, &[moved], 1);
        let tx = &mut Tx::default();
        assert!(destination.advance_tab_transfer(tx));
        assert!(source.advance_tab_transfer(tx));
        assert!(destination.advance_tab_transfer(tx));
        assert!(source.advance_tab_transfer(tx));
        assert_eq!(source.session_snapshot(), previous);
        assert_eq!(source.browser.active_tab().unwrap().id(), moved);
        assert_eq!(source.browser.tab(moved).unwrap().surface, moved_surface);
        assert!(destination.browser.tab(moved).is_none());
        assert!(!source.merged_away);
        assert!(
            session_file.is_dir(),
            "failed save must leave the blocking path intact"
        );
        drop(destination);
        std::fs::remove_dir_all(data).unwrap();
    }

    #[test]
    fn rejected_session_save_restores_tab_when_source_still_has_tabs() {
        let mut source = AppState::new(Some("one.example"));
        let original = source.browser.active_tab().unwrap().id();
        let moved = source.browser.open_tab("another.example").unwrap();
        source.browser.activate_tab(moved);
        // A pinned tab away from its pinned page keeps that page when it comes back.
        source
            .browser
            .move_tab_to(moved, TabSection::Pinned, 0)
            .unwrap();
        source.browser.tab_mut(moved).unwrap().url = "https://another.example/away".into();
        let source_before = source.session_snapshot();
        let moved_surface = source.browser.tab(moved).unwrap().surface.clone();

        let mut destination = AppState::new(Some("two.example"));
        destination.workers_started = true;
        let destination_before = destination.session_snapshot();
        let destination_active = destination.browser.active_tab().unwrap().id();

        let data = tempfile::tempdir().unwrap();
        let session_file = data.path().join("session.json");
        let unsupported_session = br#"{"format":255,"restore_on_launch":true,"windows":[]}"#;
        std::fs::write(&session_file, unsupported_session).unwrap();
        let storage = crate::storage::Storage::open(crate::storage::Paths {
            application_dir: data.path().to_owned(),
            profile_dir: data.path().join("profile"),
            history_file: data.path().join("history.sqlite"),
            session_file: session_file.clone(),
            download_history_file: data.path().join("downloads.json"),
            bookmarks_file: data.path().join("bookmarks.toml"),
            passport_file: data.path().join("passport.json"),
            config_file: data.path().join("config.toml"),
        })
        .unwrap();
        destination.storage = Some(std::sync::Arc::new(storage));

        request(&source, &destination, &[moved], 1);
        let tx = &mut Tx::default();
        assert!(destination.advance_tab_transfer(tx));
        assert!(source.advance_tab_transfer(tx));
        assert!(source.browser.tab(moved).is_none());
        assert!(source.browser.tab(original).is_some());

        assert!(destination.advance_tab_transfer(tx));
        assert!(source.advance_tab_transfer(tx));
        assert!(!in_progress());
        assert_eq!(source.session_snapshot(), source_before);
        assert_eq!(source.browser.active_tab().unwrap().id(), moved);
        assert_eq!(source.browser.tab(moved).unwrap().surface, moved_surface);
        assert_ne!(
            source
                .browser
                .tab(moved)
                .unwrap()
                .pinned_page()
                .unwrap()
                .url,
            "https://another.example/away"
        );
        assert_eq!(destination.session_snapshot(), destination_before);
        assert_eq!(
            destination.browser.active_tab().unwrap().id(),
            destination_active
        );
        assert!(destination.browser.tab(moved).is_none());
        assert_eq!(std::fs::read(&session_file).unwrap(), unsupported_session);
    }

    #[test]
    fn destination_closure_restores_the_original_owner_and_selection() {
        let mut source = AppState::new(Some("one.example"));
        let mut destination = AppState::new(Some("two.example"));
        destination.workers_started = true;
        let tab = source.browser.active_tab().unwrap().id();
        let previous = source.session_snapshot();
        request(&source, &destination, &[tab], 1);

        let tx = &mut Tx::default();
        assert!(destination.advance_tab_transfer(tx));
        assert!(source.advance_tab_transfer(tx));
        destination.closing_tab_transfer();
        assert!(source.tab_transfer_blocks_session());
        assert!(source.advance_tab_transfer(tx));
        assert_eq!(source.browser.active_tab().unwrap().id(), tab);
        assert_eq!(source.session_snapshot(), previous);
        assert!(!source.tab_transfer_blocks_session());
        assert!(destination.browser.tab(tab).is_none());
    }
    #[test]
    fn invalidated_destination_index_rolls_back_the_handoff() {
        let mut source = AppState::new(Some("one.example"));
        let mut destination = AppState::new(Some("two.example"));
        destination.workers_started = true;
        let tab = source.browser.active_tab().unwrap().id();
        let previous = source.session_snapshot();
        let destination_tab = destination.browser.active_tab().unwrap().id();
        request(&source, &destination, &[tab], 1);

        let tx = &mut Tx::default();
        assert!(destination.advance_tab_transfer(tx));
        assert!(source.advance_tab_transfer(tx));
        destination.browser.close_tab(destination_tab);
        assert!(destination.advance_tab_transfer(tx));
        assert!(source.advance_tab_transfer(tx));
        assert_eq!(source.session_snapshot(), previous);
        assert!(destination.browser.tab(tab).is_none());
    }
    #[test]
    fn escape_and_app_deactivation_rollback_a_pending_final_tab_transfer() {
        for escape in [true, false] {
            let mut source = AppState::new(Some("source.example"));
            let mut destination = AppState::new(Some("destination.example"));
            destination.workers_started = true;
            let tab = source.browser.active_tab().unwrap().id();
            let surface = source.browser.tab(tab).unwrap().surface.clone();
            let before = source.session_snapshot();
            let tx = &mut Tx::default();
            request(&source, &destination, &[tab], 1);
            assert!(destination.advance_tab_transfer(tx));
            assert!(source.advance_tab_transfer(tx));
            if escape {
                assert!(crate::shortcuts::on_key(
                    &mut source,
                    &elaris_ui::KeyEvent {
                        key: elaris_ui::Key::Escape,
                        mods: elaris_ui::Mods::default(),
                    },
                    tx
                ));
            } else {
                super::super::lifecycle::cancel_deactivated_drag(&mut source, tx);
            }
            assert!(!in_progress());
            assert!(!source.merged_away);
            assert_eq!(source.session_snapshot(), before);
            assert_eq!(source.browser.tab(tab).unwrap().surface, surface);
            assert!(destination.browser.tab(tab).is_none());
            assert!(source.tab_drag.visual().is_none());
            assert!(!destination.advance_tab_transfer(tx));
        }
    }

    /// A window of `count` tabs, the first open on one.example.
    fn window(count: usize) -> (AppState, Vec<TabId>) {
        let mut state = AppState::new(Some("one.example"));
        let mut tabs = vec![state.browser.active_tab().unwrap().id()];
        for index in 1..count {
            tabs.push(
                state
                    .browser
                    .open_tab(&format!("t{index}.example"))
                    .unwrap(),
            );
        }
        (state, tabs)
    }

    fn splits_holding(state: &AppState, id: TabId) -> usize {
        state
            .browser
            .splits()
            .filter(|split| split.contains(id))
            .count()
    }

    #[test]
    fn rollback_keeps_one_copy_of_a_split_parked_while_the_tab_was_away() {
        let (mut source, tabs) = window(4);
        source.browser.begin_split(tabs[0], 0);
        source.browser.place_split(tabs[1], 1);
        let mut moved = InTransit::extract(&mut source, &[tabs[3]]).unwrap();
        source.browser.begin_split(tabs[2], 0);
        moved.restore(&mut source);
        assert_eq!(splits_holding(&source, tabs[0]), 1);
        assert_eq!(splits_holding(&source, tabs[1]), 1);
    }

    #[test]
    fn rollback_puts_a_tab_back_in_the_parked_split_it_left() {
        for members in [2, 3] {
            let (mut source, tabs) = window(4);
            source.browser.split_view_limit = 3;
            source.browser.begin_split(tabs[0], 0);
            for (side, &tab) in tabs.iter().enumerate().take(members).skip(1) {
                source.browser.place_split(tab, side);
            }
            source.activate(tabs[3]);
            source.browser.park_split();
            let mut moved = InTransit::extract(&mut source, &[tabs[0]]).unwrap();
            moved.restore(&mut source);
            assert_eq!(source.browser.parked_splits.len(), 1, "{members}");
            assert_eq!(source.browser.parked_splits[0].tabs().count(), members);
        }

        // A tab of the split that joined another one meanwhile keeps that split; the rest come back.
        let (mut source, tabs) = window(4);
        source.browser.split_view_limit = 3;
        source.browser.begin_split(tabs[0], 0);
        source.browser.place_split(tabs[1], 1);
        source.browser.place_split(tabs[2], 2);
        source.activate(tabs[3]);
        source.browser.park_split();
        let mut moved = InTransit::extract(&mut source, &[tabs[0]]).unwrap();
        source.browser.begin_split(tabs[1], 0);
        source.browser.place_split(tabs[3], 1);
        moved.restore(&mut source);
        assert_eq!(splits_holding(&source, tabs[0]), 1);
        assert_eq!(source.browser.split_members(tabs[0]), [tabs[0], tabs[2]]);
        assert_eq!(source.browser.split_members(tabs[1]), [tabs[1], tabs[3]]);
    }

    fn regular_order(state: &AppState) -> Vec<(TabId, bool)> {
        state
            .browser
            .section_tabs(TabSection::Regular)
            .map(|tab| (tab.id(), tab.folder().is_some()))
            .collect()
    }

    #[test]
    fn rollback_puts_a_tab_back_in_the_middle_of_its_folder() {
        let (mut source, tabs) = window(4);
        source.browser.create_folder(&tabs[..3], "F").unwrap();
        let before = regular_order(&source);
        let mut moved = InTransit::extract(&mut source, &[tabs[1]]).unwrap();
        moved.restore(&mut source);
        assert_eq!(regular_order(&source), before);
    }

    #[test]
    fn rollback_puts_a_split_back_in_the_middle_of_its_folder() {
        let (mut source, tabs) = window(5);
        source.browser.create_folder(&tabs[..4], "F").unwrap();
        source.browser.begin_split(tabs[1], 0);
        source.browser.place_split(tabs[2], 1);
        let before = regular_order(&source);
        let mut moved = InTransit::extract(&mut source, &[tabs[1], tabs[2]]).unwrap();
        moved.restore(&mut source);
        assert_eq!(regular_order(&source), before);
        assert_eq!(source.browser.split_members(tabs[1]), [tabs[1], tabs[2]]);
    }

    fn regular_root(state: &AppState) -> Vec<Node> {
        state.browser.section_root(TabSection::Regular).to_vec()
    }

    #[test]
    fn a_drop_past_an_empty_top_level_folder_lands_past_it() {
        for members in [1, 2] {
            let (mut source, tabs) = window(3);
            if members == 2 {
                source.browser.begin_split(tabs[1], 0);
                source.browser.place_split(tabs[2], 1);
            }
            let moving = moving_tabs(&source.browser, tabs[1], members == 2);
            let mut destination = AppState::new(Some("x.example"));
            let x = destination.browser.active_tab().unwrap().id();
            let empty = destination
                .browser
                .create_empty_folder(TabSection::Regular, None, "E")
                .unwrap();
            let mut moved = InTransit::extract(&mut source, &moving).unwrap();
            moved
                .commit(
                    &mut destination,
                    source.window_id,
                    &moving,
                    TabSection::Regular,
                    1,
                    Some(2),
                )
                .unwrap();
            let mut expected = vec![Node::Tab(x), Node::Folder(empty)];
            expected.extend(moving.iter().map(|tab| Node::Tab(*tab)));
            assert_eq!(regular_root(&destination), expected, "{members}");
        }
    }

    #[test]
    fn a_split_dropped_by_index_beside_a_folder_keeps_its_order() {
        let (mut source, tabs) = window(3);
        source.browser.begin_split(tabs[1], 0);
        source.browser.place_split(tabs[2], 1);
        let moving = moving_tabs(&source.browser, tabs[1], true);
        let mut destination = AppState::new(Some("a.example"));
        let a = destination.browser.active_tab().unwrap().id();
        let b = destination.browser.open_tab("https://b.example").unwrap();
        let folder = destination.browser.create_folder(&[a, b], "F").unwrap();
        let mut moved = InTransit::extract(&mut source, &moving).unwrap();
        moved
            .commit(
                &mut destination,
                source.window_id,
                &moving,
                TabSection::Regular,
                1,
                None,
            )
            .unwrap();
        let mut expected = vec![Node::Folder(folder)];
        expected.extend(moving.iter().map(|tab| Node::Tab(*tab)));
        assert_eq!(regular_root(&destination), expected);
    }

    #[test]
    fn a_drop_between_empty_top_level_folders_keeps_its_slot() {
        let (mut source, tabs) = window(2);
        let mut destination = AppState::new(Some("x.example"));
        let x = destination.browser.active_tab().unwrap().id();
        let [first, second] = ["A", "B"].map(|name| {
            destination
                .browser
                .create_empty_folder(TabSection::Regular, None, name)
                .unwrap()
        });
        let mut moved = InTransit::extract(&mut source, &[tabs[1]]).unwrap();
        moved
            .commit(
                &mut destination,
                source.window_id,
                &[tabs[1]],
                TabSection::Regular,
                1,
                Some(2),
            )
            .unwrap();
        assert_eq!(
            regular_root(&destination),
            [
                Node::Tab(x),
                Node::Folder(first),
                Node::Tab(tabs[1]),
                Node::Folder(second)
            ]
        );
    }

    #[test]
    fn rollback_puts_tabs_back_past_an_empty_top_level_folder() {
        for members in [1, 2] {
            let (mut source, tabs) = window(4);
            let empty = source
                .browser
                .create_empty_folder(TabSection::Regular, None, "E")
                .unwrap();
            if members == 2 {
                source.browser.begin_split(tabs[1], 0);
                source.browser.place_split(tabs[2], 1);
            }
            // Root: t0, E, t1, t2, t3. The moved tabs sit just past the empty folder.
            source.browser.move_folder(empty, None, 1);
            let before = regular_root(&source);
            let moving = moving_tabs(&source.browser, tabs[1], members == 2);
            let mut moved = InTransit::extract(&mut source, &moving).unwrap();
            moved.restore(&mut source);
            assert_eq!(regular_root(&source), before, "{members}");
        }
    }

    #[test]
    fn a_failed_commit_beside_an_empty_folder_leaves_both_trees_as_they_were() {
        let (mut source, tabs) = window(3);
        let empty = source
            .browser
            .create_empty_folder(TabSection::Regular, None, "E")
            .unwrap();
        source.browser.move_folder(empty, None, 1);
        let source_before = regular_root(&source);
        let mut destination = AppState::new(Some("x.example"));
        destination
            .browser
            .create_empty_folder(TabSection::Regular, None, "D")
            .unwrap();
        let destination_before = regular_root(&destination);
        let mut moved = InTransit::extract(&mut source, &[tabs[1]]).unwrap();
        // An index past the destination's tabs fails the commit.
        assert!(
            moved
                .commit(
                    &mut destination,
                    source.window_id,
                    &[tabs[1]],
                    TabSection::Regular,
                    9,
                    Some(1),
                )
                .is_err()
        );
        assert_eq!(regular_root(&destination), destination_before);
        moved.restore(&mut source);
        assert_eq!(regular_root(&source), source_before);
    }

    #[test]
    fn moving_the_last_tab_keeps_a_window_that_still_holds_folders() {
        let _registry = crate::app::tests::session_registry_guard();
        let mut source = AppState::new(Some("one.example"));
        let mut destination = AppState::new(Some("two.example"));
        destination.workers_started = true;
        source
            .browser
            .create_empty_folder(TabSection::Regular, None, "Later")
            .unwrap();
        let data =
            std::env::temp_dir().join(format!("elaris-transfer-folders-{}", std::process::id()));
        let paths = crate::storage::Paths {
            application_dir: data.clone(),
            profile_dir: data.join("profile"),
            history_file: data.join("history.sqlite"),
            session_file: data.join("session.json"),
            download_history_file: data.join("downloads.json"),
            bookmarks_file: data.join("bookmarks.toml"),
            passport_file: data.join("passport.json"),
            config_file: data.join("config.toml"),
        };
        let storage = std::sync::Arc::new(crate::storage::Storage::open(paths.clone()).unwrap());
        source.storage = Some(storage.clone());
        destination.storage = Some(storage.clone());
        source.persist_session();
        destination.persist_session();
        let tab = source.browser.active_tab().unwrap().id();
        request(&source, &destination, &[tab], 1);

        let tx = &mut Tx::default();
        assert!(destination.advance_tab_transfer(tx));
        assert!(source.advance_tab_transfer(tx));
        assert!(destination.advance_tab_transfer(tx));
        source.closing_tab_transfer();
        assert!(!source.merged_away, "its folder keeps the window");
        assert!(source.browser.tabs().is_empty());
        storage.flush_on_close().unwrap();
        drop(storage);
        source.storage = None;
        destination.storage = None;

        let reopened = crate::storage::Storage::open(paths).unwrap();
        let sessions = reopened.take_sessions().unwrap();
        assert_eq!(sessions.len(), 2);
        assert!(
            sessions
                .iter()
                .any(|session| session.tabs.is_empty() && session.folders.len() == 1),
            "the folder-only window is saved"
        );
        for id in [source.window_id, destination.window_id] {
            source.shared.sessions().remove(id);
        }
        drop(reopened);
        std::fs::remove_dir_all(data).unwrap();
    }
}
