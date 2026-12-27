// SPDX-License-Identifier: GPL-3.0-only

//! Browser command identities, shortcut resolution and keybinding overrides.
//! The application translates native input into chords and dispatches resolved actions.

use std::sync::{LazyLock, RwLock};

use elaris_core::keybindings::{Chord, KeyBindings, lowercase};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Shortcut {
    SelectSpace(usize),
    DuplicateTab,
    ToggleMute,
    ToggleFavourite,
    CloseOtherTabs,
    ClearInactiveTabs,
    NewFolder,
    FolderWithTab,
    RemoveFromFolder,
    NewSpace,
    EditSpace,
    MoveTabPreviousSpace,
    MoveTabNextSpace,
    MoveSpaceLeft,
    MoveSpaceRight,
    OpenPeek,
    PeekToTab,
    PeekToSplit,
    ClosePeek,
    ExitSplit,
    RemovePane,
    CommandPalette,
    OpenExtensions,
    CustomizeToolbar,
    CustomizeAppearance,
    OpenClearData,
    NewProfile,
    NewWindow,
    NewPrivateWindow,
    NewTab,
    OpenFile,
    ReopenClosedTab,
    Close,
    /// Puts the active tab to sleep, showing another awake tab or the blank page.
    SleepTab,
    /// Puts the active pinned tab or favourite back on its pinned page, as its back arrow does.
    BackToPinnedPage,
    /// Closes the active tab for good in one press, whatever the pinned close setting says.
    ClosePinnedTab,
    /// Pins the active tab, or unpins it when it is pinned.
    TogglePin,
    /// Open the omnibox with the active page address selected.
    FocusOmnibox,
    /// Copy the active page's address, and confirm with a toast.
    CopyAddress,
    Find,
    FindNext,
    FindPrevious,
    Reload,
    ReloadBypassingCache,
    /// Open the active page's source in a new tab.
    ViewSource,
    ZapElement,
    ZoomIn,
    ZoomOut,
    ResetZoom,
    PreviousTab,
    NextTab,
    CycleRecentTab,
    CycleRecentTabBack,
    PagePreviousTab,
    PageNextTab,
    PastePlainText,
    FocusNextRegion,
    FocusPreviousRegion,
    /// The tab at this position, from zero.
    SelectTab(usize),
    SelectLastTab,
    /// Show the space before or after the one on screen.
    PreviousSpace,
    NextSpace,
    ToggleSidebar,
    OpenSettings,
    OpenHistory,
    /// Show or hide the Downloads panel.
    OpenDownloads,
    /// Show the keyboard shortcut cheatsheet.
    OpenShortcutCheatsheet,
    /// Bookmark the active page, or edit its bookmark.
    BookmarkPage,
    /// Save every web page in the window to a new bookmark folder.
    BookmarkAllTabs,
    OpenBookmarks,
    ToggleBookmarksBar,
    /// Open the omnibox searching only bookmarks.
    SearchBookmarks,
    /// Go back in the active tab's history.
    Back,
    /// Go forward in the active tab's history.
    Forward,
    /// Has no key of its own; the menu bar and the internal pages' menu open it.
    #[cfg_attr(not(target_os = "macos"), allow(dead_code))]
    OpenTaskManager,
    /// Open the separate native frame diagnostics window.
    OpenPerformanceInspector,
    ToggleDevTools,
    /// Add an empty split pane to the right, starting a split when there is none.
    AddSplitPane,
    /// Add an empty split pane in a new row below.
    AddSplitPaneBelow,
    /// Focus the next or previous pane of the split on screen.
    FocusNextPane,
    FocusPreviousPane,
    /// Swap the focused pane with the one to its right or left in the same row.
    MovePaneRight,
    MovePaneLeft,
}

/// One chord that runs a shortcut.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Binding {
    pub shortcut: Shortcut,
    pub chord: Chord,
}

