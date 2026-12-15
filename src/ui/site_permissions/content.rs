// SPDX-License-Identifier: GPL-3.0-only

use elaris_ui::tok::type_;
use elaris_ui::{El, PopupItem, PopupMenu, Shape, Transition, Tx, el, icon, row, text};

use crate::app::AppState;
use crate::site_controls::{
    SiteControlAction, SiteControlEvent, SiteControlPresentation, SiteControlsPage,
};
use crate::ui::components::controls;
use crate::ui::components::rule::hairline;
use crate::ui::icons;
use crate::ui::site_control_style as design;
use crate::ui::theme::{self, Theme};
use elaris_core::permissions::{AutoplayPolicy, PermissionKind, PermissionState};
use elaris_core::settings::SiteForceDark;

/// The overflow button's key, which its menu anchors to.
const MORE_KEY: &str = "site-controls-overflow";

/// Where the controls send their edits, so the same panel drives the app's state or a native
/// popover's copy of it.
pub(crate) type Apply<S> = fn(&mut S, SiteControlEvent, &mut Tx);

/// What the panel draws.
pub(crate) struct Panel<'a> {
    pub(crate) site: &'a SiteControlPresentation,
    pub(crate) page: SiteControlsPage,
    /// The action showing its confirmation.
    pub(crate) done: Option<SiteControlAction>,
    pub(crate) theme: &'a Theme,
    pub(crate) reduced: bool,
}

/// `child` on the panel the Rune popover draws; a native popover draws its own.
#[cfg(not(elaris_ui = "macos"))]
pub(super) fn shell(theme: &Theme, reduced_motion: bool, child: El) -> El {
    crate::ui::components::widgets::block_pointer(elaris_ui::col())
        .key("site-controls-popover")
        .w(design::WIDTH)
        .padding(design::PADDING)
        .gap(0.0)
        .radius(design::OUTER_RADIUS)
        .continuous_corners()
        .fill(theme.overlay_panel)
        .border(1.0, theme.overlay_border)
        .shadow(
            theme::MENU_SHADOW_Y,
            theme::MENU_SHADOW_BLUR,
            theme.overlay_shadow,
        )
        .transition(theme::overlay_reveal(reduced_motion))
        .token_motion(if reduced_motion {
            elaris_ui::Spring::NONE
        } else {
            theme::OMNIBOX_MOTION
        })
        .child(child)
}

/// The page the panel is on. Its width is the popover's less its padding.
pub(crate) fn content<S: 'static>(panel: &Panel, apply: Apply<S>) -> El {
    let Panel {
        site, page, theme, ..
    } = *panel;
    let transition = if panel.reduced {
        Transition::none()
    } else {
        Transition::opacity()
    };
    match page {
        SiteControlsPage::Main => main_page(panel, apply),
        SiteControlsPage::Security => security_page(theme, site, apply),
        SiteControlsPage::More => more_page(theme, site, apply),
    }
    .key(format!("site-controls-page-{}", page_key(page)))
    .transition(transition)
}

fn page_key(page: SiteControlsPage) -> &'static str {
    match page {
        SiteControlsPage::Main => "main",
        SiteControlsPage::Security => "security",
        SiteControlsPage::More => "more",
    }
}

