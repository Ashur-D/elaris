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
use std::collections::HashMap;

use super::AppState;
use crate::browser::folders::IncomingTab;
use crate::tab::TabSection;
use load::Loaded;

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
            self.import_browser_data(source, history);
        }
    }

    pub(super) fn import_browser_data(&mut self, source: Source, include_history: bool) {
        let storage = self.storage.clone();
        let tabs = !self.bookmark_import.skip_tabs;
        self.bookmark_import.start(source.label(), false, move || {
            Loaded::browser(source, tabs, include_history, storage.as_deref())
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
        let mut existing = HashMap::new();
        for tab in self.browser.space_tabs() {
            *existing.entry(tab.url.clone()).or_insert(0usize) += 1;
        }
        let mut pages = Vec::with_capacity(tabs.len());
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
            pages.push(IncomingTab {
                url: tab.url,
                title: tab.title,
                section,
                group: tab.group,
            });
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
