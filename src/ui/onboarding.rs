// SPDX-License-Identifier: GPL-3.0-only

use super::components::browser_logo;
use super::{components, icons, theme};
use crate::app::{
    AppState,
    onboarding::{Setup, Step, Transfer},
};
use elaris_bookmark_import::Source;
use elaris_core::{address::SearchEngine, settings::SidebarSide};
use elaris_ui::{
    Color, Cx, El, Pixels, Tx, col, el, icon, row, text,
    tok::{Family, TextStyle, space},
};

const WHITE: Color = Color::WHITE;
const WIDTH: f32 =
    theme::SETUP_TILE_COLUMNS as f32 * (theme::SETUP_TILE_WIDTH + space::S2) - space::S2;

fn color(code: &str) -> Color {
    elaris_ui::color::hex(code).unwrap_or(WHITE)
}

fn ink() -> Color {
    color("#172044")
}
fn accent() -> Color {
    color("#4944d9")
}
fn label(value: &str, size: f32, weight: f32) -> El {
    let style = TextStyle::new(size, weight)
        .family(Family::Named("Allo Variable"))
        .optical_size(size.min(32.));
    text(value.to_owned()).font(style).color(ink())
}
fn heading(title: &str, size: f32) -> El {
    label(title, size, 670.)
}

fn smooth(p: f32, start: f32, end: f32) -> f32 {
    let t = span(p, start, end);
    t * t * (3. - 2. * t)
}

fn welcome(progress: f32) -> El {
    welcome_reveal(
        |index| {
            let start = 0.32 + index * 0.012;
            smooth(progress, start, start + 0.15)
        },
        smooth(progress, 0.84, 1.),
        |t| 1. - t,
    )
}

fn welcome_reveal(
    letter_progress: impl Fn(f32) -> f32,
    button: f32,
    lift: impl Fn(f32) -> f32,
) -> El {
    const TITLE: &str = "Welcome to Elaris";
    thread_local! {
        static RUN: elaris_ui::text::Run = elaris_ui::text::Run::new(TITLE);
    }
    let title = RUN.with(|run| {
        row()
            .key("welcome-title")
            .role("heading")
            .label(TITLE)
            .items_center()
            .children(TITLE.char_indices().map(|(at, letter)| {
                let t = letter_progress(at as f32);
                label(&letter.to_string(), 54., 670.)
                    .advance_in(run, at)
                    .color(WHITE)
                    .a11y_hidden()
                    .opacity(t)
                    .offset(0., 15. * lift(t))
                    .blur(if t > 0. { 9. * (1. - t) } else { 0. })
            }))
    });
    let t = button;
    let mut slot = el().size(84., 48.).center();
    if t > 0. {
        slot = slot.child(
            control("Get started", |s, tx| s.setup_step(Some(Step::Look), tx))
                .size(84., 48.)
                .radius(14.)
                .continuous_corners()
                .fill(WHITE.alpha(0.85))
                .hover_fill(WHITE)
                .focus_ring(2., 3., WHITE)
                .shadow(4., 12., ink().alpha(0.12))
                .child(icon(&icons::FORWARD, 23.).color(color("#3546d4")))
                .opacity(t)
                .offset(0., 16. * lift(t))
                .blur(10. * (1. - t)),
        );
    }
    col().items_center().gap(28.).child(title).child(slot)
}

fn detail(value: &str) -> El {
    label(value, 15., 460.).color(color("#505879"))
}

fn status_text(value: &str) -> El {
    col()
        .key("setup-status")
        .w(WIDTH)
        .max_h(48.)
        .scroll(elaris_ui::ScrollSpec::default())
        .child(
            detail(value)
                .align(elaris_ui::Align::Center)
                .w(WIDTH)
                .wrap(),
        )
}

fn panel(content: El) -> El {
    content
        .radius(18.)
        .continuous_corners()
        .fill(WHITE.alpha(0.68))
        .border(1., WHITE.alpha(0.9))
        .shadow(5., 18., ink().alpha(0.055))
}

fn control(name: &str, action: impl Fn(&mut AppState, &mut Tx) + 'static) -> El {
    row()
        .key(format!("setup-{name}"))
        .role("button")
        .label(name)
        .focusable(true)
        .focus_ring(2., 3., accent())
        .cursor(elaris_ui::Cursor::Pointer)
        .center()
        .press_brightness(0.94)
        .press_scale(theme::SETUP_PRESS_SCALE)
        .on_press_tx(move |s: &mut AppState, tx| {
            if s.setup.as_ref().is_none_or(|setup| setup.finishing) {
                return;
            }
            action(s, tx)
        })
}

