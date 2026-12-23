// SPDX-License-Identifier: GPL-3.0-only

use super::{Browser, Folder, FolderId, HashSet, Node, Tab, TabId};

const INDEX_AT: usize = 32;

impl Browser {
    pub(super) fn append_folder(&mut self, folder: Folder) {
        if let Some(slots) = self.folder_slots.get_mut() {
            slots.insert(folder.id, self.folders.len());
        }
        self.folders.push(folder);
    }

    pub(super) fn folder_slot(&self, id: FolderId) -> Option<usize> {
        if self.folders.len() < INDEX_AT {
            return self.folders.iter().position(|folder| folder.id == id);
        }
        self.folder_slots
            .get_or_init(|| {
                self.folders
                    .iter()
                    .enumerate()
                    .map(|(slot, folder)| (folder.id, slot))
                    .collect()
            })
            .get(&id)
            .copied()
    }

    pub(crate) fn folder(&self, id: FolderId) -> Option<&Folder> {
        self.folders.get(self.folder_slot(id)?)
    }

    pub(super) fn folder_mut(&mut self, id: FolderId) -> Option<&mut Folder> {
        let slot = self.folder_slot(id)?;
        self.folders.get_mut(slot)
    }

    pub(super) fn subtree(&self, root: FolderId) -> Subtree {
        let mut tree = Subtree {
            root,
            nested: HashSet::new(),
        };
        tree.visit(self, root);
        tree
    }

    pub(crate) fn folder_tabs(&self, folder: FolderId) -> impl Iterator<Item = &Tab> {
        self.subtree(folder).tabs(&self.tabs)
    }

    pub(crate) fn recent_folder_tabs(
        &self,
        folder: FolderId,
        include: impl Fn(&Tab) -> bool,
    ) -> Vec<TabId> {
        let tabs = self.subtree(folder).tabs(self.shown_tabs());
        self.selection
            .ordered(tabs.filter(|tab| include(tab)).map(Tab::id))
    }

    pub(crate) fn folder_counts(&self, folder: FolderId) -> (usize, usize) {
        let tree = self.subtree(folder);
        let nested = tree.nested.len();
        (tree.tabs(&self.tabs).count(), nested)
    }
}

pub(super) struct Subtree {
    root: FolderId,
    nested: HashSet<FolderId>,
}

impl Subtree {
    fn visit(&mut self, browser: &Browser, id: FolderId) {
        let Some(folder) = browser.folder(id) else {
            return;
        };
        for node in &folder.children {
            if let Node::Folder(id) = *node
                && id != self.root
                && self.nested.insert(id)
            {
                self.visit(browser, id);
            }
        }
    }

    pub(super) fn contains(&self, id: FolderId) -> bool {
        id == self.root || self.nested.contains(&id)
    }

    pub(super) fn tabs(self, tabs: &[Tab]) -> impl Iterator<Item = &Tab> {
        tabs.iter()
            .filter(move |tab| tab.folder().is_some_and(|id| self.contains(id)))
    }
}

#[cfg(test)]
mod tests {
    use super::super::{IncomingTab, TabSection};
    use super::*;

    #[test]
    fn slots_follow_appends_reorders_nested_copies_and_ungrouping() {
        let mut browser = Browser::default();
        let append = |browser: &mut Browser, count| {
            browser.append_deferred_tabs(
                (0..count)
                    .map(|i| {
                        IncomingTab::fixture(
                            TabSection::Regular,
                            &format!("https://example.org/{i}"),
                            &format!("Tab {i}"),
                            &format!("Group {i}"),
                        )
                    })
                    .collect(),
            );
        };
        append(&mut browser, INDEX_AT - 1);
        let first = browser.folders()[0].id;
        assert!(browser.folder(first).is_some());
        assert!(browser.folder_slots.get().is_none());
        append(&mut browser, 1);
        assert_eq!(browser.folder(first).unwrap().name, "Group 0");
        assert!(browser.folder_slots.get().is_some());
        append(&mut browser, 4);
        let last = browser.folders().last().unwrap().id;
        assert!(browser.move_folder(last, Some(first), 0));
        assert_eq!(browser.folder_counts(first), (2, 1));
        let (copy, skipped) = browser.duplicate_folder(first).unwrap();
        assert_eq!(skipped, 0);
        assert_eq!(browser.folder_counts(copy), (2, 1));
        browser.ungroup_folder(first);
        assert!(browser.folder(first).is_none());
        browser.rename_folder(last, "Promoted");
        assert_eq!(browser.folder(last).unwrap().name, "Promoted");
        assert_eq!(browser.folder_counts(copy), (2, 1));
        for (i, folder) in browser.folders().iter().enumerate() {
            assert_eq!(browser.folder_slot(folder.id), Some(i));
        }
        browser.restore_folders(&[], true);
        assert!(browser.folder(copy).is_none());
        assert!(browser.folder_slots.get().is_none());
    }
}
