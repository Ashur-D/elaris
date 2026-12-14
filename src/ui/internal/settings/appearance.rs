//! Appearance: the browser layout and page style, colour, the window's material, font and motion.

use elaris_ui::tok::space;
use elaris_ui::tok::type_;
use elaris_ui::{Drag, El, Key, Phase, col, el, row, text, text_input};
use elaris_ui_kit::{Button, ButtonVariant};

use crate::app::AppState;
use crate::platform::haptics::{self, Haptic};
use crate::ui::components::menu::Dropdown;
use crate::ui::components::widgets::{row_title, switch_kit};
use crate::ui::customize::{self, Change};
use crate::ui::internal::PageContext;
use crate::ui::theme::{self, Theme};
use elaris_core::appearance::AccentColor;
use elaris_core::settings::{LAYOUT_PRESETS, PageStyle};

use super::entry::Entry;
use super::row::{marked, preference, setting, toggle};
use super::section;
use super::visual;

const ACCENT_SWATCH_SIZE: f32 = 36.0;
const ACCENT_DOT_SIZE: f32 = 20.0;
const ACCENT_GAP: f32 = 5.0;
const SLIDER_HEIGHT: f32 = 22.0;
const SLIDER_TRACK: f32 = 4.0;
const SLIDER_KNOB: f32 = 16.0;
const SLIDER_TRAVEL: f32 = theme::PAGE_CONTROL_WIDTH - SLIDER_KNOB;

const LAYOUT: Entry = Entry::new(
    "browser-layout",
    "Browser layout",
    "Where the tabs and the address bar sit.",
)
.keywords(&[
    "classic",
    "dynamic",
    "compact",
    "vertical",
    "horizontal",
    "preset",
]);
const PAGE_STYLE: Entry = Entry::new(
    "page-style",
    "Page style",
    "Show the page as a card with rounded corners, or edge to edge.",
)
.keywords(&["card", "rounded", "corners", "frame"]);
const FORCE_DARK: Entry = Entry::new(
    "force-dark",
    "Force dark mode",
    "Darken web pages that don\u{2019}t provide a dark theme of their own.",
)
.keywords(&["night", "dark", "theme", "invert"]);
const ACCENT: Entry = Entry::new(
    "accent-colour",
    "Accent colour",
    "The colour used for interactive emphasis.",
)
.keywords(&["color", "highlight", "blue", "theme"]);
const WINDOW_COLOUR: Entry = Entry::new(
    "window-colour",
    "Window colour",
    "Tint the window behind the interface. Opacity sets how strongly it shows.",
)
.keywords(&["background", "color", "tint", "hex"]);
const GLASS: Entry = Entry::new(
    "glass",
    "Glass",
    if cfg!(elaris_ui = "linux") {
        "Blur the desktop behind the window when supported by your compositor. The compositor controls blur strength."
    } else {
        "What is behind the window shows through the tabs and the frame, blurred."
    },
)
.keywords(&["blur", "translucent", "transparent", "vibrancy"]);
#[cfg(not(elaris_ui = "linux"))]
const GLASS_STYLE: Entry = Entry::new(
    "glass-style",
    "Glass style",
    "Frosted, or the Mac\u{2019}s Liquid Glass.",
)
.keywords(&["frosted", "liquid"])
.when(glass_on);
const TRANSPARENCY: Entry = Entry::new(
    "glass-transparency",
    "Transparency",
    "From the space\u{2019}s colour on the glass to clear glass.",
)
.keywords(&["opacity", "tint", "glass"])
.when(glass_on);
const GRAIN: Entry =
    Entry::new("grain", "Grain", "A still noise over the window.").keywords(&["noise", "texture"]);
const GRAIN_INTENSITY: Entry = Entry::new(
    "grain-intensity",
    "Grain intensity",
    "How strong the noise is.",
)
.keywords(&["noise", "strength"])
.when(grain_on);
const FONT: Entry = Entry::new(
    "font",
    "Interface font",
    "Used for tabs, menus, and settings.",
)
.keywords(&["typeface", "text", "family"]);
const REDUCE_MOTION: Entry = Entry::new(
    "reduce-motion",
    "Reduce motion",
    "Minimise animations and transitions throughout Elaris.",
)
.keywords(&["animation", "transitions", "accessibility"]);

