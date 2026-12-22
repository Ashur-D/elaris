// SPDX-License-Identifier: GPL-3.0-only

//! Bookmarks: importing from other browsers or a file, and exporting for them.

use elaris_bookmark_import::Source;
use elaris_ui::El;
use elaris_ui_kit::{Button, ButtonVariant};

use crate::app::AppState;
use crate::ui::components::bookmark_import::{import_status, source_control};
use crate::ui::internal::PageContext;
use crate::ui::theme;

use super::entry::Entry;
use super::row::{described, preference, setting};
use super::section;

const KEYWORDS: &[&str] = &[
    "bookmarks",
    "favorites",
    "favourites",
    "migrate",
    "switch",
    "tabs",
    "history",
];

const fn source(id: &'static str, title: &'static str, description: &'static str) -> Entry {
    Entry::new(id, title, description).keywords(KEYWORDS)
}

/// One entry per browser, in [`Source::ALL`] order.
static SOURCES: [Entry; 16] = [
    source(
        "import-arc",
        "Arc",
        "Favorites, pinned tabs and folders also become bookmarks.",
    ),
    source(
        "import-dia",
        "Dia",
        "Close private windows first. Dia can share tabs from all open windows.",
    ),
    source(
        "import-ardia",
        "Ardia",
        "Bookmarks and saved tabs. History stays in Ardia.",
    ),
    source(
        "import-helium",
        "Helium",
        "From the most recent Helium profile.",
    ),
    source(
        "import-chrome",
        "Chrome",
        "From the most recent Chrome profile.",
    ),
    source(
        "import-safari",
        "Safari",
        "Includes the Favorites bar. Safari may require Full Disk Access.",
    ),
    source(
        "import-firefox",
        "Firefox",
        "From the most recent Firefox profile.",
    ),
    source(
        "import-brave",
        "Brave",
        "From the most recent Brave profile.",
    ),
    source("import-edge", "Edge", "From the most recent Edge profile."),
    source(
        "import-vivaldi",
        "Vivaldi",
        "From the most recent Vivaldi profile.",
    ),
    source(
        "import-opera",
        "Opera",
        "From the most recent Opera profile.",
    ),
    source(
        "import-chromium",
        "Chromium",
        "From the most recent Chromium profile.",
    ),
    source("import-zen", "Zen", "From the most recent Zen profile."),
    source(
        "import-librewolf",
        "LibreWolf",
        "From the most recent LibreWolf profile.",
    ),
    source(
        "import-waterfox",
        "Waterfox",
        "From the most recent Waterfox profile.",
    ),
    source(
        "import-floorp",
        "Floorp",
        "From the most recent Floorp profile.",
    ),
];
const TABS: Entry = Entry::new(
    "import-open-tabs",
    "Include open tabs",
    "Bring saved web tabs into this space. Pages load when you select them.",
);
const HISTORY: Entry = Entry::new(
    "import-browsing-history",
    "Include browsing history",
    "Include up to 50,000 recent addresses in the next browser import only.",
);
const FILE: Entry = Entry::new(
    "import-bookmarks-file",
    "Browser export",
    "Choose bookmarks in HTML, Chromium or Safari format, an Arc sidebar, or a Dia Markdown tab export.",
)
.keywords(&[
    "html", "json", "plist", "chrome", "firefox", "safari", "arc", "open", "dia", "markdown", "md",
]);
const ARC_TABS: Entry = Entry::new(
    "import-arc-tabs",
    "Recover unpinned Arc tabs",
    "Choose StorableSidebar.json to save unpinned links as bookmarks by Space, without opening them.",
)
.keywords(&["arc", "recover", "today", "tabs", "spaces"]);
const EXPORT: Entry = Entry::new(
    "export-bookmarks",
    "Export bookmarks",
    "Save your bookmarks as an HTML file that Chrome, Safari, Firefox and others can import.",
)
.keywords(&["html", "backup", "save", "download"]);

pub(super) const ENTRIES: &[&Entry] = &[
    &TABS,
    &HISTORY,
    &SOURCES[0],
    &SOURCES[1],
    &SOURCES[2],
    &SOURCES[3],
    &SOURCES[4],
    &SOURCES[5],
    &SOURCES[6],
    &SOURCES[7],
    &SOURCES[8],
    &SOURCES[9],
    &SOURCES[10],
    &SOURCES[11],
    &SOURCES[12],
    &SOURCES[13],
    &SOURCES[14],
    &SOURCES[15],
    &FILE,
    &ARC_TABS,
    &EXPORT,
];

pub(super) fn sections(cx: &mut PageContext) -> Vec<El> {
    let tabs = preference(
        cx,
        &TABS,
        |s| !s.bookmark_import.skip_tabs,
        |s, on| s.bookmark_import.skip_tabs = !on,
    );
    let history = preference(
        cx,
        &HISTORY,
        |s| s.bookmark_import.include_history,
        |s, on| s.bookmark_import.include_history = on,
    );
    let options = section("Along with bookmarks", cx.theme, [tabs, history]);
    let mut sections = vec![options];
    let mut available: Vec<_> = import_status(cx, false).into_iter().collect();
    let mut unavailable = Vec::new();
    for (source, entry) in Source::ALL.into_iter().zip(&SOURCES) {
        let control = source_control(cx, source);
        if cx.state.bookmark_import.is_available(source) {
            available.push(setting(cx, entry, control));
        } else {
            unavailable.push(
                described(cx, entry, "No browser data found.", control)
                    .opacity(theme::UNAVAILABLE_OPACITY),
            );
        }
    }
    if !available.is_empty() {
        sections.push(section("Import from a browser", cx.theme, available));
    }
    sections.extend([from_file(cx), export(cx)]);
    if !unavailable.is_empty() {
        sections.push(section("Other browsers", cx.theme, unavailable));
    }
    sections
}

fn from_file(cx: &PageContext) -> El {
    let choose = Button::new("Choose File…")
        .variant(ButtonVariant::Neutral)
        .on_press_tx(AppState::import_browser_export)
        .build(&cx.kit)
        .key("bookmark-import-file");
    let recover = Button::new("Choose Sidebar…")
        .variant(ButtonVariant::Neutral)
        .on_press_tx(AppState::recover_arc_tabs)
        .build(&cx.kit)
        .key("bookmark-recover-arc-tabs");
    let rows = [setting(cx, &FILE, choose), setting(cx, &ARC_TABS, recover)]
        .into_iter()
        .chain(import_status(cx, true));
    section("Import from a file", cx.theme, rows)
}

fn export(cx: &PageContext) -> El {
    let save = Button::new("Export…")
        .variant(ButtonVariant::Neutral)
        .on_press_tx(|state: &mut AppState, tx| state.export_bookmarks(tx))
        .build(&cx.kit)
        .key("bookmark-export");
    section("Export", cx.theme, [setting(cx, &EXPORT, save)])
}
