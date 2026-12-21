// SPDX-License-Identifier: GPL-3.0-only

use elaris::ladybird::InstalledExtension;
use elaris_ui::tok::{space, type_};
use elaris_ui::{El, Key, col, el, row, text};
use elaris_ui_kit::{Button, ButtonVariant};

use super::{PageContext, hint, identity, note};
use crate::app::AppState;
use crate::ui::{components::widgets, icons, theme};

const SEARCH: &str = "extensions-query";

pub(super) fn view(cx: &PageContext, installed: &[InstalledExtension]) -> El {
    let catalog = &cx.state.extensions_page.catalog;
    let mut content = col()
        .w_full()
        .gap(theme::PAGE_ROW_GAP)
        .child(search(cx))
        .child(hint(
            cx.theme,
            "Firefox extensions are untested on Elaris. Review permissions before installing.",
        ));
    if let Some(error) = catalog.error {
        content = content.child(widgets::message(
            &icons::INFO,
            "Firefox Add-ons",
            error,
            cx.theme,
        ));
    }
    if !catalog.results.is_empty() {
        let heading = if catalog.query.is_empty() {
            "Popular on Firefox Add-ons".to_owned()
        } else {
            format!("Results for “{}”", catalog.query)
        };
        let mut grid = col().w_full().gap(space::S3).child(
            text(heading)
                .font(theme::PAGE_SECTION_TITLE)
                .color(cx.theme.text)
                .wrap()
                .role("heading"),
        );
        let columns = if cx.compact { 1 } else { 2 };
        for items in catalog.results.chunks(columns) {
            let mut line = row().w_full().items_stretch().gap(space::S3);
            for item in items {
                let present = installed.iter().any(|extension| extension.id == item.guid);
                let id = item.guid.clone();
                let label = if present {
                    "Installed"
                } else if catalog.downloading.as_ref() == Some(&id) {
                    "Downloading…"
                } else {
                    "Add to Elaris"
                };
                let mut button = Button::new(label)
                    .disabled(present || catalog.busy())
                    .on_press(move |state: &mut AppState| state.download_extension(&id));
                if present {
                    button = button
                        .icon(&icons::CHECK)
                        .variant(ButtonVariant::GhostMuted);
                } else {
                    button = button.icon(&icons::PLUS);
                }
                let footer = row()
                    .w_full()
                    .center_y()
                    .gap(space::S2)
                    .child(
                        col().min_w(0.0).grow(1.0).child(
                            text(format!("v{}", item.version()))
                                .font(type_::LABEL)
                                .color(cx.theme.text_muted)
                                .wrap(),
                        ),
                    )
                    .child(
                        button
                            .build(&cx.kit)
                            .key(format!("discover-add-{}", item.guid)),
                    );
                let card = widgets::surface(cx.theme)
                    .w(0.0)
                    .grow(1.0)
                    .min_w(0.0)
                    .padding(theme::PAGE_ROW_GAP)
                    .gap(space::S3)
                    .key(format!("discover-{}", item.guid))
                    .child(row().w_full().child(identity(
                        cx,
                        &item.guid,
                        item.name(),
                        item.author().unwrap_or("Unknown author"),
                    )))
                    .child(
                        col().w_full().grow(1.0).child(
                            note(item.summary(), cx.theme)
                                .max_lines(3)
                                .help(item.summary()),
                        ),
                    )
                    .child(footer);
                line = line.child(card);
            }
            if items.len() < columns {
                line = line.child(el().w(0.0).grow(1.0));
            }
            grid = grid.child(line);
        }
        content = content.child(grid);
    } else if !catalog.busy() && catalog.error.is_none() {
        content = content.child(widgets::message(
            &icons::SEARCH,
            "No extensions found",
            "Try a different name or keyword.",
            cx.theme,
        ));
    }
    if catalog.busy() && catalog.downloading.is_none() {
        content = content.child(widgets::loading("Loading Firefox Add-ons…", cx.theme));
    } else if catalog.more {
        content = content.child(
            row().w_full().center().child(
                Button::new("Show more")
                    .disabled(catalog.busy())
                    .on_press(|state: &mut AppState| state.search_extensions(true))
                    .build(&cx.kit)
                    .key("extensions-more"),
            ),
        );
    }
    content
}

fn search(cx: &PageContext) -> El {
    let catalog = &cx.state.extensions_page.catalog;
    let editor = widgets::search_editor(
        cx.theme,
        &catalog.input,
        SEARCH,
        "Search Firefox Add-ons",
        |state| &mut state.extensions_page.catalog.input,
    )
    .on_input_key(|state: &mut AppState, event, _| {
        if event.key == Key::Enter {
            state.search_extensions(false);
            return true;
        }
        false
    });
    let field = widgets::search_field(
        cx.theme,
        editor,
        SEARCH,
        "extensions-clear",
        !catalog.input.text.is_empty(),
        |state, _| {
            state.extensions_page.catalog.input.replace_text("");
            state.search_extensions(false);
        },
    );
    row()
        .w_full()
        .center_y()
        .gap(space::S2)
        .child(col().grow(1.0).min_w(0.0).child(field))
        .child(
            Button::new("Search")
                .variant(ButtonVariant::Submit)
                .disabled(catalog.downloading.is_some())
                .on_press(|state: &mut AppState| state.search_extensions(false))
                .build(&cx.kit)
                .key("extensions-search"),
        )
}
