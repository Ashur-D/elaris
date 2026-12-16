// SPDX-License-Identifier: GPL-3.0-only

//! The window's interface: a sidebar beside the active tab's page. Each part is its own module;
//! colours and measurements live in `theme`.

mod bookmarks;
pub(crate) mod components;
pub(crate) mod customize;
mod downloads;
pub(crate) mod extensions;
mod feedback;
mod find;
pub(crate) mod focus_regions;
mod folder_close;
pub(crate) mod folder_style;
pub(crate) mod form_picker;
#[cfg(any(test, debug_assertions))]
pub(crate) mod gallery;
pub(crate) mod horizontal_tabs;
pub(crate) mod icons;
pub(crate) mod internal;
mod loading_bar;
mod look_picker;
mod mini;
mod omnibox;
mod page_dialog;
mod passkey_prompt;
pub(crate) mod passport;
pub(crate) mod peek;
pub(crate) mod performance_inspector;
pub(crate) mod permission_prompt;
pub(crate) mod press_ripple;
mod profile_editor;
pub(crate) mod profile_look;
mod prompt_card;
mod quit_dialog;
mod shortcuts_panel;
mod sidebar;
mod space_creator;
mod space_editor;
pub(crate) mod space_look;
mod tab_name;
mod tab_preview;
mod toast;
pub(crate) mod toolbar;
mod translate;
pub(crate) mod updates;
pub(crate) use sidebar::folder_panel::poll as poll_folder_panel;
pub(crate) use sidebar::hover::{
    dismiss as dismiss_tab_preview, displayed as displayed_tab_preview, poll as poll_tab_preview,
};
pub(crate) mod site_control_style;
pub(crate) mod site_permissions;
pub(crate) mod split_tabs;
pub(crate) mod tab_switcher;
pub(crate) mod theme;
pub(crate) mod viewport;
pub(crate) use viewport::menu::PageMenuState;

pub(crate) use downloads::{
    Shelf as DownloadsShelf, settle_shelf as settle_downloads_shelf, toggle as toggle_downloads,
};
pub(crate) use shortcuts_panel::toggle as toggle_shortcut_cheatsheet;
pub(crate) use sidebar::drag::{
    DragVisual, MoveResult as TabDragMoveResult, TabDragState, TabDropTarget,
};
pub(crate) use sidebar::header::settle_zoom_chip;
pub(crate) use sidebar::resize::{settle as settle_sidebar, widen as widen_sidebar};
pub(crate) use sidebar::{SidebarState, flip as flip_sidebar, toggle as toggle_sidebar};
pub(crate) use sidebar::{settle_copy_link, settle_peek as settle_sidebar_peek};
pub(crate) use site_permissions::settle_site_action;
pub(crate) use theme::{TAB_REORDER_MOTION, WINDOW_MIN_SIZE, traffic_lights_origin};

use elaris_ui::SystemMaterial;
use elaris_ui::{Cx, El, MotionSource, col, row};

use crate::app::AppState;
use elaris_core::appearance::GlassStyle;

/// Paints the header over the sidebar and the page it comes before in the tree.
const HEADER_PAINT_ORDER: i16 = 1;

/// The focus key of the page viewport.
pub(crate) const VIEWPORT: &str = "viewport";
pub(crate) const HISTORY_SEARCH: &str = "history-search";
pub(crate) const HISTORY_SCROLL: &str = "history-scroll";
pub(crate) const TASK_MANAGER_SEARCH: &str = "task-manager-search";
pub(crate) const DOWNLOADS_SCROLL: &str = "downloads-scroll";
pub(crate) const DOWNLOADS_SEARCH: &str = "downloads-search";
pub(crate) const BOOKMARKS_SEARCH: &str = "bookmarks-search";
pub(crate) const BOOKMARKS_SCROLL: &str = "bookmarks-scroll";
pub(crate) const TASK_MANAGER_SCROLL: &str = "task-manager-scroll";
pub(crate) const FIND_INPUT: &str = "find-input";
#[cfg(target_os = "macos")]
pub(crate) use sidebar::tabs::floating_drag_preview;
#[cfg(test)]
pub(crate) use sidebar::tabs::folder_icon_open;
pub(crate) use theme::FIND_MOTION;

