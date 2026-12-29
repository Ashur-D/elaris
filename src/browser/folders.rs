// SPDX-License-Identifier: GPL-3.0-only

//! Tab folders: named, collapsible, nestable groups of pinned or regular tabs that a window owns.
//!
//! The pinned and regular sections are each a tree: a root list of tabs and folders, where a
//! folder holds tabs and folders in turn and may be empty. The flat tab list, which keyboard
//! order and shortcuts read, is always the tree walked depth first, after the favourites. Every
//! change goes through the tree, and [`Browser::relayout`] then rebuilds the flat list, so a tab
//! the tree does not know yet, such as one just opened, still gets a place and is never lost.

use std::collections::{HashMap, HashSet};

use elaris_bookmark_import::OpenTab;
use elaris_core::permissions::PermissionStore;
use elaris_session::PinnedPage;
use elaris_session::folder_style::{FolderColor, FolderIcon};
use elaris_session::spaces::SpaceId;

mod edit;
mod index;
mod layout;
mod placement;
mod restore;
mod snapshot;
mod tree;

pub(crate) use snapshot::FolderSnapshot;

use super::Browser;
use super::Error;
use crate::tab::{FolderId, Tab, TabId, TabSection};

pub(crate) const DEFAULT_FOLDER_NAME: &str = "New Folder";
/// The deepest a folder may sit: a root folder is at depth 1.
pub(crate) const MAX_FOLDER_DEPTH: usize = 5;

/// One entry of a section's tree.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Node {
    Tab(TabId),
    Folder(FolderId),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Folder {
    pub(crate) id: FolderId,
    pub(crate) name: String,
    /// Collapsed folders show only their header and their peeking tabs.
    pub(crate) collapsed: bool,
    /// The tabs inside that stay in view while the folder is collapsed: those that came on
    /// screen after it closed. Closing or opening the folder clears it.
    pub(crate) peeking: Vec<TabId>,
    /// Pinned or regular. A folder dragged to the other section takes its tabs along.
    pub(crate) section: TabSection,
    pub(crate) children: Vec<Node>,
    /// The user's icon, drawn in place of the plain folder. Moves and copies keep it.
    pub(crate) icon: Option<FolderIcon>,
    /// The user's colour token. Moves and copies keep it.
    pub(crate) color: Option<FolderColor>,
}

/// A restored folder's section, parent position among the saved folders, new id, and depth.
type Kept = (TabSection, Option<usize>, FolderId, usize);

/// One row of a section's sidebar outline: a folder header or a tab, `depth` folders deep.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Line {
    pub(crate) kind: LineKind,
    /// The folder holding the row, or `None` at the root.
    pub(crate) parent: Option<FolderId>,
    pub(crate) depth: usize,
    /// Inside a collapsed folder, and neither a peeking tab nor a header on the way to one.
    pub(crate) hidden: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum LineKind {
    Header(FolderId),
    Tab(TabId),
}

/// How [`Browser::sort_folder`] orders a folder's tabs.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum FolderSort {
    Site,
    Title,
}

/// A folder read from a saved session, with its tabs already restored. `parent` and `slot`
/// index the session's folders and the parent's entries; anything that does not fit is
/// dropped while the tabs stay.
#[derive(Clone, Debug, Default)]
pub(crate) struct SavedFolder {
    pub(crate) name: String,
    pub(crate) collapsed: bool,
    pub(crate) parent: Option<usize>,
    pub(crate) pinned: Option<bool>,
    pub(crate) slot: Option<usize>,
    pub(crate) tabs: Vec<TabId>,
    pub(crate) icon: Option<FolderIcon>,
    pub(crate) color: Option<FolderColor>,
    /// The space it was saved in, which its tabs overrule.
    pub(crate) space: Option<SpaceId>,
}

/// `name` trimmed, or the default name when nothing is left.
pub(crate) fn folder_name(name: &str) -> String {
    let name = name.trim();
    if name.is_empty() {
        DEFAULT_FOLDER_NAME.to_owned()
    } else {
        name.to_owned()
    }
}

fn root_index(section: TabSection) -> Option<usize> {
    match section {
        TabSection::Pinned => Some(0),
        TabSection::Regular => Some(1),
        TabSection::Favourite => None,
    }
}

const TREE_SECTIONS: [TabSection; 2] = [TabSection::Pinned, TabSection::Regular];

/// A tab brought in from another browser.
pub(crate) struct IncomingTab {
    pub(crate) section: TabSection,
    pub(crate) page: OpenTab,
}

#[cfg(test)]
impl IncomingTab {
    pub(crate) fn fixture(section: TabSection, url: &str, title: &str, group: &str) -> Self {
        use elaris_bookmark_import::TabKind;

        let kind = match section {
            TabSection::Regular => TabKind::Regular,
            TabSection::Pinned => TabKind::Pinned,
            TabSection::Favourite => TabKind::Favourite,
        };
        Self {
            section,
            page: OpenTab::new(url, title, kind, group).unwrap(),
        }
    }
}

impl Browser {
    fn push_folder(&mut self, section: TabSection, name: &str, children: Vec<Node>) -> FolderId {
        let id = FolderId::next();
        self.append_folder(Folder {
            id,
            name: folder_name(name),
            collapsed: false,
            peeking: Vec::new(),
            section,
            children,
            icon: None,
            color: None,
        });
        id
    }