/// Every chord the browser answers to by default. `[keybindings]` in `config.toml` can replace
/// any action's chords; [`resolve`] merges the two. Menus read their key equivalents from the
/// result, and the first entry for a shortcut is the one they show.
///
/// Chords kept out of this table on purpose:
/// - Native macOS keys (Cmd+Z/X/C/V/A, Cmd+Q, Cmd+H, Cmd+M, Ctrl+Cmd+F) are wired by AppKit in
///   `platform/macos/menu/construct.rs`, as every macOS app does. [`RESERVED`] keeps them free.
const DEFAULTS: &[Binding] = &[
    Binding {
        shortcut: Shortcut::DuplicateTab,
        chord: Chord::new('d', false, true),
    },
    bind(Shortcut::ToggleMute, 'm', true),
    bind(Shortcut::ToggleFavourite, 'b', true),
    bind(Shortcut::NewFolder, 'e', true),
    Binding {
        shortcut: Shortcut::FolderWithTab,
        chord: Chord::new('e', true, true),
    },
    bind(Shortcut::SelectTab(0), '1', false),
    bind(Shortcut::SelectTab(1), '2', false),
    bind(Shortcut::SelectTab(2), '3', false),
    bind(Shortcut::SelectTab(3), '4', false),
    bind(Shortcut::SelectTab(4), '5', false),
    bind(Shortcut::SelectTab(5), '6', false),
    bind(Shortcut::SelectTab(6), '7', false),
    bind(Shortcut::SelectTab(7), '8', false),
    Binding {
        shortcut: Shortcut::NewSpace,
        chord: Chord::new('n', false, true),
    },
    Binding {
        shortcut: Shortcut::EditSpace,
        chord: Chord::new('n', true, true),
    },
    Binding {
        shortcut: Shortcut::MoveTabPreviousSpace,
        chord: Chord::new(',', true, true),
    },
    Binding {
        shortcut: Shortcut::MoveTabNextSpace,
        chord: Chord::new('.', true, true),
    },
    Binding {
        shortcut: Shortcut::SelectSpace(0),
        chord: Chord::new('1', false, true),
    },
    Binding {
        shortcut: Shortcut::SelectSpace(1),
        chord: Chord::new('2', false, true),
    },
    Binding {
        shortcut: Shortcut::SelectSpace(2),
        chord: Chord::new('3', false, true),
    },
    Binding {
        shortcut: Shortcut::SelectSpace(3),
        chord: Chord::new('4', false, true),
    },
    Binding {
        shortcut: Shortcut::SelectSpace(4),
        chord: Chord::new('5', false, true),
    },
    Binding {
        shortcut: Shortcut::SelectSpace(5),
        chord: Chord::new('6', false, true),
    },
    Binding {
        shortcut: Shortcut::SelectSpace(6),
        chord: Chord::new('7', false, true),
    },
    Binding {
        shortcut: Shortcut::SelectSpace(7),
        chord: Chord::new('8', false, true),
    },
    Binding {
        shortcut: Shortcut::SelectSpace(8),
        chord: Chord::new('9', false, true),
    },
    bind(Shortcut::OpenPeek, 'p', false),
    Binding {
        shortcut: Shortcut::PeekToTab,
        chord: Chord::new('p', false, true),
    },
    Binding {
        shortcut: Shortcut::PeekToSplit,
        chord: Chord::new('p', true, true),
    },
    Binding {
        shortcut: Shortcut::ClosePeek,
        chord: Chord::new('w', false, true),
    },
    Binding {
        shortcut: Shortcut::ExitSplit,
        chord: Chord::new('\\', false, true),
    },
    Binding {
        shortcut: Shortcut::RemovePane,
        chord: Chord::new('\\', true, true),
    },
    bind(Shortcut::CommandPalette, 'k', false),
    bind(Shortcut::OpenExtensions, 'u', true),
    bind(Shortcut::NewWindow, 'n', false),
    bind(Shortcut::NewPrivateWindow, 'n', true),
    bind(Shortcut::NewTab, 't', false),
    bind(Shortcut::ReopenClosedTab, 't', true),
    bind(Shortcut::OpenFile, 'o', false),
    bind(Shortcut::Close, 'w', false),
    Binding {
        shortcut: Shortcut::SleepTab,
        chord: Chord::new('s', false, true),
    },
    bind(Shortcut::BackToPinnedPage, 'h', true),
    bind(Shortcut::ClosePinnedTab, 'w', true),
    bind(Shortcut::TogglePin, 'p', true),
    bind(Shortcut::FocusOmnibox, 'l', false),
    bind(Shortcut::CopyAddress, 'c', true),
    bind(Shortcut::Find, 'f', false),
    bind(Shortcut::FindNext, 'g', false),
    bind(Shortcut::FindPrevious, 'g', true),
    bind(Shortcut::Reload, 'r', false),
    bind(Shortcut::ReloadBypassingCache, 'r', true),
    Binding {
        shortcut: Shortcut::ViewSource,
        chord: Chord::new('u', false, true),
    },
    bind(Shortcut::ZapElement, 'x', true),
    bind(Shortcut::Back, '[', false),
    bind(Shortcut::Forward, ']', false),
    bind(Shortcut::ZoomIn, '=', false),
    bind(Shortcut::ZoomIn, '=', true),
    bind(Shortcut::ZoomOut, '-', false),
    bind(Shortcut::ResetZoom, '0', false),
    bind(Shortcut::PreviousTab, '[', true),
    bind(Shortcut::NextTab, ']', true),
    Binding {
        shortcut: Shortcut::CycleRecentTab,
        chord: Chord::control('\t', false, false),
    },
    Binding {
        shortcut: Shortcut::CycleRecentTabBack,
        chord: Chord::control('\t', true, false),
    },
    Binding {
        shortcut: Shortcut::PagePreviousTab,
        chord: Chord::control(Chord::PAGE_UP, false, false),
    },
    Binding {
        shortcut: Shortcut::PageNextTab,
        chord: Chord::control(Chord::PAGE_DOWN, false, false),
    },
    bind(Shortcut::PastePlainText, 'v', true),
    Binding {
        shortcut: Shortcut::FocusNextRegion,
        chord: Chord::function(6, false),
    },
    Binding {
        shortcut: Shortcut::FocusPreviousRegion,
        chord: Chord::function(6, true),
    },
    bind(Shortcut::SelectLastTab, '9', false),
    Binding {
        shortcut: Shortcut::PreviousSpace,
        chord: Chord::new(',', false, true),
    },
    Binding {
        shortcut: Shortcut::NextSpace,
        chord: Chord::new('.', false, true),
    },
    bind(Shortcut::ToggleSidebar, 's', false),
    bind(Shortcut::OpenHistory, HISTORY_KEY, false),
    bind(Shortcut::OpenDownloads, 'j', DOWNLOADS_SHIFT),
    Binding {
        shortcut: Shortcut::OpenShortcutCheatsheet,
        chord: Chord::new('/', true, false),
    },
    bind(Shortcut::OpenSettings, ',', false),
    Binding {
        shortcut: Shortcut::ToggleDevTools,
        chord: Chord::new('i', !cfg!(target_os = "macos"), cfg!(target_os = "macos")),
    },
    Binding {
        shortcut: Shortcut::OpenPerformanceInspector,
        chord: Chord::new('i', true, !cfg!(target_os = "macos")),
    },
    bind(Shortcut::BookmarkPage, 'd', false),
    bind(Shortcut::BookmarkAllTabs, 'd', true),
    Binding {
        shortcut: Shortcut::OpenBookmarks,
        chord: Chord::new('b', false, true),
    },
    Binding {
        shortcut: Shortcut::ToggleBookmarksBar,
        chord: Chord::new('b', true, true),
    },
    bind(Shortcut::SearchBookmarks, 'o', true),
    bind(Shortcut::AddSplitPane, '\\', false),
    bind(Shortcut::AddSplitPaneBelow, '\\', true),
    Binding {
        shortcut: Shortcut::FocusNextPane,
        chord: Chord::new(']', false, true),
    },
    Binding {
        shortcut: Shortcut::FocusPreviousPane,
        chord: Chord::new('[', false, true),
    },
    Binding {
        shortcut: Shortcut::MovePaneRight,
        chord: Chord::new(']', true, true),
    },
    Binding {
        shortcut: Shortcut::MovePaneLeft,
        chord: Chord::new('[', true, true),
    },
];