fn primary(caption: &str, next: Option<Step>) -> El {
    control(caption, move |s, t| s.setup_step(next, t))
        .gap(space::S3)
        .h(46.)
        .px(22.)
        .radius(14.)
        .continuous_corners()
        .fill(accent())
        .hover_fill(color("#3831c7"))
        .shadow(4., 12., accent().alpha(0.22))
        .child(label(caption, 15., 600.).color(WHITE))
        .child(icon(&icons::FORWARD, 17.).color(WHITE))
}

fn navigation(back: Step, forward: El) -> El {
    let progress = row().items_center().gap(6.).a11y_hidden().children(
        [
            Step::Welcome,
            Step::Look,
            Step::Preferences,
            Step::Bookmarks,
        ]
        .map(|step| {
            el().size(if step == back { 22. } else { 6. }, 6.)
                .radius(3.)
                .fill(if step == back {
                    accent()
                } else {
                    ink().alpha(0.18)
                })
        }),
    );
    row()
        .w(WIDTH)
        .items_center()
        .justify_between()
        .child(layer().center().child(progress))
        .child(
            control("Back", move |s, t| s.setup_step(Some(back), t))
                .h(46.)
                .px(16.)
                .gap(space::S2)
                .radius(14.)
                .continuous_corners()
                .fill(WHITE.alpha(0.65))
                .hover_fill(WHITE)
                .child(icon(&icons::BACK, 16.).color(ink()))
                .child(label("Back", 15., 560.)),
        )
        .child(forward)
}

fn planet(width: f32) -> El {
    thread_local! {
        static LOGO: Pixels = elaris_ui::image::svg_rgba(
            include_bytes!("../../assets/brand-kit/logo/logo.svg"), 512,
        )
        .map(|(w, h, bytes)| Pixels::from_rgba(w, h, bytes))
        .unwrap_or_else(|_| Pixels::new());
    }
    LOGO.with(|image| {
        el().size(width, width * 779. / 1146.)
            .pixels(image)
            .a11y_hidden()
    })
}

fn app_icon(width: f32) -> El {
    thread_local! {
        static ICON: Pixels = elaris_ui::image::png_rgba8(include_bytes!(
            "../../assets/brand-kit/apple/Icon Exports/Icon-iOS-Default-512@1x.png"
        ))
        .map(|image| Pixels::from_rgba(image.width(), image.height(), image.into_raw()))
        .unwrap_or_else(|_| Pixels::new());
    }
    ICON.with(|image| el().size(width, width).pixels(image).a11y_hidden())
}

fn layout_option(state: &AppState, side: SidebarSide, name: &str) -> El {
    let active = state.settings.sidebar_side == side;
    let chosen = theme::accent_color(state.settings.accent_color);
    let rail = col()
        .w(58.)
        .gap(7.)
        .child(
            row().gap(4.).children(
                ["#fc827b", "#ffc764", "#63d5a1"]
                    .map(|dot| el().size(6., 6.).radius(3.).fill(color(dot))),
            ),
        )
        .child(el().size(56., 10.).radius(3.).fill(WHITE.alpha(0.7)))
        .children([38., 28., 34.].map(|w| {
            row()
                .gap(5.)
                .items_center()
                .child(el().size(7., 7.).radius(2.).fill(chosen))
                .child(el().size(w, 3.).radius(2.).fill(ink().alpha(0.18)))
        }));
    let page = col()
        .size(136., 88.)
        .center()
        .radius(7.)
        .fill(WHITE)
        .gap(9.)
        .child(planet(30.))
        .child(el().size(80., 9.).radius(5.).fill(ink().alpha(0.065)));
    let preview = row()
        .padding(9.)
        .gap(8.)
        .radius(12.)
        .gradient(WHITE.mix(chosen, 0.14), color("#e1e0ff").mix(chosen, 0.22))
        .children(if side == SidebarSide::Left {
            [rail, page]
        } else {
            [page, rail]
        });
    let mark = radio_mark(active);
    panel(control(name, move |s, _| s.set_sidebar_side(side)))
        .role("radio")
        .checked(active)
        .size((WIDTH - 16.) * 0.5, 158.)
        .fill(WHITE.alpha(if active { 0.95 } else { 0.58 }))
        .hover_fill(WHITE)
        .border(
            if active { 2. } else { 1. },
            if active { accent() } else { WHITE },
        )
        .child(col().items_center().gap(10.).child(preview).child(
            row().items_center().gap(7.).child(mark).child(label(
                &format!("{name} sidebar"),
                15.,
                560.,
            )),
        ))
}