fn main_page<S: 'static>(panel: &Panel, apply: Apply<S>) -> El {
    let Panel { site, theme, .. } = *panel;
    let mut main = elaris_ui::col().w_full().gap(0.0);
    main = main.child(action_tiles(panel, apply));

    if site.origin.is_none() {
        let message = if site.url.is_some() {
            "Elaris pages do not use website permissions."
        } else {
            "Open a website to manage its permissions."
        };
        return main.child(note(message, theme).mt(design::SECTION_GAP));
    }

    main = main.child(
        row()
            .key("site-controls-heading")
            .h(design::CAPTION_HEIGHT)
            .px(design::INSET)
            .mt(design::SECTION_GAP / 2.0)
            .center_y()
            .child(
                text("Permissions")
                    .font(design::CAPTION)
                    .color(theme.text_muted)
                    .role("heading"),
            ),
    );
    if site.permissions_ready {
        for (kind, permission) in listed_permissions(site) {
            main = main.child(permission_row(theme, kind, permission, apply).mb(design::ROW_GAP));
        }
    } else {
        main = main.child(note(
            "Private permissions are available when the page is ready.",
            theme,
        ));
    }
    main = main
        .child(
            row()
                .key("site-controls-appearance-heading")
                .h(design::CAPTION_HEIGHT)
                .px(design::INSET)
                .mt(design::SECTION_GAP / 2.0)
                .center_y()
                .child(
                    text("Appearance")
                        .font(design::CAPTION)
                        .color(theme.text_muted)
                        .role("heading"),
                ),
        )
        .child({
            let mut appearance = elaris_ui::col()
                .w_full()
                .gap(design::ROW_GAP)
                .child(force_dark_row(theme, site, apply));
            if !site.private {
                appearance = appearance.child(autoplay_row(theme, site, apply));
            }
            appearance
        });
    main.child(separator(theme).my(design::SECTION_GAP / 2.0))
        .child(site_footer(theme, site, apply))
}

/// `button` sending `event` when pressed.
fn press<S: 'static>(button: El, apply: Apply<S>, event: SiteControlEvent) -> El {
    button.on_press_tx(move |state: &mut S, tx: &mut Tx| apply(state, event, tx))
}

/// The site's host and connection status at the bottom of its controls.
fn site_footer<S: 'static>(
    theme: &Theme,
    presentation: &SiteControlPresentation,
    apply: Apply<S>,
) -> El {
    let (status, glyph) = connection(presentation);
    let chip = row()
        .key("site-security-chip")
        .h_full()
        .grow(1.0)
        .min_w(0.0)
        .px(design::INSET)
        .gap(design::ICON_GAP)
        .center_y()
        .radius(design::INNER_RADIUS)
        .hover(theme.hover)
        .press(theme.press)
        .focus_ring(theme::FOCUS_WIDTH, 1.0, theme.focus)
        .label(format!("{}, {status}", hostname(presentation)))
        .role("button")
        .focusable(true)
        .child(icon(glyph, design::ROW_GLYPH).color(theme.icon))
        .child(
            text(hostname(presentation).to_owned())
                .font(design::ROW_TITLE)
                .color(theme.text)
                .grow(1.0)
                .min_w(0.0)
                .single_line()
                .truncate(),
        )
        .child(icon(&icons::CHEVRON_RIGHT, 11.0).color(theme.text_muted));
    let more = header_button(
        MORE_KEY,
        "More site actions",
        &icons::MORE,
        design::CYCLE_ROW_HEIGHT,
        theme,
    );
    row()
        .key("site-controls-footer")
        .w_full()
        .h(design::CYCLE_ROW_HEIGHT)
        .gap(design::ROW_GAP)
        .center_y()
        .child(press(
            chip,
            apply,
            SiteControlEvent::Page(SiteControlsPage::Security),
        ))
        .child(more.on_press_tx({
            let site = presentation.clone();
            move |state: &mut S, tx: &mut Tx| open_more(tx, &site, apply, state)
        }))
}

/// An icon button for the panel. The panel also runs in the native popover, whose state is not the
/// app's, so it can't take the shared hover highlight, whose handler needs the app's state.
fn header_button(
    key: &str,
    label: &str,
    glyph: &'static elaris_ui::Icon,
    size: f32,
    theme: &Theme,
) -> El {
    controls::icon_button_style(key, label, glyph, size, theme)
        .hover(theme.overlay_control_hover)
        .role("button")
        .focusable(true)
}

/// A subpage's header: a way back, the title and the site, and a way to close the controls.
fn page_header<S: 'static>(theme: &Theme, title: &str, subtitle: &str, apply: Apply<S>) -> El {
    let back = header_button(
        "site-controls-back",
        "Back to site settings",
        &icons::BACK,
        theme::ICON_BUTTON,
        theme,
    );
    let close = header_button(
        "site-controls-close",
        "Close site controls",
        &icons::CLOSE,
        theme::ICON_BUTTON,
        theme,
    );
    row()
        .key("site-controls-header")
        .w_full()
        .h(design::HEADER_HEIGHT)
        .gap(design::ROW_GAP)
        .center_y()
        .child(press(
            back,
            apply,
            SiteControlEvent::Page(SiteControlsPage::Main),
        ))
        .child(title_stack(title, subtitle, theme).px(design::ROW_GAP))
        .child(press(close, apply, SiteControlEvent::Close))
}