fn glass_on(state: &AppState) -> bool {
    state.settings.glass_enabled
}

fn grain_on(state: &AppState) -> bool {
    state.settings.grain_enabled
}

pub(super) const ENTRIES: &[&Entry] = &[
    &LAYOUT,
    &PAGE_STYLE,
    &FORCE_DARK,
    &ACCENT,
    &WINDOW_COLOUR,
    &GLASS,
    #[cfg(not(elaris_ui = "linux"))]
    &GLASS_STYLE,
    &TRANSPARENCY,
    &GRAIN,
    &GRAIN_INTENSITY,
    &FONT,
    &REDUCE_MOTION,
];

pub(super) fn sections(cx: &mut PageContext) -> Vec<El> {
    vec![
        layout(cx),
        colours(cx),
        window_colour(cx),
        material(cx),
        fonts(cx),
        motion(cx),
    ]
}

/// The browser's arrangement and page style, each drawn as a miniature window.
fn layout(cx: &mut PageContext) -> El {
    let state = cx.state;
    let theme = cx.theme;
    let current = state.layout_preset();
    let count = LAYOUT_PRESETS.len();
    let presets = LAYOUT_PRESETS.iter().enumerate().map(|(index, preset)| {
        let id = preset.id;
        visual::option(
            theme,
            format!("layout-{}", preset.label.to_lowercase()),
            preset.label,
            current == Some(id),
            (index, count),
            visual::layout_sketch(theme, preset, state.settings.page_style),
        )
        .on_press_tx(move |state: &mut AppState, tx| {
            state.set_layout_preset(id);
            tx.animated();
            tx.motion(theme::SIDEBAR_TOGGLE);
        })
    });
    let styles = PageStyle::ALL.iter().enumerate().map(|(index, &style)| {
        visual::option(
            theme,
            format!("page-style-{}", style.config_key()),
            style.label(),
            state.settings.page_style == style,
            (index, PageStyle::ALL.len()),
            visual::page_style_sketch(theme, style),
        )
        .on_press_tx(move |state: &mut AppState, tx| {
            state.set_page_style(style);
            tx.animated();
        })
    });
    let titled = |entry: &Entry, note: Option<&str>, options: El| {
        let mut copy = col()
            .w_full()
            .gap(theme::PAGE_ROW_COPY_GAP)
            .child(row_title(entry.title, theme))
            .child(
                text(entry.description)
                    .font(type_::BODY)
                    .color(theme.text_muted)
                    .wrap(),
            );
        if let Some(note) = note {
            copy = copy.child(text(note).font(type_::BODY).color(theme.text_muted).wrap());
        }
        marked(
            cx,
            entry.key(),
            col()
                .w_full()
                .gap(theme::PAGE_ROW_PADDING)
                .child(copy)
                .child(options),
        )
    };
    // A layout assembled by hand in Tabs & sidebar matches no preset, and none is marked.
    let custom = current
        .is_none()
        .then_some("Custom: set up in Tabs & sidebar.");
    section(
        "Layout",
        theme,
        [
            titled(
                &LAYOUT,
                custom,
                visual::group("layout-options", "Browser layout", presets),
            ),
            titled(
                &PAGE_STYLE,
                None,
                visual::group("page-style-options", "Page style", styles),
            ),
        ],
    )
}

fn colours(cx: &mut PageContext) -> El {
    let state = cx.state;
    section(
        "Colour",
        cx.theme,
        [
            preference(
                cx,
                &FORCE_DARK,
                |s| s.settings.force_dark,
                AppState::set_force_dark,
            ),
            setting(
                cx,
                &ACCENT,
                accent_color_control(state.settings.accent_color, cx.theme),
            ),
        ],
    )
}

