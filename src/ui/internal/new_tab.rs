// SPDX-License-Identifier: GPL-3.0-only

//! The New Tab page and the empty window share a backdrop and a default-browser prompt.

use crate::app::{AppState, DefaultBrowserBanner};
use crate::ui::{
    components::widgets,
    icons,
    theme::{self, Theme},
    window,
};
use elaris_ui::tok::space;
use elaris_ui::{Color, El, Pixels, Transition, col, el, icon, row, text};
use elaris_ui_kit::{Button, ButtonVariant, IconButton, IconButtonVariant};

pub(in crate::ui) fn blank_page(state: &AppState, theme: &Theme) -> El {
    let mut page = el().key("new-tab-page").w_full().h_full();
    let [width, height] =
        elaris_ui::memo::layout_size("new-tab-page").unwrap_or_else(|| window::size(state));
    if let Some(wash) = theme.wash {
        page = page
            .transition(Transition::none())
            .center()
            .child(corner(width, height, [0.0, 1.03], 0.91, wash.home[1]))
            .child(corner(width, height, [1.0, 0.0], 0.96, wash.home[0]))
            .children((!state.browser.private).then(|| planet(width.min(height) * 0.3)));
    }
    if !state.browser.private
        && !state.is_mini()
        && width >= theme::DEFAULT_BROWSER_BANNER_MIN_WIDTH
        && let Some(banner) = state.default_browser_banner
    {
        page = page.child(default_browser(state, theme, banner, width));
    }
    page
}

fn corner(width: f32, height: f32, center: [f32; 2], scale: f32, color: Color) -> El {
    el().absolute(0.0, 0.0)
        .w_full()
        .h_full()
        .radial_gradient(
            center,
            [width * scale, height * scale],
            [(0.0, color), (1.0, color.alpha(0.0))],
        )
        .inert()
        .a11y_hidden()
}

fn default_browser(
    state: &AppState,
    theme: &Theme,
    banner: DefaultBrowserBanner,
    width: f32,
) -> El {
    let (message, secondary, primary) = match banner {
        DefaultBrowserBanner::Offer => (
            "Elaris works best as your default browser",
            Button::new("Try it for a week")
                .help("Make Elaris your default. After seven days, choose whether to keep it or switch back.")
                .on_press(AppState::try_default_browser),
            Button::new("Set Elaris as default").on_press(AppState::make_default_browser),
        ),
        DefaultBrowserBanner::Review => (
            "Your week with Elaris is up",
            Button::new("Switch back")
                .help("Restore your previous default browser")
                .on_press(AppState::restore_default_browser),
            Button::new("Keep Elaris").on_press(AppState::keep_default_browser),
        ),
    };
    let mut kit = theme.kit(theme.internal_page);
    kit.c.border_muted = theme.separator;
    kit.c.bg_button_neutral = theme.overlay_control;
    let primary = primary.build(&kit).key("default-browser-primary");
    let muted = if theme.text_muted == theme.text {
        theme.text
    } else {
        theme.text_muted.alpha(0.8)
    };
    kit.c.text_base = muted;
    kit.c.icon_muted = muted;
    let message = state.default_browser_error.as_deref().unwrap_or(message);
    let copy = row()
        .center_y()
        .gap(space::S2)
        .child(
            icon(&icons::PLANET, theme::ICON)
                .color(muted)
                .opacity(0.65)
                .a11y_hidden(),
        )
        .child(
            text(message)
                .font(kit.ty.ui_medium)
                .color(muted)
                .min_w(0.0)
                .truncate()
                .help(message),
        );
    let actions = row()
        .center_y()
        .gap(space::S3)
        .child(
            secondary
                .variant(ButtonVariant::Outline)
                .build(&kit)
                .key("default-browser-secondary"),
        )
        .child(primary);
    let close = IconButton::new(&icons::CLOSE)
        .variant(IconButtonVariant::GhostMuted)
        .help("Dismiss until next launch")
        .on_press(AppState::dismiss_default_browser)
        .build(&kit)
        .key("default-browser-dismiss");
    let compact = width < theme::PAGE_READING_WIDTH;
    let inset = if compact { space::S3 } else { space::S6 };
    let content = if compact {
        col()
            .gap(space::S2)
            .child(
                row()
                    .center_y()
                    .justify_between()
                    .child(copy.min_w(0.0))
                    .child(close),
            )
            .child(actions.justify_end())
    } else {
        row()
            .center_y()
            .gap(space::S3)
            .child(copy.min_w(0.0).grow(1.0))
            .child(actions)
            .child(close)
    };
    content
        .key("default-browser-banner")
        .pin(Some(inset), None, Some(inset), Some(space::S3))
}

fn planet(width: f32) -> El {
    thread_local! {
        static LOGO: Pixels = elaris_ui::image::svg_rgba(
            include_bytes!("../../../assets/brand-kit/monotone-planet.svg"), 512,
        )
        .map(|(w, h, bytes)| Pixels::from_rgba(w, h, bytes))
        .unwrap_or_else(|_| Pixels::new());
    }
    let width = width.min(164.0);
    LOGO.with(|image| {
        el().key("new-tab-planet")
            .size(width, width * 779.0 / 1146.0)
            .pixels(image)
            .opacity(0.08)
            .inert()
            .a11y_hidden()
    })
}

pub(super) fn view(cx: &mut super::PageContext) -> El {
    let page = blank_page(cx.state, cx.theme);
    if !cx.state.browser.private {
        return page;
    }
    let detail = "Pages you visit here won’t appear in History. Bookmarks and downloaded files stay on this device.";
    page.center().child(widgets::message(
        &icons::LOCK,
        "Private browsing",
        detail,
        cx.theme,
    ))
}
