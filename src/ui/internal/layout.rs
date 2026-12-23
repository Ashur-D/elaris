// SPDX-License-Identifier: GPL-3.0-only

//! The shared frame around every native page: header, optional toolbar and scrolling content.

use elaris_ui::tok::{space, type_};
use elaris_ui::{El, Icon, ScrollSpec, Transition, col, icon, row, text};

use crate::ui::theme::{self, Theme};

/// What a page renderer returns; the frame supplies the title, alignment and scrolling.
pub(super) struct PageLayout {
    /// A stable key for the scroll region, so scroll position survives re-renders.
    pub(super) scroll_key: &'static str,
    icon: &'static Icon,
    /// Controls that stay pinned under the title while the content scrolls.
    toolbar: Option<El>,
    /// One line under the title saying what the page is for.
    description: Option<String>,
    /// Category navigation: a sticky column beside the content, or a row in the toolbar when
    /// the pane is too narrow for both.
    nav: Option<El>,
    content: El,
}

impl PageLayout {
    pub(super) fn new(scroll_key: &'static str, icon: &'static Icon, content: El) -> Self {
        Self {
            scroll_key,
            icon,
            toolbar: None,
            description: None,
            nav: None,
            content,
        }
    }

    pub(super) fn toolbar(mut self, toolbar: El) -> Self {
        self.toolbar = Some(toolbar);
        self
    }

    pub(super) fn description(mut self, description: impl Into<String>) -> Self {
        self.description = Some(description.into());
        self
    }

    pub(super) fn nav(mut self, nav: El) -> Self {
        self.nav = Some(nav);
        self
    }

    pub(super) fn view(self, title: &str, cx: &super::PageContext) -> El {
        let (side, top) = match self.nav {
            Some(nav) if cx.side_nav => (Some(nav), None),
            nav => (None, nav),
        };
        let (inset, gap, top_padding) = if cx.narrow() {
            (space::S2, space::S2, space::S3)
        } else {
            (
                theme::PAGE_SECTION_GAP,
                theme::PAGE_GROUP_PADDING,
                theme::PAGE_TOP_PADDING,
            )
        };
        let header = col()
            .key("internal-page-header")
            .w_full()
            .gap(gap)
            .pt(top_padding)
            .child(header(
                self.icon,
                title,
                self.description.as_deref(),
                cx.theme,
                cx.narrow(),
            ))
            .children(top)
            .children(self.toolbar);
        let body = col()
            .w_full()
            .pt(inset)
            .pb(theme::PAGE_CATEGORY_GAP)
            // Swapping categories replaces the content outright rather than overlapping it.
            .child_exit(Transition::none())
            .child(self.content);
        let scroll = |body: El| {
            col()
                .key(self.scroll_key)
                .w_full()
                .grow(1.0)
                .min_h(theme::PAGE_MIN_LIST_HEIGHT)
                .scroll(ScrollSpec {
                    stick_bottom: false,
                })
                .child(body)
        };
        let Some(nav) = side else {
            return col()
                .key("internal-page")
                .w_full()
                .h_full()
                .min_h(0.0)
                .scroll(ScrollSpec {
                    stick_bottom: false,
                })
                .child(centered(header, inset))
                .child(scroll(centered(body, inset)));
        };
        // Master-detail: the navigation stays put at the left from the top of the page, and the
        // title, filter and list share one column beside it.
        let width = theme::PAGE_CONTENT_WIDTH + theme::PAGE_NAV_WIDTH + theme::PAGE_SECTION_GAP;
        let detail = col()
            .grow(1.0)
            .min_w(0.0)
            .h_full()
            .min_h(0.0)
            .scroll(ScrollSpec {
                stick_bottom: false,
            })
            .child(header)
            .child(scroll(body));
        let nav = col()
            .key("internal-page-nav")
            .w(theme::PAGE_NAV_WIDTH)
            .h_full()
            .min_h(0.0)
            .pt(theme::PAGE_TOP_PADDING)
            .scroll(ScrollSpec {
                stick_bottom: false,
            })
            .child(nav);
        col()
            .key("internal-page")
            .w_full()
            .h_full()
            .min_h(0.0)
            .child(
                row().w_full().h_full().min_h(0.0).justify_center().child(
                    row()
                        .w_full()
                        .max_w(width)
                        .h_full()
                        .min_h(0.0)
                        .px(theme::PAGE_SECTION_GAP)
                        .gap(theme::PAGE_SECTION_GAP)
                        .child(nav)
                        .child(detail),
                ),
            )
    }
}

/// A page's title with its icon, and the line saying what the page is for.
pub(in crate::ui) fn header(
    page_icon: &'static Icon,
    title: &str,
    description: Option<&str>,
    theme: &Theme,
    narrow: bool,
) -> El {
    let (glyph, gap, font) = if narrow {
        (theme::ICON, space::S2, theme::PAGE_CATEGORY_TITLE)
    } else {
        (
            theme::PAGE_HEADER_ICON,
            theme::PAGE_GROUP_PADDING,
            theme::PAGE_TITLE,
        )
    };
    let size = glyph + gap;
    let line = row().w_full().center_y().gap(gap).child(
        row()
            .size(size, size)
            .center()
            .radius(theme::PAGE_GROUP_RADIUS)
            .continuous_corners()
            .fill(theme.accent.alpha(theme::PAGE_HIGHLIGHT_ALPHA))
            .child(icon(page_icon, glyph).color(theme.accent).a11y_hidden()),
    );
    let title = text(title)
        .font(font)
        .color(theme.text)
        .wrap()
        .role("heading");
    let summary = description.map(|summary| {
        text(summary)
            .key("internal-page-description")
            .font(type_::BODY)
            .color(theme.text_muted)
            .wrap()
    });
    let copy = col().min_w(0.0).gap(theme::PAGE_ROW_COPY_GAP);
    if narrow {
        copy.w_full()
            .child(line.child(title.shrink()))
            .children(summary)
    } else {
        line.child(copy.grow(1.0).child(title).children(summary))
    }
}

fn centered(content: El, inset: f32) -> El {
    row().w_full().justify_center().child(
        col()
            .w_full()
            .max_w(theme::PAGE_CONTENT_WIDTH)
            .px(inset)
            .child(content),
    )
}
