// SPDX-License-Identifier: GPL-3.0-only

use elaris_ui::tok::type_;
use elaris_ui::{El, Link, LinkPaint, ScrollSpec, Span, TextStyle, Tx, col, row, text};
use elaris_ui_kit::Button;

use super::components::controls;
use super::theme::{self, Theme};
use super::{icons, viewport};
use crate::app::AppState;
use crate::browser::reader::{Article, Block, Kind, Reader};
use crate::tab::{Tab, TabId};

pub(super) fn action(state: &AppState) -> Option<(TabId, &'static str)> {
    let tab = state.browser.active_tab()?;
    let id = tab.id();
    if state.is_mini() || state.picking_element(id) {
        return None;
    }
    let label = match tab.reader {
        Reader::Open(_) => "Exit Reader View",
        Reader::Pending(_) => "Cancel Reader View",
        Reader::Off if state.browser.can_read(id) => "Show Reader View",
        Reader::Off => return None,
    };
    Some((id, label))
}

pub(super) fn toggle(state: &mut AppState, id: TabId, tx: &mut Tx) {
    if action(state).is_none_or(|(target, _)| target != id) {
        return;
    }
    state.dismiss_find();
    state.refresh_active_page();
    state.dismiss_context_menu();
    if !state.browser.exit_reader(id) {
        state.browser.request_reader(id);
    }
    tx.focus(viewport::focus_key(&state.browser), false);
}

pub(super) fn button(state: &AppState, theme: &Theme) -> Option<El> {
    let (id, label) = action(state)?;
    Some(
        controls::icon_button(
            "reader-button",
            label,
            &icons::BOOK,
            theme::ICON_BUTTON,
            theme,
        )
        .on_press_tx(move |state: &mut AppState, tx| toggle(state, id, tx)),
    )
}

pub(super) fn view(tab: &Tab, article: &Article, dark: bool, inset: f32, scroll: &str) -> El {
    let id = tab.id();
    let request = article.request;
    let theme = theme::palette(article.dark.unwrap_or(dark), false, 100);
    let size = f32::from(article.size);
    let mut body = col()
        .w_full()
        .max_w((size * 38.0).min(840.0))
        .px(theme::PAGE_SECTION_GAP)
        .py(theme::PAGE_CATEGORY_GAP)
        .gap(size * 0.85)
        .child(
            text(tab.committed_url.as_str())
                .font(type_::LABEL)
                .color(theme.text_muted)
                .single_line()
                .truncate_middle()
                .help(tab.committed_url.as_str()),
        );
    if !tab.title.is_empty()
        && !article
            .blocks
            .iter()
            .any(|block| block.kind == Kind::Heading(1))
    {
        body = body.child(
            text(tab.title.as_str())
                .role("heading")
                .level(1)
                .wrap_anywhere()
                .font(TextStyle::new(size * 1.7, 700.0))
                .color(theme.text),
        );
    }
    for (index, block) in article.blocks.iter().enumerate() {
        let mut line =
            paragraph(block, size, &theme).key(format!("reader-{request}-block-{index}"));
        if !block.links.is_empty() {
            line = line.on_link(move |state: &mut AppState, url, tx| {
                if select_article(state, id, request).is_none() {
                    return;
                }
                if let Err(error) = state.browser.navigate(id, url) {
                    state.address_error = Some(error.to_string());
                }
                tx.focus(viewport::focus_key(&state.browser), false);
            });
        }
        body = body.child(line);
    }
    col()
        .key(format!("reader-{request}"))
        .transition(elaris_ui::Transition::none())
        .role("article")
        .label("Reader View")
        .fill(theme.internal_page)
        .w_full()
        .h_full()
        .min_h(0.0)
        .pt(inset)
        .scroll(ScrollSpec {
            stick_bottom: false,
        })
        .child(toolbar(id, article, &theme))
        .child(
            col()
                .key(scroll)
                .w_full()
                .min_h(theme::PAGE_MIN_LIST_HEIGHT)
                .grow(1.0)
                .scroll(ScrollSpec {
                    stick_bottom: false,
                })
                .child(row().w_full().justify_center().child(body)),
        )
}

