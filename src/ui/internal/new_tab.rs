// SPDX-License-Identifier: GPL-3.0-only

//! Ordinary tabs stay blank. Private tabs explain what persists.

use crate::ui::{components::widgets, icons};
use elaris_ui::{El, el};

pub(in crate::ui) fn blank_page() -> El {
    el().key("new-tab-page").w_full().h_full()
}

pub(super) fn view(cx: &mut super::PageContext) -> El {
    if !cx.state.browser.private {
        return blank_page();
    }
    let detail = "Pages you visit here won’t appear in History. Bookmarks and downloaded files stay on this device.";
    blank_page().center().child(widgets::message(
        &icons::LOCK,
        "Private browsing",
        detail,
        cx.theme,
    ))
}
