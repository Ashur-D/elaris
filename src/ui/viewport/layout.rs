// SPDX-License-Identifier: GPL-3.0-only

//! Lays out the viewport's panes: one page, two side by side, or a grid, with the add-pane button.

use super::arrange;
use super::divider::{divider, grid_divider, live_divider};
use super::overlay::{header_above_page, indicator, labeled_indicator};
use super::page::page;
use super::panes::DropPreview;
use super::picker;
use crate::app::AppState;
use crate::browser::split;
use crate::tab::TabId;
use crate::ui::theme::{self, Theme};
use elaris_ui::{El, el};

/// The container's padding holds the page in from the window's edges, the sidebar being the
/// edge it sits against; the page's own element clips to rounded corners and takes input in the page's
/// coordinates.
pub(crate) fn view(
    state: &AppState,
    theme: &Theme,
    overlays: &mut Vec<El>,
    reduced_motion: bool,
) -> El {
    let compact = state.compact_toolbar() && state.browser.fullscreen_tab().is_none();
    let top_padding = if !compact && header_above_page(state) {
        theme::HEADER_HEIGHT
    } else {
        state.page_inset()
    };
    let fullscreen = state.browser.fullscreen_tab().is_some();
    let top_padding = if fullscreen { 0.0 } else { top_padding };
    let horizontal = state.horizontal_tabs();
    let right = state.sidebar_on_right();
    let inset = if fullscreen {
        0.0
    } else if horizontal {
        state.page_inset().min(theme::HORIZONTAL_VIEWPORT_INSET)
    } else {
        state.page_inset()
    };
    let radius = if fullscreen { 0.0 } else { state.page_radius() };
    let viewport = if compact {
        elaris_ui::col()
    } else {
        elaris_ui::row()
    }
    .key("viewport-container")
    .diagnostic_animation_source(elaris_ui::MotionSource::Viewport)
    .grow(1.0)
    // Its size comes from the window, never from the frame inside: otherwise the last
    // frame holds it open and a narrower window never reaches the page.
    .min_w(0.0)
    .min_h(0.0)
    // With the sidebar hidden, the page sits below the header and in from the left edge too.
    .pt(if horizontal {
        crate::ui::bookmarks::horizontal_page_gap(state)
    } else {
        top_padding
    })
    .pl(if horizontal || state.sidebar.collapsed || right {
        inset
    } else {
        0.0
    })
    .pr(if right && !state.sidebar.collapsed {
        0.0
    } else {
        inset
    })
    .pb(inset);
    let viewport = if horizontal {
        viewport.w_full().h(0.0)
    } else {
        viewport.h_full()
    };
    if state.toolbar_customize.is_some() && !fullscreen {
        return viewport.child(crate::ui::toolbar::workbench(state, theme, overlays));
    }
    let panes = state.browser.visible_tabs();
    let preview = state.split_preview;
    let split = state.browser.displayed_split();
    let layout = elaris_ui::row()
        .key("page-layout")
        .scale(if state.browser.peek.is_some() {
            theme::PEEK_BACKGROUND_SCALE
        } else {
            1.0
        })
        .w_full()
        .h_full()
        .min_w(0.0)
        .on_layout_tx(|state: &mut AppState, rect, tx| {
            if state.split_rect == rect {
                tx.live_only();
            } else {
                // Refresh chrome that depends on the measured pane geometry.
                tx.wake_after(std::time::Duration::ZERO);
            }
            state.split_rect = rect;
            state.browser.set_viewport([rect[2], rect[3]]);
        });
    // One stationary clip owns all four corners. Rounding the moving surface
    // separately exposes a second antialiased edge against the toolbar.
    let shared_clip = compact
        && split.is_none()
        && !matches!(preview, Some(DropPreview::Side(_)))
        && state
            .browser
            .active_tab()
            .is_some_and(|tab| !tab.is_internal());
    let (viewport, layout, panel) = if compact {
        let background = state
            .browser
            .active_tab()
            .filter(|tab| !tab.is_internal())
            .map_or(theme.internal_page, |tab| {
                tab.surface.toolbar_background(theme.page)
            });
        let reserved = theme::COMPACT_TOOLBAR_HEIGHT - super::overlay::toolbar_overlap(state);
        let strip = el()
            .key("compact-toolbar-background")
            .w_full()
            .h(theme::COMPACT_TOOLBAR_HEIGHT);
        let layout = layout.h(0.0).grow(1.0).min_h(0.0);
        if shared_clip {
            let strip = strip.absolute(0.0, 0.0).paint_order(1).inert();
            let strip = if reserved < theme::COMPACT_TOOLBAR_HEIGHT {
                #[cfg(target_os = "macos")]
                let strip = strip
                    .radius(radius)
                    .continuous_corners()
                    .system_material(elaris_ui::SystemMaterial::Toolbar);
                #[cfg(not(target_os = "macos"))]
                let strip = strip.backdrop_blur(theme::OMNIBOX_BACKDROP_BLUR);
                // Native materials clear their own fill to reveal AppKit's blur.
                strip.child(
                    el().w_full()
                        .h_full()
                        .fill(background.alpha(theme::COMPACT_TOOLBAR_TINT))
                        .inert(),
                )
            } else {
                strip
            };
            let panel = elaris_ui::col()
                .key("compact-toolbar-fill")
                .w_full()
                .h_full()
                .min_h(0.0)
                .continuous_corners()
                .clip_rounded(radius)
                .fill(background)
                .pt(reserved)
                .child(strip);
            (viewport, layout, Some(panel))
        } else {
            let strip = strip.child(
                el().key("compact-toolbar-fill")
                    .w_full()
                    .h(theme::COMPACT_TOOLBAR_HEIGHT)
                    .corners([radius, radius, 0.0, 0.0])
                    .continuous_corners()
                    .fill(background)
                    .inert(),
            );
            (viewport.child(strip), layout, None)
        }
    } else {
        (viewport, layout, None)
    };
    let wrap = |id: Option<TabId>, side: usize, weight: f32, child: El| {
        let internal = id
            .and_then(|id| state.browser.tab(id))
            .is_some_and(crate::tab::Tab::is_internal);
        let themed_background = internal || id.is_none();
        let radius = if shared_clip { 0.0 } else { radius };
        let pane = el()
            .key(wrapper_key(id, side))
            .w(0.0)
            .grow(weight)
            .min_w(0.0)
            .h_full()
            .min_h(0.0)
            .fill(if themed_background {
                theme.internal_page
            } else {
                theme.page
            })
            .radius(radius)
            // A page replaces another at once, as in a tab switch. An animated update, such as
            // the sidebar rows closing, must not fade the old pane out and the new one in.
            .transition(elaris_ui::Transition::none());
        let surface = id
            .and_then(|id| state.browser.tab(id))
            .filter(|tab| !tab.is_internal())
            .map(|tab| &tab.surface);
        let (mut pane, continuous) = pane_content(pane, child, surface, radius, theme);
        if compact && themed_background && split.is_none() {
            let corners = [0.0, 0.0, radius, radius];
            pane = pane.corners(corners).clip_corners(corners);
        }
        if let Some(tab) = id.and_then(|id| state.browser.tab(id)) {
            let key = wrapper_key(id, side);
            let mut prompt = crate::ui::permission_prompt::passkey_pane(state, tab, theme, &key);
            prompt.extend(crate::ui::page_dialog::pane(state, tab, theme, &key));
            if !prompt.is_empty() {
                pane = pane.child(
                    el().pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0))
                        .clip_rounded(radius)
                        .children(prompt),
                );
            }
        }
        if !horizontal
            && split.is_some()
            && id.is_some()
            && id == state.browser.active_tab().map(crate::tab::Tab::id)
        {
            let border = el()
                .key("focused-pane-border")
                .pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0))
                .radius(radius)
                .border(1.5, theme.accent.alpha(0.7))
                .inert()
                .a11y_hidden();
            pane = pane.child(if continuous {
                border.continuous_corners()
            } else {
                border
            });
        }
        pane
    };
    let preview_pane = || wrap(None, 1, 1.0, indicator(theme, radius));
    let preview_side = match preview {
        Some(DropPreview::Side(side)) => Some(side),
        _ => None,
    };
    // A split's row over the page lights the whole page, which that split would replace.
    let page_preview = (preview == Some(DropPreview::Page)).then(|| {
        let [_, _, width, height] = state.split_rect;
        indicator(theme, radius)
            .key("page-drop-preview")
            .absolute(0.0, 0.0)
            .size(width, height)
    });
    let Some(split) = split else {
        let page = wrap(
            panes[0],
            0,
            1.0,
            page(state, theme, overlays, reduced_motion, 0),
        );
        let layout = match preview_side {
            Some(0) => layout
                .child(preview_pane())
                .child(divider(state, false, theme))
                .child(page),
            Some(1) => layout
                .child(page)
                .child(divider(state, false, theme))
                .child(preview_pane()),
            _ => layout.child(page),
        };
        let layout = layout.children(page_preview);
        return viewport.child(match panel {
            Some(panel) => panel.child(layout),
            None => layout,
        });
    };
    let append_preview = (preview_side == Some(panes.len())).then(|| {
        let [_, _, width, height] = state.split_rect;
        let [x, y, w, h] = split
            .grown()
            .pane_rect([0.0, 0.0, width, height], panes.len());
        labeled_indicator(theme, radius, "Add Pane")
            .key("split-add-preview")
            .absolute(x, y)
            .size(w, h)
            .border(2.0, theme.focus)
    });
    // A tab dropped on a pane replaces the tab it shows.
    let pane_child = |state: &AppState, overlays: &mut Vec<El>, side: usize| {
        let Some(id) = panes[side] else {
            return picker::view(state, theme, side);
        };
        let child = page(state, theme, overlays, reduced_motion, side);
        if preview_side != Some(side) {
            return child;
        }
        let label = state.browser.tab(id).map_or("", |tab| tab.label());
        child.child(
            labeled_indicator(theme, radius, &format!("Replace {label}")).pin(
                Some(0.0),
                Some(0.0),
                Some(0.0),
                Some(0.0),
            ),
        )
    };
    arrange::card(state, theme, overlays);
    let arranging = arrange::preview(state, &split, theme, radius, reduced_motion);
    let rows = split.row_ranges();
    // Flex weights that reproduce the panes' whole-pixel rects, so page and engine agree. They
    // stay raw sizes: Taffy mishandles grow factors that sum to just under one.
    let rects: Vec<_> = (0..panes.len())
        .map(|side| split.pane_rect(state.split_rect, side))
        .collect();
    let share = |sizes: &mut dyn Iterator<Item = f32>, size: f32, count: usize| {
        let total: f32 = sizes.sum();
        if total > 0.0 {
            size
        } else {
            1.0 / count as f32
        }
    };
    if rows.len() == 1 && split.pane_count == 2 {
        let mut layout = layout;
        for (side, id) in panes.iter().copied().enumerate() {
            let child = pane_child(state, overlays, side);
            let weight = share(&mut rects.iter().map(|rect| rect[2]), rects[side][2], 2);
            if side == 1 {
                layout = layout.child(live_divider(state, theme));
            }
            layout = layout.child(wrap(id, side, weight, child));
        }
        if let Some(button) = add_split_pane_button(state, theme) {
            layout = layout.child(button);
        }
        return viewport.child(
            layout
                .children(arranging)
                .children(append_preview)
                .children(page_preview),
        );
    }
    let mut grid = elaris_ui::col()
        .key("split-grid")
        .w_full()
        .h_full()
        .min_h(0.0)
        .gap(split::DIVIDER);
    let row_count = rows.len();
    let row_heights: Vec<_> = rows.iter().map(|range| rects[range.start][3]).collect();
    for (row_index, range) in rows.into_iter().enumerate() {
        let start = range.start;
        let row_rects = &rects[range.clone()];
        let row_panes = &panes[range];
        let mut grid_row = elaris_ui::row()
            .key(format!("split-grid-row-{row_index}"))
            .w_full()
            .h(0.0)
            .min_h(0.0)
            .grow(share(
                &mut row_heights.iter().copied(),
                row_heights[row_index],
                row_count,
            ));
        for (column, id) in row_panes.iter().copied().enumerate() {
            let side = start + column;
            let child = pane_child(state, overlays, side);
            let count = row_panes.len();
            let weight = share(
                &mut row_rects.iter().map(|rect| rect[2]),
                row_rects[column][2],
                count,
            );
            if column == 1 {
                grid_row = grid_row.child(grid_divider(state, row_index, count, theme));
            } else if column > 1 {
                grid_row = grid_row.child(el().w(split::DIVIDER).inert());
            }
            grid_row = grid_row.child(wrap(id, side, weight, child));
        }
        grid = grid.child(grid_row);
    }
    let mut layout = layout.child(grid);
    if let Some(button) = add_split_pane_button(state, theme) {
        layout = layout.child(button);
    }
    viewport.child(
        layout
            .children(arranging)
            .children(append_preview)
            .children(page_preview),
    )
}