/// A subpage: its header, then `body` beneath a separator.
fn subpage<S: 'static>(
    theme: &Theme,
    presentation: &SiteControlPresentation,
    title: &str,
    apply: Apply<S>,
    body: El,
) -> El {
    elaris_ui::col()
        .w_full()
        .gap(0.0)
        .child(page_header(theme, title, hostname(presentation), apply))
        .child(separator(theme).my(design::SECTION_GAP / 2.0))
        .child(body)
}

fn security_page<S: 'static>(
    theme: &Theme,
    presentation: &SiteControlPresentation,
    apply: Apply<S>,
) -> El {
    let (status, glyph) = connection(presentation);
    let description = if presentation.https_scheme {
        "Your information, such as passwords and payment details, is encrypted when sent to this site."
    } else {
        "Avoid sending passwords or payment information to this site."
    };
    let body = row()
        .key("site-security-status")
        .w_full()
        .px(design::INSET)
        .py(design::SECTION_GAP)
        .gap(design::ICON_GAP)
        .items_start()
        .child(icon(glyph, design::ROW_GLYPH).color(theme.icon))
        .child(
            elaris_ui::col()
                .grow(1.0)
                .min_w(0.0)
                .gap(design::ROW_GAP * 2.0)
                .child(text(status).font(design::TITLE).color(theme.text))
                .child(
                    text(description)
                        .font(design::SUBTITLE.lh(16.0))
                        .color(theme.text_muted)
                        .wrap()
                        .h(design::EXPLANATION_HEIGHT),
                ),
        );
    subpage(theme, presentation, "Security", apply, body)
}

/// The actions behind the overflow button, in groups the native menu separates.
fn more_groups(site: &SiteControlPresentation) -> Vec<Vec<(String, bool, SiteControlEvent)>> {
    let choice = |label: &str, event| (label.to_owned(), false, event);
    let mut site_actions = Vec::new();
    if !site.private || site.permissions_ready {
        let label = if site.private {
            "Reset private permissions for this site"
        } else {
            "Reset settings for this site"
        };
        site_actions.push(choice(label, SiteControlEvent::Reset));
    }
    if site.url.is_some() {
        site_actions.push(choice("Copy page address", SiteControlEvent::CopyAddress));
    }
    vec![
        vec![choice("Clear Cache", SiteControlEvent::ClearCache)],
        site_actions,
        vec![choice(
            "All Site Settings",
            SiteControlEvent::Action(SiteControlAction::Settings),
        )],
    ]
}

/// The actions on the more page.
fn more_choices(site: &SiteControlPresentation) -> Vec<(String, bool, SiteControlEvent)> {
    more_groups(site).into_iter().flatten().collect()
}

/// Opens the overflow actions as the platform's menu below the overflow button. Where the
/// platform has none, it opens the more page.
fn open_more<S: 'static>(
    tx: &mut Tx,
    site: &SiteControlPresentation,
    apply: Apply<S>,
    state: &mut S,
) {
    if cfg!(test) || !elaris_ui::popup_menu_supported() {
        apply(state, SiteControlEvent::Page(SiteControlsPage::More), tx);
        return;
    }
    let mut menu = PopupMenu::new();
    let mut events = Vec::new();
    for group in more_groups(site)
        .into_iter()
        .filter(|group| !group.is_empty())
    {
        if !events.is_empty() {
            menu = menu.separator();
        }
        for (label, _, event) in group {
            menu = menu.item(PopupItem::new(events.len().to_string(), label));
            events.push(event);
        }
    }
    tx.popup_menu(
        menu,
        MORE_KEY,
        move |state: &mut S, picked: Option<&str>, tx: &mut Tx| {
            let event = picked
                .and_then(|id| id.parse::<usize>().ok())
                .and_then(|index| events.get(index).copied());
            if let Some(event) = event {
                apply(state, event, tx);
            }
        },
    );
}