/// Command-Y on macOS, and Control-H elsewhere.
const HISTORY_KEY: char = if cfg!(target_os = "macos") { 'y' } else { 'h' };

/// Command-Shift-J on macOS, and Control-J elsewhere.
const DOWNLOADS_SHIFT: bool = cfg!(target_os = "macos");

const fn bind(shortcut: Shortcut, key: char, shift: bool) -> Binding {
    Binding {
        shortcut,
        chord: Chord::new(key, shift, false),
    }
}

/// Chords the system's edit and application keys own, which a page and the menu bar rely on.
const RESERVED: &[(Chord, &str)] = &[
    (Chord::new('z', false, false), "Undo"),
    (Chord::new('z', true, false), "Redo"),
    (Chord::new('x', false, false), "Cut"),
    (Chord::new('c', false, false), "Copy"),
    (Chord::new('v', false, false), "Paste"),
    (Chord::new('a', false, false), "Select All"),
    (Chord::new('q', false, false), "Quit"),
    #[cfg(target_os = "macos")]
    (Chord::new('h', false, false), "Hide Elaris"),
    #[cfg(target_os = "macos")]
    (Chord::new('h', false, true), "Hide Others"),
    #[cfg(target_os = "macos")]
    (Chord::new('m', false, false), "Minimize"),
];

/// How Settings lists the actions: each group's title and its actions with their titles. An
/// action missing here still shows, under "Other", titled from its name.
const GROUPS: &[(&str, &[(Shortcut, &str)])] = &[
    (
        "Windows and tabs",
        &[
            (Shortcut::NewWindow, "New window"),
            (Shortcut::NewPrivateWindow, "New private window"),
            (Shortcut::NewTab, "New tab"),
            (Shortcut::ReopenClosedTab, "Reopen closed tab"),
            (Shortcut::Close, "Close tab"),
            (Shortcut::SleepTab, "Hibernate tab"),
            (Shortcut::BackToPinnedPage, "Back to pinned page"),
            (Shortcut::ClosePinnedTab, "Close pinned tab for good"),
            (Shortcut::TogglePin, "Pin or unpin tab"),
            (Shortcut::PreviousTab, "Previous tab"),
            (Shortcut::NextTab, "Next tab"),
            (Shortcut::CycleRecentTab, "Cycle recent tabs forward"),
            (Shortcut::CycleRecentTabBack, "Cycle recent tabs backward"),
            (Shortcut::PagePreviousTab, "Previous tab (alternate)"),
            (Shortcut::PageNextTab, "Next tab (alternate)"),
            (Shortcut::SelectLastTab, "Last tab"),
            (Shortcut::ToggleSidebar, "Show or hide the sidebar"),
        ],
    ),
    (
        "Tab actions",
        &[
            (Shortcut::DuplicateTab, "Duplicate tab"),
            (Shortcut::ToggleMute, "Mute or unmute tab"),
            (Shortcut::ToggleFavourite, "Add or remove favourite"),
            (Shortcut::CloseOtherTabs, "Close other tabs"),
            (Shortcut::ClearInactiveTabs, "Clear inactive tabs"),
        ],
    ),
    (
        "Folders",
        &[
            (Shortcut::NewFolder, "New folder"),
            (Shortcut::FolderWithTab, "New folder with current tab"),
            (Shortcut::RemoveFromFolder, "Move tab out of folder"),
        ],
    ),
    (
        "Tab positions",
        &[
            (Shortcut::SelectTab(0), "Select tab 1"),
            (Shortcut::SelectTab(1), "Select tab 2"),
            (Shortcut::SelectTab(2), "Select tab 3"),
            (Shortcut::SelectTab(3), "Select tab 4"),
            (Shortcut::SelectTab(4), "Select tab 5"),
            (Shortcut::SelectTab(5), "Select tab 6"),
            (Shortcut::SelectTab(6), "Select tab 7"),
            (Shortcut::SelectTab(7), "Select tab 8"),
        ],
    ),
    (
        "Spaces",
        &[
            (Shortcut::PreviousSpace, "Previous space"),
            (Shortcut::NextSpace, "Next space"),
            (Shortcut::NewSpace, "New space"),
            (Shortcut::EditSpace, "Edit current space"),
            (Shortcut::MoveTabPreviousSpace, "Move tab to previous space"),
            (Shortcut::MoveTabNextSpace, "Move tab to next space"),
            (Shortcut::MoveSpaceLeft, "Move space left"),
            (Shortcut::MoveSpaceRight, "Move space right"),
            (Shortcut::SelectSpace(0), "Select space 1"),
            (Shortcut::SelectSpace(1), "Select space 2"),
            (Shortcut::SelectSpace(2), "Select space 3"),
            (Shortcut::SelectSpace(3), "Select space 4"),
            (Shortcut::SelectSpace(4), "Select space 5"),
            (Shortcut::SelectSpace(5), "Select space 6"),
            (Shortcut::SelectSpace(6), "Select space 7"),
            (Shortcut::SelectSpace(7), "Select space 8"),
            (Shortcut::SelectSpace(8), "Select space 9"),
        ],
    ),
    (
        "Peek",
        &[
            (Shortcut::OpenPeek, "Peek at an address or search"),
            (Shortcut::PeekToTab, "Open Peek in a tab"),
            (Shortcut::PeekToSplit, "Open Peek in split view"),
            (Shortcut::ClosePeek, "Close Peek"),
        ],
    ),
    (
        "Navigation",
        &[
            (Shortcut::FocusOmnibox, "Address bar"),
            (Shortcut::CopyAddress, "Copy address"),
            (Shortcut::Back, "Back"),
            (Shortcut::Forward, "Forward"),
            (Shortcut::Reload, "Reload"),
            (Shortcut::ReloadBypassingCache, "Reload without cache"),
            (Shortcut::OpenFile, "Open file"),
        ],
    ),
    (
        "Page",
        &[
            (Shortcut::Find, "Find in page"),
            (Shortcut::PastePlainText, "Paste as plain text in page"),
            (Shortcut::FocusNextRegion, "Focus next window region"),
            (
                Shortcut::FocusPreviousRegion,
                "Focus previous window region",
            ),
            (Shortcut::FindNext, "Find next"),
            (Shortcut::FindPrevious, "Find previous"),
            (Shortcut::ZoomIn, "Zoom in"),
            (Shortcut::ZoomOut, "Zoom out"),
            (Shortcut::ResetZoom, "Reset zoom"),
            (Shortcut::ViewSource, "View page source"),
            (Shortcut::ZapElement, "Hide an element"),
        ],
    ),
    (
        "Split view",
        &[
            (Shortcut::AddSplitPane, "Add pane"),
            (Shortcut::AddSplitPaneBelow, "Add pane below"),
            (Shortcut::FocusNextPane, "Focus next pane"),
            (Shortcut::FocusPreviousPane, "Focus previous pane"),
            (Shortcut::MovePaneRight, "Move pane right"),
            (Shortcut::MovePaneLeft, "Move pane left"),
            (Shortcut::ExitSplit, "Exit split view"),
            (Shortcut::RemovePane, "Remove pane from split"),
        ],
    ),
    (
        "Bookmarks and history",
        &[
            (Shortcut::BookmarkPage, "Bookmark this page"),
            (Shortcut::BookmarkAllTabs, "Bookmark all tabs"),
            (Shortcut::OpenBookmarks, "Manage bookmarks"),
            (Shortcut::ToggleBookmarksBar, "Toggle bookmarks bar"),
            (Shortcut::SearchBookmarks, "Search bookmarks"),
            (Shortcut::OpenHistory, "Show history"),
            (Shortcut::OpenDownloads, "Show downloads"),
        ],
    ),
    (
        "Browser",
        &[
            (Shortcut::OpenSettings, "Settings"),
            (Shortcut::CommandPalette, "Command palette"),
            (Shortcut::OpenExtensions, "Manage extensions"),
            (Shortcut::CustomizeToolbar, "Customize toolbar"),
            (Shortcut::CustomizeAppearance, "Customize appearance"),
            (Shortcut::OpenClearData, "Clear browsing data dialog"),
            (Shortcut::NewProfile, "New profile"),
            (Shortcut::OpenTaskManager, "Task manager"),
            (Shortcut::OpenShortcutCheatsheet, "Keyboard shortcuts"),
        ],
    ),
    (
        "Developer",
        &[
            (Shortcut::ToggleDevTools, "Developer tools"),
            (Shortcut::OpenPerformanceInspector, "Performance inspector"),
        ],
    ),
];