pub(crate) fn view(state: &AppState, cx: &mut Cx<AppState>) -> El {
    #[cfg(elaris_ui = "macos")]
    crate::platform::macos::menu::refresh(state);
    state.system_reduced_motion.set(cx.system_reduced_motion());
    theme::follow_compositor_blur(cx.window_backdrop_supported(elaris_ui::WindowBackdrop::Blur));
    // `./elaris run --ui --gallery`: the component sheet in place of the browser, for UI work.
    #[cfg(debug_assertions)]
    if gallery::requested() {
        return gallery::view(state, cx);
    }
    if state.is_mini() {
        return mini::view(state, cx);
    }
    theme::follow_system_contrast(cx.system_increased_contrast());
    let theme = theme::for_settings(&state.settings, cx.system_dark());
    let dark = theme.dark;
    if state.settings.reduce_motion {
        cx.reduced_motion(true);
    }
    // Return activates a focused button, as it does in every other browser's chrome.
    cx.press_on_return();
    let reduced_motion = cx.is_reduced_motion();
    state.browser.note_scale(cx.env().scale);
    state.browser.note_dark(dark);
    let (light_selection, dark_selection) =
        theme::page_selection_colors(state.settings.accent_color);
    state
        .browser
        .note_selection_colors(light_selection, dark_selection);
    crate::platform::note_page_backdrop(
        state
            .browser
            .active_tab()
            .filter(|tab| !tab.is_internal())
            .map_or(theme.page, |tab| tab.surface.background_or(theme.page)),
    );
    let mut overlays = Vec::new();

    let fullscreen = state.browser.fullscreen_tab().is_some();
    let horizontal = state.horizontal_tabs();
    #[cfg(elaris_ui = "macos")]
    cx.set_titlebar(theme::native_titlebar(
        if horizontal {
            theme::HORIZONTAL_STRIP_HEIGHT
        } else {
            theme::HEADER_HEIGHT
        },
        sidebar::peek_controls_inset(state),
    ));
    let window_size = cx
        .layout_size("window")
        .unwrap_or([WINDOW_MIN_SIZE.0, WINDOW_MIN_SIZE.1]);
    #[cfg(not(elaris_ui = "linux"))]
    let titlebar_inset = cx.titlebar_inset();
    #[cfg(elaris_ui = "linux")]
    let titlebar_inset = 0.0;
    let mut window = toolbar::track_drags(
        state,
        window_surface(state, &theme, horizontal, cx.env().scale),
    );
    if !horizontal {
        window = sidebar::observe_edges(window, state, window_size);
    }
    if fullscreen {
        window = window.child(viewport::view(state, &theme, &mut overlays, reduced_motion));
    } else if horizontal {
        window = window
            .child(horizontal_tabs::view(
                state,
                cx,
                &theme,
                &mut overlays,
                reduced_motion,
            ))
            .children(bookmarks::bar(state, &theme, &mut overlays, window_size[1]))
            .child(viewport::view(state, &theme, &mut overlays, reduced_motion));
    } else {
        let sidebar = sidebar::view(state, cx, &theme, &mut overlays, reduced_motion);
        let page = viewport::view(state, &theme, &mut overlays, reduced_motion);
        let header = sidebar::header::shown(state)
            .then(|| sidebar::header::view(state, &theme, cx, &mut overlays, reduced_motion));
        // First in the tree, so Tab and screen readers meet the browser controls before the tabs
        // and the page; `paint_order` keeps them drawn over both.
        window = window.children(header.map(|header| header.paint_order(HEADER_PAINT_ORDER)));
        window = if state.sidebar_on_right() {
            window.child(page).child(sidebar)
        } else {
            window.child(sidebar).child(page)
        };
        if state.sidebar.collapsed {
            window = window.child(sidebar::peek(
                state,
                cx,
                &theme,
                window_size,
                titlebar_inset,
                &mut overlays,
                reduced_motion,
            ));
        } else {
            let window_width = cx.layout_size("window").map_or(0.0, |size| size[0]);
            window = window.child(sidebar::resize::handle(state, window_width));
        }
    }
    // Once per frame: the docked and the floating sidebar both draw the tab list while it closes.
    if !fullscreen {
        sidebar::tabs::drag_overlay(state, &theme, &mut overlays, reduced_motion);
    }
    if state.browser.peek.is_some() {
        window = window.child(peek::backdrop(&theme));
    }
    window = window.child(peek::layer(state, &theme, reduced_motion));
    let show_panels = state.browser.peek.is_none() && state.tab_switcher.is_none();
    if show_panels
        && let Some(find) = find::view(state, &theme, reduced_motion, viewport::page_origin(state))
    {
        overlays.push(find);
    }
    overlays.extend(tab_preview::view(state, cx, &theme, reduced_motion));
    overlays.extend(sidebar::folder_panel::view(
        state,
        cx,
        &theme,
        reduced_motion,
    ));
    viewport::menu::view(state, &theme, &mut overlays, window_size[1]);
    sidebar::tabs::context_menu(state, &theme, &mut overlays, window_size[1]);
    overlays.extend(tab_name::card(state, cx, &theme));
    #[cfg(elaris_ui = "macos")]
    customize::screen_anchor(state, &mut overlays, window_size);
    #[cfg(not(elaris_ui = "macos"))]
    customize::view(state, &theme, &mut overlays, window_size, reduced_motion);
    sidebar::header::history_menu(state, &theme, &mut overlays, window_size[1]);
    sidebar::header::reload_menu(state, &theme, &mut overlays, window_size[1]);
    let height = cx
        .layout_size("window")
        .map_or(WINDOW_MIN_SIZE.1, |size| size[1]);
    overlays.extend(tab_switcher::view(
        state,
        cx,
        &theme,
        height,
        reduced_motion,
    ));
    overlays.extend(toast::view(state, &theme, window_size[0], reduced_motion));
    #[cfg(not(elaris_ui = "macos"))]
    site_permissions::view(state, &theme, &mut overlays, reduced_motion);
    overlays.extend(permission_prompt::view(
        state,
        &theme,
        viewport::page_origin(state),
    ));
    form_picker::view(state, &theme, &mut overlays, reduced_motion, window_size[1]);
    page_dialog::view(state, &theme, &mut overlays);
    folder_style::view(state, cx, &theme, &mut overlays);
    folder_close::view(state, &theme, &mut overlays);
    profile_editor::view(state, &theme, &mut overlays);
    space_editor::view(state, &theme, &mut overlays);
    feedback::view(state, &theme, &mut overlays);
    quit_dialog::view(state, &theme, &mut overlays);
    // These panels are the last children of the base window. AppKit draws hosted glass
    // above the entire Metal layer, so a menu, prompt or other kit overlay must win.
    if show_panels {
        let frontmost = overlays.is_empty();
        if !state.inline_omnibox()
            && let Some(overlay) =
                omnibox::view(state, cx, &theme, height, reduced_motion, frontmost)
        {
            window = window.child(overlay);
        } else if let Some(overlay) =
            shortcuts_panel::view(state, &theme, window_size[1], reduced_motion)
        {
            window = window.child(overlay);
        } else if let Some(overlay) =
            downloads::view(state, cx, &theme, height, reduced_motion, frontmost)
        {
            window = window.child(overlay);
        }
    }
    let (hover_enter, hover_exit) = if reduced_motion {
        (elaris_ui::Anim::INSTANT, elaris_ui::Anim::INSTANT)
    } else {
        (theme::HOVER_ENTER, theme::HOVER_EXIT)
    };
    elaris_ui_kit::root(
        window
            .diagnostic_animation_source(MotionSource::BrowserChrome)
            .hover_motion_within(hover_enter, hover_exit),
        overlays,
    )
}

