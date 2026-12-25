// SPDX-License-Identifier: GPL-3.0-only

//! Visual options: a row of small drawings, one of which is chosen. Also the miniature browser
//! windows those drawings are made of, drawn from the current settings so each choice shows how
//! it would look here.

use elaris_core::settings::{
    AddressBarPosition, LayoutPreset, NewTabPosition, PageStyle, SidebarSide, TabLayout,
};
use elaris_ui::tok::{radius, type_};
use elaris_ui::{El, Spring, col, el, icon, row, text};

use crate::app::AppState;
use crate::ui::components::widgets::{preview_choice, row_title};
use crate::ui::icons;
use crate::ui::internal::PageContext;
use crate::ui::theme::{self, Theme};

use super::entry::Entry;
use super::row::marked;

const HEIGHT: f32 = 3.0 * theme::HORIZONTAL_STRIP_HEIGHT + theme::NAV_GAP;
const INSET: f32 = theme::ROW_PADDING;
const GAP: f32 = theme::NAV_GAP;
const GLYPH: f32 = theme::ICON;
const ROW: f32 = theme::HORIZONTAL_TAB_HEIGHT;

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
    preview_choice(theme, key, label, selected, (index, count), sketch)
        .w(0.0)
        .grow(1.0)
}

/// The choices side by side, wrapping when the pane is narrow. Tab reaches the chosen one and
/// the arrow keys pick its neighbours.
pub(super) fn group(key: &str, label: &str, options: impl IntoIterator<Item = El>) -> El {
    row()
        .key(key)
        .role("radiogroup")
        .label(label)
        .focus_group()
        .w_full()
        .gap(theme::SETTINGS_OPTION_GAP)
        .children(options)
}

/// `entry`'s row for a picture choice: its title, description and an optional `note`, with the
/// `options` beneath at the row's full width.
pub(super) fn setting(cx: &PageContext, entry: &Entry, note: Option<&str>, options: El) -> El {
    let theme = cx.theme;
    let copy = col()
        .w_full()
        .gap(theme::PAGE_ROW_COPY_GAP)
        .child(row_title(entry.title, theme))
        .child(
            text(entry.description)
                .font(type_::BODY)
                .color(theme.text_muted)
                .wrap(),
        )
        .children(note.map(|note| text(note).font(type_::BODY).color(theme.text_muted).wrap()));
    marked(
        cx,
        entry.key(),
        col()
            .w_full()
            .gap(theme::PAGE_ROW_PADDING)
            .child(copy)
            .child(options),
    )
}

/// `entry`'s row with a picture per choice, `(value, label, sketch)`, the one equal to `current`
/// chosen. Pressing a picture applies `pick`; with a `motion`, the window springs to its new shape.
/// Each picture is keyed `{entry id}-{label}`, in lowercase with dashes.
pub(super) fn pictures<T: Copy + PartialEq + 'static>(
    cx: &PageContext,
    entry: &Entry,
    note: Option<&str>,
    current: Option<T>,
    choices: Vec<(T, &str, El)>,
    pick: fn(&mut AppState, T),
    motion: Option<Spring>,
) -> El {
    let count = choices.len();
    let mut options = choices
        .into_iter()
        .enumerate()
        .map(|(index, (value, label, sketch))| {
            option(
                cx.theme,
                format!("{}-{}", entry.id, label.to_lowercase().replace(' ', "-")),
                label,
                current == Some(value),
                (index, count),
                sketch,
            )
            .on_press_tx(move |state: &mut AppState, tx| {
                pick(state, value);
                if let Some(motion) = motion {
                    tx.animated();
                    tx.motion(motion);
                }
            })
        });
    let key = format!("{}-options", entry.id);
    let choices = if count > 3 && cx.compact {
        group(&key, entry.title, options.map(|item| item.w_full())).equal_columns(1)
    } else if count > 3 {
        let first = row()
            .w_full()
            .gap(theme::SETTINGS_OPTION_GAP)
            .children(options.by_ref().take(3));
        let second = row()
            .w_full()
            .gap(theme::SETTINGS_OPTION_GAP)
            .children(options);
        group(
            &key,
            entry.title,
            [col()
                .w_full()
                .gap(theme::PAGE_ROW_PADDING)
                .child(first)
                .child(second)],
        )
    } else {
        group(&key, entry.title, options)
    };
    setting(cx, entry, note, choices)
}