/// The permissions the main page lists: a private window lists only those it can change.
fn listed_permissions(
    site: &SiteControlPresentation,
) -> impl Iterator<Item = (PermissionKind, PermissionState)> {
    let private = site.private;
    site.permissions
        .into_iter()
        .filter(move |(kind, _)| !private || crate::engine::PRIVATE_PERMISSION_KINDS.contains(kind))
}

/// The height of `page`'s content, inside the popover's padding: what its elements add up to,
/// for a native popover that is given its size.
#[cfg(any(elaris_ui = "macos", test))]
pub(crate) fn height(site: &SiteControlPresentation, page: SiteControlsPage) -> f32 {
    use crate::ui::components::rule::HAIRLINE;

    let rows = |count: usize| {
        count as f32 * design::ROW_HEIGHT + count.saturating_sub(1) as f32 * design::ROW_GAP
    };
    let rule = HAIRLINE + design::SECTION_GAP;
    let subpage = |body: f32| design::HEADER_HEIGHT + rule + body;
    match page {
        SiteControlsPage::Main if site.origin.is_none() => {
            design::ACTION_HEIGHT + design::SECTION_GAP + design::NOTE_HEIGHT
        }
        SiteControlsPage::Main => {
            let permissions = if site.permissions_ready {
                listed_permissions(site).count() as f32
                    * (design::CYCLE_ROW_HEIGHT + design::ROW_GAP)
            } else {
                design::NOTE_HEIGHT
            };
            let appearance = if site.private {
                design::CYCLE_ROW_HEIGHT
            } else {
                design::CYCLE_ROW_HEIGHT * 2.0 + design::ROW_GAP
            };
            design::ACTION_HEIGHT
                + design::SECTION_GAP / 2.0
                + design::CAPTION_HEIGHT
                + permissions
                + design::SECTION_GAP / 2.0
                + design::CAPTION_HEIGHT
                + appearance
                + rule
                + design::CYCLE_ROW_HEIGHT
        }
        SiteControlsPage::Security => subpage(
            design::SECTION_GAP * 2.0
                + design::TITLE.line_height
                + design::ROW_GAP * 2.0
                + design::EXPLANATION_HEIGHT,
        ),
        SiteControlsPage::More => subpage(rows(more_choices(site).len())),
    }
}

fn more_page<S: 'static>(
    theme: &Theme,
    presentation: &SiteControlPresentation,
    apply: Apply<S>,
) -> El {
    let actions = more_choices(presentation);
    subpage(
        theme,
        presentation,
        "More",
        apply,
        choices_list(theme, "site-more-action", actions, apply),
    )
}

/// One row for each choice, with a tick beside the selected one.
fn choices_list<S: 'static>(
    theme: &Theme,
    key: &str,
    choices: impl IntoIterator<Item = (String, bool, SiteControlEvent)>,
    apply: Apply<S>,
) -> El {
    elaris_ui::col()
        .w_full()
        .gap(design::ROW_GAP)
        .children(
            choices
                .into_iter()
                .enumerate()
                .map(|(index, (label, selected, event))| {
                    press(
                        choice_row(theme, format!("{key}-{index}"), &label, selected),
                        apply,
                        event,
                    )
                }),
        )
}

fn choice_row(theme: &Theme, key: String, label: &str, selected: bool) -> El {
    let mut choice = row()
        .key(key)
        .w_full()
        .h(design::ROW_HEIGHT)
        .px(design::INSET)
        .center_y()
        .radius(design::INNER_RADIUS)
        .hover(theme.hover)
        .press(theme.press)
        .focus_ring(theme::FOCUS_WIDTH, 1.0, theme.focus)
        .role("button")
        .label(label.to_owned())
        .focusable(true)
        .child(
            text(label.to_owned())
                .font(design::ROW_TITLE)
                .color(theme.text)
                .grow(1.0)
                .min_w(0.0)
                .single_line()
                .truncate(),
        );
    if selected {
        choice = choice.child(
            elaris_ui::canvas(
                Shape::new()
                    .stroke(icons::TICK.to_vec(), theme::TICK_STROKE, theme.accent)
                    .view_box(theme::ICON, theme::ICON),
            )
            .size(design::ROW_GLYPH, design::ROW_GLYPH),
        );
    }
    choice
}

