// SPDX-License-Identifier: GPL-3.0-only

use super::{Browser, Command, Tab, TabId};

pub(crate) struct ExtensionSidebar {
    pub(crate) page: Box<Tab>,
    pub(crate) name: String,
    pub(crate) visible: bool,
    pub(crate) focused: bool,
    pub(crate) width: f32,
    pub(crate) bounds: Option<[f32; 4]>,
}

impl Browser {
    pub(super) fn open_extension_sidebar(&mut self, source: TabId, request: u64, name: String) {
        if self.tab(source).is_none() || self.engine.is_none() {
            return;
        }
        let id = TabId::next();
        let mut page = Box::new(Tab::new(id, "about:blank".into()));
        page.engine.pending_load = None;
        page.engine.opened = true;
        page.zoom_override = Some(100);
        self.send_engine(Command::AdoptExtensionSidebar {
            source,
            request,
            tab: id,
            surface: page.surface.clone(),
            display: self.display,
        });
        let width = self.extension_sidebar.as_ref().map_or(320.0, |p| p.width);
        self.show_sidebar(ExtensionSidebar {
            page,
            name,
            visible: true,
            focused: false,
            width,
            bounds: None,
        });
    }

    fn show_sidebar(&mut self, panel: ExtensionSidebar) {
        if let Some(mut old) = self.extension_sidebar.replace(panel) {
            old.visible = false;
            old.focused = false;
            self.hidden_sidebars.push(old);
        }
        self.sync_engine();
    }

    pub(super) fn set_sidebar_visible(&mut self, id: TabId, visible: bool) {
        if let Some(panel) = self
            .extension_sidebar
            .as_mut()
            .filter(|p| p.page.id() == id)
        {
            panel.visible = visible;
            panel.focused &= visible;
            self.sync_engine();
        } else if visible
            && let Some(index) = self.hidden_sidebars.iter().position(|p| p.page.id() == id)
        {
            let mut panel = self.hidden_sidebars.swap_remove(index);
            panel.visible = true;
            self.show_sidebar(panel);
        }
    }

    pub(crate) fn layout_extension_sidebar(&mut self, id: TabId, rect: [f32; 4]) {
        if let Some(panel) = self
            .extension_sidebar
            .as_mut()
            .filter(|p| p.page.id() == id)
            && panel.bounds != Some(rect)
        {
            panel.bounds = Some(rect);
            self.sync_engine();
        }
    }

    pub(crate) fn resize_extension_sidebar(&mut self, width: f32) {
        if let Some(panel) = &mut self.extension_sidebar {
            panel.width = width;
        }
    }

    pub(crate) fn focus_extension_sidebar(&mut self, focused: bool) {
        if let Some(panel) = &mut self.extension_sidebar
            && panel.visible
            && panel.focused != focused
        {
            panel.focused = focused;
            self.reset_input();
            self.sync_engine();
        }
    }

    pub(crate) fn close_extension_sidebar(&mut self) -> bool {
        let Some(panel) = self.extension_sidebar.take() else {
            return false;
        };
        if panel.focused {
            self.reset_input();
        }
        self.release_sidebar(panel);
        true
    }

    pub(super) fn sidebar_closed(&mut self, id: TabId) {
        if self
            .extension_sidebar
            .as_ref()
            .is_some_and(|p| p.page.id() == id)
        {
            self.close_extension_sidebar();
        } else if let Some(index) = self.hidden_sidebars.iter().position(|p| p.page.id() == id) {
            let panel = self.hidden_sidebars.swap_remove(index);
            self.release_sidebar(panel);
        }
    }

    pub(super) fn close_all_sidebars(&mut self) {
        self.close_extension_sidebar();
        for panel in std::mem::take(&mut self.hidden_sidebars) {
            self.release_sidebar(panel);
        }
    }

    fn release_sidebar(&self, panel: ExtensionSidebar) {
        let id = panel.page.id();
        self.send_engine(Command::Close(id));
        if let Some(engine) = &self.engine {
            engine.discard_tab_updates(id);
        }
        id.release();
    }
}
