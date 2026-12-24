// SPDX-License-Identifier: GPL-3.0-only

mod selector;
#[cfg(test)]
mod tests;

use std::sync::atomic::{AtomicU64, Ordering};

use elaris_core::permissions::PermissionStore;
use elaris_ui::Tx;

use super::AppState;
use crate::browser::Polled;
use crate::engine::ViewCommand;
use crate::tab::{Tab, TabId};

pub(super) struct Picker {
    tab: TabId,
    url: String,
    request: Option<u64>,
}

fn host(tab: &Tab) -> Option<String> {
    let host = PermissionStore::host(&tab.committed_url)?;
    selector::valid_host(&host).then_some(host)
}

impl AppState {
    fn picker_target(&self) -> Option<&Tab> {
        self.browser.active_tab().filter(|tab| {
            !self.browser.private
                && !self.is_mini()
                && self.browser.engine_ready()
                && self.browser.input_page() == Some(tab.id())
                && self.content_blocking_dialog.is_none()
                && !tab.is_internal()
                && !tab.asleep
                && !tab.loading
                && !tab.web_fullscreen
                && tab.crash.is_none()
                && tab.error.is_none()
                && tab.page_dialog.is_none()
                && tab.pending_view_reset.is_none()
                && tab.url == tab.committed_url
        })
    }

    pub(crate) fn can_start_shields_picker(&self) -> bool {
        self.shields_picker.is_none() && self.picker_target().and_then(host).is_some()
    }

    pub(crate) fn start_shields_picker(&mut self, tx: &mut Tx) {
        if !self.can_start_shields_picker() {
            return;
        }
        let Some(tab) = self.browser.active_tab() else {
            return;
        };
        self.shields_picker = Some(Picker {
            tab: tab.id(),
            url: tab.committed_url.clone(),
            request: None,
        });
        self.site_permissions_open = false;
        self.dismiss_find();
        self.dismiss_page_menu();
        tx.focus(crate::ui::viewport::page_focus_key(&self.browser), false);
    }

    pub(crate) fn picking_element(&self, id: TabId) -> bool {
        self.shields_picker.as_ref().is_some_and(|picker| {
            picker.tab == id
                && self
                    .picker_target()
                    .is_some_and(|tab| tab.id() == id && tab.committed_url == picker.url)
        })
    }

    pub(crate) fn cancel_shields_picker(&mut self) {
        self.shields_picker = None;
    }

    pub(crate) fn pick_shields_element(&mut self, id: TabId, point: [f32; 2]) {
        static NEXT_REQUEST: AtomicU64 = AtomicU64::new(1);
        if self.picking_element(id)
            && let Some(picker) = &mut self.shields_picker
            && picker.request.is_none()
        {
            let request_id = NEXT_REQUEST.fetch_add(1, Ordering::Relaxed);
            picker.request = Some(request_id);
            let point = point.map(|pos| crate::input::device(pos, self.browser.scale()));
            self.browser
                .send(id, ViewCommand::PickElement { request_id, point });
        }
    }

    pub(super) fn poll_shields_picker(&mut self, polled: &Polled, tx: &mut Tx) -> bool {
        let Some(picker) = &self.shields_picker else {
            return false;
        };
        if !self.picking_element(picker.tab)
            || polled.engine_restarted
            || polled.committed.iter().any(|(id, ..)| *id == picker.tab)
        {
            self.cancel_shields_picker();
            return true;
        }
        let Some((_, _, path)) = polled
            .picked_elements
            .iter()
            .find(|(id, request, _)| *id == picker.tab && Some(*request) == picker.request)
        else {
            return false;
        };
        self.cancel_shields_picker();
        let Some(host) = self.picker_target().and_then(host) else {
            return true;
        };
        let Some(rule) = selector::rule(&host, path) else {
            self.toasts.show(tx, "Couldn’t pick this element");
            return true;
        };
        super::open_settings(self, tx);
        self.select_settings_category("settings-privacy", tx);
        self.open_custom_content_blocker_rules();
        let draft = &mut self.custom_content_blocker_filters;
        if !draft.text.lines().any(|line| line.trim() == rule) {
            if !draft.text.is_empty() && !draft.text.ends_with('\n') {
                draft.insert("\n");
            }
            draft.insert(&rule);
        }
        true
    }
}