fn switch_row(
    state: &AppState,
    cx: &mut Cx<AppState>,
    name: &'static str,
    copy: El,
    read: fn(&AppState) -> bool,
    set: fn(&mut AppState, bool, &mut Tx),
) -> El {
    let change = move |state: &mut AppState, next: bool, tx: &mut Tx| {
        if state.setup.as_ref().is_some_and(|setup| !setup.finishing) {
            set(state, next, tx);
        }
    };
    let mut kit = theme::for_settings(&state.settings, false).kit(WHITE);
    kit.c.bg_accent = accent();
    kit.c.layer_04 = ink().alpha(0.20);
    let switch =
        components::controls::switch(state, cx, &kit, format!("setup-{name}"), name, read, change);
    row()
        .key(format!("setup-row-{name}"))
        .center_y()
        .justify_between()
        .gap(space::S3)
        .cursor(elaris_ui::Cursor::Pointer)
        .on_background_press_tx(move |state: &mut AppState, tx| change(state, !read(state), tx))
        .child(copy)
        .child(switch)
}

fn preferences(state: &AppState, cx: &mut Cx<AppState>) -> El {
    use SearchEngine::*;
    let mut engines = row()
        .role("radiogroup")
        .label("Search engine")
        .padding(4.)
        .radius(13.)
        .fill(ink().alpha(0.065));
    for engine in [Google, DuckDuckGo, Brave, Bing] {
        let selected = state.settings.search_engine == engine;
        let mut item = control(engine.label(&[]), move |s, _| s.set_search_engine(engine))
            .role("radio")
            .checked(selected)
            .size((WIDTH - 48.) / 4., 36.)
            .radius(10.)
            .hover_fill(WHITE.alpha(0.58));
        if selected {
            item = item.fill(WHITE).shadow(1., 4., ink().alpha(0.13));
        }
        engines = engines.child(item.child(label(
            if engine == Brave {
                "Brave"
            } else {
                engine.label(&[])
            },
            14.,
            if selected { 650. } else { 490. },
        )));
    }
    let toggle = switch_row(
        state,
        cx,
        "Content blocking",
        col()
            .gap(2.)
            .child(label("Content blocking", 16., 610.))
            .child(detail("Block ads and trackers as you browse.")),
        |s| s.settings.content_blocking.enabled,
        |s, next, tx| {
            if !s.reduced_motion() {
                tx.animated();
                tx.motion(theme::SIDEBAR_TOGGLE);
            }
            s.set_content_blocking(next);
        },
    )
    .w(WIDTH - 40.);
    let settings = panel(
        col()
            .w(WIDTH)
            .padding(20.)
            .gap(17.)
            .child(
                col()
                    .gap(10.)
                    .child(label("Search engine", 16., 610.))
                    .child(engines),
            )
            .child(el().w_full().h(1.).fill(ink().alpha(0.09)))
            .child(toggle),
    );
    let privacy = row()
        .items_center()
        .gap(6.)
        .child(icon(&icons::LOCK, 15.).color(accent()))
        .child(detail("Private windows never save browsing history."));
    page(
        "Browse your way",
        "Choose how you search and what gets blocked.",
        col().items_center().gap(18.).child(settings).child(privacy),
        Step::Look,
        primary("Continue", Some(Step::Bookmarks)),
    )
}

fn accent_swatches(state: &AppState) -> El {
    use elaris_core::appearance::AccentColor;
    let mut swatches = row().role("radiogroup").label("Accent colour").gap(10.);
    for accent in AccentColor::ALL {
        let selected = state.settings.accent_color == accent;
        let swatch = theme::accent_color(accent);
        swatches = swatches.child(
            control(accent.label(), move |s, tx| {
                if !s.reduced_motion() {
                    tx.animated();
                    tx.motion(theme::SIDEBAR_TOGGLE);
                }
                s.set_accent_color(accent)
            })
            .role("radio")
            .checked(selected)
            .size(36., 36.)
            .radius(18.)
            .border(if selected { 2. } else { 0. }, swatch)
            .hover_fill(WHITE.alpha(0.6))
            .child(
                el().size(26., 26.)
                    .radius(13.)
                    .fill(swatch)
                    .scale(if selected { 0.82 } else { 1. }),
            ),
        );
    }
    swatches
}

