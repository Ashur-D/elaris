// SPDX-License-Identifier: GPL-3.0-only

//! Made-up import results for tests and the setup and Settings captures.

use super::*;

impl BookmarkImport {
    pub(crate) fn show_result(&mut self, key: &str) -> Source {
        let mut report = Report::default();
        let source = match key.rsplit('-').next().unwrap() {
            "repeat" => {
                report.profiles = 1;
                report.spaces = 2;
                report.bookmarks.skipped = 128;
                report.tabs.skipped = 34;
                report.history.skipped = 12408;
                Source::Chrome
            }
            "partial" => {
                report.profiles = 1;
                report.bookmarks.added = 42;
                report.denied = true;
                report.tabs.incomplete = true;
                report.history.incomplete = true;
                report
                    .warnings
                    .push("Access to saved tabs was denied.".into());
                report.warnings.push("Couldn’t import history.".into());
                Source::Safari
            }
            "ardia" => {
                report.profiles = 1;
                report.spaces = 1;
                report.bookmarks.added = 9;
                report.tabs.added = 12;
                Source::Ardia
            }
            "denied" => {
                self.fail(Error::Denied("Safari").to_string(), true);
                return Source::Safari;
            }
            _ => {
                report.profiles = 2;
                report.spaces = 3;
                report.bookmarks.added = 128;
                report.tabs.added = 34;
                report.tabs.skipped = 2;
                report.history.added = 12408;
                Source::Chrome
            }
        };
        let options = ImportOptions::ALL.for_source(source);
        report.source = Some((source, options));
        self.status = Some(report.status(source.label(), false));
        source
    }
}

impl AppState {
    /// Starts an import begun in setup that fails with `error`.
    pub(crate) fn fail_setup_import(&mut self, error: Error) {
        let destination = self.import_destination();
        self.bookmark_import
            .start("Chrome", false, destination, move || Err(error));
        self.bookmark_import.from_setup = true;
    }
}