#[cfg_attr(not(target_os = "macos"), allow(unused_variables))]
fn pane_content(
    pane: El,
    child: El,
    surface: Option<&crate::engine::Surface>,
    radius: f32,
    theme: &Theme,
) -> (El, bool) {
    #[cfg(any(target_os = "macos", target_os = "linux"))]
    // The surface cuts a hole in the pane, so it waits for the first frame; until then the
    // pane's own fill shows rather than the window behind it.
    if let Some(gpu) = surface
        .filter(|surface| surface.frames() > 0)
        .and_then(|surface| surface.gpu.as_ref())
        .filter(|gpu| !gpu.shows_bitmap())
    {
        #[cfg(target_os = "macos")]
        gpu.set_layer_background(
            surface
                .map_or(theme.page, |surface| surface.background_or(theme.page))
                .premul_srgb(1.0),
        );
        // A native surface already clips to its own radius. An additional rounded
        // clip multiplies its edge coverage and leaves dark fringes along the cutout.
        return (
            anchored_frame(pane.native_surface(gpu.native(), elaris_ui::SurfaceFit::Fill))
                .child(child.clip_rounded(radius)),
            false,
        );
    }
    let pane = pane.continuous_corners().clip_rounded(radius);
    let content = match surface {
        #[cfg(any(target_os = "macos", target_os = "linux"))]
        Some(surface) if surface.gpu.as_ref().is_some_and(|gpu| !gpu.shows_bitmap()) => {
            pane.child(child)
        }
        Some(surface) => {
            let frame = el()
                .key("page-pixels-surface")
                .pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0))
                .inert()
                .pixels_fit(&surface.pixels, elaris_ui::SurfaceFit::Fill);
            pane.fill(surface.background_or(theme.page))
                .child(anchored_frame(frame))
                .child(child)
        }
        None => pane.child(child),
    };
    (content, true)
}

/// Keep the last paint at device scale while Ladybird catches up with the pane.
/// Peek uses its own scaled surface for the card animation.
fn anchored_frame(frame: El) -> El {
    frame
        .surface_anchor(elaris_ui::Align::Start, elaris_ui::Align::Start)
        .surface_unscaled(true)
}

fn add_split_pane_button(state: &AppState, theme: &Theme) -> Option<El> {
    let split = state.browser.displayed_split()?;
    let room = split.pane_count < state.browser.split_view_limit.min(split::MAX_PANES);
    (room && !split.panes().contains(&None)).then(|| {
        crate::ui::components::controls::floating_icon_button(
            "add-split-pane",
            "Add Pane",
            &crate::ui::icons::PLUS,
            theme::ICON_BUTTON,
            theme,
        )
        .pin(
            None,
            Some(theme::VIEWPORT_INSET),
            Some(theme::VIEWPORT_INSET),
            None,
        )
        .on_press_tx(|state: &mut AppState, tx| state.add_split_pane(false, tx))
    })
}

fn wrapper_key(id: Option<TabId>, side: usize) -> String {
    id.map_or_else(
        || format!("empty-web-pane-{side}"),
        |id| format!("web-pane-{}", id.raw()),
    )
}
