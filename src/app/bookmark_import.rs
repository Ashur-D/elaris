// SPDX-License-Identifier: GPL-3.0-only

//! Bringing bookmarks in from other browsers, and writing them out for them. Reading happens off
//! the UI thread; the result is merged into the shared list when it lands.

use std::cell::OnceCell;
use std::collections::HashMap;
use std::path::PathBuf;

use elaris_bookmark_import::{Error, Import, OpenTab, Source, TabKind};
use elaris_ui::{FileDialogOptions, Latest, Tx};

use super::AppState;
use crate::tab::TabSection;

/// The file types an import accepts and an export writes.
const IMPORT_TYPES: [&str; 5] = ["html", "htm", "json", "plist", ""];
const EXPORT_NAME: &str = "Elaris Bookmarks.html";

#[derive(Default)]
struct Loaded {
    name: String,
    bookmarks: Import,
    tabs: Vec<OpenTab>,
    history: usize,
    skipped: usize,
    warnings: Vec<String>,
    dia_export: bool,
    denied: bool,
}

#[derive(Default)]
pub(crate) struct BookmarkImport {
    work: Latest<Result<Loaded, Error>>,
    pub(crate) skip_tabs: bool,
    pub(crate) include_history: bool,
    /// What the read in flight is from, which the page shows while it runs.
    pub(crate) running: Option<String>,
    /// Whether the read in flight, or last finished, was a picked file rather than a browser.
    from_file: bool,
    /// How the last import or export went, kept on the page until the next one.
    pub(crate) status: Option<Status>,
    /// The browsers found on this device, looked for once.
    available: OnceCell<Vec<Source>>,
}

pub(crate) struct Status {
    /// Whether it came from a picked file, so the page shows it beside the file control.
    pub(crate) from_file: bool,
    pub(crate) message: String,
    pub(crate) failed: bool,
    /// The system is hiding the file; Full Disk Access would let Elaris read it.
    pub(crate) needs_disk_access: bool,
    pub(crate) dia_export: bool,
}

impl BookmarkImport {
    /// Whether `source` has importable data on this device.
    pub(crate) fn is_available(&self, source: Source) -> bool {
        self.available
            .get_or_init(|| {
                Source::ALL
                    .into_iter()
                    .filter(|s| s.is_available())
                    .collect()
            })
            .contains(&source)
    }

    fn finish(&mut self, message: String, failed: bool) {
        self.running = None;
        self.status = Some(Status {
            from_file: self.from_file,
            message,
            failed,
            needs_disk_access: false,
            dia_export: false,
        });
    }

    fn fail(&mut self, error: &Error) {
        self.finish(error.to_string(), true);
        if let Some(status) = &mut self.status {
            status.needs_disk_access = matches!(error, Error::Denied(_));
        }
    }
}

impl AppState {
    /// Imports `source`'s bookmarks in one step.
    pub(crate) fn import_bookmarks_from(&mut self, source: Source) {
        if self.bookmark_import.running.is_none() {
            let history = std::mem::take(&mut self.bookmark_import.include_history);
            self.import_browser_data(source, history);
        }
    }

    pub(super) fn import_browser_data(&mut self, source: Source, include_history: bool) {
        if self.bookmark_import.running.is_some() {
            return;
        }
        self.bookmark_import.status = None;
        self.bookmark_import.from_file = false;
        self.bookmark_import.running = Some(source.label().to_owned());
        let storage = self.storage.clone();
        let include_tabs = !self.bookmark_import.skip_tabs;
        self.bookmark_import.work.request((), move |()| {
            let mut data = Loaded {
                name: source.label().to_owned(),
                ..Default::default()
            };
            let bookmark_error = match source.load() {
                Ok(import) => {
                    data.bookmarks = import;
                    None
                }
                Err(error) => Some(error),
            };
            if include_tabs {
                match source.load_tabs() {
                    Ok(tabs) if !tabs.is_empty() => data.tabs = tabs,
                    Ok(_) => data.warnings.push("No saved web tabs found.".into()),
                    Err(_) if source == Source::Dia => {
                        data.dia_export = true;
                        data.warnings
                            .push("Export tabs as Markdown in Dia, then choose the file.".into());
                    }
                    Err(Error::NotFound(_)) => data.warnings.push("No saved tabs found.".into()),
                    Err(_) => data.warnings.push("Couldn’t read saved tabs.".into()),
                }
            }
            if include_history {
                let result = storage.as_ref().and_then(|storage| {
                    let visits = source.load_history().ok()?;
                    let count = visits.len();
                    let rows = visits
                        .into_iter()
                        .map(|v| (v.url, v.title, v.last_visited, v.visit_count))
                        .collect();
                    let added = storage.history().import(rows).ok()?;
                    Some((added, count.saturating_sub(added)))
                });
                if let Some((added, skipped)) = result {
                    data.history = added;
                    data.skipped = skipped;
                } else {
                    data.warnings.push("Couldn’t import history.".into());
                }
            }
            if let Some(error) = bookmark_error {
                data.denied = matches!(error, Error::Denied(_));
                if data.tabs.is_empty()
                    && data.history + data.skipped == 0
                    && !data.dia_export
                    && (data.denied || data.warnings.is_empty())
                {
                    return Err(error);
                }
                if !matches!(error, Error::Empty | Error::NotFound(_)) {
                    data.warnings.push("Couldn’t read bookmarks.".into());
                }
            }
            Ok(data)
        });
    }