/// The window's background, glass included, laid out as a column or a row.
fn window_surface(state: &AppState, theme: &theme::Theme, vertical: bool, scale: f32) -> El {
    let mut window = if vertical { col() } else { row() }
        .key("window")
        .w_full()
        .h_full();
    let glass_enabled = theme::glass(&state.settings);
    // macOS glass replaces the fill, while compositor blur keeps it as a tint. The "window-tint"
    // layer already tints the glass, so only the fallback fill stays here.
    window = window.fill(if glass_enabled && !cfg!(elaris_ui = "macos") {
        elaris_ui::Color::TRANSPARENT
    } else {
        theme.window
    });
    if glass_enabled {
        window = window.system_material(glass_material(state.settings.glass_style));
    }
    // Keep the effect layers mounted as their settings change. Stable children let the renderer
    // update their opacity in place instead of rebuilding the window's content tree.
    window
        .child(
            elaris_ui::el()
                .key("window-frost")
                .absolute(0.0, 0.0)
                .w_full()
                .h_full()
                .opacity(if glass_enabled && theme::frosts(&state.settings) {
                    f32::from(state.settings.tint_opacity) / 100.0
                } else {
                    0.0
                })
                .system_material(SystemMaterial::Popover),
        )
        .child(
            elaris_ui::el()
                .key("window-tint")
                .absolute(0.0, 0.0)
                .w_full()
                .h_full()
                .opacity(if glass_enabled { 1.0 } else { 0.0 })
                .fill(theme.window),
        )
        .children(sidebar::spaces::tint(state))
        .child(components::grain::layer(
            state.settings.grain_enabled,
            state.settings.grain,
            scale,
        ))
}

pub(crate) fn glass_material(style: GlassStyle) -> SystemMaterial {
    match style {
        GlassStyle::Frosted => SystemMaterial::Popover,
        GlassStyle::Liquid => SystemMaterial::Glass,
    }
}