/// Each action `[keybindings]` can rebind, by its name there.
const NAMES: &[(Shortcut, &str)] = &[
    (Shortcut::DuplicateTab, "duplicate_tab"),
    (Shortcut::ToggleMute, "toggle_mute"),
    (Shortcut::ToggleFavourite, "toggle_favourite"),
    (Shortcut::CloseOtherTabs, "close_other_tabs"),
    (Shortcut::ClearInactiveTabs, "clear_inactive_tabs"),
    (Shortcut::NewFolder, "new_folder"),
    (Shortcut::FolderWithTab, "folder_with_tab"),
    (Shortcut::RemoveFromFolder, "remove_from_folder"),
    (Shortcut::SelectTab(0), "select_tab_1"),
    (Shortcut::SelectTab(1), "select_tab_2"),
    (Shortcut::SelectTab(2), "select_tab_3"),
    (Shortcut::SelectTab(3), "select_tab_4"),
    (Shortcut::SelectTab(4), "select_tab_5"),
    (Shortcut::SelectTab(5), "select_tab_6"),
    (Shortcut::SelectTab(6), "select_tab_7"),
    (Shortcut::SelectTab(7), "select_tab_8"),
    (Shortcut::NewSpace, "new_space"),
    (Shortcut::EditSpace, "edit_space"),
    (Shortcut::MoveTabPreviousSpace, "move_tab_previous_space"),
    (Shortcut::MoveTabNextSpace, "move_tab_next_space"),
    (Shortcut::MoveSpaceLeft, "move_space_left"),
    (Shortcut::MoveSpaceRight, "move_space_right"),
    (Shortcut::SelectSpace(0), "select_space_1"),
    (Shortcut::SelectSpace(1), "select_space_2"),
    (Shortcut::SelectSpace(2), "select_space_3"),
    (Shortcut::SelectSpace(3), "select_space_4"),
    (Shortcut::SelectSpace(4), "select_space_5"),
    (Shortcut::SelectSpace(5), "select_space_6"),
    (Shortcut::SelectSpace(6), "select_space_7"),
    (Shortcut::SelectSpace(7), "select_space_8"),
    (Shortcut::SelectSpace(8), "select_space_9"),
    (Shortcut::OpenPeek, "open_peek"),
    (Shortcut::PeekToTab, "peek_to_tab"),
    (Shortcut::PeekToSplit, "peek_to_split"),
    (Shortcut::ClosePeek, "close_peek"),
    (Shortcut::ExitSplit, "exit_split"),
    (Shortcut::RemovePane, "remove_pane"),
    (Shortcut::CommandPalette, "command_palette"),
    (Shortcut::OpenExtensions, "open_extensions"),
    (Shortcut::CustomizeToolbar, "customize_toolbar"),
    (Shortcut::CustomizeAppearance, "customize_appearance"),
    (Shortcut::OpenClearData, "open_clear_data"),
    (Shortcut::NewProfile, "new_profile"),
    (Shortcut::NewWindow, "new_window"),
    (Shortcut::NewPrivateWindow, "new_private_window"),
    (Shortcut::NewTab, "new_tab"),
    (Shortcut::OpenFile, "open_file"),
    (Shortcut::ReopenClosedTab, "reopen_closed_tab"),
    (Shortcut::Close, "close_tab"),
    (Shortcut::SleepTab, "hibernate_tab"),
    (Shortcut::BackToPinnedPage, "back_to_pinned_page"),
    (Shortcut::ClosePinnedTab, "close_pinned_tab"),
    (Shortcut::TogglePin, "toggle_pin"),
    (Shortcut::FocusOmnibox, "focus_address_bar"),
    (Shortcut::CopyAddress, "copy_address"),
    (Shortcut::Find, "find"),
    (Shortcut::FindNext, "find_next"),
    (Shortcut::FindPrevious, "find_previous"),
    (Shortcut::Reload, "reload"),
    (Shortcut::ReloadBypassingCache, "reload_bypassing_cache"),
    (Shortcut::ViewSource, "view_source"),
    (Shortcut::ZapElement, "zap_element"),
    (Shortcut::ToggleDevTools, "toggle_devtools"),
    (Shortcut::ZoomIn, "zoom_in"),
    (Shortcut::ZoomOut, "zoom_out"),
    (Shortcut::ResetZoom, "reset_zoom"),
    (Shortcut::PreviousTab, "previous_tab"),
    (Shortcut::NextTab, "next_tab"),
    (Shortcut::CycleRecentTab, "cycle_recent_tab"),
    (Shortcut::CycleRecentTabBack, "cycle_recent_tab_back"),
    (Shortcut::PagePreviousTab, "page_previous_tab"),
    (Shortcut::PageNextTab, "page_next_tab"),
    (Shortcut::PastePlainText, "paste_plain_text"),
    (Shortcut::FocusNextRegion, "focus_next_region"),
    (Shortcut::FocusPreviousRegion, "focus_previous_region"),
    (Shortcut::SelectLastTab, "select_last_tab"),
    (Shortcut::PreviousSpace, "previous_space"),
    (Shortcut::NextSpace, "next_space"),
    (Shortcut::ToggleSidebar, "toggle_sidebar"),
    (Shortcut::OpenSettings, "open_settings"),
    (Shortcut::OpenHistory, "open_history"),
    (Shortcut::OpenDownloads, "open_downloads"),
    (Shortcut::BookmarkPage, "bookmark_page"),
    (Shortcut::BookmarkAllTabs, "bookmark_all_tabs"),
    (Shortcut::OpenBookmarks, "open_bookmarks"),
    (Shortcut::ToggleBookmarksBar, "toggle_bookmarks_bar"),
    (Shortcut::SearchBookmarks, "search_bookmarks"),
    (Shortcut::Back, "back"),
    (Shortcut::Forward, "forward"),
    (Shortcut::OpenTaskManager, "open_task_manager"),
    (
        Shortcut::OpenPerformanceInspector,
        "open_performance_inspector",
    ),
    (Shortcut::OpenShortcutCheatsheet, "open_shortcut_cheatsheet"),
    (Shortcut::AddSplitPane, "add_split_pane"),
    (Shortcut::AddSplitPaneBelow, "add_split_pane_below"),
    (Shortcut::FocusNextPane, "focus_next_pane"),
    (Shortcut::FocusPreviousPane, "focus_previous_pane"),
    (Shortcut::MovePaneRight, "move_pane_right"),
    (Shortcut::MovePaneLeft, "move_pane_left"),
];

