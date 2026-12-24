// SPDX-License-Identifier: GPL-3.0-only

//! Privacy & security: content blocking, browsing data, what is cleared on quit, and the privacy notice.

use elaris_core::settings::BrowsingDataKind;
use elaris_ui::El;
use elaris_ui_kit::{Button, ButtonVariant};

use crate::app::{self, AppState};
use crate::ui::components::widgets;
use crate::ui::internal::PageContext;
use crate::ui::internal::clear_data;

use super::blocking;
use super::entry::Entry;
use super::row::{described, setting};
use super::{captioned_section, section};

const NOTICE: Entry = Entry::new(
    "privacy-notice",
    "How Elaris handles your data",
    "What stays on this device, what is sent to websites and providers, and how private windows work.",
)
.keywords(&["private browsing", "private windows", "incognito", "policy", "telemetry"]);
const CLEAR_DATA: Entry = Entry::new(
    "clear-browsing-data",
    "Clear browsing data",
    "Remove history, cookies and site data, cached files and download history.",
)
.keywords(&["delete", "cookies", "cache", "history", "wipe"]);
const CLEAR_ON_QUIT: Entry = Entry::new(
    "clear-on-quit",
    "Clear on quit",
    "Choose what to remove each time you quit. Force quitting may skip this.",
)
.keywords(&[
    "cookies",
    "site data",
    "history",
    "cache",
    "download history",
    "exit",
]);

pub(super) const ENTRIES: &[&Entry] = &[
    &blocking::BLOCKING,
    &blocking::MODE,
    &blocking::SUBSCRIPTION,
    &blocking::FILTER_FILE,
    &blocking::CUSTOM_RULES,
    &CLEAR_DATA,
    &CLEAR_ON_QUIT,
    &NOTICE,
];

pub(super) fn sections(cx: &mut PageContext) -> Vec<El> {
    let mut sections = vec![blocking::content_blocking(cx)];
    sections.extend(blocking::filter_lists(cx));
    sections.extend(blocking::custom_filters(cx));
    sections.extend([browsing_data(cx), clear_on_quit(cx)]);
    sections.push(notice(cx));
    sections
}

fn notice(cx: &mut PageContext) -> El {
    let control = Button::new("Read")
        .variant(ButtonVariant::Neutral)
        .on_press_tx(app::open_privacy_notice)
        .build(&cx.kit)
        .key("settings-privacy-notice");
    section("Privacy notice", cx.theme, [setting(cx, &NOTICE, control)])
}

fn browsing_data(cx: &mut PageContext) -> El {
    if let Some(dialog) = cx.state.clear_data {
        clear_data::dialog(dialog, cx);
    }
    let open = Button::new("Clear…")
        .variant(ButtonVariant::Danger)
        .on_press(AppState::open_clear_data)
        .build(&cx.kit)
        .key("settings-clear-data");
    let description = match (
        &cx.state.clear_data_status,
        cx.state.browsing_data_size_bytes,
    ) {
        (Some(status), _) => status.clone(),
        (None, Some(bytes)) => {
            format!(
                "{} Using {}.",
                CLEAR_DATA.description,
                format_data_size(bytes)
            )
        }
        (None, None) => CLEAR_DATA.description.to_owned(),
    };
    section(
        "Browsing data",
        cx.theme,
        [described(cx, &CLEAR_DATA, &description, open)],
    )
}

fn clear_on_quit(cx: &mut PageContext) -> El {
    let warning = cx.state.previous_quit_cleanup_incomplete().then_some(
        "Elaris could not confirm that the last cleanup finished. You can clear browsing data manually above.",
    );
    let rows = BrowsingDataKind::ALL.map(|kind| {
        let control = cx.switch(
            kind.key(),
            kind.label(),
            move |s| s.settings.clear_on_quit.contains(&kind),
            move |state, _, _| state.toggle_clear_on_quit(kind),
        );
        let description = match kind {
            BrowsingDataKind::History => "Removes visited pages, not bookmarks or open tabs.",
            BrowsingDataKind::SiteData => {
                "Signs you out of websites and removes saved website data."
            }
            BrowsingDataKind::Cache => "Removes local copies of previously loaded content.",
            BrowsingDataKind::DownloadHistory => {
                "Removes finished download records, not files on disk."
            }
        };
        widgets::switch_setting(cx, kind.label(), description, control).key(kind.key())
    });
    captioned_section(cx, "Clear on quit", &CLEAR_ON_QUIT, warning, None, rows)
}

fn format_data_size(bytes: u64) -> String {
    const UNITS: [&str; 5] = ["B", "KB", "MB", "GB", "TB"];
    let mut amount = bytes as f64;
    let mut unit = 0;
    while amount >= 1024.0 && unit < UNITS.len() - 1 {
        amount /= 1024.0;
        unit += 1;
    }
    if unit == 0 {
        format!("{bytes} B")
    } else {
        format!("{amount:.1} {}", UNITS[unit])
    }
}