fn frame(theme: &Theme, window: El) -> El {
    el().key("sketch")
        .w_full()
        .h(HEIGHT)
        .fill(theme.hover)
        .border(1.0, theme.separator)
        .radius(radius::MD)
        .clip_rounded(radius::MD)
        .a11y_hidden()
        .child(
            window
                .fill(theme.window.alpha(1.0))
                .border(1.0, theme.separator),
        )
}

fn corner(theme: &Theme, window: El, side: SidebarSide) -> El {
    let (left, right) = match side {
        SidebarSide::Left => (Some(theme::ICON), None),
        SidebarSide::Right => (None, Some(theme::ICON)),
    };
    frame(
        theme,
        window
            .pin(left, Some(theme::ICON), right, None)
            .size(2.0 * theme::HORIZONTAL_TAB_MAX, 5.0 * ROW)
            .radius(radius::LG)
            .clip_rounded(radius::LG),
    )
}

fn crop(theme: &Theme, window: El) -> El {
    corner(theme, window, SidebarSide::Left)
}

fn controls(theme: &Theme, size: f32) -> El {
    row().center().gap(size / 2.0).children((0..3).map(|_| {
        el().size(size, size)
            .radius(size / 2.0)
            .fill(theme.window_control)
    }))
}

fn item(theme: &Theme, glyph: &'static elaris_ui::Icon, label: &str) -> El {
    let color = theme.text;
    row()
        .h(ROW)
        .center_y()
        .gap(GAP)
        .px(INSET)
        .child(icon(glyph, GLYPH).color(color))
        .children((!label.is_empty()).then(|| {
            text(label)
                .font(theme::row_type(true))
                .color(color)
                .nowrap()
        }))
}

fn field(theme: &Theme, label: &str) -> El {
    row()
        .w(0.0)
        .grow(1.0)
        .h(ROW)
        .center_y()
        .gap(INSET)
        .px(INSET)
        .radius(radius::SM)
        .fill(theme.tab_active.alpha(1.0))
        .child(icon(&icons::SITE_CONTROLS, GLYPH).color(theme.icon))
        .child(
            text(label)
                .font(theme::row_type(false))
                .color(theme.text_muted)
                .single_line()
                .truncate()
                .w(0.0)
                .grow(1.0),
        )
}

fn toolbar(theme: &Theme, centered: bool) -> El {
    let space = || centered.then(|| el().w(0.0).grow(0.4));
    row()
        .w_full()
        .py(GAP)
        .px(INSET)
        .center_y()
        .gap(INSET)
        .children(
            [&icons::BACK, &icons::FORWARD, &icons::RELOAD].map(|glyph| {
                icon(glyph, GLYPH)
                    .color(theme.icon)
                    .opacity(theme.disabled_opacity)
            }),
        )
        .children(space())
        .child(field(
            theme,
            if centered {
                "Search"
            } else {
                "Search or type a URL"
            },
        ))
        .children(space())
        .child(icon(&icons::STAR, GLYPH).color(theme.icon))
        .child(icon(&icons::SIDEBAR, GLYPH).color(theme.icon))
}

fn page(theme: &Theme, style: PageStyle, split: bool) -> El {
    let card = style == PageStyle::Card;
    let pane = || {
        el().w(0.0)
            .grow(1.0)
            .h_full()
            .fill(theme.page)
            .radius(if card { radius::MD } else { 0.0 })
    };
    row()
        .w(0.0)
        .grow(1.0)
        .h_full()
        .padding(if card { INSET } else { 0.0 })
        .gap(if card { GAP } else { 1.0 })
        .child(pane())
        .children(split.then(pane))
}

fn below_toolbar(theme: &Theme, style: PageStyle, split: bool) -> El {
    page(theme, style, split).w_full().h(0.0)
}