fn select_article(state: &mut AppState, id: TabId, request: u64) -> Option<&mut Article> {
    if state.browser.active_tab().map(Tab::id) != Some(id) {
        if !state.browser.visible_tabs().contains(&Some(id)) {
            return None;
        }
        state.activate(id);
    }
    match &mut state.browser.tab_mut(id)?.reader {
        Reader::Open(article) if article.request == request => Some(article),
        _ => None,
    }
}

fn toolbar(id: TabId, article: &Article, theme: &Theme) -> El {
    let kit = theme.kit(theme.internal_page);
    let dark = theme.dark;
    let request = article.request;
    let resize = |label: &'static str, help: &'static str, delta, disabled| {
        Button::new(label)
            .help(help)
            .disabled(disabled)
            .on_press(move |state: &mut AppState| {
                if let Some(article) = select_article(state, id, request) {
                    article.resize(delta);
                }
            })
            .build(&kit)
            .label(help)
    };
    row()
        .w_full()
        .center_y()
        .justify_center()
        .flex_wrap()
        .gap(theme::TAB_GAP)
        .padding(theme::ROW_PADDING)
        .child(
            Button::new("Exit Reader View")
                .icon(&icons::BACK)
                .on_press_tx(move |state: &mut AppState, tx| {
                    if select_article(state, id, request).is_some() {
                        state.browser.exit_reader(id);
                        tx.focus(viewport::focus_key(&state.browser), false);
                    }
                })
                .build(&kit)
                .key(format!("reader-{request}-exit")),
        )
        .child(
            resize("A−", "Decrease text size", -1, article.size == Article::MIN)
                .key(format!("reader-{request}-smaller")),
        )
        .child(
            text(article.size.to_string())
                .font(type_::LABEL)
                .color(theme.text),
        )
        .child(
            resize("A+", "Increase text size", 1, article.size == Article::MAX)
                .key(format!("reader-{request}-larger")),
        )
        .child(
            Button::new(if dark { "Light" } else { "Dark" })
                .icon(if dark { &icons::SUN } else { &icons::MOON })
                .on_press(move |state: &mut AppState| {
                    if let Some(article) = select_article(state, id, request) {
                        article.dark = Some(!dark);
                    }
                })
                .build(&kit)
                .key(format!("reader-{request}-theme")),
        )
}

fn paragraph(block: &Block, size: f32, theme: &Theme) -> El {
    let body = TextStyle::new(size, 400.0).lh(size * 1.6);
    let mut line = text(block.text.as_str())
        .w_full()
        .wrap_anywhere()
        .selectable(true)
        .font(body)
        .color(theme.text);
    if !block.links.is_empty() {
        let mut spans = Vec::new();
        for link in &block.links {
            let range = link.range.clone();
            spans.push(
                Span::new(range.start, range.end)
                    .color(theme.accent)
                    .underline(theme.accent),
            );
            line = line.link(
                Link::new(range, link.url.as_str())
                    .help(link.url.as_str())
                    .focused(LinkPaint::new().ring(theme.focus, theme::FOCUS_WIDTH)),
            );
        }
        line = line.spans(spans);
    }
    match block.kind {
        Kind::Heading(level) => {
            let scale = match level {
                1 => 1.7,
                2 => 1.4,
                _ => 1.15,
            };
            line.role("heading")
                .level(u32::from(level))
                .font(TextStyle::new(size * scale, 700.0))
        }
        Kind::Caption => line
            .color(theme.text_muted)
            .font(TextStyle::new(size * 0.9, 400.0).italic()),
        Kind::Quote => line.font(body.italic()).pl(size),
        Kind::Pre => line
            .font(body.mono())
            .fill(theme.settings_surface)
            .padding(theme::ROW_PADDING),
        Kind::Item(_) => line.role("listitem").pl(size),
        Kind::Paragraph => line,
    }
}