/// Glass and its style and transparency. Elaris draws glass on macOS and on Linux compositors that
/// blur behind windows.
fn glass_rows(cx: &PageContext, kit: &elaris_ui_kit::Kit) -> Vec<El> {
    let state = cx.state;
    let glass = elaris_ui_kit::Switch::new(state.settings.glass_enabled)
        .standard()
        .label("Glass")
        .hide_label()
        .on_toggle_tx(|state: &mut AppState, tx| {
            state.set_glass_enabled(!state.settings.glass_enabled);
            tx.animated();
        })
        .build(kit);
    let mut rows = vec![toggle(cx, &GLASS, glass)];
    // The other glass settings only show through glass, so their rows leave while it is off.
    if glass_on(state) {
        // Compositor blur has one look, so the style choice is the Mac's alone.
        #[cfg(not(elaris_ui = "linux"))]
        rows.push(setting(cx, &GLASS_STYLE, glass_style(cx)));
        rows.push(setting(
            cx,
            &TRANSPARENCY,
            percent_slider(
                state,
                cx.theme,
                "transparency-slider",
                "Transparency",
                |state| 100u8.saturating_sub(state.settings.tint_opacity),
                |state, value| state.set_tint_opacity(100u8.saturating_sub(value)),
            ),
        ));
    }
    rows
}

/// Frosted or Liquid Glass.
#[cfg(not(elaris_ui = "linux"))]
fn glass_style(cx: &PageContext) -> El {
    use elaris_core::appearance::GlassStyle;

    elaris_ui_kit::SegmentedControl::new(
        &GlassStyle::ALL.map(GlassStyle::label),
        GlassStyle::ALL
            .iter()
            .position(|style| *style == cx.state.settings.glass_style),
    )
    .width(Some(theme::PAGE_CONTROL_WIDTH))
    .label("Glass style")
    .on_pick(|state: &mut AppState, index, _| state.set_glass_style(GlassStyle::ALL[index]))
    .build(&cx.kit)
}

/// What the window is made of: glass and grain, each with its strength while on.
fn material(cx: &mut PageContext) -> El {
    let state = cx.state;
    let kit = switch_kit(&cx.kit);
    let mut rows = glass_rows(cx, &kit);
    let grain = elaris_ui_kit::Switch::new(state.settings.grain_enabled)
        .standard()
        .label("Grain")
        .hide_label()
        .on_toggle_tx(|state: &mut AppState, tx| {
            state.set_grain_enabled(!state.settings.grain_enabled);
            tx.animated();
        })
        .build(&kit);
    rows.push(toggle(cx, &GRAIN, grain));
    if grain_on(state) {
        rows.push(setting(
            cx,
            &GRAIN_INTENSITY,
            percent_slider(
                state,
                cx.theme,
                "grain-slider",
                "Intensity",
                |state| state.settings.grain,
                |state, value| state.set_grain(value),
            ),
        ));
    }
    section("Material", cx.theme, rows)
}

const FONT_SEARCH: &str = "settings-font-search";