pub(super) fn tab_style_sketch(theme: &Theme, connected: bool) -> El {
    const ZOOM: f32 = 1.2;
    let controls = controls(theme, theme::ICON - 2.0).w(3.0 * theme::ICON_BUTTON);
    let tab = row()
        .h(theme::HORIZONTAL_TAB_HEIGHT)
        .center_y()
        .radius(theme::HORIZONTAL_TAB_RADIUS)
        .px(theme::ROW_PADDING)
        .gap(theme::ROW_GAP)
        .child(icon(&icons::PAGE, theme::ICON).color(theme.text))
        .child(
            text("New Tab")
                .font(theme::row_type(true))
                .color(theme.text)
                .nowrap(),
        )
        .child(icon(&icons::CLOSE, theme::COMPACT_CLOSE_ICON).color(theme.icon));
    let strip = row()
        .w_full()
        .h(theme::HORIZONTAL_STRIP_HEIGHT)
        .center_y()
        .child(controls)
        .child(crate::ui::horizontal_tabs::active_tab(
            connected, tab, theme,
        ))
        .child(
            el().w(theme::HEADER_HEIGHT)
                .center()
                .child(icon(&icons::PLUS, theme::ICON).color(theme.icon)),
        );
    let field = row()
        .h(theme::HORIZONTAL_FIELD_HEIGHT)
        .grow(1.0)
        .center_y()
        .px(theme::ROW_PADDING)
        .gap(theme::ROW_GAP)
        .radius(theme::HORIZONTAL_TAB_RADIUS)
        .fill(if connected {
            theme.address_field.alpha(1.0)
        } else {
            theme.tab_active.alpha(1.0)
        })
        .child(icon(&icons::SITE_CONTROLS, theme::ICON).color(theme.icon))
        .child(
            text("Search or type a URL")
                .font(theme::row_type(false))
                .color(theme.text_muted)
                .nowrap(),
        );
    let mut navigation = row()
        .w_full()
        .center_y()
        .pl(theme::NAV_GAP)
        .gap(theme::NAV_GAP)
        .children(
            [&icons::BACK, &icons::FORWARD, &icons::RELOAD].map(|glyph| {
                el().size(theme::ICON_BUTTON, theme::ICON_BUTTON)
                    .center()
                    .child(
                        icon(glyph, theme::ICON)
                            .color(theme.icon)
                            .opacity(theme.disabled_opacity),
                    )
            }),
        )
        .child(field);
    if connected {
        navigation = navigation
            .py(theme::NAV_GAP)
            .fill(theme.tab_active.alpha(1.0));
    }
    let window = col()
        .absolute(theme::CLOSE_BUTTON, theme::ICON)
        .origin(0.0, 0.0)
        .scale(ZOOM)
        .size(
            2.0 * theme::HORIZONTAL_TAB_MAX,
            3.0 * theme::HORIZONTAL_STRIP_HEIGHT,
        )
        .radius(radius::LG)
        .child(strip)
        .child(navigation.pb(theme::NAV_GAP))
        .child(el().w_full().grow(1.0).fill(theme.page));
    frame(theme, window)
}

fn sidebar(
    theme: &Theme,
    side: SidebarSide,
    address: AddressBarPosition,
    style: PageStyle,
    tabs: El,
    split: bool,
) -> El {
    let top = address == AddressBarPosition::Toolbar;
    let rail = col()
        .w(if split { 9.0 * ROW } else { 5.0 * ROW })
        .h_full()
        .px(GAP)
        .children((!top).then(|| {
            row()
                .h(ROW)
                .center_y()
                .gap(INSET)
                .px(GAP)
                .child(controls(theme, theme::COMPACT_CLOSE_ICON))
                .child(icon(&icons::SIDEBAR, GLYPH).color(theme.icon))
        }))
        .children(
            (address == AddressBarPosition::Sidebar)
                .then(|| row().w_full().child(field(theme, "Search"))),
        )
        .child(tabs);
    let mut content = page(theme, style, split);
    if address == AddressBarPosition::CompactToolbar {
        content = content.child(
            row()
                .pin(Some(INSET), Some(INSET), Some(INSET), None)
                .padding(GAP)
                .radius(radius::MD)
                .fill(theme.window.alpha(1.0))
                .child(field(theme, "Search")),
        );
    }
    let body = match side {
        SidebarSide::Left => row().child(rail).child(content),
        SidebarSide::Right => row().child(content).child(rail),
    };
    corner(
        theme,
        col()
            .children(top.then(|| toolbar(theme, false)))
            .child(body.w_full().h(0.0).grow(1.0)),
        side,
    )
}

