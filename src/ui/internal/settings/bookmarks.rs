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

macro_rules! browser_entries {
    ($($browser:ident => $id:literal, $description:expr;)+) => {
        const fn browser_entry(source: Source) -> &'static Entry {
            match source {
                $(Source::$browser => {
                    const ENTRY: Entry = Entry::new($id, Source::$browser.label(), $description)
                        .keywords(KEYWORDS);
                    &ENTRY
                },)+
            }
        }

        pub(super) const ENTRIES: &[&Entry] = &[
            &TABS, &HISTORY,
            $(browser_entry(Source::$browser),)+
            &FILE, &ARC_TABS, &EXPORT,
        ];
    };
}

browser_entries! {
    Arc => "import-arc", "Favorites, pinned tabs and folders also become bookmarks.";
    Dia => "import-dia", "Close private windows first. Dia can share tabs from all open windows.";
    Ardia => "import-ardia", "Bookmarks and saved tabs. History stays in Ardia.";
    Helium => "import-helium", "From the most recent Helium profile.";
    Chrome => "import-chrome", "From the most recent Chrome profile.";
    Safari => "import-safari", "Includes the Favorites bar. Safari may require Full Disk Access.";
    Firefox => "import-firefox", "From the most recent Firefox profile.";
    Brave => "import-brave", "From the most recent Brave profile.";
    Edge => "import-edge", "From the most recent Edge profile.";
    Vivaldi => "import-vivaldi", "From the most recent Vivaldi profile.";
    Opera => "import-opera", "From the most recent Opera profile.";
    Chromium => "import-chromium", "From the most recent Chromium profile.";
    Zen => "import-zen", "From the most recent Zen profile.";
    LibreWolf => "import-librewolf", "From the most recent LibreWolf profile.";
    Waterfox => "import-waterfox", "From the most recent Waterfox profile.";
    Floorp => "import-floorp", "From the most recent Floorp profile.";
}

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
    for source in Source::ALL {
        let entry = browser_entry(source);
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
