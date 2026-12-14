// SPDX-License-Identifier: GPL-3.0-only

//! Renaming a tab from its inline name field. The name replaces the page's title wherever the
//! interface shows the tab, and the session keeps it.

use elaris_ui::{TextEdit, Tx};

use super::AppState;
use crate::tab::TabId;

/// The key of a tab's inline name field.
pub(crate) fn rename_key(tab: TabId) -> String {
    format!("tab-name-{}", tab.raw())
}

impl AppState {
    /// Opens `tab`'s inline name field with its shown name selected, saving any rename in
    /// progress.
    pub(crate) fn start_tab_rename(&mut self, tab: TabId, tx: &mut Tx) {
        self.commit_tab_rename();
        let Some(name) = self
            .browser
            .tab(tab)
            .map(|found| found.display_title().to_owned())
        else {
            return;
        };
        let mut input = TextEdit::new(name);
        input.anchor = 0;
        input.focus = input.text.len();
        self.tab_name_input = input;
        self.renaming_tab = Some(tab);
        tx.focus(rename_key(tab), true);
    }

    /// Names the tab being renamed from its field. A blank name gives the tab back its page's
    /// title. Leaving the page's own title as it was names nothing, so it keeps updating.
    pub(crate) fn commit_tab_rename(&mut self) {
        let Some(tab) = self.renaming_tab.take() else {
            return;
        };
        let input = std::mem::take(&mut self.tab_name_input);
        let unchanged = self.browser.tab(tab).is_some_and(|found| {
            found.custom_title().is_none() && found.title.trim() == input.text.trim()
        });
        if !unchanged {
            self.browser.rename_tab(tab, &input.text);
        }
    }

    pub(crate) fn cancel_tab_rename(&mut self) {
        self.renaming_tab = None;
        self.tab_name_input = TextEdit::default();
    }
}