fn look(state: &AppState) -> El {
    let choices = col()
        .gap(16.)
        .child(
            row()
                .role("radiogroup")
                .label("Sidebar placement")
                .gap(16.)
                .child(layout_option(state, SidebarSide::Left, "Left"))
                .child(layout_option(state, SidebarSide::Right, "Right")),
        )
        .child(panel(
            row()
                .size(WIDTH, 68.)
                .px(20.)
                .items_center()
                .justify_between()
                .child(label("Accent colour", 16., 610.))
                .child(accent_swatches(state)),
        ));
    page(
        "Make Elaris yours",
        "Pick a side for your tabs and a colour for your browser.",
        choices,
        Step::Welcome,
        primary("Continue", Some(Step::Preferences)),
    )
}

fn radio_mark(active: bool) -> El {
    let mark = el()
        .size(15., 15.)
        .center()
        .radius(8.)
        .border(1., ink().alpha(0.2));
    if active {
        mark.fill(accent())
            .child(icon(&icons::CHECK, 11.).color(WHITE))
    } else {
        mark
    }
}

fn default_browser(state: &AppState, cx: &mut Cx<AppState>) -> El {
    let is_default = state.is_known_default_browser();
    let choice = if is_default {
        row()
            .items_center()
            .gap(space::S2)
            .child(radio_mark(true))
            .child(label("Elaris is your default browser", 16., 600.))
    } else {
        let name = "Make Elaris my default browser";
        let toggle = switch_row(
            state,
            cx,
            name,
            label(name, 16., 610.),
            |s| s.setup.as_ref().is_some_and(|setup| setup.make_default),
            |s, next, _| {
                if let Some(setup) = s.setup.as_mut() {
                    setup.make_default = next;
                }
            },
        )
        .size(WIDTH, 68.)
        .px(20.);
        panel(toggle).hover_fill(WHITE)
    };
    let mut body = col()
        .items_center()
        .gap(20.)
        .child(app_icon((cx.window_size().1 - 382.).clamp(88., 128.)))
        .child(choice);
    if !is_default && let Some(error) = &state.default_browser_error {
        body = body.child(status_text(error));
    }
    page(
        "You’re all set",
        if is_default {
            "Your next tab is ready."
        } else {
            "Open links from other apps in Elaris. You can change this later."
        },
        body,
        Step::Bookmarks,
        primary("Start browsing", None),
    )
}

fn logo_id(source: Source) -> String {
    format!("setup-logo-{}", source.label())
}

/// One browser to import from: its logo over its name.
fn source_tile(source: Source) -> El {
    panel(control(source.label(), move |s, tx| {
        s.setup_import(source, tx)
    }))
    .label(format!("Import from {}", source.label()))
    .size(theme::SETUP_TILE_WIDTH, theme::SETUP_TILE_HEIGHT)
    .hover_fill(WHITE)
    .child(
        col()
            .items_center()
            .gap(space::S2)
            .child(
                browser_logo::view(source, theme::SETUP_TILE_LOGO)
                    .key(logo_id(source))
                    .matched(logo_id(source)),
            )
            .child(label(source.label(), 13., 560.)),
    )
}

/// The browsers installed here, looked for once.
fn installed_sources() -> Vec<Source> {
    thread_local! {
        static INSTALLED: Vec<Source> =
            Source::ALL.into_iter().filter(|s| s.app().is_some()).collect();
    }
    INSTALLED.with(Clone::clone)
}