    /// Adds `pages` after the tabs their sections hold, none of them loaded yet. Neighbours in
    /// the same folder share it; a folder deeper than [`MAX_FOLDER_DEPTH`] empties into the
    /// deepest one allowed.
    pub(crate) fn append_deferred_tabs(&mut self, pages: Vec<IncomingTab>) {
        self.append_in_space(self.active_space, pages, false);
    }

    pub(crate) fn append_in_space(
        &mut self,
        space: SpaceId,
        mut pages: Vec<IncomingTab>,
        migrating: bool,
    ) -> usize {
        if pages.is_empty() {
            return 0;
        }
        let profile = self.space_profile(space);
        let mut added = 0;
        let mut existing = HashMap::new();
        if migrating {
            for tab in self
                .tabs
                .iter()
                .filter(|t| t.profile() == profile && self.tab_in_space(t, space, profile))
            {
                let url = tab.pinned_page().map_or(&tab.url, |page| &page.url);
                *existing
                    .entry((tab.section(), tab.folder(), url.clone()))
                    .or_insert(0usize) += 1;
            }
        }
        pages.sort_by_key(|page| page.section);
        for block in pages.chunk_by(|a, b| a.section == b.section) {
            let section = block[0].section;
            let mut tabs = Vec::with_capacity(block.len());
            let mut open: Vec<(&str, FolderId)> = Vec::new();
            let mut available = HashMap::new();
            if migrating {
                self.index_import_folders(self.space_root(section, space), None, &mut available);
            }
            for IncomingTab { page, .. } in block {
                let mut parent = None;
                if let Some(root) = root_index(section) {
                    let path = &page.folders[..page.folders.len().min(MAX_FOLDER_DEPTH)];
                    let shared = open
                        .iter()
                        .zip(path)
                        .take_while(|((key, _), folder)| *key == folder.key)
                        .count();
                    open.truncate(shared);
                    parent = open.last().map(|(_, id)| *id);
                    for folder in &path[shared..] {
                        let name = folder_name(&folder.name);
                        let prior = available
                            .get_mut(&(parent, name.clone()))
                            .and_then(Vec::pop);
                        let id = prior.unwrap_or_else(|| {
                            let id = self.push_folder(section, &name, Vec::new());
                            if let Some(added) = self.folder_mut(id) {
                                added.collapsed = folder.collapsed;
                                added.color = folder.color;
                            }
                            if parent.is_none() && space != self.active_space {
                                self.parked_roots.entry(space).or_default()[root]
                                    .push(Node::Folder(id));
                            } else {
                                self.container_mut(section, parent).push(Node::Folder(id));
                            }
                            id
                        });
                        open.push((&folder.key, id));
                        parent = Some(id);
                    }
                }
                let url = page.pinned_url.as_ref().unwrap_or(&page.url);
                if migrating
                    && let Some(count) = existing.get_mut(&(section, parent, url.clone()))
                    && *count > 0
                {
                    *count -= 1;
                    continue;
                }
                let tab = self.incoming_tab(section, page, space);
                if parent.is_none() {
                    self.append_root_tab(tab.id(), section, space);
                } else {
                    self.container_mut(section, parent)
                        .push(Node::Tab(tab.id()));
                }
                if page.selected && space != self.active_space {
                    self.space_memory
                        .entry(space)
                        .or_default()
                        .last_tab
                        .get_or_insert(tab.id());
                }
                tabs.push(tab);
            }
            if tabs.is_empty() {
                continue;
            }
            added += tabs.len();
            let at = self.block_end(section, space, profile);
            self.invalidate_tab_views();
            self.tab_slots.take();
            self.tabs.splice(at..at, tabs);
        }
        if added > 0 {
            self.sync_tab_membership();
            self.mark_session_changed();
        }
        added
    }

    fn index_import_folders(
        &self,
        nodes: &[Node],
        parent: Option<FolderId>,
        available: &mut HashMap<(Option<FolderId>, String), Vec<FolderId>>,
    ) {
        for node in nodes.iter().rev() {
            if let Node::Folder(id) = node
                && let Some(folder) = self.folder(*id)
            {
                available
                    .entry((parent, folder.name.clone()))
                    .or_default()
                    .push(*id);
                self.index_import_folders(&folder.children, Some(*id), available);
            }
        }
    }

    fn incoming_tab(&self, section: TabSection, page: &OpenTab, space: SpaceId) -> Tab {
        let mut tab = Tab::new(TabId::next_in(self.window.id), page.url.clone());
        tab.set_profile(self.space_profile(space));
        tab.title.clone_from(&page.title);
        tab.set_custom_title(page.custom_title.as_deref());
        tab.set_favicon(page.favicon.clone());
        tab.engine.deferred_load = true;
        tab.error.clone_from(&self.engine_error);
        if section != TabSection::Regular
            && let Some(url) = &page.pinned_url
        {
            // Its title isn't known, so the tab goes by its address there until it loads.
            tab.set_pinned_page(Some(PinnedPage {
                url: url.clone(),
                title: String::new(),
                favicon: page.pinned_favicon.clone(),
                landing: None,
            }));
        }
        tab.set_section(section);
        tab.set_space(space);
        if section == TabSection::Favourite {
            self.keep_favourite_in(&mut tab, space);
        }
        tab
    }
}

#[cfg(test)]
mod tests;
