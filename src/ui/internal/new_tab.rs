// SPDX-License-Identifier: GPL-3.0-only

//! Ordinary tabs stay blank. Private tabs explain what persists.

use crate::app::AppState;
use crate::ui::{components::widgets, icons, theme::Theme, window};
use elaris_ui::{Color, El, Pixels, Transition, el};

pub(in crate::ui) fn blank_page(state: &AppState, theme: &Theme) -> El {
    let page = el().key("new-tab-page").w_full().h_full();
    let Some(wash) = theme.wash else {
        return page;
    };
    let [width, height] =
        elaris_ui::memo::layout_size("new-tab-page").unwrap_or_else(|| window::size(state));
    let corner = |center, scale: f32, color: Color| {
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
    };
    page.transition(Transition::none())
        .center()
        .child(corner([0.0, 1.03], 0.91, wash.home[1]))
        .child(corner([1.0, 0.0], 0.96, wash.home[0]))
        .children((!state.browser.private).then(|| planet(width.min(height) * 0.3)))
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
