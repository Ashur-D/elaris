// SPDX-License-Identifier: GPL-3.0-only

use super::{
    Browser, FolderColor, FolderIcon, FolderId, FolderSort, Node, PermissionStore, TabId,
    TabSection, folder_name, root_index,
};

impl Browser {
    /// Puts `tabs`, a tab or the tabs of one split, into a new folder where the first of them
    /// is. Favourites keep no folders, and a folder at the deepest level holds no new one.
    pub(crate) fn create_folder(&mut self, tabs: &[TabId], name: &str) -> Option<FolderId> {
        let first = self.tab(*tabs.first()?)?;
        let section = first.section();
        if section == TabSection::Favourite || tabs.iter().any(|id| self.tab(*id).is_none()) {
            return None;
        }
        let parent = self.parent_of(Node::Tab(first.id()));
        if parent.is_some_and(|parent| !self.can_add_subfolder(parent)) {
            return None;
        }
        let container = self.container(section, parent);
        let at = container
            .iter()
            .position(|node| *node == Node::Tab(tabs[0]))?;
        let slot = at
            - container[..at]
                .iter()
                .filter(|node| matches!(node, Node::Tab(tab) if tabs.contains(tab)))
                .count();
        for tab in tabs {
            self.detach(Node::Tab(*tab));
            if let Some(tab) = self.tab_mut(*tab) {
                tab.set_section(section);
            }
        }
        let id = self.push_folder(section, name, tabs.iter().copied().map(Node::Tab).collect());
        let container = self.container_mut(section, parent);
        let slot = slot.min(container.len());
        container.insert(slot, Node::Folder(id));
        self.folders_changed();
        Some(id)
    }

    /// Adds an empty folder at the end of `parent`, or of `section`'s root.
    pub(crate) fn create_empty_folder(
        &mut self,
        section: TabSection,
        parent: Option<FolderId>,
        name: &str,
    ) -> Option<FolderId> {
        root_index(section)?;
        if self.private && section != TabSection::Regular {
            return None;
        }
        if let Some(parent) = parent
            && (self.folder_section(parent) != Some(section) || !self.can_add_subfolder(parent))
        {
            return None;
        }
        let id = self.push_folder(section, name, Vec::new());
        self.container_mut(section, parent).push(Node::Folder(id));
        self.folders_changed();
        Some(id)
    }

    /// Where `tab` sits among its section's tabs.
    pub(crate) fn index_in_section(&self, tab: TabId) -> Option<usize> {
        let section = self.tab(tab)?.section();
        self.section_tabs(section)
            .position(|candidate| candidate.id() == tab)
    }

    pub(crate) fn rename_folder(&mut self, id: FolderId, name: &str) {
        if let Some(folder) = self.folder_mut(id) {
            let name = folder_name(name);
            if folder.name != name {
                folder.name = name;
                self.bump_tabs_revision();
                self.mark_session_changed();
            }
        }
    }

    /// Gives `id` an icon, or with `None` the plain folder back.
    pub(crate) fn set_folder_icon(&mut self, id: FolderId, icon: Option<FolderIcon>) {
        if let Some(folder) = self.folder_mut(id)
            && folder.icon != icon
        {
            folder.icon = icon;
            self.bump_tabs_revision();
            self.mark_session_changed();
        }
    }

    /// Gives `id` a colour, or with `None` the interface's own colours back.
    pub(crate) fn set_folder_color(&mut self, id: FolderId, color: Option<FolderColor>) {
        if let Some(folder) = self.folder_mut(id)
            && folder.color != color
        {
            folder.color = color;
            self.bump_tabs_revision();
            self.mark_session_changed();
        }
    }

    /// Opens or closes `id`. A change, or closing a folder already closed, stops every tab
    /// inside it from peeking, so closing a folder hides even the tab on screen.
    pub(crate) fn set_folder_collapsed(&mut self, id: FolderId, collapsed: bool) {
        let Some(folder) = self.folder_mut(id) else {
            return;
        };
        let changed = folder.collapsed != collapsed;
        if !changed && !collapsed {
            return;
        }
        folder.collapsed = collapsed;
        let within = self.subtree(id);
        for folder in &mut self.folders {
            if within.contains(folder.id) {
                folder.peeking.clear();
            }
        }
        if changed {
            self.bump_tabs_revision();
            self.mark_session_changed();
        }
    }