fn source_grid(state: &AppState) -> El {
    let import = &state.bookmark_import;
    let sources = installed_sources();
    let mut list = col().gap(space::S2).items_center();
    if sources.is_empty() {
        list = list.child(detail("No other browsers found."));
    }
    let mut tile = 0;
    for group in sources.chunks(theme::SETUP_TILE_COLUMNS) {
        list = list.child(
            row()
                .gap(space::S2)
                .children(group.iter().copied().map(|source| {
                    // Tiles settle in one after another, behind the section's own entrance.
                    let Stage { progress, .. } = STAGE.with(std::cell::Cell::get);
                    let start = 0.2 + 0.035 * tile as f32;
                    tile += 1;
                    let t = ease_out(span(progress, start, start + 0.5));
                    source_tile(source).opacity(t).scale(0.96 + 0.04 * t)
                })),
        );
    }
    if sources.len() > theme::SETUP_TILE_COLUMNS {
        let height = STAGE.with(|stage| stage.get().height);
        let status_space = if import.status.is_some() { 58. } else { 0. };
        list = list
            .key("setup-sources")
            .w(WIDTH + 24.)
            .h((height - 280. - status_space).min(2. * theme::SETUP_TILE_HEIGHT + 24.))
            .py(6.)
            .scroll(elaris_ui::ScrollSpec::default())
            .scroll_edge_fade(8.);
    }
    let files = row()
        .gap(space::S3)
        .child(
            control("Choose file…", |state: &mut AppState, tx: &mut Tx| {
                state.import_bookmarks_from_file(tx, false);
            })
            .h(34.)
            .gap(space::S2)
            .child(icon(&icons::FOLDER, 16.).color(accent()))
            .child(label("Bookmarks file…", 15., 560.).color(accent())),
        )
        .child(
            control("Choose Dia tab export", AppState::import_dia_tabs)
                .h(34.)
                .child(label("Dia tab export…", 15., 560.).color(accent())),
        );
    let mut list = col().items_center().gap(10.).child(list).child(files);
    if let Some(status) = &import.status {
        list = list.child(status_text(&status.message));
    }
    list
}

/// The chosen browser's logo on the left hands a stream of bookmarks to Elaris on the right.
fn transfer_stage(state: &AppState, transfer: &Transfer) -> El {
    let import = &state.bookmark_import;
    let source = transfer.source;
    let e = transfer.elapsed;
    let reduced = state.reduced_motion();
    // Seconds since the outcome showed.
    let after = transfer.landed.map(|at| if reduced { 1e3 } else { e - at });
    let failed = after.is_some() && import.status.as_ref().is_some_and(|s| s.failed);
    let arrived = after.filter(|_| !failed);
    let complete = arrived.is_some();
    let gap = theme::SETUP_TRANSFER_GAP;

    // The source bobs as it sends, settles once done, and shakes off a failed read.
    let mut logo_dx = 0.;
    let mut logo_dy = if after.is_none() && !reduced {
        (e * 3.2).sin() * 3.
    } else {
        0.
    };
    if let (true, Some(t)) = (failed, after) {
        let k = (1. - t / 0.5).max(0.);
        logo_dx = (t * 42.).sin() * 7. * k;
        logo_dy = 0.;
    }
    let sender = if complete {
        el().size(0., 0.)
    } else {
        browser_logo::view(source, theme::SETUP_TRANSFER_LOGO)
            .key(logo_id(source))
            .matched(logo_id(source))
            .offset(logo_dx, logo_dy)
    };

    // Bookmarks travel along an arc: a ribbon of dots that thins out once the read has ended.
    let stream_out = after.map_or(0., |t| ease_out(span(t, 0., 0.35)));
    let mut path = el().size(if complete { 0. } else { gap }, theme::SETUP_TRANSFER_LOGO);
    if !reduced {
        for i in 0..theme::SETUP_TRANSFER_DOTS {
            let phase = (e * 0.62 + i as f32 / theme::SETUP_TRANSFER_DOTS as f32).fract();
            let x = phase * gap;
            let lift = (phase * std::f32::consts::PI).sin();
            let size = 4. + 3. * lift;
            path = path.child(
                el().absolute(
                    x - size / 2.,
                    theme::SETUP_TRANSFER_LOGO / 2. - size / 2. - 22. * lift,
                )
                .size(size, size)
                .radius(size / 2.)
                .fill(accent())
                .opacity(lift * (1. - stream_out)),
            );
        }
    }

    // Elaris swells as the last bookmarks land, with a ring rippling out of it.
    let pulse = arrived.map_or(0., |t| (std::f32::consts::PI * span(t, 0., 0.5)).sin());
    let ring = arrived.map_or(0., |t| ease_out(span(t, 0., 0.9)));
    let size = theme::SETUP_TRANSFER_LOGO;
    let receiver = el()
        .size(size * 1.3, size)
        .center()
        .child(
            el().absolute(0., 0.).size(size * 1.3, size).center().child(
                el().size(size, size)
                    .radius(size / 2.)
                    .border(2., accent().alpha(0.6 * (1. - ring)))
                    .scale(0.9 + 0.6 * ring)
                    .opacity(if arrived.is_some() { 1. } else { 0. }),
            ),
        )
        .child(app_icon(size).scale(1. + 0.1 * pulse))
        .child(if complete {
            el().absolute(size * 0.98, size * 0.03)
                .size(24., 24.)
                .radius(12.)
                .fill(accent())
                .center()
                .child(icon(&icons::CHECK, 14.).color(WHITE))
        } else {
            el()
        });

    let caption = match (after, &import.status) {
        (Some(_), Some(status)) => status_text(&status.message),
        (Some(_), None) => detail("Import complete"),
        _ => detail(&format!("Importing from {}…", source.label())),
    };
    let mut info = col().items_center().gap(space::S2).w(WIDTH).child(caption);
    if after.is_some() && import.status.as_ref().is_some_and(|s| s.needs_disk_access) {
        info = info.child(
            control("Open Full Disk Access", |s, _| {
                s.open_disk_access_settings()
            })
            .child(label("Open Full Disk Access", 14., 600.).color(accent())),
        );
    }
    if after.is_some() && import.status.as_ref().is_some_and(|s| s.dia_export) {
        info = info.child(
            control("Choose Dia tab export", AppState::import_dia_tabs)
                .h(30.)
                .child(label("Choose Dia tab export…", 14., 560.).color(accent())),
        );
    }
    if failed {
        info = info.child(
            control(
                "Import from another browser",
                AppState::setup_import_another,
            )
            .h(30.)
            .child(label("Import from another browser", 14., 560.).color(accent())),
        );
    }
    col()
        .items_center()
        .gap(space::S6)
        .child(
            row()
                .items_center()
                .child(sender)
                .child(path)
                .child(receiver),
        )
        .child(info)
}