/// The window's own colour over the glass, picked the same way as in the Customize popover:
/// the copy and a reset on top, then the colour area beside its sliders.
fn window_colour(cx: &mut PageContext) -> El {
    let settings = &cx.state.settings;
    let apply = |state: &mut AppState, change, _: &mut _| state.apply_customize(change);
    let area = customize::color_square(settings, theme::PAGE_COLOR_AREA_HEIGHT, apply);
    let sliders = customize::color_sliders(settings, cx.theme, apply);
    let color_code = customize::color_code_input(
        &cx.state.customize_color_input,
        cx.theme,
        "settings-background-color-input",
        |state: &mut AppState| &mut state.customize_color_input,
        |state: &mut AppState, tx| {
            if let Some(color) = customize::parse_color_code_live(&state.customize_color_input.text)
            {
                tx.animated();
                state.apply_customize(Change::Color(Some(color)));
            }
        },
    );
    // Always present, so the row doesn't change shape as the colour is set.
    let reset = Button::new("Reset")
        .variant(ButtonVariant::GhostMuted)
        .disabled(settings.background_color.is_none())
        .on_press(|state: &mut AppState| state.apply_customize(Change::Color(None)))
        .build(&cx.kit)
        .key("background-reset");
    let copy = col()
        .grow(1.0)
        .min_w(0.0)
        .gap(theme::PAGE_ROW_COPY_GAP)
        .child(row_title(WINDOW_COLOUR.title, cx.theme))
        .child(
            text(WINDOW_COLOUR.description)
                .font(type_::BODY)
                .color(cx.theme.text_muted)
                .wrap(),
        );
    let header = row()
        .w_full()
        .gap(theme::PAGE_ROW_GAP)
        .center_y()
        .child(copy)
        .child(reset);
    let picker = if cx.compact {
        col().w_full().gap(space::S3).child(area).child(sliders)
    } else {
        // Two equal halves: the colour area, and the sliders centred beside it.
        row()
            .w_full()
            .gap(theme::PAGE_ROW_GAP)
            .child(col().w(0.0).grow(1.0).child(area))
            .child(
                col()
                    .w(0.0)
                    .grow(1.0)
                    .h(theme::PAGE_COLOR_AREA_HEIGHT)
                    .justify_center()
                    .child(sliders),
            )
    };
    let body = col()
        .w_full()
        .gap(theme::PAGE_ROW_PADDING)
        .child(header)
        .child(picker)
        .child(color_code);
    section(
        "Background",
        cx.theme,
        [marked(cx, WINDOW_COLOUR.key(), body)],
    )
}

fn fonts(cx: &mut PageContext) -> El {
    let state = cx.state;
    let input = text_input(&state.font_search, type_::BODY)
        .key(FONT_SEARCH)
        .single_line()
        .grow(1.0)
        .min_w(0.0)
        .color(cx.theme.text)
        .caret(cx.theme.text, cx.theme.selection)
        .no_focus_ring()
        .placeholder("Search fonts", cx.theme.text_muted)
        .label("Search fonts")
        .on_edit(|state: &mut AppState| &mut state.font_search)
        .on_input_key(|state: &mut AppState, event, _| {
            if event.key == Key::Escape {
                state.open_dropdown = None;
                true
            } else {
                false
            }
        });
    let search = row()
        .h(theme::FIELD_HEIGHT)
        .min_h(theme::FIELD_HEIGHT)
        .center_y()
        .px(theme::FIELD_PADDING)
        .radius(theme::FIELD_RADIUS)
        .continuous_corners()
        .fill(cx.theme.overlay_control)
        .child(input);
    let families = if state.open_dropdown == Some(AppState::FONT_PICKER) {
        state.font_choices()
    } else {
        vec![state.settings.font.clone()]
    };
    let font = Dropdown::new(AppState::FONT_PICKER, "Interface font")
        .options(families.into_iter().map(|family| (family.clone(), family)))
        .current(state.settings.font.clone())
        .search(search)
        .on_open(|state, tx| {
            state.prepare_font_picker();
            tx.focus_when_shown(FONT_SEARCH, false);
        })
        .on_choose(|state, family: String| state.set_font(&family))
        .build(state, cx.theme, cx.overlays);
    section("Font", cx.theme, [setting(cx, &FONT, font)])
}

fn motion(cx: &mut PageContext) -> El {
    section(
        "Motion",
        cx.theme,
        [preference(
            cx,
            &REDUCE_MOTION,
            |s| s.settings.reduce_motion,
            AppState::set_reduce_motion,
        )],
    )
}

