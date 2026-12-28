// SPDX-License-Identifier: GPL-3.0-only

//! The page surface: the web page element with its pointer, wheel and key handlers, hover link, and swipe arrow.
use crate::platform::haptics::{self, Haptic};

use super::input::{mouse_kind, page_key};
use super::panes::pane_key;
use crate::app::AppState;
use crate::ui::theme::{self, Theme};
use elaris::engine_api::{FileDragStage, MouseKind};
use elaris_ui::{El, Phase, PointerButton, Transition, el};

pub(in crate::ui) fn page_hover(page: El, tab: &crate::tab::Tab, theme: &Theme) -> El {
    use elaris_ui::tok::{radius, space, type_};

    let page = page.cursor(tab.page_cursor).help(tab.tooltip.as_str());
    if tab.hovered_link.is_empty() {
        return page;
    }
    let mut bubble = elaris_ui::row().key("page-hovered-link");
    if tab.hovered_link_right {
        bubble = bubble.justify_end();
    }
    page.child(
        bubble
            .pin(Some(space::S2), None, Some(space::S2), Some(space::S2))
            .inert()
            .a11y_hidden()
            .child(
                elaris_ui::text(tab.hovered_link.as_str())
                    .min_w(0.0)
                    .truncate()
                    .font(type_::LABEL)
                    .color(theme.text)
                    .fill(theme.overlay_panel)
                    .radius(radius::SM)
                    .px(space::S2)
                    .py(space::S1)
                    .help(tab.hovered_link.as_str()),
            ),
    )
}

fn element_picker(state: &AppState, theme: &Theme) -> El {
    use elaris_ui::{col, row, text, tok::type_};
    use elaris_ui_kit::{Button, ButtonVariant};
    let above = state.picker_above();
    let panel = col()
        .pin(
            Some(theme::ROW_PADDING),
            above.then_some(theme::ROW_PADDING),
            None,
            (!above).then_some(theme::ROW_PADDING),
        )
        .fill(theme.overlay_panel)
        .border(1.0, theme.overlay_border)
        .radius(theme::FIELD_RADIUS)
        .padding(theme::ROW_PADDING)
        .gap(theme::TAB_GAP);
    let Some(review) = state.element_review() else {
        return panel.key("shields-picker-hint").inert().child(
            text("Click to select · Esc to cancel")
                .font(type_::LABEL)
                .color(theme.text),
        );
    };
    let index = review.index;
    let count = review.choices.len();
    let rule = &review.choices[index];
    let (host, selector) = rule.split_once("##").unwrap_or_default();
    let restoring = review.restoring;
    let title = if restoring {
        format!("Hidden on {host} · {} of {count}", index + 1)
    } else {
        format!("Block this element on {host}?")
    };
    let kit = theme.kit(theme.overlay_panel);
    let pending = state.custom_filter_validation.is_pending();
    let mut panel = panel
        .key("shields-picker-review")
        .w(280.0)
        .gap(theme::ROW_PADDING)
        .child(
            text(title)
                .font(type_::LABEL)
                .color(theme.text)
                .single_line()
                .truncate_middle(),
        )
        .child(
            text(selector.to_owned())
                .font(type_::BODY)
                .color(theme.text_muted)
                .single_line()
                .truncate_middle()
                .help(rule.clone()),
        );
    if count > 1 {
        let step = |label: &'static str, to: usize| {
            Button::new(label)
                .variant(ButtonVariant::Neutral)
                .disabled(pending || to >= count)
                .on_press(move |state: &mut AppState| state.select_element(to))
                .build(&kit)
        };
        panel = panel.child(
            row()
                .gap(theme::TAB_GAP)
                .child(step(
                    if restoring { "Previous" } else { "Smaller" },
                    index.wrapping_sub(1),
                ))
                .child(step(if restoring { "Next" } else { "Larger" }, index + 1)),
        );
    }
    if let Some(error) = &state.content_blocking_error {
        panel = panel.child(
            text(error.clone())
                .font(type_::LABEL)
                .color(theme.text)
                .single_line()
                .truncate()
                .help(error.clone()),
        );
    }
    panel.child(
        row()
            .w_full()
            .gap(theme::TAB_GAP)
            .child(
                Button::new("Cancel")
                    .variant(ButtonVariant::Neutral)
                    .on_press(AppState::cancel_shields_picker)
                    .build(&kit),
            )
            .child(el().grow(1.0))
            .child(
                Button::new(if pending {
                    "Checking…"
                } else if restoring {
                    "Restore"
                } else {
                    "Block"
                })
                .variant(ButtonVariant::Submit)
                .disabled(pending)
                .on_press_tx(AppState::save_custom_content_blocker_rules)
                .build(&kit)
                .key("shields-picker-confirm"),
            ),
    )
}