/// A bold line above a muted one, truncated to the space beside them.
fn title_stack(title: &str, subtitle: &str, theme: &Theme) -> El {
    elaris_ui::col()
        .grow(1.0)
        .min_w(0.0)
        .gap(design::ROW_GAP)
        .child(
            text(title.to_owned())
                .font(design::TITLE)
                .color(theme.text)
                .single_line()
                .truncate(),
        )
        .child(
            text(subtitle.to_owned())
                .font(design::SUBTITLE)
                .color(theme.text_muted)
                .single_line()
                .truncate(),
        )
}

fn note(message: &str, theme: &Theme) -> El {
    text(message.to_owned())
        .w_full()
        .font(type_::BODY.lh(design::NOTE_LINE_HEIGHT))
        .color(theme.text_muted)
        .wrap()
        .px(design::INSET)
        .py(design::SECTION_GAP / 2.0)
        .h(design::NOTE_HEIGHT)
}

fn hostname(presentation: &SiteControlPresentation) -> &str {
    presentation
        .origin
        .as_deref()
        .and_then(|origin| origin.rsplit("//").next())
        .map(|host| host.strip_prefix("www.").unwrap_or(host))
        .unwrap_or("This site")
}

fn connection(presentation: &SiteControlPresentation) -> (&'static str, &'static elaris_ui::Icon) {
    if presentation.https_scheme {
        ("Connection is secure", &icons::LOCK)
    } else {
        ("Connection is not secure", &icons::INFO)
    }
}

fn action_tiles<S: 'static>(panel: &Panel, apply: Apply<S>) -> El {
    let Panel {
        done,
        theme,
        reduced,
        ..
    } = *panel;
    let mut actions = row()
        .key("site-control-actions")
        .w_full()
        .gap(design::ACTION_GAP);
    for action in SiteControlAction::ALL {
        let confirmed = done == Some(action);
        let glyph = match action {
            SiteControlAction::CopyUrl => controls::confirm_glyph(
                "site-action-copy",
                &icons::COPY,
                design::GLYPH,
                confirmed,
                theme,
                reduced,
            ),
            SiteControlAction::DuplicateTab => {
                icon(&icons::DUPLICATE, design::GLYPH).color(theme.text)
            }
            SiteControlAction::Reload => icon(&icons::RELOAD, design::GLYPH).color(theme.text),
            SiteControlAction::Settings => {
                icon(&icons::SITE_CONTROLS, design::GLYPH).color(theme.text)
            }
        };
        let tile = el()
            .key(format!("site-action-{}", action as usize))
            .w((design::WIDTH - design::PADDING * 2.0 - design::ACTION_GAP * 3.0) / 4.0)
            .h(design::ACTION_HEIGHT)
            .center()
            .radius(design::INNER_RADIUS)
            .fill(theme.overlay_control)
            .hover(theme.overlay_control_hover)
            .press(theme.press)
            .press_scale(theme::PRESS_SCALE)
            .focus_ring(theme::FOCUS_WIDTH, 1.0, theme.focus)
            .label(action.label())
            .help(if confirmed {
                action.confirmation().unwrap_or(action.label())
            } else {
                action.label()
            })
            .help_side(elaris_ui::Side::Right)
            .help_open(confirmed)
            .role("button")
            .focusable(true)
            .child(glyph);
        actions = actions.child(press(tile, apply, SiteControlEvent::Action(action)));
    }
    actions
}

/// Returns the action tiles to their glyphs once their confirmation has shown long enough.
pub(crate) fn settle_site_action(state: &mut AppState, clock: f64) -> bool {
    match state.site_action_done {
        Some((_, until)) if clock >= until => {
            state.site_action_done = None;
            true
        }
        _ => false,
    }
}

/// How a cycling row's glyph and value are coloured.
#[derive(Clone, Copy)]
enum Tone {
    Neutral,
    Accent,
    Danger,
}

/// The item after `current` in `all`, wrapping to the first.
fn next<T: Copy + PartialEq>(all: &[T], current: T) -> T {
    let index = all
        .iter()
        .position(|item| *item == current)
        .map_or(0, |i| i + 1);
    all[index % all.len()]
}

