// SPDX-License-Identifier: GPL-3.0-only

//! State for the Downloads page. Its filter belongs to the tab's route (`?q=`), so it deep-links,
//! restores and differs per tab; the text field here only mirrors it for editing.

use elaris_session::internal::{InternalPage, InternalRoute};
use elaris_ui::{TextEdit, Tx};

use super::AppState;
use crate::tab::Tab;

/// Rows the page lists before "Show more", so a long history stays cheap to build and lay out.
pub(crate) const PAGE_SIZE: usize = 100;

#[derive(Default)]
pub(crate) struct DownloadsPage {
    pub(crate) input: TextEdit,
    /// How many rows the page lists, in whole pages.
    pub(crate) shown: usize,
}

impl DownloadsPage {
    pub(crate) fn limit(&self) -> usize {
        self.shown.max(PAGE_SIZE)
    }
}

impl AppState {
    /// The filter the active tab's Downloads route holds: what the page lists by.
    pub(crate) fn downloads_route_filter(&self) -> Option<&str> {
        let route = self.browser.active_tab()?.internal.as_ref()?;
        (route.page() == Some(InternalPage::Downloads)).then(|| route.query().unwrap_or_default())
    }

    /// Points the text field at the active tab's filter, which changes when the route does: Back,
    /// Forward, a deep link or switching tabs.
    pub(crate) fn sync_downloads_filter(&mut self) {
        let Some(filter) = self.downloads_route_filter() else {
            return;
        };
        if self.downloads_page.input.text.trim() != filter.trim() {
            let filter = filter.to_owned();
            self.downloads_page.input.replace_text(filter);
            self.downloads_page.shown = 0;
        }
    }

    pub(crate) fn downloads_filter_changed(&mut self, tx: &mut Tx) {
        let Some(id) = self.browser.active_tab().map(Tab::id) else {
            return;
        };
        let route =
            InternalRoute::filtered(InternalPage::Downloads, &self.downloads_page.input.text);
        self.browser.replace_internal(id, route);
        self.downloads_page.shown = 0;
        tx.instant();
        tx.scroll_to_instant(crate::ui::DOWNLOADS_SCROLL, 0.0, 0.0);
    }

    pub(crate) fn clear_downloads_filter(&mut self, tx: &mut Tx) {
        self.downloads_page.input.replace_text(String::new());
        self.downloads_filter_changed(tx);
        tx.focus(crate::ui::DOWNLOADS_SEARCH, false);
    }
}