/// The keymap in use, shared by every window like the menu bar. `None` until the configuration
/// is first applied, which means [`DEFAULTS`].
static KEYMAP: RwLock<Option<Vec<Binding>>> = RwLock::new(None);

fn with_keymap<R>(read: impl FnOnce(&[Binding]) -> R) -> R {
    let keymap = KEYMAP.read().expect("keymap lock poisoned");
    read(keymap.as_deref().unwrap_or(DEFAULTS))
}

/// A `[keybindings]` entry the keymap could not use, and the action it belongs to when the name
/// is one.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Conflict {
    pub shortcut: Option<Shortcut>,
    pub message: String,
}

/// Merges `[keybindings]` into the defaults. An overridden action keeps only the chords it is
/// given, and a chord it claims is taken from whichever action had it by default. Returns the
/// keymap and each override that could not be used.
fn resolve(overrides: &KeyBindings) -> (Vec<Binding>, Vec<Conflict>) {
    let mut keymap: Vec<Binding> = Vec::new();
    let mut overridden = Vec::new();
    let mut issues = Vec::new();
    for (name, chords) in overrides {
        let Some(&(shortcut, _)) = NAMES.iter().find(|(_, known)| known == name) else {
            issues.push(Conflict {
                shortcut: None,
                message: format!("Unknown action [keybindings].{name}"),
            });
            continue;
        };
        overridden.push(shortcut);
        for &chord in chords {
            let label = chord_label(chord);
            let problem = if let Some(owner) = reserved_by(chord) {
                Some(format!("{label} is reserved for {owner}"))
            } else {
                keymap
                    .iter()
                    .find(|binding| binding.chord == chord)
                    .map(|taken| {
                        let other = title(taken.shortcut).to_lowercase();
                        format!("{label} is also set for {other}")
                    })
            };
            if let Some(problem) = problem {
                issues.push(Conflict {
                    shortcut: Some(shortcut),
                    message: format!("[keybindings].{name}: {problem}"),
                });
            } else {
                keymap.push(Binding { shortcut, chord });
            }
        }
    }
    let claimed: Vec<Chord> = keymap.iter().map(|binding| binding.chord).collect();
    keymap.extend(DEFAULTS.iter().copied().filter(|binding| {
        !overridden.contains(&binding.shortcut) && !claimed.contains(&binding.chord)
    }));
    (keymap, issues)
}