fn bookmarks(state: &AppState, setup: &Setup, cx: &mut Cx<AppState>) -> El {
    let completed = setup.transfer.as_ref().is_some_and(|transfer| {
        transfer.landed.is_some()
            && !state
                .bookmark_import
                .status
                .as_ref()
                .is_some_and(|status| status.failed)
    });
    let body = match &setup.transfer {
        Some(transfer) => transfer_stage(state, transfer),
        None => {
            let tabs = switch_row(
                state,
                cx,
                "Include open tabs",
                label("Include open tabs", 16., 610.),
                |s| !s.bookmark_import.skip_tabs,
                |s, next, _| s.bookmark_import.skip_tabs = !next,
            )
            .size(WIDTH, 40.)
            .px(20.);
            let name = "Include browsing history";
            let include_history = switch_row(
                state,
                cx,
                name,
                label(name, 16., 610.),
                |s| s.setup.as_ref().is_some_and(|setup| setup.include_history),
                |s, next, _| {
                    if let Some(setup) = s.setup.as_mut() {
                        setup.include_history = next;
                    }
                },
            )
            .size(WIDTH, 40.)
            .px(20.);
            col()
                .items_center()
                .gap(16.)
                .child(panel(col().py(4.).child(tabs).child(include_history)))
                .child(source_grid(state))
        }
    };
    page(
        if completed {
            "Import complete"
        } else {
            "Bring your browser with you"
        },
        if completed {
            "You can import more later in Settings → Bookmarks."
        } else if setup.transfer.is_some() {
            "You can continue setting up Elaris at any time."
        } else {
            "Choose a browser to bring over bookmarks and folders."
        },
        body,
        Step::Preferences,
        primary("Continue", Some(Step::DefaultBrowser)),
    )
}

fn layer() -> El {
    el().pin(Some(0.), Some(0.), Some(0.), Some(0.))
}
fn mesh() -> Pixels {
    const GRID: [[u32; 5]; 4] = [
        [0x395694, 0x1b2d65, 0x171f53, 0x323597, 0x5e5dfb],
        [0x253c78, 0x15244f, 0x121943, 0x252779, 0x494bd1],
        [0x4278c5, 0x243e82, 0x192458, 0x191e56, 0x2c3188],
        [0x76b4fb, 0x426eca, 0x283f85, 0x202762, 0x171d4f],
    ];
    let mut rgba = Vec::with_capacity(160 * 100 * 4);
    for y in 0..100 {
        for x in 0..160 {
            let u = x as f32 / 159.;
            let v = y as f32 / 99.;
            let x = (4. * u + 0.44 * (v * 5. + u * 3.).sin()).clamp(0., 3.999);
            let y = (3. * v + 0.38 * (u * 6. - v * 2.).sin()).clamp(0., 2.999);
            let (i, j) = (x as usize, y as usize);
            let (fx, fy) = (smooth(x.fract(), 0., 1.), smooth(y.fract(), 0., 1.));
            for shift in [16, 8, 0] {
                let sample = |c: u32| ((c >> shift) & 255u32) as f32;
                let line = |row: [u32; 5]| sample(row[i]) * (1. - fx) + sample(row[i + 1]) * fx;
                rgba.push((line(GRID[j]) * (1. - fy) + line(GRID[j + 1]) * fy).round() as u8);
            }
            rgba.push(255);
        }
    }
    Pixels::from_rgba(160, 100, rgba)
}