    pub(crate) fn import_dia_tabs(&mut self, tx: &mut Tx) {
        if self.bookmark_import.running.is_some() {
            return;
        }
        let options = FileDialogOptions {
            title: "Choose Dia’s Markdown tab export".to_owned(),
            ..Default::default()
        }
        .filter("Dia tabs", &["md", "markdown", "json"]);
        tx.open_file(
            options,
            self.profile_dialog(|state, result, _| match result {
                Ok(Some(path)) if state.bookmark_import.running.is_none() => {
                    if let Some(setup) = state.setup.as_mut() {
                        setup.transfer = None;
                    }
                    state.bookmark_import.running = Some("Dia".into());
                    state.bookmark_import.status = None;
                    state.bookmark_import.from_file = true;
                    state.bookmark_import.work.request(path, |path| {
                        Ok(Loaded {
                            name: "Dia".into(),
                            tabs: elaris_bookmark_import::read_dia_export(&path)?,
                            ..Default::default()
                        })
                    });
                }
                Err(error) => state.bookmark_import.finish(error.to_string(), true),
                _ => {}
            }),
        );
    }

    /// Asks for a bookmarks file, then imports it.
    pub(crate) fn import_bookmarks_from_file(&mut self, tx: &mut Tx, arc_tabs: bool) {
        if self.bookmark_import.running.is_some() {
            return;
        }
        let options = FileDialogOptions {
            title: if arc_tabs {
                "Choose Arc’s StorableSidebar.json"
            } else {
                "Import Bookmarks"
            }
            .to_owned(),
            ..Default::default()
        }
        .filter(
            "Bookmarks",
            if arc_tabs {
                &["json"][..]
            } else {
                &IMPORT_TYPES
            },
        );
        tx.open_file(
            options,
            self.profile_dialog(move |state: &mut AppState, result, _| match result {
                Ok(Some(path)) => state.import_bookmark_file(path, arc_tabs),
                Ok(None) => {}
                Err(error) => {
                    state.bookmark_import.from_file = true;
                    state.bookmark_import.finish(error.to_string(), true);
                }
            }),
        );
    }

    fn import_bookmark_file(&mut self, path: PathBuf, arc_tabs: bool) {
        let name = path.file_name().map_or_else(
            || "file".to_owned(),
            |name| name.to_string_lossy().into_owned(),
        );
        if self.bookmark_import.running.is_some() {
            return;
        }
        self.bookmark_import.status = None;
        self.bookmark_import.from_file = true;
        self.bookmark_import.running = Some(name.clone());
        self.bookmark_import.work.request((), move |()| {
            if arc_tabs {
                let tabs = elaris_bookmark_import::recover_arc_tabs(&path)?;
                return Ok(Loaded {
                    name: "Arc Unpinned Tabs".to_owned(),
                    bookmarks: tabs,
                    ..Default::default()
                });
            }
            let (label, import) = elaris_bookmark_import::read_file_labeled(&path)?;
            Ok(Loaded {
                name: label.map_or(name, str::to_owned),
                bookmarks: import,
                ..Default::default()
            })
        });
    }