/// Installs the process-wide keymap. Callers refresh platform menus after the lock is released.
pub fn install(overrides: &KeyBindings) -> Vec<String> {
    let (keymap, issues) = resolve(overrides);
    *KEYMAP.write().expect("keymap lock poisoned") = Some(keymap);
    issues.into_iter().map(|issue| issue.message).collect()
}
impl Shortcut {
    /// The chord that runs this shortcut, if it has one.
    pub fn binding(self) -> Option<Binding> {
        with_keymap(|keymap| {
            keymap
                .iter()
                .copied()
                .find(|binding| binding.shortcut == self)
        })
    }

    /// The action's name in `[keybindings]`.
    pub fn name(self) -> Option<&'static str> {
        NAMES
            .iter()
            .find(|(shortcut, _)| *shortcut == self)
            .map(|(_, name)| *name)
    }

    /// The chord as a menu shows it: "⇧⌘D" on macOS, "Ctrl+Shift+D" elsewhere.
    pub fn hint(self) -> Option<String> {
        self.binding().map(|binding| chord_label(binding.chord))
    }

    /// The current binding as keycap labels.
    pub fn keycaps(self) -> Option<Vec<String>> {
        self.binding().map(|binding| chord_keycaps(binding.chord))
    }
}

/// A chord as menus show it: "⌥⇧⌘D" on macOS, "Ctrl+Shift+Alt+D" elsewhere.
pub fn chord_label(chord: Chord) -> String {
    let separator = if cfg!(target_os = "macos") { "" } else { "+" };
    chord_keycaps(chord).join(separator)
}

/// A chord as one label per key, modifiers first, for drawing each as a keycap. The platform
/// picks the names: glyphs on macOS, words elsewhere.
pub fn chord_keycaps(chord: Chord) -> Vec<String> {
    if let Some(n) = chord.function_number() {
        let mut caps = Vec::new();
        if chord.shift {
            caps.push(
                if cfg!(target_os = "macos") {
                    "⇧"
                } else {
                    "Shift"
                }
                .into(),
            );
        }
        caps.push(format!("F{n}"));
        return caps;
    }
    let key = match chord.key {
        '\t' => "Tab".into(),
        Chord::PAGE_UP => "Page Up".into(),
        Chord::PAGE_DOWN => "Page Down".into(),
        key => key.to_ascii_uppercase().to_string(),
    };
    let mut caps = Vec::with_capacity(4);
    if cfg!(target_os = "macos") {
        caps.extend(chord.option.then(|| "⌥".to_owned()));
        caps.extend(chord.shift.then(|| "⇧".to_owned()));
        caps.push(if chord.control { "⌃" } else { "⌘" }.to_owned());
    } else {
        caps.push("Ctrl".to_owned());
        caps.extend(chord.shift.then(|| "Shift".to_owned()));
        caps.extend(chord.option.then(|| "Alt".to_owned()));
    }
    caps.push(key);
    caps
}

/// The overrides in `[keybindings]` the keymap could not use.
pub fn conflicts(overrides: &KeyBindings) -> Vec<Conflict> {
    resolve(overrides).1
}

/// What a reserved chord does, if `chord` is one.
pub fn reserved_by(chord: Chord) -> Option<&'static str> {
    RESERVED
        .iter()
        .find(|(reserved, _)| *reserved == chord)
        .map(|(_, owner)| *owner)
}

pub fn browser_chords() -> Vec<Chord> {
    with_keymap(|keymap| {
        keymap
            .iter()
            .map(|binding| binding.chord)
            .chain(RESERVED.iter().map(|(chord, _)| *chord))
            .collect()
    })
}

/// The action `chord` runs now, if any.
pub fn owner(chord: Chord) -> Option<Shortcut> {
    with_keymap(|keymap| binding_owner(keymap, chord))
}

fn binding_owner(keymap: &[Binding], chord: Chord) -> Option<Shortcut> {
    keymap
        .iter()
        .find(|binding| binding.chord == chord)
        .map(|binding| binding.shortcut)
}

/// The action's title in Settings.
pub fn title(shortcut: Shortcut) -> String {
    settings_list()
        .iter()
        .find(|(_, listed, _)| *listed == shortcut)
        .map_or_else(String::new, |(_, _, title)| title.clone())
}

/// Every rebindable action in Settings order, as (group title, action, action title).
pub fn settings_list() -> &'static [(&'static str, Shortcut, String)] {
    // Only the names and order are fixed. Bindings are resolved at the point of use.
    static LIST: LazyLock<Vec<(&str, Shortcut, String)>> = LazyLock::new(|| {
        let mut listed: Vec<_> = GROUPS
            .iter()
            .flat_map(|(group, actions)| {
                actions
                    .iter()
                    .map(move |(shortcut, title)| (*group, *shortcut, (*title).to_owned()))
            })
            .collect();
        for &(shortcut, name) in NAMES {
            if !listed.iter().any(|(_, listed, _)| *listed == shortcut) {
                let mut title = name.replace('_', " ");
                title[..1].make_ascii_uppercase();
                listed.push(("Other", shortcut, title));
            }
        }
        listed
    });
    &LIST
}

/// Resolve a chord against the current keymap.
pub fn shortcut(pressed: Chord) -> Option<Shortcut> {
    with_keymap(|keymap| shortcut_in(keymap, pressed))
}

fn shortcut_in(keymap: &[Binding], pressed: Chord) -> Option<Shortcut> {
    binding_owner(keymap, pressed)
}

