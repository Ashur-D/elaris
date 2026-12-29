// SPDX-License-Identifier: GPL-3.0-only

//! Bookmarks: importing from other browsers or a file, and exporting for them.

use elaris_bookmark_import::Source;
use elaris_ui::El;
use elaris_ui_kit::{Button, ButtonVariant};

use crate::app::AppState;
use crate::ui::components::bookmark_import::{import_status, source_control};
use crate::ui::internal::PageContext;

use super::entry::Entry;
use super::row::{preference, setting};
use super::section;

const KEYWORDS: &[&str] = &["bookmarks", "favorites", "favourites", "migrate", "switch"];

macro_rules! browser_entries {
    ($($browser:ident => $id:literal, $description:expr;)+) => {
        const fn browser_entry(source: Source) -> &'static Entry {
            match source {
                $(Source::$browser => {
                    const ENTRY: Entry = Entry::new($id, Source::$browser.label(), $description)
                        .keywords(KEYWORDS)
                        .when(|state| state.bookmark_import.is_available(Source::$browser));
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
    Arc => "import-arc", "Keeps Spaces by profile. Favorites and pins also become bookmarks.";
    Dia => "import-dia", "Close private windows first. Dia can share tabs from all open windows.";
    Ardia => "import-ardia", "Bookmarks and saved tabs. History stays in Ardia.";
    Helium => "import-helium", "All available Helium profiles, kept separate.";
    Chrome => "import-chrome", "All available Chrome profiles, kept separate.";
    Safari => "import-safari", "Includes the Favorites bar. Safari may require Full Disk Access.";
    Firefox => "import-firefox", "All available Firefox profiles, kept separate.";
    Brave => "import-brave", "All available Brave profiles, kept separate.";
    Edge => "import-edge", "All available Edge profiles, kept separate.";
    Vivaldi => "import-vivaldi", "All available Vivaldi profiles, kept separate.";
    Opera => "import-opera", "All available Opera profiles, kept separate.";
    Chromium => "import-chromium", "All available Chromium profiles, kept separate.";
    Zen => "import-zen", "Keeps workspaces and folders by profile.";
    LibreWolf => "import-librewolf", "All available LibreWolf profiles, kept separate.";
    Waterfox => "import-waterfox", "All available Waterfox profiles, kept separate.";
    Floorp => "import-floorp", "All available Floorp profiles, kept separate.";
}

const TABS: Entry = Entry::new(
    "import-open-tabs",
    "Include open tabs",
    "Restores saved windows and workspaces as Spaces. Sign-ins stay in your old browser.",
);
const HISTORY: Entry = Entry::new(
    "import-browsing-history",
    "Include browsing history",
    "Up to 50,000 recent pages per profile. Applies to your next import only.",
);
const FILE: Entry = Entry::new(
    "import-bookmarks-file",
    "Import a browser export",
    "Choose HTML, Chromium or Safari bookmarks, an Arc sidebar or a Dia Markdown export.",
)
.keywords(&[
    "html", "json", "plist", "chrome", "chromium", "firefox", "safari", "arc", "open", "dia",
    "markdown", "md",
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
    let options = section(
        "Import options",
        "What to bring over with your bookmarks",
        cx.theme,
        [tabs, history],
    );
    let mut sections = vec![options];
    let mut available: Vec<_> = import_status(cx, false).into_iter().collect();
    for source in Source::ALL {
        let entry = browser_entry(source);
        if (entry.visible)(cx.state) {
            available.push(setting(cx, entry, source_control(cx, source)));
        }
    }
    if !available.is_empty() {
        sections.push(section(
            "Import from a browser",
            "Browsers found on this computer",
            cx.theme,
            available,
        ));
    }
    sections.extend([from_file(cx), export(cx)]);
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
    section(
        "Import from a file",
        "Use a copy you exported earlier",
        cx.theme,
        rows,
    )
}

fn export(cx: &PageContext) -> El {
    let save = Button::new("Export…")
        .variant(ButtonVariant::Neutral)
        .on_press_tx(|state: &mut AppState, tx| state.export_bookmarks(tx))
        .build(&cx.kit)
        .key("bookmark-export");
    section(
        "Export",
        "Take your bookmarks to another browser",
        cx.theme,
        [setting(cx, &EXPORT, save)],
    )
}