/// A single-line setting row: pressing it sends `event`, which moves the setting to its next value.
fn cycle_row<S: 'static>(
    theme: &Theme,
    key: String,
    glyph: &'static elaris_ui::Icon,
    title: &str,
    (value, tone): (&str, Tone),
    apply: Apply<S>,
    event: SiteControlEvent,
) -> El {
    let (glyph_color, value_color) = match tone {
        Tone::Neutral => (theme.icon, theme.text_muted),
        Tone::Accent => (theme.accent, theme.accent),
        Tone::Danger => (theme.danger, theme.danger),
    };
    let row = row()
        .key(key)
        .w_full()
        .h(design::CYCLE_ROW_HEIGHT)
        .px(design::INSET)
        .gap(design::ICON_GAP)
        .center_y()
        .radius(design::INNER_RADIUS)
        .hover(theme.hover)
        .press(theme.press)
        .focus_ring(theme::FOCUS_WIDTH, 1.0, theme.focus)
        .child(icon(glyph, design::ROW_GLYPH).color(glyph_color))
        .child(
            text(title.to_owned())
                .font(design::ROW_TITLE)
                .color(theme.text)
                .grow(1.0)
                .min_w(0.0)
                .single_line()
                .truncate(),
        )
        .child(
            text(value.to_owned())
                .font(design::SUBTITLE)
                .color(value_color)
                .single_line(),
        )
        .role("button")
        .label(format!("{title}, {value}"))
        .focusable(true);
    press(row, apply, event)
}

fn permission_row<S: 'static>(
    theme: &Theme,
    kind: PermissionKind,
    permission: PermissionState,
    apply: Apply<S>,
) -> El {
    let glyph = match kind {
        PermissionKind::Microphone => &icons::MICROPHONE,
        PermissionKind::Camera => &icons::CAMERA,
        PermissionKind::Location => &icons::LOCATION,
        PermissionKind::Notifications => &icons::NOTIFICATIONS,
    };
    let (label, tone) = match permission {
        PermissionState::Ask => ("Default", Tone::Neutral),
        PermissionState::Allow => ("Allowed", Tone::Accent),
        PermissionState::Block => ("Blocked", Tone::Danger),
    };
    let all = [
        PermissionState::Ask,
        PermissionState::Allow,
        PermissionState::Block,
    ];
    cycle_row(
        theme,
        format!("site-permission-{}", kind.key()),
        glyph,
        kind.label(),
        (label, tone),
        apply,
        SiteControlEvent::Permission(kind, next(&all, permission)),
    )
}

fn autoplay_row<S: 'static>(
    theme: &Theme,
    presentation: &SiteControlPresentation,
    apply: Apply<S>,
) -> El {
    let (label, tone) = match presentation.autoplay {
        None => ("Default".to_owned(), Tone::Neutral),
        Some(AutoplayPolicy::Allow) => ("Allowed".to_owned(), Tone::Accent),
        Some(policy) => (policy.label().to_owned(), Tone::Danger),
    };
    let all = std::iter::once(None)
        .chain(AutoplayPolicy::ALL.map(Some))
        .collect::<Vec<_>>();
    cycle_row(
        theme,
        "site-autoplay".to_owned(),
        &icons::AUTOPLAY,
        "Autoplay",
        (&label, tone),
        apply,
        SiteControlEvent::Autoplay(next(&all, presentation.autoplay)),
    )
}

fn force_dark_row<S: 'static>(
    theme: &Theme,
    presentation: &SiteControlPresentation,
    apply: Apply<S>,
) -> El {
    let (label, tone) = match presentation.force_dark {
        SiteForceDark::FollowGlobal => ("Default", Tone::Neutral),
        SiteForceDark::ForceOn => ("On", Tone::Accent),
        SiteForceDark::ForceOff => ("Off", Tone::Neutral),
    };
    cycle_row(
        theme,
        "site-force-dark".to_owned(),
        &icons::CONTRAST,
        "Force dark mode",
        (label, tone),
        apply,
        SiteControlEvent::ForceDark(next(&SiteForceDark::ALL, presentation.force_dark)),
    )
}

fn separator(theme: &Theme) -> El {
    hairline(theme.overlay_border).key("site-controls-separator")
}