/// The unshifted key a typed character came from, so `{` and `+` match `[` and `=`, and Option-B
/// (typed as `∫` on a US Mac layout) matches `b`, as Option-[ and Option-] (`“` and `‘`, with
/// Shift `”` and `’`) match `[` and `]`.
pub fn typed_chord(typed: char, shift: bool, option: bool) -> Chord {
    let key = match lowercase(typed) {
        '{' => '[',
        '}' => ']',
        '+' => '=',
        '?' => '/',
        '<' if shift => ',',
        '>' if shift => '.',
        '∫' | 'ı' if option => 'b',
        '|' => '\\',
        '“' | '”' => '[',
        '‘' | '’' => ']',
        key => key,
    };
    Chord::new(key, shift, option)
}

#[cfg(test)]
mod tests {

    use super::*;

    #[test]
    fn keycaps_list_modifiers_first_then_the_key() {
        let chord = Chord {
            control: false,
            key: 't',
            shift: true,
            option: true,
        };
        let expected: &[&str] = if cfg!(target_os = "macos") {
            &["⌥", "⇧", "⌘", "T"]
        } else {
            &["Ctrl", "Shift", "Alt", "T"]
        };
        assert_eq!(chord_keycaps(chord), expected);
        let plain = Chord {
            control: false,
            key: 'w',
            shift: false,
            option: false,
        };
        assert_eq!(chord_keycaps(plain).len(), 2);
    }

    fn press(key: char, shift: bool) -> Option<Shortcut> {
        shortcut(typed_chord(key, shift, false))
    }

    fn press_alt(key: char, shift: bool) -> Option<Shortcut> {
        shortcut(typed_chord(key, shift, true))
    }

    #[test]
    fn knows_the_browser_shortcuts() {
        assert_eq!(press('n', false), Some(Shortcut::NewWindow));
        assert_eq!(press('n', true), Some(Shortcut::NewPrivateWindow));
        assert_eq!(press('t', false), Some(Shortcut::NewTab));
        assert_eq!(press('t', true), Some(Shortcut::ReopenClosedTab));
        assert_eq!(press('T', true), Some(Shortcut::ReopenClosedTab));
        assert_eq!(press('w', false), Some(Shortcut::Close));
        assert_eq!(press('W', true), Some(Shortcut::ClosePinnedTab));
        assert_eq!(press('H', true), Some(Shortcut::BackToPinnedPage));
        assert_eq!(press('P', true), Some(Shortcut::TogglePin));
        assert_eq!(press('l', false), Some(Shortcut::FocusOmnibox));
        assert_eq!(press('c', true), Some(Shortcut::CopyAddress));
        assert_eq!(press('r', false), Some(Shortcut::Reload));
        assert_eq!(press('R', true), Some(Shortcut::ReloadBypassingCache));
        assert_eq!(press('=', false), Some(Shortcut::ZoomIn));
        assert_eq!(press('-', false), Some(Shortcut::ZoomOut));
        assert_eq!(press('0', false), Some(Shortcut::ResetZoom));
        assert_eq!(press('f', false), Some(Shortcut::Find));
        assert_eq!(press('g', false), Some(Shortcut::FindNext));
        assert_eq!(press('G', true), Some(Shortcut::FindPrevious));
        assert_eq!(press('s', false), Some(Shortcut::ToggleSidebar));
        assert_eq!(press(',', false), Some(Shortcut::OpenSettings));
        assert_eq!(press('{', true), Some(Shortcut::PreviousTab));
        assert_eq!(press(']', true), Some(Shortcut::NextTab));
        assert_eq!(press('1', false), Some(Shortcut::SelectTab(0)));
        assert_eq!(press('8', false), Some(Shortcut::SelectTab(7)));
        assert_eq!(press('9', false), Some(Shortcut::SelectLastTab));
        assert_eq!(press('d', false), Some(Shortcut::BookmarkPage));
        assert_eq!(press('D', true), Some(Shortcut::BookmarkAllTabs));
        assert_eq!(press_alt('s', false), Some(Shortcut::SleepTab));
        assert_eq!(press_alt('S', true), None);
        assert_eq!(press('O', true), Some(Shortcut::SearchBookmarks));
        assert_eq!(press('?', true), Some(Shortcut::OpenShortcutCheatsheet));
        assert_eq!(press_alt('b', false), Some(Shortcut::OpenBookmarks));
        assert_eq!(press_alt('b', true), Some(Shortcut::ToggleBookmarksBar));
        assert_eq!(press_alt('ı', true), Some(Shortcut::ToggleBookmarksBar));
    }

    #[test]
    fn every_binding_answers_to_its_own_chord() {
        // A chord shadowed by an earlier entry, or listed twice, fails here.
        for binding in DEFAULTS {
            assert_eq!(
                shortcut(binding.chord),
                Some(binding.shortcut),
                "{binding:?}"
            );
            assert!(
                binding.shortcut.name().is_some(),
                "{binding:?} has no [keybindings] name"
            );
        }
    }

    fn overrides(entries: &[(&str, &[&str])]) -> KeyBindings {
        entries
            .iter()
            .map(|(name, chords)| {
                let chords = chords
                    .iter()
                    .map(|text| Chord::parse(text).unwrap())
                    .collect();
                ((*name).to_owned(), chords)
            })
            .collect()
    }

    #[test]
    fn all_default_shortcuts_are_listed_remappable_and_clearable() {
        for binding in DEFAULTS {
            let action = binding.shortcut;
            let name = action.name().unwrap();
            assert!(
                settings_list().iter().any(|(_, entry, _)| *entry == action),
                "{name}"
            );
            assert_eq!(Chord::parse(&binding.chord.to_string()), Ok(binding.chord));
            let (changed, errors) = resolve(&overrides(&[(name, &["mod+shift+alt+j"])]));
            assert!(errors.is_empty(), "{name}: {errors:?}");
            assert_eq!(
                shortcut_in(&changed, Chord::new('j', true, true)),
                Some(action)
            );
            assert_eq!(shortcut_in(&changed, binding.chord), None, "{name}");
            let (cleared, _) = resolve(&overrides(&[(name, &[])]));
            assert!(
                !cleared.iter().any(|entry| entry.shortcut == action),
                "{name}"
            );
        }
    }

