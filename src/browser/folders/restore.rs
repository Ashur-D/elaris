// SPDX-License-Identifier: GPL-3.0-only

use super::{
    Browser, Folder, FolderId, HashMap, Kept, MAX_FOLDER_DEPTH, Node, SavedFolder, SpaceId,
    TREE_SECTIONS, Tab, TabId, TabSection, folder_name, root_index,
};

impl Browser {
    /// Rebuilds the folders of a restored session around its `restored` tabs, which must
    /// already be in session order. `keep_regular` is false when only pinned tabs came back.
    /// A tab named by two folders stays in the first; a folder whose parent is missing, later
    /// in the list, too deep, or in another section goes to the root; a folder's tabs that sit
    /// apart in flat order leave it after its first run, so flat order always survives.
    pub(crate) fn restore_folders(&mut self, saved: &[SavedFolder], keep_regular: bool) {
        let eligible: HashMap<_, _> = self
            .tabs
            .iter()
            .filter(|tab| tab.section() != TabSection::Favourite)
            .map(|tab| (tab.id(), tab))
            .collect();
        let mut owner: HashMap<TabId, usize> = HashMap::new();
        for (index, folder) in saved.iter().enumerate() {
            for tab in &folder.tabs {
                if eligible.contains_key(tab) {
                    owner.entry(*tab).or_insert(index);
                }
            }
        }
        // A folder sits in the space its tabs do, else the one it was saved in, else the first.
        let first = self.spaces.first();
        let folder_space: Vec<SpaceId> = saved
            .iter()
            .enumerate()
            .map(|(index, folder)| {
                folder
                    .tabs
                    .iter()
                    .find(|tab| owner.get(tab) == Some(&index))
                    .and_then(|tab| eligible.get(tab).copied())
                    .map(Tab::space)
                    .or_else(|| folder.space.filter(|space| self.spaces.contains(*space)))
                    .unwrap_or(first)
            })
            .collect();
        // `None` for a saved folder that is dropped.
        let mut kept: Vec<Option<Kept>> = Vec::new();
        for (index, folder) in saved.iter().enumerate() {
            let section = match folder.pinned {
                Some(true) => Some(TabSection::Pinned),
                Some(false) => Some(TabSection::Regular),
                None => folder
                    .tabs
                    .iter()
                    .find(|tab| owner.get(tab) == Some(&index))
                    .and_then(|tab| eligible.get(tab).copied())
                    .map(Tab::section),
            };
            let section = section.filter(|section| {
                (keep_regular || *section != TabSection::Regular)
                    && !(self.private && *section != TabSection::Regular)
            });
            let entry = section.map(|section| {
                let parent = folder
                    .parent
                    .filter(|parent| *parent < index)
                    .and_then(|parent| kept[parent].map(|kept| (parent, kept)))
                    .filter(|(parent, (parent_section, _, _, depth))| {
                        *parent_section == section
                            && *depth < MAX_FOLDER_DEPTH
                            && folder_space[*parent] == folder_space[index]
                    });
                let depth = parent.map_or(1, |(_, (_, _, _, depth))| depth + 1);
                (
                    section,
                    parent.map(|(parent, _)| parent),
                    FolderId::next(),
                    depth,
                )
            });
            kept.push(entry);
        }
        let path = |index: usize| {
            let mut path = vec![index];
            while let Some((_, Some(parent), _, _)) = kept[*path.last().unwrap()] {
                path.push(parent);
            }
            path.reverse();
            path
        };

        let mut folders: Vec<Folder> = Vec::new();
        let mut all_roots: HashMap<SpaceId, [Vec<Node>; 2]> = HashMap::new();
        let mut opened = vec![false; saved.len()];
        let space_ids: Vec<SpaceId> = self.spaces.all().iter().map(|space| space.id).collect();
        for (space, section) in space_ids
            .iter()
            .flat_map(|space| TREE_SECTIONS.map(|section| (*space, section)))
        {
            let root = root_index(section).unwrap_or_default();
            let roots = all_roots.entry(space).or_default();
            let mut stack: Vec<usize> = Vec::new();
            let section_tabs: Vec<TabId> = self
                .tabs
                .iter()
                .filter(|tab| tab.section() == section && tab.space() == space)
                .map(Tab::id)
                .collect();
            for tab in section_tabs {
                let target = owner.get(&tab).copied().filter(|index| {
                    folder_space[*index] == space
                        && matches!(kept[*index], Some((kept, ..)) if kept == section)
                });
                let wanted = target.map(path).unwrap_or_default();
                let common = stack
                    .iter()
                    .zip(&wanted)
                    .take_while(|(open, wanted)| open == wanted)
                    .count();
                stack.truncate(common);
                for index in &wanted[common..] {
                    if opened[*index] {
                        break;
                    }
                    let (_, _, id, _) = kept[*index].expect("a kept folder");
                    opened[*index] = true;
                    folders.push(Folder {
                        id,
                        name: folder_name(&saved[*index].name),
                        collapsed: saved[*index].collapsed,
                        peeking: Vec::new(),
                        section,
                        children: Vec::new(),
                        icon: saved[*index].icon,
                        color: saved[*index].color,
                    });
                    push_child(
                        &mut folders,
                        &mut roots[root],
                        stack.last(),
                        &kept,
                        Node::Folder(id),
                    );
                    stack.push(*index);
                }
                push_child(
                    &mut folders,
                    &mut roots[root],
                    stack.last(),
                    &kept,
                    Node::Tab(tab),
                );
            }
        }
        for (index, entry) in kept.iter().enumerate() {
            let Some((section, parent, id, _)) = *entry else {
                continue;
            };
            if opened[index] {
                continue;
            }
            opened[index] = true;
            folders.push(Folder {
                id,
                name: folder_name(&saved[index].name),
                collapsed: saved[index].collapsed,
                peeking: Vec::new(),
                section,
                children: Vec::new(),
                icon: saved[index].icon,
                color: saved[index].color,
            });
            let root = root_index(section).unwrap_or_default();
            let container = match parent.and_then(|parent| kept[parent]) {
                Some((_, _, parent, _)) => {
                    &mut folders
                        .iter_mut()
                        .find(|folder| folder.id == parent)
                        .expect("a parent comes first")
                        .children
                }
                None => &mut all_roots.entry(folder_space[index]).or_default()[root],
            };
            let slot = saved[index]
                .slot
                .unwrap_or(container.len())
                .min(container.len());
            container.insert(slot, Node::Folder(id));
        }
        self.folders = folders;
        self.folder_roots = all_roots.remove(&self.active_space).unwrap_or_default();
        self.parked_roots = all_roots;
        self.relayout();
        self.bump_tabs_revision();
    }
}

/// Adds `node` to the folder at the top of a restore's open stack, or to the root.
fn push_child(
    folders: &mut [Folder],
    root: &mut Vec<Node>,
    top: Option<&usize>,
    kept: &[Option<Kept>],
    node: Node,
) {
    match top.and_then(|top| kept[*top]) {
        Some((_, _, id, _)) => {
            if let Some(folder) = folders.iter_mut().find(|folder| folder.id == id) {
                folder.children.push(node);
            }
        }
        None => root.push(node),
    }
}