fn tabs(theme: &Theme) -> El {
    col()
        .w_full()
        .pt(GAP)
        .child(
            item(theme, &icons::PAGE, "New Tab")
                .w_full()
                .radius(radius::SM)
                .fill(theme.tab_active),
        )
        .child(item(theme, &icons::HISTORY, "History"))
        .child(item(theme, &icons::STAR, "Bookmarks"))
}

fn horizontal(theme: &Theme, compact: bool, tabs: El, style: PageStyle, split: bool) -> El {
    let strip = row()
        .w_full()
        .h(theme::HORIZONTAL_STRIP_HEIGHT)
        .px(INSET)
        .center_y()
        .gap(INSET)
        .child(controls(theme, theme::COMPACT_CLOSE_ICON))
        .child(tabs)
        .child(icon(&icons::PLUS, GLYPH).color(theme.icon))
        .children(compact.then(|| field(theme, "Search")));
    crop(
        theme,
        col()
            .child(strip)
            .children((!compact).then(|| toolbar(theme, false)))
            .child(below_toolbar(theme, style, split)),
    )
}

pub(super) fn layout_sketch(
    theme: &Theme,
    preset: &LayoutPreset,
    side: SidebarSide,
    style: PageStyle,
) -> El {
    match preset.tab_layout {
        TabLayout::Vertical => sidebar(theme, side, preset.address_bar, style, tabs(theme), false),
        TabLayout::Horizontal if preset.show_tab_strip_when_empty => horizontal(
            theme,
            false,
            item(theme, &icons::PAGE, "New Tab")
                .radius(radius::SM)
                .fill(theme.tab_active.alpha(1.0)),
            style,
            false,
        ),
        TabLayout::Horizontal if !preset.compact_tabs => crop(
            theme,
            col()
                .child(
                    row()
                        .center_y()
                        .px(INSET)
                        .gap(INSET)
                        .child(controls(theme, theme::COMPACT_CLOSE_ICON))
                        .child(toolbar(theme, false).w(0.0).grow(1.0)),
                )
                .child(below_toolbar(theme, style, false)),
        ),
        TabLayout::Horizontal => horizontal(
            theme,
            preset.compact_tabs,
            item(theme, &icons::PAGE, "")
                .radius(radius::SM)
                .fill(theme.tab_active.alpha(1.0)),
            style,
            false,
        ),
    }
}

pub(super) fn page_style_sketch(theme: &Theme, style: PageStyle) -> El {
    sidebar(
        theme,
        SidebarSide::Left,
        AddressBarPosition::Sidebar,
        style,
        tabs(theme),
        false,
    )
}

pub(super) fn sidebar_sketch(
    state: &AppState,
    theme: &Theme,
    side: SidebarSide,
    address: AddressBarPosition,
) -> El {
    sidebar(
        theme,
        side,
        address,
        state.settings.page_style,
        tabs(theme),
        false,
    )
}

pub(super) fn new_tab_sketch(state: &AppState, theme: &Theme, position: NewTabPosition) -> El {
    let new_tab = || item(theme, &icons::PLUS, "New Tab");
    let rail = col()
        .children((position == NewTabPosition::Top).then(new_tab))
        .child(
            item(theme, &icons::STAR, "Saved")
                .w_full()
                .radius(radius::SM)
                .fill(theme.tab_active),
        )
        .child(item(theme, &icons::HISTORY, "History"))
        .children((position == NewTabPosition::Bottom).then(new_tab));
    rail_sketch(state, theme, rail)
}