fn welcome_sky(scale: f32, p: f32) -> El {
    thread_local! {
        static MESH: Pixels = mesh();
    }
    let drift = smooth(p, 0., 1.);
    let mut sky = col()
        .w_full()
        .h_full()
        .center()
        .child(MESH.with(|pixels| layer().pixels(pixels).a11y_hidden()));
    for (center, radii, tint) in [
        (
            [0.02 + 0.22 * drift, 0.26 + 0.64 * drift],
            [340., 245.],
            "#bbd9fc",
        ),
        (
            [0.93 - 0.32 * drift, 0.85 - 0.75 * drift],
            [290., 235.],
            "#5e5dfb",
        ),
    ] {
        let light = color(tint);
        sky = sky.child(layer().radial_gradient(
            center,
            radii,
            [
                (0., light.alpha(0.36)),
                (0.5, light.alpha(0.14)),
                (1., Color::TRANSPARENT),
            ],
        ));
    }
    sky.child(components::grain::layer(true, 30, scale))
}

#[cfg(elaris_ui = "macos")]
fn launch_view(scale: f32, frame: f32) -> El {
    use elaris_ui::{ElementShader, ShaderSpec};
    thread_local! {
        static LAUNCH: ShaderSpec = ShaderSpec::new(include_str!("onboarding/launch.wgsl"));
    }
    let shader = LAUNCH.with(|spec| ElementShader::new(spec).uniform_f32(frame));
    let sky = welcome_sky(scale, 1.)
        .shader(shader)
        .opacity(smooth(frame, 0., 82.));
    let mut root = col()
        .key("onboarding")
        .w_full()
        .h_full()
        .center()
        .instant_changes()
        .child(layer().child(sky));
    if frame < 406. {
        let rise = smooth(frame, 263., 319.);
        let exit = smooth(frame, 389., 406.);
        let y = 168. * (-(frame - 266.).max(0.) / 20.).exp();
        root = root.child(
            layer().center().child(
                planet(148.)
                    .offset(0., y - 22. * smooth(frame, 306., 406.) - 34. * exit)
                    .opacity(rise * (1. - exit))
                    .blur(9. * (1. - rise + exit)),
            ),
        );
    }
    if frame >= 266. {
        root = root.child(el().absolute(0., 0.).w_full().h(42.).window_drag());
    }
    root.child(welcome_reveal(
        |index| {
            let start = 442. + 1.85 * index;
            smooth(frame, start, start + 56.)
        },
        smooth(frame, 540., 600.),
        |t| 7.5 * (1. - t).powi(2),
    ))
}

fn sky(scale: f32, (w, h): (f32, f32)) -> El {
    let mut root = col()
        .w_full()
        .h_full()
        .center()
        .gradient(color("#f3f5ff"), color("#e0e7ff"));
    for (center, radii, hex) in [
        ([0.02, 0.2], [0.52 * w, h], "#a5dcff"),
        ([0.11, 1.07], [0.59 * w, 0.77 * h], "#839dff"),
        ([1., 0.78], [0.46 * w, 0.95 * h], "#b4a1ff"),
        ([0.91, 0.04], [0.36 * w, 0.66 * h], "#ffdbea"),
        ([0.49, 0.4], [0.51 * w, 0.78 * h], "#ffffff"),
    ] {
        let c = color(hex);
        root = root.child(layer().radial_gradient(center, radii, [(0., c), (1., c.alpha(0.))]));
    }
    root.child(components::grain::layer(true, 24, scale))
}

