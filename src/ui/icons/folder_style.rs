// SPDX-License-Identifier: GPL-3.0-only

//! Icons a user can give a tab folder, drawn for Elaris on the 24-unit grid.

use super::icon;
use elaris_ui::Icon;
use elaris_session::folder_style::FolderIcon;

/// The artwork for a folder's chosen icon.
pub(crate) fn folder_icon(choice: FolderIcon) -> &'static Icon {
    match choice {
        FolderIcon::Work => &WORK,
        FolderIcon::Code => &CODE,
        FolderIcon::Book => &BOOK,
        FolderIcon::Globe => &GLOBE,
        FolderIcon::Star => &STAR,
        FolderIcon::Heart => &HEART,
        FolderIcon::Music => &MUSIC,
        FolderIcon::Shopping => &SHOPPING,
        FolderIcon::Game => &GAME,
        FolderIcon::School => &SCHOOL,
        FolderIcon::Home => &HOME,
    }
}

static WORK: Icon = icon(
    "folder-work",
    r#"<g transform="scale(0.6666667)" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><rect x="3" y="7.5" width="18" height="12.5" rx="2.5"/><path d="M8.5 7.5V5.5A1.5 1.5 0 0 1 10 4H14A1.5 1.5 0 0 1 15.5 5.5V7.5"/><path d="M3 12.5H21"/><path d="M12 11.5V13.5"/></g>"#,
);

static CODE: Icon = icon(
    "folder-code",
    r#"<g transform="scale(0.6666667)" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M8 7.5L3.5 12L8 16.5"/><path d="M16 7.5L20.5 12L16 16.5"/><path d="M13.5 5.5L10.5 18.5"/></g>"#,
);

static BOOK: Icon = icon(
    "folder-book",
    r#"<g transform="scale(0.6666667)" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M12 6.5C10.3 5.2 8 4.5 4 4.5V18C8 18 10.3 18.7 12 20C13.7 18.7 16 18 20 18V4.5C16 4.5 13.7 5.2 12 6.5Z"/><path d="M12 6.5V20"/></g>"#,
);

static GLOBE: Icon = icon(
    "folder-globe",
    r#"<g transform="scale(0.6666667)" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><circle cx="12" cy="12" r="8.5"/><path d="M3.5 12H20.5"/><path d="M12 3.5C14.4 6 15.5 9 15.5 12C15.5 15 14.4 18 12 20.5C9.6 18 8.5 15 8.5 12C8.5 9 9.6 6 12 3.5Z"/></g>"#,
);

static STAR: Icon = icon(
    "folder-star",
    r#"<g transform="scale(0.6666667)" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M12 3.8L14.4 8.9L19.8 9.6L15.8 13.3L16.9 18.7L12 16L7.1 18.7L8.2 13.3L4.2 9.6L9.6 8.9Z"/></g>"#,
);

static HEART: Icon = icon(
    "folder-heart",
    r#"<g transform="scale(0.6666667)" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M12 19.5C7 16 3.5 12.8 3.5 9A4.3 4.3 0 0 1 12 7.2A4.3 4.3 0 0 1 20.5 9C20.5 12.8 17 16 12 19.5Z"/></g>"#,
);

static MUSIC: Icon = icon(
    "folder-music",
    r#"<g transform="scale(0.6666667)" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M9 17.5V5.5L19 3.5V15.5"/><circle cx="6.5" cy="17.5" r="2.5"/><circle cx="16.5" cy="15.5" r="2.5"/><path d="M9 9.5L19 7.5"/></g>"#,
);

static SHOPPING: Icon = icon(
    "folder-shopping",
    r#"<g transform="scale(0.6666667)" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M5 8H19L18 19A1.5 1.5 0 0 1 16.5 20.5H7.5A1.5 1.5 0 0 1 6 19Z"/><path d="M9 10.5V7A3 3 0 0 1 15 7V10.5"/></g>"#,
);

static GAME: Icon = icon(
    "folder-game",
    r#"<g transform="scale(0.6666667)" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M7.5 7H16.5A4.5 4.5 0 0 1 21 11.5V14.5A2.5 2.5 0 0 1 16.8 16.3L15 14.5H9L7.2 16.3A2.5 2.5 0 0 1 3 14.5V11.5A4.5 4.5 0 0 1 7.5 7Z"/><path d="M7.5 9.5V12.5"/><path d="M6 11H9"/><path d="M15 10.5H15.01"/><path d="M17 12.5H17.01"/></g>"#,
);

static SCHOOL: Icon = icon(
    "folder-school",
    r#"<g transform="scale(0.6666667)" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M2.5 9.5L12 5L21.5 9.5L12 14Z"/><path d="M6.5 11.5V16C8 17.5 10 18.5 12 18.5C14 18.5 16 17.5 17.5 16V11.5"/><path d="M21.5 9.5V14.5"/></g>"#,
);

static HOME: Icon = icon(
    "folder-home",
    r#"<g transform="scale(0.6666667)" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M4 10.5L12 4L20 10.5"/><path d="M6 9V18.5A1.5 1.5 0 0 0 7.5 20H16.5A1.5 1.5 0 0 0 18 18.5V9"/><path d="M10 20V14.5H14V20"/></g>"#,
);
