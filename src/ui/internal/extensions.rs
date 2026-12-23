// SPDX-License-Identifier: GPL-3.0-only

//! Installed extensions and discovery through Firefox Add-ons.

mod discover;
mod installed;
use elaris_session::folder_style::FolderColor;
use elaris_ui::tok::{space, type_};
use elaris_ui::{El, col, el, icon, row, text};
use elaris_ui_kit::{Button, ButtonVariant, SegmentedControl};

use crate::app::AppState;
use crate::ui::components::widgets;
use crate::ui::icons;
use crate::ui::theme::{self, Theme};

use super::PageContext;
use super::layout::PageLayout;

const SCROLL: &str = "extensions-scroll";

pub(super) fn view(cx: &mut PageContext) -> PageLayout {
    let (state, theme) = (cx.state, cx.theme);
    if !state.extension_controls_allowed() {
        return PageLayout::new(
            SCROLL,
            &icons::EXTENSION,
            widgets::message(
                &icons::INFO,
                "Extension management unavailable",
                "Manage extensions in a non-private window of the default profile.",
                theme,
            ),
        );
    }
    let page = &state.extensions_page;
    let switch = SegmentedControl::new(
        &["Installed", "Discover"],
        Some(usize::from(page.catalog.open)),
    )
    .label("Extensions view")
    .width(Some(210.0))
    .on_pick(|state: &mut AppState, index, _| {
        if index == 1 {
            state.discover_extensions();
        } else {
            state.extensions_page.catalog.open = false;
        }
    })
    .build(&cx.kit)
    .key("extensions-view");
    let install = Button::new(if cx.compact {
        "File…"
    } else {
        "Install from file…"
    })
    .help("Install from file")
    .icon(&icons::FOLDER)
    .variant(ButtonVariant::Ghost)
    .on_press_tx(AppState::choose_extension_to_install)
    .build(&cx.kit)
    .key("extensions-install");
    let tools = row()
        .w_full()
        .center_y()
        .justify_between()
        .flex_wrap()
        .gap(space::S2);
    let description = if page.catalog.open {
        "Searches are sent to Mozilla.".to_owned()
    } else if let Some(list) = page.list.as_ref().filter(|items| !items.is_empty()) {
        let enabled = list
            .iter()
            .filter(|item| item.enabled && !item.removal_pending)
            .count();
        format!("{} installed · {enabled} enabled", list.len())
    } else {
        "Manage and discover extensions.".to_owned()
    };
    let layout = |content: El| {
        PageLayout::new(
            if page.catalog.open {
                "discover-scroll"
            } else {
                SCROLL
            },
            &icons::EXTENSION,
            content,
        )
        .description(description)
        .toolbar(
            tools
                .children(page.list.is_some().then_some(switch))
                .child(install),
        )
    };
    let Some(list) = &page.list else {
        return layout(match &page.load_error {
            Some(error) => widgets::message(&icons::INFO, "Extensions unavailable", error, theme),
            None => widgets::loading("Loading extensions…", theme),
        });
    };
    if page.catalog.open {
        return layout(discover::view(cx, list));
    }
    layout(installed::view(cx, list))
}

fn identity(cx: &PageContext, id: &str, name: &str, subtitle: &str) -> El {
    let size = theme::ICON_TILE;
    let tile = row()
        .size(size, size)
        .center()
        .a11y_hidden()
        .key(format!("extension-icon-{id}"));
    let tile = if let Some(pixels) = cx
        .state
        .pinned_extension_icon(id)
        .or_else(|| cx.state.extensions_page.catalog.icon(id))
    {
        tile.child(
            el().size(theme::PAGE_HEADER_ICON, theme::PAGE_HEADER_ICON)
                .key(format!("extension-art-{id}"))
                .pixels(pixels),
        )
    } else {
        let colors = FolderColor::ALL;
        let index = id.bytes().fold(0usize, |acc, byte| {
            acc.wrapping_mul(31).wrapping_add(byte as usize)
        });
        let ink = cx.theme.folder_ink(Some(colors[index % colors.len()]));
        tile.radius(theme::PAGE_GROUP_RADIUS)
            .continuous_corners()
            .fill(ink.alpha(theme::PAGE_HIGHLIGHT_ALPHA))
            .child(
                text(
                    name.chars()
                        .next()
                        .unwrap_or('?')
                        .to_uppercase()
                        .to_string(),
                )
                .font(theme::PAGE_CATEGORY_TITLE)
                .color(ink),
            )
    };
    row()
        .center_y()
        .gap(space::S3)
        .grow(1.0)
        .min_w(0.0)
        .child(tile)
        .child(
            col()
                .grow(1.0)
                .min_w(0.0)
                .gap(theme::PAGE_ROW_COPY_GAP)
                .child(
                    text(name)
                        .font(theme::PAGE_SECTION_TITLE)
                        .color(cx.theme.text)
                        .wrap(),
                )
                .child(
                    text(subtitle)
                        .font(type_::LABEL)
                        .color(cx.theme.text_muted)
                        .wrap(),
                ),
        )
}

fn hint(theme: &Theme, message: &str) -> El {
    row()
        .w_full()
        .gap(space::S2)
        .child(
            icon(&icons::INFO, theme::ICON)
                .color(theme.text_muted)
                .a11y_hidden(),
        )
        .child(col().grow(1.0).min_w(0.0).child(note(message, theme)))
}

fn note(line: &str, theme: &Theme) -> El {
    text(line).font(type_::BODY).color(theme.text_muted).wrap()
}