    /// Asks where to save the bookmarks, then writes them in the format other browsers import.
    pub(crate) fn export_bookmarks(&mut self, tx: &mut Tx) {
        let options = FileDialogOptions {
            title: "Export Bookmarks".to_owned(),
            file_name: Some(EXPORT_NAME.to_owned()),
            ..Default::default()
        }
        .filter("Bookmarks HTML", &["html"]);
        tx.save_file(
            options,
            self.profile_dialog(|state: &mut AppState, result, tx| match result {
                Ok(Some(path)) => {
                    let html = elaris_bookmark_import::export_html(&state.bookmarks());
                    match crate::storage::write_private_atomic(&path, html.as_bytes(), "bookmarks")
                    {
                        Ok(()) => {
                            state.bookmark_import.status = None;
                            state.toasts.show(tx, "Bookmarks exported");
                        }
                        Err(error) => {
                            state.bookmark_import.from_file = true;
                            state
                                .bookmark_import
                                .finish(format!("Couldn't save the file: {error}"), true);
                        }
                    }
                }
                Ok(None) => {}
                Err(error) => state.bookmark_import.finish(error.to_string(), true),
            }),
        );
    }

    /// Merges a finished read into the bookmarks. Returns whether anything changed on screen.
    pub(super) fn poll_bookmark_import(&mut self, tx: &mut Tx) -> bool {
        let Some(loaded) = self.bookmark_import.work.take() else {
            return false;
        };
        let mut data = match loaded {
            Ok(loaded) => loaded,
            Err(error) => {
                self.bookmark_import.fail(&error);
                // The attempt has just listed Elaris under Full Disk Access, so take them there.
                if matches!(error, Error::Denied(_)) {
                    self.open_disk_access_settings();
                }
                return true;
            }
        };
        let name = &data.name;
        let now = super::bookmarks::now();
        let mut bookmarks = 0;
        if data.bookmarks.link_count() > 0 {
            if let Some(summary) = self.change_bookmarks(|bookmarks| {
                elaris_bookmark_import::merge(bookmarks, data.bookmarks, name, now)
            }) {
                bookmarks = summary.added;
                data.skipped += summary.skipped;
            } else {
                let reason = self.bookmarks.error.take().unwrap_or_default();
                data.warnings
                    .push(format!("Couldn't import bookmarks. {reason}"));
            }
        }
        let (tabs, skipped) = self.restore_imported_tabs(data.tabs);
        data.skipped += skipped;
        let added = bookmarks + tabs + data.history;
        let failed = added + data.skipped == 0;
        let mut message = if added == 0 {
            format!("Nothing new from {name}")
        } else if tabs == 0 {
            imported_message(bookmarks, data.history, name)
        } else {
            let mut parts = vec![format!("{tabs} tab{}", if tabs == 1 { "" } else { "s" })];
            if bookmarks + data.history > 0 {
                parts.push(imported_counts(bookmarks, data.history));
            }
            format!("Imported {} from {name}", parts.join(" and "))
        };
        if data.skipped > 0 {
            message.push_str(&format!(" · {} already in Elaris", data.skipped));
        }
        if !data.warnings.is_empty() {
            message.push_str(&format!(". {}", data.warnings.join(" ")));
        }
        self.bookmark_import.finish(message.clone(), failed);
        if let Some(status) = &mut self.bookmark_import.status {
            status.dia_export = data.dia_export;
            status.needs_disk_access = data.denied;
        }
        if self.setup.is_none() {
            self.toasts.show(tx, message);
        }
        true
    }

    fn restore_imported_tabs(&mut self, tabs: Vec<OpenTab>) -> (usize, usize) {
        if tabs.is_empty() {
            return (0, 0);
        }
        let mut existing = HashMap::new();
        for tab in self.browser.space_tabs() {
            *existing.entry(tab.url.clone()).or_insert(0usize) += 1;
        }
        let blank = self.browser.active_tab().is_none();
        let mut groups = Vec::new();
        let mut added = 0;
        let mut skipped = 0;
        for tab in tabs {
            if let Some(count) = existing.get_mut(&tab.url)
                && *count > 0
            {
                *count -= 1;
                skipped += 1;
                continue;
            }
            let section = match tab.kind {
                TabKind::Favourite => TabSection::Favourite,
                TabKind::Pinned => TabSection::Pinned,
                TabKind::Regular => TabSection::Regular,
            };
            let Ok(id) = self
                .browser
                .restore_tab_in_section(&tab.url, &tab.title, true, section)
            else {
                continue;
            };
            added += 1;
            if section != TabSection::Favourite && !tab.group.is_empty() {
                groups.push((section, tab.group, id));
            }
        }
        for group in groups.chunk_by(|a, b| a.0 == b.0 && a.1 == b.1) {
            let ids = group.iter().map(|entry| entry.2).collect::<Vec<_>>();
            self.browser.create_folder(&ids, &group[0].1);
        }
        if blank && added > 0 {
            self.browser.show_no_tab();
        }
        (added, skipped)
    }