pub(super) fn sidebar_pinned_sketch(state: &AppState, theme: &Theme, grid: bool) -> El {
    let pins = [
        (&icons::STAR, "Saved"),
        (&icons::HISTORY, "History"),
        (&icons::DOWNLOAD, "Downloads"),
    ];
    let pinned = if grid {
        row().w_full().gap(GAP).children(pins.map(|(glyph, _)| {
            item(theme, glyph, "")
                .w(0.0)
                .grow(1.0)
                .justify_center()
                .radius(radius::SM)
                .fill(theme.address_field)
        }))
    } else {
        col()
            .w_full()
            .children(pins.map(|(glyph, label)| item(theme, glyph, label)))
    };
    let rail = col()
        .gap(GAP)
        .child(pinned)
        .child(el().w_full().h(1.0).fill(theme.separator))
        .child(
            item(theme, &icons::PAGE, "New Tab")
                .w_full()
                .radius(radius::SM)
                .fill(theme.tab_active),
        );
    rail_sketch(state, theme, rail)
}

/// A window's sidebar corner with `rail` as its tab list.
fn rail_sketch(state: &AppState, theme: &Theme, rail: El) -> El {
    let rail = rail.w(5.0 * ROW).h_full().px(GAP);
    let content = page(theme, state.settings.page_style, false);
    let body = match state.settings.sidebar_side {
        SidebarSide::Left => row().child(rail).child(content),
        SidebarSide::Right => row().child(content).child(rail),
    };
    corner(
        theme,
        col()
            .child(
                row()
                    .w_full()
                    .h(ROW)
                    .px(INSET)
                    .gap(INSET)
                    .center_y()
                    .child(controls(theme, theme::COMPACT_CLOSE_ICON))
                    .child(icon(&icons::SIDEBAR, GLYPH).color(theme.icon)),
            )
            .child(body.w_full().grow(1.0).h(0.0).pb(INSET)),
        state.settings.sidebar_side,
    )
    .h(HEIGHT + ROW)
}

pub(super) fn pinned_sketch(state: &AppState, theme: &Theme, full: bool) -> El {
    let pinned = row()
        .center_y()
        .gap(GAP)
        .child(item(
            theme,
            &icons::STAR,
            if full { "Bookmarks" } else { "" },
        ))
        .child(item(
            theme,
            &icons::HISTORY,
            if full { "History" } else { "" },
        ))
        .child(el().w(1.0).h(theme::ICON).fill(theme.separator))
        .child(
            item(theme, &icons::PAGE, "New Tab")
                .radius(radius::SM)
                .fill(theme.tab_active),
        );
    horizontal(
        theme,
        state.compact_tabs(),
        pinned,
        state.settings.page_style,
        false,
    )
}

pub(super) fn empty_address_sketch(state: &AppState, theme: &Theme, full_width: bool) -> El {
    crop(
        theme,
        col()
            .child(toolbar(theme, !full_width))
            .child(below_toolbar(theme, state.settings.page_style, false)),
    )
}

pub(super) fn hidden_sidebar_sketch(state: &AppState, theme: &Theme, keep_toolbar: bool) -> El {
    crop(
        theme,
        col()
            .children(keep_toolbar.then(|| toolbar(theme, false)))
            .child(below_toolbar(theme, state.settings.page_style, false)),
    )
}

pub(super) fn split_titles_sketch(state: &AppState, theme: &Theme, all: bool) -> El {
    let split = row()
        .center_y()
        .radius(radius::SM)
        .fill(theme.tab_active)
        .child(item(theme, &icons::HISTORY, "History"))
        .child(el().w(1.0).h(theme::ICON).fill(theme.separator))
        .child(item(
            theme,
            &icons::STAR,
            if all && !state.compact_tabs() {
                "Bookmarks"
            } else {
                ""
            },
        ));
    if state.horizontal_tabs() {
        horizontal(
            theme,
            state.compact_tabs(),
            split,
            state.settings.page_style,
            true,
        )
    } else {
        let tabs = col().w_full().pt(GAP).child(split.w_full()).child(item(
            theme,
            &icons::PAGE,
            "New Tab",
        ));
        sidebar(
            theme,
            state.settings.sidebar_side,
            state.settings.address_bar,
            state.settings.page_style,
            tabs,
            true,
        )
    }
}