pub(super) fn view(state: &AppState, setup: &Setup, cx: &mut Cx<AppState>) -> El {
    let scale = cx.env().scale;
    let window = cx.window_size();
    #[cfg(elaris_ui = "macos")]
    if setup.intro()
        && let Some(launch) = &setup.launch
        && !cx.is_reduced_motion()
    {
        return launch_view(scale, launch.frame);
    }
    let p = setup.progress;
    let intro = if setup.intro() { p } else { 1. };
    let mut root = if setup.step == Step::Welcome {
        welcome_sky(scale, intro)
    } else {
        sky(scale, window)
    };
    if !setup.finishing && !setup.intro() && p < 0.68 {
        let fade = 1. - smooth(p, 0., 0.68);
        if setup.step == Step::Look && !setup.back {
            root = root.child(welcome_sky(scale, 1.).absolute(0., 0.).opacity(fade));
        } else if setup.step == Step::Welcome && setup.back {
            root = root.child(sky(scale, window).absolute(0., 0.).opacity(fade));
        }
    }
    root = root.child(el().absolute(0., 0.).w_full().h(42.).window_drag());
    if intro < 0.30 {
        let rise = smooth(intro, 0., 0.15);
        let exit = smooth(intro, 0.19, 0.30);
        root = root.child(
            layer().center().child(
                planet(132.)
                    .offset(0., 32. * (1. - rise) - 18. * exit)
                    .scale(0.84 + 0.16 * rise)
                    .blur(6. * (1. - rise + exit))
                    .opacity(rise * (1. - exit)),
            ),
        );
    }
    STAGE.with(|stage| {
        stage.set(Stage {
            progress: if setup.finishing { 1. } else { p },
            direction: if setup.back { -1. } else { 1. },
            height: (window.1 - 56.).clamp(414., 504.),
        })
    });
    let body = match setup.step {
        Step::Welcome if setup.intro() => welcome(intro),
        Step::Welcome => enter(welcome(1.), 0.),
        Step::Look => look(state),
        Step::Preferences => preferences(state, cx),
        Step::DefaultBrowser => default_browser(state, cx),
        Step::Bookmarks => bookmarks(state, setup, cx),
    };
    if setup.finishing {
        return reveal(root, body, p, window, state.sidebar_on_right());
    }
    root.key("onboarding")
        .frame_motion(elaris_ui::Anim::INSTANT)
        .child(body)
}

#[derive(Clone, Copy)]
struct Stage {
    progress: f32,
    height: f32,
    /// 1 when moving forward, -1 when going back.
    direction: f32,
}

thread_local! {
    static STAGE: std::cell::Cell<Stage> = const {
        std::cell::Cell::new(Stage { progress: 1., direction: 1., height: 414. })
    };
}

fn enter(child: El, start: f32) -> El {
    let Stage {
        progress,
        direction,
        ..
    } = STAGE.with(std::cell::Cell::get);
    let t = ease_out(span(progress, start, start + 0.6));
    child
        .opacity(t)
        .offset(direction * theme::SETUP_STEP_SLIDE * (1. - t), 0.)
}

fn page(title: &str, subtitle: &str, body: El, back: Step, forward: El) -> El {
    let Stage {
        height, direction, ..
    } = STAGE.with(std::cell::Cell::get);
    let from_welcome = back == Step::Welcome && direction > 0.;
    let nav = navigation(back, forward);
    let header = col()
        .items_center()
        .gap(7.)
        .child(heading(title, 35. + (height - 414.) * 0.1).role("heading"))
        .child(detail(subtitle));
    col()
        .items_center()
        .justify_between()
        .h(height)
        .child(enter(header, if from_welcome { 0.24 } else { 0. }))
        .child(enter(body, if from_welcome { 0.32 } else { 0.12 }))
        .child(if from_welcome { enter(nav, 0.4) } else { nav })
}

fn span(p: f32, from: f32, to: f32) -> f32 {
    ((p - from) / (to - from)).clamp(0., 1.)
}

/// Quint ease-out: a quick start that settles slowly.
fn ease_out(t: f32) -> f32 {
    1. - (1. - t).powi(5)
}

fn reveal(sky: El, body: El, p: f32, (w, h): (f32, f32), right: bool) -> El {
    let leave = smooth(p, 0., 0.36);
    let sweep = smooth(p, 0.12, 1.);
    let center = [if right { 1.3 * w } else { -0.3 * w }, 0.36 * h];
    let feather = w * 0.72;
    let reach = (1.3 * w).hypot(0.64 * h);
    let radius = 0.3 * w + (reach + feather - 0.3 * w) * sweep;
    let veil = sky
        .child(
            body.offset(0., -14. * leave)
                .opacity(1. - leave)
                .blur(9. * leave),
        )
        .cutout_circle(center, radius - feather, radius)
        .opacity(1. - smooth(p, 0.28, 1.));
    el().w_full()
        .h_full()
        .key("onboarding")
        .instant_changes()
        .hit()
        .child(veil)
}