    /// Opens the system's Full Disk Access list, where Elaris can be switched on. macOS offers no
    /// prompt for it, and the setting applies once Elaris is reopened.
    pub(crate) fn open_disk_access_settings(&mut self) {
        #[cfg(target_os = "macos")]
        let _ = std::process::Command::new("open")
            .arg("x-apple.systempreferences:com.apple.preference.security?Privacy_AllFiles")
            .spawn();
    }
}

/// "Imported 12 bookmarks and 3,400 history items from Chrome".
fn imported_message(bookmarks: usize, history: usize, from: &str) -> String {
    format!(
        "Imported {} from {from}",
        imported_counts(bookmarks, history)
    )
}

fn imported_counts(bookmarks: usize, history: usize) -> String {
    let count = |n: usize, one: &str, many: &str| {
        let digits = n.to_string();
        let mut grouped = String::new();
        for (i, c) in digits.chars().enumerate() {
            if i > 0 && (digits.len() - i).is_multiple_of(3) {
                grouped.push(',');
            }
            grouped.push(c);
        }
        format!("{grouped} {}", if n == 1 { one } else { many })
    };
    match (bookmarks, history) {
        (_, 0) => count(bookmarks, "bookmark", "bookmarks"),
        (0, _) => count(history, "history item", "history items"),
        _ => format!(
            "{} and {}",
            count(bookmarks, "bookmark", "bookmarks"),
            count(history, "history item", "history items")
        ),
    }
}

#[cfg(test)]
mod message_tests {
    use super::*;

    #[test]
    fn dia_export_merges_deferred_tabs_and_groups_without_replacing_the_active_page() {
        let root = tempfile::tempdir().unwrap();
        let path = root.path().join("tabs.md");
        std::fs::write(&path, "# Pinned Tabs\n- [Pin](https://p.test)\n# Open Tabs\n## Research\n- [First](https://one.test)\n- [Second](https://two.test)").unwrap();
        let mut state = AppState::new_in(
            &crate::profiles::ProfileShared::detached(),
            Some("https://current.test/"),
        );
        let active = state.browser.active_tab().unwrap().id();
        let tabs = elaris_bookmark_import::read_dia_export(&path).unwrap();
        assert_eq!(state.restore_imported_tabs(tabs.clone()), (3, 0));
        assert_eq!(state.restore_imported_tabs(tabs), (0, 3));
        assert_eq!(state.browser.active_tab().unwrap().id(), active);
        let pinned = &state.browser.tabs()[0];
        assert_eq!(pinned.section(), TabSection::Pinned);
        assert_eq!(pinned.pinned_page().unwrap().url, "https://p.test/");
        assert!(
            state
                .browser
                .tabs()
                .iter()
                .filter(|tab| tab.id() != active)
                .all(|tab| tab.engine.deferred_load)
        );
        let saved = state.session_snapshot();
        let mut reopened = AppState::new_in(&crate::profiles::ProfileShared::detached(), None);
        reopened.restore_session(&saved);
        assert_eq!(reopened.browser.tabs().len(), 4);
        assert_eq!(reopened.browser.folders()[0].name, "Research");
        assert_eq!(reopened.browser.tabs()[3].title, "Second");
        assert_eq!(
            reopened.browser.active_tab().unwrap().url,
            "https://current.test/"
        );
    }

    #[test]
    fn a_tab_only_import_on_first_run_keeps_the_page_blank_until_selection() {
        let mut state = AppState::new_in(&crate::profiles::ProfileShared::detached(), None);
        let tab = OpenTab {
            url: "https://site.test/".into(),
            title: "Page".into(),
            kind: TabKind::Regular,
            group: String::new(),
        };
        let tabs = vec![tab.clone(), tab];
        assert_eq!(state.restore_imported_tabs(tabs.clone()), (2, 0));
        assert_eq!(state.restore_imported_tabs(tabs), (0, 2));
        assert!(state.browser.active_tab().is_none());
        assert!(
            state
                .browser
                .tabs()
                .iter()
                .all(|tab| tab.engine.deferred_load)
        );
        assert!(state.session_snapshot().blank);
    }

    #[test]
    fn import_message_names_what_came_over() {
        assert_eq!(
            super::imported_message(1, 0, "Arc"),
            "Imported 1 bookmark from Arc"
        );
        assert_eq!(
            super::imported_message(0, 24845, "Helium"),
            "Imported 24,845 history items from Helium"
        );
        assert_eq!(
            super::imported_message(3, 1, "Zen"),
            "Imported 3 bookmarks and 1 history item from Zen"
        );
    }
}
