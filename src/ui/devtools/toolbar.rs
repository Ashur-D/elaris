// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use crate::ui::components::controls::icon_button_style;
use elaris_ui_kit::SegmentedControl;

fn tabs(cx: &mut Cx<AppState>, id: TabId, theme: &Theme, panel: Panel, width: f32) -> El {
    let fallback = SegmentedControl::new(&["Elements", "Console", "Sources"], Some(panel as usize))
        .width(Some(width))
        .label("Developer tools")
        .on_pick(move |s: &mut AppState, index, _| switch(s, id, index))
        .build(&theme.kit(theme.overlay_panel));
    #[cfg(all(target_os = "macos", elaris_ui = "macos"))]
    {
        let fallback = row().center().child(fallback);
        let view =
            elaris_ui::SwiftView::custom("DevToolsTabs", (panel as usize).to_string(), fallback)
                .color_scheme(theme.glass_scheme());
        cx.native_view("devtools-tabs", view)
            .size(width, 40.0)
            .on_native_message(move |s: &mut AppState, message| {
                if let Ok(index) = message.parse() {
                    switch(s, id, index);
                }
            })
    }
    #[cfg(not(all(target_os = "macos", elaris_ui = "macos")))]
    {
        let _ = cx;
        fallback.key("devtools-tabs")
    }
}

pub(super) fn header(
    cx: &mut Cx<AppState>,
    id: TabId,
    state: &State,
    theme: &Theme,
    width: f32,
) -> El {
    let action = |key, label, icon| {
        icon_button_style(key, label, icon, 26.0, theme)
            .press_scale(1.0)
            .press_motion(Anim::INSTANT, Anim::INSTANT)
    };
    let toggle = action(
        "devtools-pick",
        "Select an element on the page",
        &icons::INSPECT,
    )
    .fill(if state.picking {
        theme.selection
    } else {
        theme.overlay_panel
    })
    .on_press_tx(move |s: &mut AppState, tx| {
        switch(s, id, 0);
        let t = tools(s, id);
        t.picking = !t.picking;
        t.hover = 0;
        s.browser.inspect(id, Command::Clear);
        tx.focus(viewport::page_focus_key(&s.browser), false);
    });
    let refresh = action("devtools-refresh", "Refresh inspector", &icons::RELOAD).on_press(
        move |s: &mut AppState| {
            let t = tools(s, id);
            t.error = None;
            let command = match (t.document, t.panel) {
                (0, _) => Command::Open { context: false },
                (_, Panel::Sources) => Command::Sources,
                _ => Command::Refresh,
            };
            s.browser.inspect(id, command);
        },
    );
    let close = action("devtools-close", "Close developer tools", &icons::CLOSE).on_press_tx(
        move |s: &mut AppState, tx| {
            tx.instant();
            s.browser.toggle_devtools(id, false);
            tx.focus(viewport::page_focus_key(&s.browser), false);
        },
    );
    let roomy = width >= 370.0;
    let w = (width - if roomy { 138.0 } else { 80.0 }).min(242.0);
    let actions = || row().w(0.0).grow(1.0).center_y().gap(space::S1);
    row()
        .w_full()
        .h(40.0)
        .center_y()
        .px(space::S2)
        .gap(space::S1)
        .child(actions().child(toggle))
        .child(tabs(cx, id, theme, state.panel, w).animated_changes())
        .child(
            actions()
                .justify_end()
                .children((roomy && state.panel != Panel::Console).then_some(refresh))
                .child(close),
        )
}
