// SPDX-License-Identifier: GPL-3.0-only

//! Site settings: how pages load by default, and the exceptions saved for individual sites.

use elaris_ui::El;
use elaris_ui::text;
use elaris_ui::tok::type_;
use elaris_ui_kit::{Button, ButtonVariant, SegmentedControl};

use crate::app::AppState;
use crate::ui::components::widgets::setting_with;
use crate::ui::internal::PageContext;
use elaris_core::permissions::AutoplayPolicy;

use super::entry::Entry;
use super::row::{described, marked, setting};
use super::section;

const ZOOM: Entry = Entry::new(
    "page-zoom",
    "Default page zoom",
    "Make text and images larger or smaller. Sites you’ve zoomed individually keep their own size.",
)
.keywords(&["scale", "size", "magnify"]);
const AUTOPLAY: Entry = Entry::new(
    "autoplay",
    "Autoplay",
    "Choose whether a site can play video or sound before you press play.",
)
.keywords(&["video", "audio", "media", "sound"]);
const EXCEPTIONS: Entry = Entry::new(
    "site-exceptions",
    "Saved site settings",
    "Permissions, autoplay, zoom and dark mode saved for individual sites.",
)
.keywords(&[
    "exceptions",
    "camera",
    "microphone",
    "location",
    "notifications",
    "permissions",
    "reset",
    "remove",
])
.when(|state| !state.browser.private);

pub(super) const ENTRIES: &[&Entry] = &[&ZOOM, &AUTOPLAY, &EXCEPTIONS];

pub(super) fn sections(cx: &mut PageContext) -> Vec<El> {
    vec![defaults(cx), saved(cx)]
}

fn defaults(cx: &mut PageContext) -> El {
    const ZOOM_OPTIONS: [u16; 5] = [75, 90, 100, 125, 150];
    let current = cx.state.settings.page_zoom;
    let selected = ZOOM_OPTIONS.iter().position(|&zoom| zoom == current);
    let zoom = SegmentedControl::new(&["75%", "90%", "100%", "125%", "150%"], selected)
        .fit()
        .label("Default page zoom")
        .on_pick(|state: &mut AppState, index, _| state.set_page_zoom(ZOOM_OPTIONS[index]))
        .build(&cx.kit);
    let autoplay = SegmentedControl::new(
        &AutoplayPolicy::ALL.map(AutoplayPolicy::label),
        AutoplayPolicy::ALL
            .iter()
            .position(|policy| *policy == cx.state.settings.autoplay),
    )
    .fit()
    .label("Autoplay")
    .on_pick(|state: &mut AppState, index, _| {
        state.set_autoplay_default(AutoplayPolicy::ALL[index]);
    })
    .build(&cx.kit);
    section(
        "Defaults",
        "How pages open unless you’ve chosen otherwise",
        cx.theme,
        [
            if selected.is_some() {
                setting(cx, &ZOOM, zoom)
            } else {
                described(
                    cx,
                    &ZOOM,
                    &format!("Currently {current}%. {}", ZOOM.description),
                    zoom,
                )
            },
            setting(cx, &AUTOPLAY, autoplay),
        ],
    )
}

/// The sites with saved settings, filtered by host, each with a reset.
fn saved(cx: &mut PageContext) -> El {
    const SUMMARY: &str = "Permissions and exceptions for individual websites";
    // A private window keeps no site settings of its own, and leaves the saved ones alone.
    if cx.state.browser.private {
        return section(
            "Saved sites",
            SUMMARY,
            cx.theme,
            [
                text("Saved site settings aren\u{2019}t shown in private windows.")
                    .font(type_::BODY)
                    .color(cx.theme.text_muted)
                    .wrap(),
            ],
        );
    }
    let all = cx.state.site_exceptions();
    if all.is_empty() {
        let hint = text("No saved sites yet. Changes you make to a site’s permissions, zoom, autoplay or dark mode will appear here.")
            .font(type_::BODY)
            .color(cx.theme.text_muted)
            .wrap();
        return section(
            "Saved sites",
            SUMMARY,
            cx.theme,
            [marked(cx, EXCEPTIONS.key(), hint)],
        );
    }
    let filter = super::row::filter(
        cx,
        &cx.state.site_filter,
        "site-filter",
        "Filter saved sites",
        |state| &mut state.site_filter,
        |state, _| state.site_filter.clear(),
    );
    let query = cx.state.site_filter.text.trim().to_lowercase();
    let mut rows = vec![marked(cx, EXCEPTIONS.key(), filter)];
    let last_site = all.len() == 1;
    let shown = all
        .into_iter()
        .filter(|site| site.host.contains(&query))
        .map(|site| {
            let detail = text(site.notes.join(" · "))
                .font(type_::BODY)
                .color(cx.theme.text_muted)
                .wrap();
            let host = site.host.clone();
            let reset = Button::new("Reset")
                .variant(ButtonVariant::Neutral)
                .on_press_tx(move |state: &mut AppState, tx| {
                    state.reset_site_exceptions(&host);
                    let target = if last_site {
                        state.site_filter.clear();
                        super::shell::SEARCH_FIELD
                    } else {
                        "site-filter"
                    };
                    if tx.by_keys() {
                        tx.focus(target, true);
                    }
                })
                .build(&cx.kit);
            setting_with(cx, &site.host, detail, reset).key(format!("site-{}", site.host))
        });
    rows.extend(shown);
    if rows.len() == 1 {
        rows.push(super::row::unmatched(
            cx,
            "No matching sites",
            "site-filter",
            |state, _| state.site_filter.clear(),
        ));
    }
    section("Saved sites", SUMMARY, cx.theme, rows)
}