/// The interactive page content above the pane's backing surface.
pub(super) fn page(
    state: &AppState,
    cx: &mut elaris_ui::Cx<AppState>,
    theme: &Theme,
    overlays: &mut Vec<El>,
    reduced_motion: bool,
    side: usize,
) -> El {
    let mut page = el().key(pane_key(side));
    let id = state.browser.visible_tabs()[side];
    let buttons = [
        PointerButton::Middle,
        PointerButton::Back,
        PointerButton::Forward,
    ];
    let focus = move |state: &mut AppState, tx: &mut elaris_ui::Tx| {
        if let Some(id) = id
            && state.browser.active_tab().map(crate::tab::Tab::id) != Some(id)
        {
            state.activate(id);
        }
        tx.focus(pane_key(side), false);
    };
    let focused = state.browser.focused_side() == side;
    let mut internal = false;
    let mut reading = false;
    if let Some(tab) = id.and_then(|id| state.browser.tab(id)) {
        if !tab.is_internal() && tab.surface.graphics_error() {
            return page
                .w_full()
                .h_full()
                .child(super::crash::graphics_error(tab, theme));
        }
        if tab.page_covered {
            return page.w_full().h_full().inert().a11y_hidden();
        }
        if focused && let Some(tools) = tab.devtools.as_deref() {
            let zoom = f32::from(state.browser.page_zoom(tab)) / 100.0;
            page = page.children(crate::ui::devtools::highlight(tools, zoom, theme));
            if tools.picking {
                return crate::ui::devtools::picker(page, tab.id(), side, tools, zoom, theme);
            }
        }
        if state.picking_element(tab.id()) {
            let id = tab.id();
            return page
                .w_full()
                .h_full()
                .on_screen_layout_tx(move |state: &mut AppState, rect, tx| {
                    state.browser.layout_page_origin(Some(side), rect);
                    tx.live_only();
                })
                .focusable(true)
                .no_focus_ring()
                .cursor(if state.element_review().is_some() {
                    elaris_ui::Cursor::Default
                } else {
                    elaris_ui::Cursor::Crosshair
                })
                .on_pointer_move_local(move |state: &mut AppState, pointer, tx| {
                    state.preview_element(id, [pointer.x, pointer.y]);
                    tx.live_only();
                })
                .label("Pick an element to hide. Press Escape to cancel.")
                .on_key(|state: &mut AppState, event, _| {
                    if event.key == elaris_ui::Key::Escape {
                        state.cancel_shields_picker();
                        return true;
                    }
                    false
                })
                .on_secondary_press_local(|state: &mut AppState, _, _| {
                    state.cancel_shields_picker()
                })
                .on_press_tx(move |state: &mut AppState, tx| {
                    if let Some(p) = tx.press_point() {
                        state.pick_shields_element(id, [p.x, p.y]);
                    }
                })
                .child(element_picker(state, theme));
        }
        if let crate::browser::reader::Reader::Open(article) = &tab.reader {
            internal = true;
            reading = true;
            let inset = if super::toolbar::overlays_pane(state) {
                theme::COMPACT_TOOLBAR_HEIGHT
            } else if state.browser.displayed_split().is_some() {
                super::arrange::GRIP_BAND
            } else {
                0.0
            };
            let scroll = format!("reader-scroll-{}", article.request);
            let id = tab.id();
            // The pane must have no press handler for Space to scroll. A drag handler
            // on either element would take selection drags away from the text.
            let article = crate::ui::reader::view(tab, article, theme.dark, inset, &scroll)
                .pointer_buttons(buttons)
                .on_background_press_tx(move |state: &mut AppState, tx| {
                    focus(state, tx);
                    if tx.button() == PointerButton::Back {
                        state.browser.go_back(id);
                    }
                })
                .press_on_down();
            page = page.child(article).keys_scroll(scroll);
        } else if let Some(route) = &tab.internal {
            internal = true;
            let (content, region) = crate::ui::internal::view(
                state,
                cx,
                (tab.id(), route),
                theme,
                overlays,
                reduced_motion,
                side,
            );
            page = page.child(content);
            // Focus is on this pane or in the page's search field, and the region that scrolls
            // lies inside the one and beside the other.
            if let Some(region) = region {
                page = page.keys_scroll(region);
            }
        }
        if focused
            && !internal
            && !state.omnibox.open
            && !state.page_menu.open()
            && state.browser.page_focused()
            && let Some(rect) = tab.ime_caret
        {
            let [x, y, w, h] = rect.map(|v| v as f32 / state.browser.scale());
            page = page.child(
                el().key("page-ime-caret")
                    .absolute(x, y)
                    .size(w.max(1.0), h.max(1.0))
                    .ime_cursor(),
            );
        }
        if !internal {
            page = page_hover(page, tab, theme);
        }
        if let Some(crash) = super::crash::crash_page(tab, theme) {
            page = page.child(crash);
        }
        if !internal {
            let swipe = state.browser.swipe().filter(|swipe| swipe.tab == tab.id());
            page = page.child(state.swipe_motion.layer(swipe, theme, reduced_motion));
        }
    } else {
        internal = true;
        page = page.child(crate::ui::internal::blank_page(state, theme));
    }
    if internal
        && !reading
        && let Some(mix) = state.space_theme()
    {
        page = page.child(
            crate::ui::components::grain::layer(true, mix.noise, cx.env().scale)
                .key(format!("pane-grain-{side}"))
                .paint_order(-1)
                .transition(Transition::none()),
        );
    }
    page = page.children(super::arrange::grip(
        state,
        theme,
        side,
        reduced_motion,
        overlays,
    ));
    page = page.child_exit(if reduced_motion {
        elaris_ui::Transition::none()
    } else {
        elaris_ui::Transition::opacity()
    });
    let mut page = page.w_full().h_full();
    if !internal && let Some(tree) = id.and_then(|id| state.browser.accessibility_tree(id)) {
        page = page.accessibility_graft(tree);
    }
    if !reading {
        page = page.pointer_buttons(buttons);
        page = page.on_drag(move |state: &mut AppState, drag, tx| {
            if drag.phase == Phase::Down {
                focus(state, tx);
            }
            // Ladybird paints a selection as it grows. A press can move focus between panes, and
            // a release can open Peek.
            if drag.phase == Phase::Move && !internal {
                tx.live_only();
            }
            // A mouse's back and forward buttons reach the page like any other, and Ladybird
            // traverses history on their release unless the page cancels it.
            if !internal {
                state.browser.drag_pointer(
                    mouse_kind(drag.phase, drag.cancelled()),
                    [drag.x, drag.y],
                    tx.button(),
                    tx.mods(),
                    drag.clicks,
                );
            }
        });
    }
    page = page
        .on_screen_layout_tx(move |state: &mut AppState, rect, tx| {
            state.browser.layout_page_origin(Some(side), rect);
            tx.live_only();
        })
        .focusable(true)
        .no_focus_ring()
        .label(if reading { "Reader View" } else { "Web page" })
        .on_secondary_press_local(move |state: &mut AppState, p, tx| {
            let Some(id) = id else { return };
            state.activate(id);
            state.dismiss_find();
            tx.focus(pane_key(side), false);
            state.dismiss_page_menu();
            if reading {
                return;
            }
            if internal {
                state.page_menu.open_internal(id, p.window());
                return;
            }
            let press = state.browser.press_page_menu(id, [p.x, p.y], tx.mods());
            state.page_menu.anchor = Some((id, p.window(), press));
            state.page_menu.point_in_page = [p.x, p.y];
        })
        .on_pointer_move_local(move |state: &mut AppState, pointer, tx| {
            let mut changed = super::arrange::track_grip(state, side, Some(pointer.y));
            if let Some(id) = id.filter(|_| !internal) {
                state
                    .browser
                    .hover_page(id, MouseKind::Move, [pointer.x, pointer.y], tx.mods());
                changed |= state.browser.tab_mut(id).is_some_and(|tab| {
                    tab.dodge_hovered_link([pointer.x, pointer.y], [pointer.w, pointer.h])
                });
            }
            // The pointer over the page has left the floating toolbar.
            changed |= super::toolbar::hovered(state, false, tx);
            if !changed {
                tx.live_only();
            }
        })
        .on_hover_change(move |state: &mut AppState, inside, tx| {
            let mut changed = !inside && super::arrange::track_grip(state, side, None);
            if let Some(id) = id.filter(|_| !inside && !internal) {
                changed |= state
                    .browser
                    .hover_page(id, MouseKind::Leave, [0.0; 2], tx.mods());
            }
            if !changed {
                tx.live_only();
            }
        })
        .on_wheel(move |state: &mut AppState, wheel, tx| {
            if let Some(id) = id.filter(|_| !internal) {
                // Ladybird paints the scroll. Only an existing history swipe can move
                // or dismiss the arrow here, and a floating toolbar changing shape.
                // Starting a swipe happens on the engine reply.
                let folded = wheel.dy.abs() > wheel.dx.abs()
                    && super::toolbar::scrolled(state, id, wheel.dy, tx);
                if !folded && state.browser.swipe().is_none() {
                    tx.live_only();
                }
                if state.browser.wheel_page(id, wheel) {
                    haptics::play(Haptic::Snap);
                }
                true
            } else {
                false
            }
        })
        .on_magnify(move |state: &mut AppState, magnify, tx| {
            if let Some(id) = id.filter(|_| !internal) {
                if magnify.wheel {
                    // It focuses its pane, as a press does: the zoom shows only for the focused
                    // tab, and notches turned over another pane don't count toward this one.
                    if state.browser.active_tab().map(crate::tab::Tab::id) != Some(id) {
                        state.activate(id);
                        tx.focus(pane_key(side), false);
                    }
                    if let Some(step) = state.browser.ctrl_wheel(id, magnify, tx.mods()) {
                        state.change_page_zoom(id, step);
                    }
                } else {
                    tx.live_only();
                    state.browser.pinch_page(id, magnify, tx.mods());
                }
                true
            } else {
                false
            }
        })
        // Files dragged in from another app reach the page as Ladybird's drag events.
        .on_drop_hover(move |state: &mut AppState, over, tx| {
            let Some(id) = id.filter(|_| !internal) else {
                return;
            };
            if over {
                let point = tx.drop_point().map_or([0.0; 2], |p| [p.x, p.y]);
                let paths = tx.drag_paths().unwrap_or_default().to_vec();
                state
                    .browser
                    .file_drag_page(id, FileDragStage::Start, point, tx.mods(), paths);
            } else {
                state.browser.file_drag_page(
                    id,
                    FileDragStage::End,
                    [0.0; 2],
                    tx.mods(),
                    Vec::new(),
                );
            }
        })
        .on_drop_move(move |state: &mut AppState, pointer, tx| {
            if let Some(id) = id.filter(|_| !internal) {
                let point = [pointer.x, pointer.y];
                state
                    .browser
                    .file_drag_page(id, FileDragStage::Move, point, tx.mods(), Vec::new());
            }
        })
        .on_drop_files(move |state: &mut AppState, files, tx| {
            if let Some(id) = id.filter(|_| !internal) {
                let point = tx.drop_point().map_or([0.0; 2], |p| [p.x, p.y]);
                state.browser.file_drag_page(
                    id,
                    FileDragStage::Drop,
                    point,
                    tx.mods(),
                    files.to_vec(),
                );
            }
        })
        .on_key(move |state: &mut AppState, key, tx| {
            if state.browser.focused_side() == side {
                page_key(state, key, tx)
            } else {
                false
            }
        })
        .on_key_up(move |state: &mut AppState, key, tx| {
            tx.live_only();
            state.browser.focused_side() == side
                && !internal
                && state.browser.key(key, false, false, tx.physical_key())
        });

    #[cfg(not(feature = "ladybird-bridge"))]
    let page = page.children((!internal).then(|| ui_only_badge(theme)));

    page
}