    /// Ends `folder`, leaving its tabs and subfolders where they are, one level up.
    pub(crate) fn ungroup_folder(&mut self, folder: FolderId) {
        let Some(index) = self.folder_slot(folder) else {
            return;
        };
        let section = self.folders[index].section;
        let parent = self.parent_of(Node::Folder(folder));
        let removed = self.folders.remove(index);
        self.folder_slots.take();
        let container = self.container_mut(section, parent);
        if let Some(at) = container
            .iter()
            .position(|node| *node == Node::Folder(folder))
        {
            container.splice(at..=at, removed.children);
        }
        self.folders_changed();
    }

    /// Removes `folder` and the folders inside it when none of them holds a tab.
    pub(crate) fn delete_empty_folder(&mut self, folder: FolderId) -> bool {
        if self.folder(folder).is_none() || self.folder_tabs(folder).next().is_some() {
            return false;
        }
        self.detach(Node::Folder(folder));
        self.relayout();
        self.bump_tabs_revision();
        self.mark_session_changed();
        true
    }

    /// Puts `tabs` at the end of `folder`, in their order.
    pub(crate) fn move_into_folder(&mut self, tabs: &[TabId], folder: FolderId) {
        let Some(section) = self.folder_section(folder) else {
            return;
        };
        if self.private && section != TabSection::Regular {
            return;
        }
        let mut moved = false;
        for tab in tabs {
            if self.tab(*tab).is_none() {
                continue;
            }
            self.detach(Node::Tab(*tab));
            if let Some(tab) = self.tab_mut(*tab) {
                tab.set_section(section);
            }
            self.container_mut(section, Some(folder))
                .push(Node::Tab(*tab));
            moved = true;
        }
        if moved {
            self.folders_changed();
        }
    }

    /// Takes `tabs` out of their folder, one level up, just past the folder, in their order.
    pub(crate) fn move_out_of_folder(&mut self, tabs: &[TabId]) {
        let mut previous: Option<(Node, FolderId)> = None;
        for &tab in tabs {
            let Some(folder) = self.parent_of(Node::Tab(tab)) else {
                continue;
            };
            let Some(section) = self.folder_section(folder) else {
                continue;
            };
            let parent = self.parent_of(Node::Folder(folder));
            let after = previous
                .filter(|(_, left)| *left == folder)
                .map_or(Node::Folder(folder), |(node, _)| node);
            self.detach(Node::Tab(tab));
            let container = self.container_mut(section, parent);
            let at = container
                .iter()
                .position(|node| *node == after)
                .map_or(container.len(), |at| at + 1);
            container.insert(at, Node::Tab(tab));
            previous = Some((Node::Tab(tab), folder));
        }
        if previous.is_some() {
            self.folders_changed();
        }
    }

    /// Orders `folder`'s own tabs by site or title. Its subfolders keep their places, and a split
    /// whose panes are all the folder's own tabs sorts by its first pane and lands together, in
    /// pane order.
    pub(crate) fn sort_folder(&mut self, folder: FolderId, sort: FolderSort) {
        let Some(children) = self.folder(folder).map(|folder| folder.children.clone()) else {
            return;
        };
        let own: Vec<TabId> = children
            .iter()
            .filter_map(|node| match node {
                Node::Tab(tab) => Some(*tab),
                Node::Folder(_) => None,
            })
            .collect();
        let slots: Vec<usize> = children
            .iter()
            .enumerate()
            .filter(|(_, node)| matches!(node, Node::Tab(_)))
            .map(|(slot, _)| slot)
            .collect();
        // A split is one unit, in pane order, only when every pane is the folder's own tab, as
        // the sidebar draws it; otherwise its panes sort alone.
        let mut units: Vec<Vec<TabId>> = Vec::new();
        for tab in &own {
            if units.iter().any(|unit| unit.contains(tab)) {
                continue;
            }
            let members = self.split_members(*tab);
            if members.iter().all(|member| own.contains(member)) {
                units.push(members);
            } else {
                units.push(vec![*tab]);
            }
        }
        let key = |tab: TabId| {
            let tab = self.tab(tab);
            let title = tab.map_or(String::new(), |tab| tab.display_title().to_lowercase());
            let url = tab.map_or(String::new(), |tab| tab.url.clone());
            match sort {
                FolderSort::Site => {
                    let host = PermissionStore::host(&url).unwrap_or_else(|| url.clone());
                    let host = host.strip_prefix("www.").unwrap_or(&host).to_owned();
                    (host, title)
                }
                FolderSort::Title => (title, url),
            }
        };
        units.sort_by_cached_key(|unit| key(unit[0]));
        let mut sorted = children;
        for (slot, tab) in slots.into_iter().zip(units.into_iter().flatten()) {
            sorted[slot] = Node::Tab(tab);
        }
        if let Some(target) = self.folder_mut(folder)
            && target.children != sorted
        {
            target.children = sorted;
            self.folders_changed();
        }
    }
}