fn accent_color_control(selected: AccentColor, theme: &Theme) -> El {
    let mut choices = row()
        .key("accent-colour-options")
        .role("radiogroup")
        .label("Accent colour")
        .w(ACCENT_SWATCH_SIZE * AccentColor::ALL.len() as f32
            + ACCENT_GAP * (AccentColor::ALL.len() - 1) as f32)
        .gap(ACCENT_GAP)
        .center_y();

    for (index, accent) in AccentColor::ALL.into_iter().enumerate() {
        let is_selected = selected == accent;
        let mut choice = el()
            .key(format!("accent-colour-{}", accent.config_key()))
            .role("radio")
            .label(accent.label())
            .checked(is_selected)
            .position_in_set(index + 1, AccentColor::ALL.len())
            .size(ACCENT_SWATCH_SIZE, ACCENT_SWATCH_SIZE)
            .radius(ACCENT_SWATCH_SIZE / 2.0)
            .center()
            .focus_ring(theme::FOCUS_WIDTH, 1.0, theme.focus)
            .hover(theme.hover)
            .press(theme.press)
            .on_press(move |state: &mut AppState| state.set_accent_color(accent))
            .child(
                el().key("swatch")
                    .size(ACCENT_DOT_SIZE, ACCENT_DOT_SIZE)
                    .radius(ACCENT_DOT_SIZE / 2.0)
                    .fill(theme::accent_color(accent))
                    .a11y_hidden(),
            );
        if is_selected {
            choice = choice.border(3.0, theme.accent);
        }
        choices = choices.child(choice);
    }

    choices
}

/// Writes a slider value, snapping once as it reaches either end.
fn set_with_haptic(
    state: &mut AppState,
    value: u8,
    get: fn(&AppState) -> u8,
    set: fn(&mut AppState, u8),
) {
    let before = get(state);
    set(state, value);
    if before != value && matches!(value, 0 | 100) {
        haptics::play(Haptic::Snap);
    }
}

/// A 0 through 100 slider for the value `get` reads from the state and `set` writes back.
fn percent_slider(
    state: &AppState,
    theme: &Theme,
    key: &'static str,
    label: &'static str,
    get: fn(&AppState) -> u8,
    set: fn(&mut AppState, u8),
) -> El {
    let value = get(state).min(100);
    let position = SLIDER_KNOB / 2.0 + f32::from(value) / 100.0 * SLIDER_TRAVEL;
    el().key(key)
        .role("slider")
        .label(label)
        .range_value(f64::from(value), 0.0, 100.0)
        .range_step(1.0)
        .a11y_value(format!("{value}%"))
        .size(theme::PAGE_CONTROL_WIDTH, SLIDER_HEIGHT)
        .on_step(move |state: &mut AppState, steps, _| {
            let next = (i16::from(get(state)) + steps as i16).clamp(0, 100) as u8;
            set_with_haptic(state, next, get, set);
        })
        .on_drag(
            move |state: &mut AppState, drag: &mut Drag, _| match drag.phase {
                Phase::Down => {
                    drag.data = f32::from(get(state));
                    set(state, slider_value_at(drag.x));
                }
                Phase::Move => set_with_haptic(state, slider_value_at(drag.x), get, set),
                Phase::Up if drag.cancelled() => set(state, drag.data.clamp(0.0, 100.0) as u8),
                Phase::Up => {}
            },
        )
        .child(
            el().key("track")
                .absolute(0.0, (SLIDER_HEIGHT - SLIDER_TRACK) / 2.0)
                .size(theme::PAGE_CONTROL_WIDTH, SLIDER_TRACK)
                .radius(SLIDER_TRACK / 2.0)
                .fill(theme.control_border),
        )
        .child(
            el().key("fill")
                .absolute(0.0, (SLIDER_HEIGHT - SLIDER_TRACK) / 2.0)
                .size(position, SLIDER_TRACK)
                .radius(SLIDER_TRACK / 2.0)
                .fill(theme.focus),
        )
        .child(
            el().key("knob")
                .absolute(
                    position - SLIDER_KNOB / 2.0,
                    (SLIDER_HEIGHT - SLIDER_KNOB) / 2.0,
                )
                .size(SLIDER_KNOB, SLIDER_KNOB)
                .radius(SLIDER_KNOB / 2.0)
                .fill(theme.icon),
        )
}

/// The 0 through 100 value under a pointer `x` points from the slider's left edge.
fn slider_value_at(x: f32) -> u8 {
    (((x - SLIDER_KNOB / 2.0) / SLIDER_TRAVEL).clamp(0.0, 1.0) * 100.0).round() as u8
}