#[cfg(not(feature = "ladybird-bridge"))]
fn ui_only_badge(theme: &Theme) -> El {
    use elaris_ui::tok::type_;
    use elaris_ui::{row, text};

    row()
        .key("ui-only-mode")
        .inert()
        .pin(
            None,
            None,
            Some(theme::VIEWPORT_BADGE_INSET),
            Some(theme::VIEWPORT_BADGE_INSET),
        )
        .px(theme::ROW_PADDING)
        .py(theme::TAB_GAP)
        .radius(theme::FIELD_RADIUS)
        .fill(theme.overlay_panel)
        .border(theme::OMNIBOX_BORDER_WIDTH, theme.overlay_border)
        .child(
            text("UI Only Mode")
                .font(type_::LABEL)
                .color(theme.text_muted),
        )
}

fn frame_layer(key: &'static str) -> El {
    el().key(key)
        .pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0))
        .inert()
        .transition(elaris_ui::Transition::none())
}

pub(super) fn pixel_layer() -> El {
    frame_layer("page-pixels-surface")
}

/// Shows the page's frames in `pane`: Rune's GPU samples Ladybird's own surface where it can,
/// and otherwise the engine copies each frame into pixels.
pub(in crate::ui) fn page_surface(pane: El, surface: &crate::engine::Surface, theme: &Theme) -> El {
    if surface.graphics_error() {
        return el()
            .w_full()
            .h_full()
            .center()
            .fill(theme.page)
            .role("alert")
            .child(
                elaris_ui::text(
                    "GPU rendering unavailable. Check your Vulkan driver and restart Elaris.",
                )
                .wrap()
                .color(theme.text),
            );
    }
    // Keep the surface directly under the interactive pane; the pane supplies the Rune clip,
    // while a hosted CALayerHost receives its mask above.
    #[cfg(any(target_os = "macos", target_os = "linux"))]
    if let Some(gpu) = surface.gpu.as_ref().filter(|gpu| !gpu.shows_bitmap()) {
        return pane.child(
            frame_layer("page-native-surface")
                .native_surface(gpu.native(), elaris_ui::SurfaceFit::Fill),
        );
    }
    pane.child(pixel_layer().pixels(&surface.pixels))
}

