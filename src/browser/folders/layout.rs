// SPDX-License-Identifier: GPL-3.0-only

use super::{
    Browser, Folder, FolderId, HashMap, HashSet, MAX_FOLDER_DEPTH, Node, SpaceId, TREE_SECTIONS,
    Tab, TabId, TabSection, root_index,
};

impl Browser {
    /// Rebuilds folders and restores flat order from the tree after the window's tabs changed.
    /// Entries for closed tabs, tabs now in another section, missing folders, or a folder seen
    /// twice drop out; a folder left out of the tree, with what it holds, is forgotten. A tab the tree lacks joins
    /// the root just past where its flat neighbour before it sits, so new tabs keep their place
    /// and no tab is lost.
    pub(crate) fn relayout(&mut self) {
        let first = self.spaces.first();
        for tab in &mut self.tabs {
            if !self.spaces.contains(tab.space()) {
                tab.set_space(first);
            }
        }
        // Every space's roots are rebuilt together, so one that lost or gained a tab is
        // brought up to date wherever it is parked.
        let active = self.active_space;
        let mut roots = std::mem::take(&mut self.parked_roots);
        roots.insert(active, std::mem::take(&mut self.folder_roots));
        let space_ids: Vec<SpaceId> = self.spaces.all().iter().map(|space| space.id).collect();
        self.folder_slots.take();
        let mut pool: HashMap<FolderId, Folder> = std::mem::take(&mut self.folders)
            .into_iter()
            .map(|folder| (folder.id, folder))
            .collect();
        let mut kept_folders = Vec::new();
        let mut tracked = HashSet::new();
        for space in &space_ids {
            let live: HashMap<TabId, TabSection> = self
                .tabs
                .iter()
                .filter(|tab| tab.section() != TabSection::Favourite && tab.space() == *space)
                .map(|tab| (tab.id(), tab.section()))
                .collect();
            let space_roots = roots.entry(*space).or_default();
            for section in TREE_SECTIONS {
                let index = root_index(section).unwrap_or_default();
                let root = std::mem::take(&mut space_roots[index]);
                space_roots[index] = clean(
                    root,
                    section,
                    1,
                    &live,
                    &mut pool,
                    &mut tracked,
                    &mut kept_folders,
                );
            }
        }
        roots.retain(|space, _| space_ids.contains(space));
        self.folders = kept_folders;
        // A tab peeks only from the folders around it, so one that left or closed stops.
        for at in 0..self.folders.len() {
            let id = self.folders[at].id;
            let peeking = std::mem::take(&mut self.folders[at].peeking);
            let kept = peeking
                .into_iter()
                .filter(|tab| self.node_holds(Node::Folder(id), *tab))
                .collect();
            self.folders[at].peeking = kept;
        }

        let order: Vec<(TabId, TabSection, SpaceId)> = self
            .tabs
            .iter()
            .map(|tab| (tab.id(), tab.section(), tab.space()))
            .collect();
        for (position, (id, section, space)) in order.iter().enumerate() {
            let Some(root) = root_index(*section) else {
                continue;
            };
            if tracked.contains(id) {
                continue;
            }
            let previous = order[..position]
                .iter()
                .rev()
                .find(|(other, other_section, other_space)| {
                    other_section == section && other_space == space && tracked.contains(other)
                })
                .map(|(other, _, _)| *other);
            let space_roots = roots.entry(*space).or_default();
            let at = previous
                .and_then(|previous| {
                    space_roots[root]
                        .iter()
                        .position(|node| self.node_holds(*node, previous))
                })
                .map_or(0, |at| at + 1);
            space_roots[root].insert(at, Node::Tab(*id));
            tracked.insert(*id);
        }

        let mut tabs: HashMap<TabId, Tab> = std::mem::take(&mut self.tabs)
            .into_iter()
            .map(|tab| (tab.id(), tab))
            .collect();
        let mut flat: Vec<Tab> = order
            .iter()
            .filter(|(_, section, _)| *section == TabSection::Favourite)
            .filter_map(|(id, _, _)| tabs.remove(id))
            .map(|mut tab| {
                tab.set_folder(None);
                tab
            })
            .collect();
        // The active space comes first, then the others in switcher order.
        let ranked = std::iter::once(&active).chain(space_ids.iter().filter(|id| **id != active));
        for space in ranked {
            let Some(space_roots) = roots.get(space) else {
                continue;
            };
            for section in TREE_SECTIONS {
                let index = root_index(section).unwrap_or_default();
                self.flatten(&space_roots[index], None, &mut tabs, &mut flat);
            }
        }
        self.tabs = flat;
        self.folder_roots = roots.remove(&active).unwrap_or_default();
        self.parked_roots = roots;
    }

    /// [`Self::relayout`] for a window with no folders: the roots are just the flat list, so
    /// rebuilding them costs one pass and moves no tab. Callers keep the flat list in section
    /// order, and with no folder left every tab already has none.
    pub(in crate::browser) fn sync_roots_without_folders(&mut self) {
        for root in &mut self.folder_roots {
            root.clear();
        }
        self.parked_roots.clear();
        for tab in &self.tabs {
            let Some(root) = root_index(tab.section()) else {
                continue;
            };
            let roots = if tab.space() == self.active_space {
                &mut self.folder_roots
            } else {
                self.parked_roots.entry(tab.space()).or_default()
            };
            roots[root].push(Node::Tab(tab.id()));
        }
    }

    fn flatten(
        &self,
        nodes: &[Node],
        folder: Option<FolderId>,
        tabs: &mut HashMap<TabId, Tab>,
        flat: &mut Vec<Tab>,
    ) {
        for node in nodes {
            match node {
                Node::Tab(id) => {
                    if let Some(mut tab) = tabs.remove(id) {
                        tab.set_folder(folder);
                        flat.push(tab);
                    }
                }
                Node::Folder(id) => {
                    if let Some(inner) = self.folder(*id) {
                        self.flatten(&inner.children, Some(*id), tabs, flat);
                    }
                }
            }
        }
    }

    pub(super) fn node_holds(&self, node: Node, tab: TabId) -> bool {
        match node {
            Node::Tab(id) => id == tab,
            Node::Folder(folder) => self.folder(folder).is_some_and(|folder| {
                folder
                    .children
                    .iter()
                    .any(|child| self.node_holds(*child, tab))
            }),
        }
    }
}

/// Keeps the entries of `nodes` that still belong in `section` at `depth`, moving each kept
/// folder from `pool` to `kept` so none is visited twice.
fn clean(
    nodes: Vec<Node>,
    section: TabSection,
    depth: usize,
    live: &HashMap<TabId, TabSection>,
    pool: &mut HashMap<FolderId, Folder>,
    tracked: &mut HashSet<TabId>,
    kept: &mut Vec<Folder>,
) -> Vec<Node> {
    let mut out = Vec::with_capacity(nodes.len());
    for node in nodes {
        match node {
            Node::Tab(id) => {
                if live.get(&id) == Some(&section) && tracked.insert(id) {
                    out.push(node);
                }
            }
            Node::Folder(id) => {
                let Some(mut folder) = pool.remove(&id) else {
                    continue;
                };
                if folder.section != section || depth > MAX_FOLDER_DEPTH {
                    continue;
                }
                let children = std::mem::take(&mut folder.children);
                let slot = kept.len();
                kept.push(folder);
                let children = clean(children, section, depth + 1, live, pool, tracked, kept);
                kept[slot].children = children;
                out.push(node);
            }
        }
    }
    out
}
