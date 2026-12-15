// SPDX-License-Identifier: GPL-3.0-only

//! Visual options: a row of small drawings, one of which is chosen. Also the miniature browser
//! windows those drawings are made of.

use elaris_core::settings::{AddressBarPosition, LayoutPreset, PageStyle, TabLayout};
use elaris_ui::tok::{radius, space, type_};
use elaris_ui::{El, canvas, col, el, row, text};

use crate::ui::icons;
use crate::ui::theme::{self, Theme};

/// A miniature window's outer size, and the gap between its parts.
/// The widest a sketch grows; narrower panes share the width between the options.
const SKETCH_MAX_WIDTH: f32 = 148.0;
const SKETCH_HEIGHT: f32 = 64.0;
const GAP: f32 = 3.0;
const INSET: f32 = 4.0;
const CORNER: f32 = radius::MD;
/// Heights of the toolbar bar and tab, and the widths of a tab and a sidebar.
const BAR: f32 = 8.0;
const TAB: f32 = 18.0;
const SIDEBAR: f32 = 26.0;

/// One choice, drawn as `sketch` over its label. `index` and `count` place it in its group for
/// assistive technology; the caller adds the press handler.
pub(super) fn option(
    theme: &Theme,
    key: String,
    label: &str,
    selected: bool,
    (index, count): (usize, usize),
    sketch: El,
) -> El {
    let tick = canvas(
        elaris_ui::Shape::new()
            .stroke(icons::TICK.to_vec(), theme::TICK_STROKE, theme.accent)
            .view_box(theme::ICON, theme::ICON),
    )
    .size(theme::ICON, theme::ICON)
    .opacity(if selected { 1.0 } else { 0.0 })
    .a11y_hidden();
    // A thicker accent border and a tick, so selection never rests on colour alone.
    let frame = col()
        .key("frame")
        .w_full()
        .radius(CORNER + theme::SELECTED_BORDER)
        .continuous_corners()
        .padding(theme::SELECTED_BORDER)
        .border(
            theme::SELECTED_BORDER,
            if selected {
                theme.accent
            } else {
                elaris_ui::Color::TRANSPARENT
            },
        )
        .child(sketch);
    col()
        .key(key)
        .w(0.0)
        .grow(1.0)
        .max_w(SKETCH_MAX_WIDTH + 2.0 * theme::SELECTED_BORDER)
        .role("radio")
        .label(label)
        .checked(selected)
        .position_in_set(index + 1, count)
        .focusable(true)
        .focus_ring(theme::FOCUS_WIDTH, 1.0, theme.focus)
        .radius(CORNER)
        .gap(space::S2)
        .child(frame)
        .child(
            row()
                .gap(space::S1)
                .center_y()
                .px(theme::SELECTED_BORDER)
                .child(
                    text(label)
                        .font(type_::LABEL)
                        .color(if selected {
                            theme.text
                        } else {
                            theme.text_muted
                        })
                        .a11y_hidden(),
                )
                .child(tick),
        )
}

/// The choices side by side, wrapping when the pane is narrow.
pub(super) fn group(key: &str, label: &str, options: impl IntoIterator<Item = El>) -> El {
    row()
        .key(key)
        .role("radiogroup")
        .label(label)
        .w_full()
        .gap(theme::PAGE_ROW_GAP)
        .children(options)
}

/// A miniature Elaris window arranged as `preset` says, its page a card or edge to edge. Parts
/// are flat blocks: where things sit is the whole message.
pub(super) fn layout_sketch(theme: &Theme, preset: &LayoutPreset, page: PageStyle) -> El {
    let bar = || el().h(BAR).w_full().radius(BAR / 2.0).fill(theme.hover);
    let strip = || {
        row()
            .w_full()
            .px(GAP)
            .pt(GAP)
            .child(el().w(TAB).h(BAR).radius(radius::SM).fill(theme.tab_active))
    };
    let toolbar = || row().w_full().padding(GAP).child(bar());
    let body = match preset.tab_layout {
        TabLayout::Vertical => {
            let mut sidebar = col().w(SIDEBAR).h_full().padding(GAP).gap(GAP);
            if preset.address_bar == AddressBarPosition::Sidebar {
                sidebar = sidebar.child(bar());
            }
            let top = (preset.address_bar == AddressBarPosition::Toolbar).then(toolbar);
            let mut area = page_area(theme, page);
            if preset.address_bar == AddressBarPosition::CompactToolbar {
                area = area.child(row().absolute(0.0, INSET).w_full().px(SIDEBAR).child(bar()));
            }
            col()
                .w_full()
                .h(SKETCH_HEIGHT)
                .children(top)
                .child(row().w_full().grow(1.0).child(sidebar).child(area))
        }
        TabLayout::Horizontal => {
            let top = if preset.compact_tabs {
                // Tabs and the address field share one row.
                row()
                    .w_full()
                    .gap(GAP)
                    .padding(GAP)
                    .center_y()
                    .child(el().w(TAB).h(BAR).radius(radius::SM).fill(theme.tab_active))
                    .child(bar())
            } else if preset.show_tab_strip_when_empty {
                col().w_full().child(strip()).child(toolbar())
            } else {
                // The tab row only appears once a tab opens.
                col().w_full().child(toolbar())
            };
            col()
                .w_full()
                .h(SKETCH_HEIGHT)
                .child(top)
                .child(page_area(theme, page))
        }
    };
    body.key("sketch")
        .fill(theme.window)
        .radius(CORNER)
        .clip_rounded(CORNER)
        .a11y_hidden()
}

/// A small window with a sidebar beside the page, as the Page style choice draws it.
pub(super) fn page_style_sketch(theme: &Theme, style: PageStyle) -> El {
    row()
        .key("sketch")
        .w_full()
        .h(SKETCH_HEIGHT)
        .fill(theme.window)
        .radius(CORNER)
        .clip_rounded(CORNER)
        .a11y_hidden()
        .child(el().w(SIDEBAR).h_full())
        .child(page_area(theme, style))
}

/// The page: inset with rounded corners, or filling its area up to a hairline.
fn page_area(theme: &Theme, style: PageStyle) -> El {
    match style {
        PageStyle::Card => col().grow(1.0).h_full().padding(INSET).child(
            el().w_full()
                .h_full()
                .radius(CORNER - INSET)
                .fill(theme.page),
        ),
        PageStyle::EdgeToEdge => el().grow(1.0).h_full().fill(theme.page),
    }
}
