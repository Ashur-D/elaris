// SPDX-License-Identifier: GPL-3.0-only

use elaris_ui::tok::type_;
use elaris_ui::{
    El, Link, LinkPaint, LiveRegion, ScrollSpec, Span, TextStyle, Tx, col, el, row, text,
};

use super::components::controls;
use super::components::widgets::block_pointer;
use super::theme::{self, Theme};
use super::{icons, viewport};
use crate::app::AppState;
use crate::browser::reader::{Article, Block, Kind, Reader};
use crate::tab::{Tab, TabId};

/// What the Reader View command does now, or `None` while it has to show as disabled.
pub(crate) fn action(state: &AppState) -> Option<(TabId, &'static str)> {
    let tab = state.browser.active_tab()?;
    let id = tab.id();
    if state.is_mini() || state.picking_element(id) {
        return None;
    }
    let label = match tab.reader {
        Reader::Open(_) => "Exit Reader View",
        Reader::Pending(_) => "Cancel Reader View",
        Reader::Ready if state.browser.can_read(id) => "Show Reader View",
        _ => return None,
    };
    Some((id, label))
}

pub(crate) fn toggle(state: &mut AppState, id: TabId, tx: &mut Tx) {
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

pub(super) fn view(tab: &Tab, article: &Article, dark: bool, inset: f32, scroll: &str) -> El {
    let id = tab.id();
    let request = article.request;
    let theme = theme::palette(article.dark.unwrap_or(dark), false, 100);
    let size = f32::from(article.size);
    let mut body = col()
        .w_full()
        .max_w((size * 38.0).min(840.0))
        .px(theme::PAGE_SECTION_GAP)
        .pt(theme::FIND_INSET + theme::FIND_HEIGHT + theme::PAGE_CATEGORY_GAP)
        .pb(theme::PAGE_CATEGORY_GAP)
        .gap(size * 0.85)
        .child(
            text(tab.url.as_str())
                .font(type_::LABEL)
                .color(theme.text_muted)
                .single_line()
                .truncate_middle()
                .help(tab.url.as_str()),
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
            // Link presses target the text directly, bypassing the pane's background press.
            line = line
                .on_press_tx(move |state: &mut AppState, tx| {
                    if select_article(state, id, request).is_some() {
                        tx.focus(viewport::focus_key(&state.browser), false);
                    }
                })
                .press_on_down()
                .on_link(move |state: &mut AppState, url, tx| {
                    if tx.button() == elaris_ui::PointerButton::Middle
                        || select_article(state, id, request).is_none()
                    {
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
        // Before the article for the Tab order, though it floats over it.
        .child(
            row()
                .key(format!("reader-{request}-controls-position"))
                .pin(Some(0.0), Some(inset + theme::FIND_INSET), Some(0.0), None)
                .justify_center()
                .paint_order(1)
                .child(toolbar(id, article, &theme)),
        )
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
    let dark = theme.dark;
    let request = article.request;
    let button = |name: &str, label: &str, glyph, disabled: bool| {
        controls::compact_icon_button_style(
            &format!("reader-{request}-{name}"),
            label,
            glyph,
            theme::FIND_BUTTON,
            theme::FIND_ICON,
            theme,
        )
        .continuous_corners()
        .role("button")
        .focusable(!disabled)
        .disabled(disabled)
        .opacity(if disabled {
            theme.disabled_opacity
        } else {
            1.0
        })
    };
    let resize = |name: &str, label: &str, glyph, delta, disabled| {
        button(name, label, glyph, disabled).on_press(move |state: &mut AppState| {
            if let Some(article) = select_article(state, id, request) {
                article.resize(delta);
            }
        })
    };
    let divider = || {
        el().size(theme::OMNIBOX_BORDER_WIDTH, theme::FIND_CLOSE_RULE)
            .fill(theme.overlay_border)
    };
    block_pointer(row())
        .key(format!("reader-{request}-controls"))
        .h(theme::FIND_HEIGHT)
        .px(theme::FIND_PADDING)
        .gap(theme::FIND_GAP)
        .center_y()
        .radius(theme::FIND_RADIUS)
        .continuous_corners()
        .fill(theme.overlay_panel)
        .border(theme::OMNIBOX_BORDER_WIDTH, theme.overlay_border)
        .shadow(
            theme::FIND_SHADOW_Y,
            theme::FIND_SHADOW_BLUR,
            theme.overlay_shadow.alpha(theme::FIND_SHADOW_ALPHA),
        )
        .role("group")
        .label("Reader View controls")
        .child(
            button("exit", "Exit Reader View", &icons::BACK, false).on_press_tx(
                move |state: &mut AppState, tx| {
                    if select_article(state, id, request).is_some() {
                        state.browser.exit_reader(id);
                        tx.focus(viewport::focus_key(&state.browser), false);
                    }
                },
            ),
        )
        .child(divider())
        .child(resize(
            "smaller",
            "Decrease text size",
            &icons::MINIMIZE,
            -1,
            article.size == Article::MIN,
        ))
        .child(
            text(article.size.to_string())
                .key(format!("reader-{request}-size"))
                .font(theme::FIND_COUNT_TEXT.features("'tnum' 1"))
                .color(theme.text)
                .single_line()
                .label(format!("Text size {}", article.size))
                .live_region(LiveRegion::Polite),
        )
        .child(resize(
            "larger",
            "Increase text size",
            &icons::PLUS,
            1,
            article.size == Article::MAX,
        ))
        .child(divider())
        .child(
            button(
                "theme",
                if dark {
                    "Use light page"
                } else {
                    "Use dark page"
                },
                if dark { &icons::SUN } else { &icons::MOON },
                false,
            )
            .on_press(move |state: &mut AppState| {
                if let Some(article) = select_article(state, id, request) {
                    article.dark = Some(!dark);
                }
            }),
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