    #[test]
    fn overrides_replace_an_actions_keys_and_take_their_chords() {
        let (keymap, issues) = resolve(&overrides(&[
            ("new_tab", &["mod+y"]),
            ("toggle_sidebar", &["mod+shift+t", "mod+alt+s"]),
            ("copy_address", &[]),
        ]));
        assert!(issues.is_empty(), "{issues:?}");
        let run = |text| shortcut_in(&keymap, Chord::parse(text).unwrap());
        assert_eq!(run("mod+y"), Some(Shortcut::NewTab));
        assert_eq!(run("mod+t"), None);
        assert_eq!(run("mod+shift+t"), Some(Shortcut::ToggleSidebar));
        assert_eq!(run("mod+alt+s"), Some(Shortcut::ToggleSidebar));
        assert_eq!(run("mod+s"), None);
        assert_eq!(run("mod+shift+c"), None);
        assert_eq!(run("mod+w"), Some(Shortcut::Close));
        // The first chord an override lists is the one menus show.
        let sidebar = keymap
            .iter()
            .find(|b| b.shortcut == Shortcut::ToggleSidebar);
        assert_eq!(sidebar.unwrap().chord, Chord::parse("mod+shift+t").unwrap());
    }

    #[test]
    fn non_english_letters_match_the_chords_saved_for_them() {
        for (typed, shift, saved) in [
            ('ü', false, "mod+ü"),
            ('Ü', true, "mod+shift+ü"),
            // Caps Lock types the capital without Shift.
            ('Ü', false, "mod+ü"),
            ('ß', false, "mod+ß"),
            // A dotless i without Option is a Turkish key, not US Option-B.
            ('ı', false, "mod+ı"),
            ('Д', true, "mod+shift+д"),
            // The lowercase of this Turkish letter is two characters.
            ('İ', true, "mod+shift+İ"),
        ] {
            let pressed = typed_chord(typed, shift, false);
            assert_eq!(pressed.to_string(), saved);
            let (keymap, issues) = resolve(&overrides(&[("new_tab", &[saved])]));
            assert!(issues.is_empty(), "{issues:?}");
            assert_eq!(shortcut_in(&keymap, pressed), Some(Shortcut::NewTab));
        }
    }

    #[test]
    fn unusable_overrides_are_reported_and_skipped() {
        let (keymap, issues) = resolve(&overrides(&[
            ("open_task_manager", &["mod+k"]),
            ("reload", &["mod+k"]),
            ("find", &["mod+c"]),
            ("teleport", &["mod+j"]),
        ]));
        assert_eq!(issues.len(), 3, "{issues:?}");
        let has = |text: &str, shortcut: Option<Shortcut>| {
            issues
                .iter()
                .any(|issue| issue.message.contains(text) && issue.shortcut == shortcut)
        };
        assert!(has("reserved for Copy", Some(Shortcut::Find)));
        assert!(has("[keybindings].teleport", None));
        // `find` sorts before `open_task_manager` and `reload`, and `open_task_manager` claims
        // mod+k before `reload` does.
        assert!(has("also set for task manager", Some(Shortcut::Reload)));
        let run = |text| shortcut_in(&keymap, Chord::parse(text).unwrap());
        assert_eq!(run("mod+k"), Some(Shortcut::OpenTaskManager));
        assert_eq!(run("mod+r"), None);
        assert_eq!(run("mod+f"), None);
    }

    #[test]
    fn shifted_space_chords_accept_the_typed_punctuation() {
        assert_eq!(press_alt('<', true), Some(Shortcut::MoveTabPreviousSpace));
        assert_eq!(press_alt('>', true), Some(Shortcut::MoveTabNextSpace));
    }

    #[test]
    fn palette_actions_can_be_assigned_and_number_keys_can_be_cleared() {
        for &(_, action, _) in settings_list() {
            let name = action.name().unwrap();
            let (map, issues) = resolve(&overrides(&[(name, &["mod+1"])]));
            assert!(issues.is_empty());
            assert_eq!(
                shortcut_in(&map, Chord::new('1', false, false)),
                Some(action)
            );
            let (cleared, issues) = resolve(&overrides(&[(name, &[])]));
            assert!(issues.is_empty());
            if let Some(binding) = action.binding() {
                assert_eq!(shortcut_in(&cleared, binding.chord), None);
            }
        }
    }

    #[test]
    fn every_named_action_is_distinct() {
        for (index, (shortcut, name)) in NAMES.iter().enumerate() {
            assert!(
                NAMES[index + 1..]
                    .iter()
                    .all(|(other, other_name)| other != shortcut && other_name != name),
                "{name}"
            );
        }
    }

    #[test]
    fn element_picker_can_be_reassigned_without_taking_cut() {
        assert_eq!(press('x', true), Some(Shortcut::ZapElement));
        let (map, issues) = resolve(&overrides(&[("zap_element", &["mod+alt+x"])]));
        assert!(issues.is_empty());
        assert_eq!(shortcut_in(&map, Chord::new('x', true, false)), None);
        assert_eq!(
            shortcut_in(&map, Chord::new('x', false, true)),
            Some(Shortcut::ZapElement)
        );
    }

    #[test]
    fn menus_show_the_registry_chord() {
        let back = Shortcut::Back.binding().unwrap();
        assert_eq!(back.chord, Chord::new('[', false, false));
        assert!(Shortcut::OpenBookmarks.binding().unwrap().chord.option);
        assert_eq!(Shortcut::OpenTaskManager.binding(), None);
    }

    #[test]
    fn leaves_other_keys_alone() {
        assert_eq!(press('q', true), None);
        assert_eq!(press('[', false), Some(Shortcut::Back));
        assert_eq!(press(']', false), Some(Shortcut::Forward));
        assert_eq!(press('0', true), None);
        assert_eq!(press('q', false), None);
        assert_eq!(press('c', false), None);
        assert_eq!(press('x', false), None);
    }
}
