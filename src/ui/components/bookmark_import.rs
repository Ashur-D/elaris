// SPDX-License-Identifier: GPL-3.0-only

//! The pieces of the bookmark import offer, shared by Settings and any first-run screen: one
//! control per browser, and what the last attempt brought over and left behind.

use elaris_bookmark_import::Source;
use elaris_ui::tok::{space, type_};
use elaris_ui::{Align, Color, El, col, el, row, text};
use elaris_ui_kit::{Button, ButtonVariant};

use crate::app::{AppState, bookmark_import::Status};
use crate::ui::internal::PageContext;

/// What trails a browser's row: a one-click import, which turns into a loading button while it
/// reads. Nothing trails a browser that has no bookmarks here.
pub(crate) fn source_control(cx: &PageContext, source: Source) -> El {
    let import = &cx.state.bookmark_import;
    if import.running.as_deref() == Some(source.label()) {
        Button::new("Importing…")
            .variant(ButtonVariant::Loading)
            .build(&cx.kit)
            .label(format!("Importing from {}", source.label()))
    } else if import.is_available(source) {
        Button::new("Import")
            .variant(ButtonVariant::Neutral)
            .on_press(move |state: &mut AppState| state.import_bookmarks_from(source))
            .build(&cx.kit)
            .label(format!("Import from {}", source.label()))
            .key(format!("bookmark-import-{}", source.label()))
    } else {
        el()
    }
}

/// How prominent a piece of the summary is.
#[derive(Clone, Copy)]
pub(crate) enum Tone {
    Name,
    Outcome,
    Quiet,
}

/// What came over from an import, then what stays in `browser` because Elaris can't import it.
/// Setup and Settings draw text and rules their own way.
pub(crate) fn import_summary(
    status: &Status,
    browser: Option<Source>,
    rule: Color,
    label: impl Fn(&str, Tone) -> El,
) -> El {
    let item = |name: &str, outcome: &str| {
        row()
            .key(format!("import-result-{name}"))
            .role("listitem")
            .label(format!("{name}: {outcome}"))
            .w_full()
            .items_start()
            .gap(space::S3)
            .child(label(name, Tone::Name))
            .child(
                label(outcome, Tone::Outcome)
                    .grow(1.)
                    .min_w(0.)
                    .align(Align::End)
                    .wrap(),
            )
    };
    let list = |title: &str, rows: Vec<El>| {
        col()
            .role("list")
            .label(title)
            .w_full()
            .gap(space::S1)
            .child(label(title, Tone::Quiet))
            .children(rows)
    };
    let rows = status.rows.iter().map(|row| item(row.name, &row.outcome));
    let mut summary = col()
        .key("import-summary")
        .w_full()
        .gap(space::S3)
        .child(list(&format!("From {}", status.origin), rows.collect()))
        .children(
            status
                .notes
                .iter()
                .map(|note| label(note, Tone::Quiet).w_full().wrap()),
        );
    if let Some(browser) = browser {
        let stays = format!("Stay in {}", browser.label());
        summary = summary.child(el().w_full().h(1.).fill(rule)).child(list(
            "Can’t be imported",
            vec![
                item("Passwords", &stays),
                item("Site sign-ins", "Sign in again in Elaris"),
                item("Extensions and settings", &stays),
            ],
        ));
    }
    summary
}

pub(crate) fn import_status(cx: &PageContext, from_file: bool) -> Option<El> {
    let status = cx.state.bookmark_import.status.as_ref()?;
    if status.from_file != from_file {
        return None;
    }
    let message = if status.rows.is_empty() {
        text(status.message.clone())
            .font(type_::BODY)
            .color(if status.failed {
                cx.theme.danger
            } else {
                cx.theme.text_muted
            })
            .wrap()
    } else {
        import_summary(status, status.source, cx.theme.separator, |value, tone| {
            text(value.to_owned()).font(type_::BODY).color(match tone {
                Tone::Quiet => cx.theme.text_muted,
                Tone::Name | Tone::Outcome => cx.theme.text,
            })
        })
    };
    let fix = status.needs_disk_access.then(|| {
        Button::new("Open Full Disk Access")
            .variant(ButtonVariant::Neutral)
            .on_press(|state: &mut AppState| state.open_disk_access_settings())
            .build(&cx.kit)
            .key("bookmark-import-disk-access")
    });
    let export = status.dia_export.then(|| {
        Button::new("Choose Dia tab export…")
            .variant(ButtonVariant::Neutral)
            .on_press_tx(AppState::import_dia_tabs)
            .build(&cx.kit)
            .key("bookmark-import-dia-export")
    });
    Some(
        col()
            .key("bookmark-import-status")
            .w_full()
            .gap(space::S2)
            .child(message)
            .children(fix)
            .children(export),
    )
}
