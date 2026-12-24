// SPDX-License-Identifier: GPL-3.0-only

use super::{Browser, Folder, FolderId, Line, LineKind, Node, Tab, TabId, TabSection, root_index};

impl Browser {
    pub(crate) fn folders(&self) -> &[Folder] {
        &self.folders
    }

    /// The root entries of `section`, empty for favourites.
    pub(crate) fn section_root(&self, section: TabSection) -> &[Node] {
        root_index(section).map_or(&[], |index| &self.folder_roots[index])
    }

    pub(super) fn container_mut(
        &mut self,
        section: TabSection,
        parent: Option<FolderId>,
    ) -> &mut Vec<Node> {
        match parent {
            Some(parent) => {
                &mut self
                    .folder_mut(parent)
                    .expect("a placement checks its folder first")
                    .children
            }
            None => &mut self.folder_roots[root_index(section).expect("a tree section")],
        }
    }

    pub(super) fn container(&self, section: TabSection, parent: Option<FolderId>) -> &[Node] {
        match parent {
            Some(parent) => self.folder(parent).map_or(&[], |folder| &folder.children),
            None => self.section_root(section),
        }
    }

    /// The folder holding `node`, or `None` at the root.
    pub(crate) fn parent_of(&self, node: Node) -> Option<FolderId> {
        self.folders
            .iter()
            .find(|folder| folder.children.contains(&node))
            .map(|folder| folder.id)
    }

    /// `folder`'s ancestors, nearest first.
    pub(crate) fn folder_ancestors(&self, folder: FolderId) -> Vec<FolderId> {
        let mut ancestors = Vec::new();
        let mut node = Node::Folder(folder);
        while let Some(parent) = self.parent_of(node) {
            if ancestors.contains(&parent) {
                break;
            }
            ancestors.push(parent);
            node = Node::Folder(parent);
        }
        ancestors
    }

    /// How deep `folder` sits: 1 at the root.
    pub(crate) fn folder_depth(&self, folder: FolderId) -> usize {
        self.folder_ancestors(folder).len() + 1
    }

    /// How many folder levels `folder` holds, itself included.
    pub(crate) fn folder_height(&self, folder: FolderId) -> usize {
        1 + self.folder(folder).map_or(0, |folder| {
            folder
                .children
                .iter()
                .filter_map(|child| match child {
                    Node::Folder(child) => Some(self.folder_height(*child)),
                    Node::Tab(_) => None,
                })
                .max()
                .unwrap_or(0)
        })
    }

    /// Whether `folder` is `ancestor` or sits somewhere inside it.
    pub(crate) fn folder_within(&self, folder: FolderId, ancestor: FolderId) -> bool {
        folder == ancestor || self.folder_ancestors(folder).contains(&ancestor)
    }

    pub(crate) fn folder_section(&self, folder: FolderId) -> Option<TabSection> {
        self.folder(folder).map(|folder| folder.section)
    }

    /// `section`'s folders in sidebar order, each with its depth.
    pub(crate) fn section_folders(&self, section: TabSection) -> Vec<(FolderId, usize)> {
        fn walk(browser: &Browser, nodes: &[Node], depth: usize, out: &mut Vec<(FolderId, usize)>) {
            for node in nodes {
                if let Node::Folder(id) = node {
                    out.push((*id, depth));
                    if let Some(folder) = browser.folder(*id) {
                        walk(browser, &folder.children, depth + 1, out);
                    }
                }
            }
        }
        let mut folders = Vec::new();
        walk(self, self.section_root(section), 1, &mut folders);
        folders
    }

    /// `section`'s tree as sidebar rows, in flat tab order. A collapsed folder hides what it
    /// holds except its peeking tabs, with the headers on the way to them. A tab inside nested
    /// collapsed folders shows only when each of them lets it peek.
    pub(crate) fn outline(&self, section: TabSection) -> Vec<Line> {
        fn walk(
            browser: &Browser,
            nodes: &[Node],
            parent: Option<FolderId>,
            depth: usize,
            peeking: Option<&[TabId]>,
            lines: &mut Vec<Line>,
        ) {
            for node in nodes {
                let hidden = peeking
                    .is_some_and(|tabs| !tabs.iter().any(|tab| browser.node_holds(*node, *tab)));
                match *node {
                    Node::Tab(id) => lines.push(Line {
                        kind: LineKind::Tab(id),
                        parent,
                        depth,
                        hidden,
                    }),
                    Node::Folder(id) => {
                        let Some(folder) = browser.folder(id) else {
                            continue;
                        };
                        lines.push(Line {
                            kind: LineKind::Header(id),
                            parent,
                            depth,
                            hidden,
                        });
                        let narrowed: Vec<TabId>;
                        let inner = if folder.collapsed {
                            narrowed = folder
                                .peeking
                                .iter()
                                .copied()
                                .filter(|tab| peeking.is_none_or(|tabs| tabs.contains(tab)))
                                .collect();
                            Some(narrowed.as_slice())
                        } else {
                            peeking
                        };
                        walk(browser, &folder.children, Some(id), depth + 1, inner, lines);
                    }
                }
            }
        }
        let mut lines = Vec::new();
        walk(self, self.section_root(section), None, 0, None, &mut lines);
        lines
    }

    /// Lets `tab`, and the tabs split with it, peek out of every collapsed folder around them,
    /// as a tab that comes on screen inside a closed folder does.
    pub(crate) fn peek_out(&mut self, tab: TabId) {
        for tab in self.split_members(tab) {
            self.peek_tab_out(tab);
        }
    }

    /// Lets only `tab` peek out of every collapsed folder around it, leaving its split alone.
    pub(super) fn peek_tab_out(&mut self, tab: TabId) {
        let mut at = self.tab(tab).and_then(Tab::folder);
        while let Some(id) = at {
            at = self.parent_of(Node::Folder(id));
            self.reveal(id, tab);
        }
    }

    /// Lets `tab`, on screen inside `id`, peek out of it while it is collapsed, or opens it when
    /// regular folders open instead.
    pub(super) fn reveal(&mut self, id: FolderId, tab: TabId) {
        let open = self.open_folders_on_peek;
        let Some(folder) = self.folder_mut(id).filter(|folder| folder.collapsed) else {
            return;
        };
        if open && folder.section == TabSection::Regular {
            self.set_folder_collapsed(id, false);
        } else if !folder.peeking.contains(&tab) {
            folder.peeking.push(tab);
        }
    }

    /// Makes tabs coming on screen inside closed regular folders open them rather than peek out,
    /// opening at once each one a tab already peeks out of. Says whether any opened.
    pub(crate) fn set_open_folders_on_peek(&mut self, open: bool) -> bool {
        if self.open_folders_on_peek == open {
            return false;
        }
        self.open_folders_on_peek = open;
        if !open {
            return false;
        }
        let peeking: Vec<FolderId> = self
            .folders
            .iter()
            .filter(|folder| {
                folder.collapsed
                    && !folder.peeking.is_empty()
                    && folder.section == TabSection::Regular
            })
            .map(|folder| folder.id)
            .collect();
        for &folder in &peeking {
            self.set_folder_collapsed(folder, false);
        }
        !peeking.is_empty()
    }
}
