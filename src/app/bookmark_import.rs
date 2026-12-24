// SPDX-License-Identifier: GPL-3.0-only

mod files;
mod load;
mod report;

#[cfg(test)]
mod message_tests;
#[cfg(test)]
use report::imported_message;

use elaris_bookmark_import::{Error, OpenTab, Source, TabKind};
use elaris_ui::{Latest, Tx};
use std::cell::OnceCell;
use std::collections::{HashMap, HashSet};

use super::AppState;
use crate::browser::folders::IncomingTab;
use crate::tab::TabSection;
use load::Loaded;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct ImportOptions {
    pub bookmarks: bool,
    pub tabs: bool,
    pub history: bool,
}

impl ImportOptions {
    pub const ALL: Self = Self {
        bookmarks: true,
        tabs: true,
        history: true,
    };

    pub fn for_source(self, source: Source) -> Self {
        Self {
            history: self.history && source != Source::Ardia,
            ..self
        }
    }

    pub fn any(self) -> bool {
        self.bookmarks || self.tabs || self.history
    }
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
    pub(crate) partial: bool,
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

    fn start(
        &mut self,
        name: &str,
        from_file: bool,
        read: impl FnOnce() -> Result<Loaded, Error> + Send + 'static,
    ) {
        if self.running.is_some() {
            return;
        }
        self.running = Some(name.to_owned());
        self.from_file = from_file;
        self.status = None;
        self.work.request((), move |()| read());
    }

    fn fail(&mut self, message: String, denied: bool) {
        self.running = None;
        self.status = Some(Status {
            from_file: self.from_file,
            message,
            failed: true,
            needs_disk_access: denied,
            dia_export: false,
            partial: false,
        });
    }
}

impl AppState {
    pub(crate) fn import_bookmarks_from(&mut self, source: Source) {
        if self.bookmark_import.running.is_none() {
            let history = std::mem::take(&mut self.bookmark_import.include_history);
            self.import_browser_data(
                source,
                ImportOptions {
                    bookmarks: true,
                    tabs: !self.bookmark_import.skip_tabs,
                    history,
                },
            );
        }
    }

    pub(super) fn import_browser_data(&mut self, source: Source, options: ImportOptions) {
        let storage = self.storage.clone();
        self.bookmark_import.start(source.label(), false, move || {
            Loaded::browser(source, options, storage.as_deref())
        });
    }

    pub(super) fn poll_bookmark_import(&mut self, tx: &mut Tx) -> bool {
        let Some(result) = self.bookmark_import.work.take() else {
            return false;
        };
        match result {
            Err(error) => {
                let denied = matches!(error, Error::Denied(_));
                self.bookmark_import.fail(error.to_string(), denied);
                if denied {
                    self.open_disk_access_settings();
                }
            }
            #[cfg(target_os = "macos")]
            Ok(mut data) if data.try_dia && Source::Dia.app().is_some() => {
                use crate::platform::macos::dia;
                if dia::confirm() {
                    self.bookmark_import.work.request(data, |mut data| {
                        data.dia_response(dia::open_tabs());
                        Ok(data)
                    });
                } else {
                    data.report.dia_export = true;
                    self.apply_import(data, tx);
                }
            }
            Ok(mut data) => {
                if data.try_dia {
                    data.dia_response(None);
                }
                self.apply_import(data, tx);
            }
        }
        true
    }

    fn apply_import(&mut self, data: Loaded, tx: &mut Tx) {
        let mut report = data.report;
        if data.bookmarks.link_count() > 0 {
            let now = super::bookmarks::now();
            if let Some(summary) = self.change_bookmarks(|bookmarks| {
                elaris_bookmark_import::merge(bookmarks, data.bookmarks, &data.name, now)
            }) {
                report.bookmarks = summary.added;
                report.skipped += summary.skipped;
            } else {
                let reason = self.bookmarks.error.take().unwrap_or_default();
                report
                    .warnings
                    .push(format!("Couldn't import bookmarks. {reason}"));
            }
        }
        let (tabs, skipped) = self.restore_imported_tabs(data.tabs);
        report.tabs = tabs;
        report.skipped += skipped;
        let status = report.status(&data.name, self.bookmark_import.from_file);
        if self.setup.is_none() {
            self.toasts.show(tx, status.message.clone());
        }
        self.bookmark_import.running = None;
        self.bookmark_import.status = Some(status);
    }

    fn restore_imported_tabs(&mut self, tabs: Vec<OpenTab>) -> (usize, usize) {
        if tabs.is_empty() {
            return (0, 0);
        }
        // Counted by address, apart for tabs that are pinned: an ordinary tab on the same page
        // doesn't stand in for a pin. A pin counts as where it was pinned, not where it is now.
        let mut existing: HashMap<(bool, String), usize> = HashMap::new();
        for tab in self.browser.space_tabs() {
            let home = tab.pinned_page().map_or(&tab.url, |page| &page.url);
            let key = (tab.section() != TabSection::Regular, home.clone());
            *existing.entry(key).or_default() += 1;
        }
        let pins: HashSet<String> = existing
            .keys()
            .filter(|(pinned, _)| *pinned)
            .map(|(_, home)| home.clone())
            .collect();
        let mut take = |pinned: bool, url: &str| match existing.get_mut(&(pinned, url.to_owned())) {
            Some(count) if *count > 0 => {
                *count -= 1;
                true
            }
            _ => false,
        };
        let mut pages = Vec::with_capacity(tabs.len());
        let mut skipped = 0;
        for page in tabs {
            let section = match page.kind {
                TabKind::Favourite => TabSection::Favourite,
                TabKind::Pinned => TabSection::Pinned,
                TabKind::Regular => TabSection::Regular,
            };
            let home = page.pinned_url.as_ref().unwrap_or(&page.url);
            let pinned = section != TabSection::Regular;
            // An ordinary tab isn't needed where its page is pinned, and leaves that pin to match
            // the pin it came from.
            if take(pinned, home) || !pinned && pins.contains(home) {
                skipped += 1;
                continue;
            }
            pages.push(IncomingTab { section, page });
        }
        let added = pages.len();
        self.browser.append_deferred_tabs(pages);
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