#[test]
fn page_wheels_reach_the_engine_without_rebuilding_chrome() {
    use crate::engine::{Command, Engine, ViewCommand};
    use elaris_ui::{Env, Runtime};
    use std::cell::Cell;

    thread_local! {
        static BUILDS: Cell<usize> = const { Cell::new(0) };
    }
    let mut state = AppState::new(Some("scroll.example"));
    let (engine, fake) = Engine::fake();
    state.browser.connect(engine);
    let mut window = Runtime::new(
        state,
        |state, cx| {
            BUILDS.set(BUILDS.get() + 1);
            crate::ui::view(state, cx)
        },
        (1080.0, 720.0),
        Env::default(),
    );
    window.check_live_only(false);
    window.frame(0.0);
    window.frame(0.016);
    BUILDS.set(0);
    for i in 2..12 {
        window.wheel_event(elaris_ui::WheelEvent::new(0.0, 12.0).at(640.0, 360.0));
        window.frame(f64::from(i) * 0.016);
    }
    let wheels = fake.commands.try_iter().filter(|command| {
        matches!(command, Command::View(_, ViewCommand::Mouse(event)) if event.kind == MouseKind::Wheel)
    });
    assert_eq!(wheels.count(), 10);
    assert_eq!(BUILDS.get(), 0);
}
