// SPDX-License-Identifier: GPL-3.0-only

use elaris_ui::tok::type_;
use elaris_ui::{El, Shape, Transition, Tx, el, icon, row, text};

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
        SiteControlsPage::Autoplay => autoplay_page(theme, site, apply),
        SiteControlsPage::ForceDark => force_dark_page(theme, site, apply),
        SiteControlsPage::More => more_page(theme, site, apply),
    }
    .key(format!("site-controls-page-{}", page_key(page)))
    .transition(transition)
}

fn page_key(page: SiteControlsPage) -> &'static str {
    match page {
        SiteControlsPage::Main => "main",
        SiteControlsPage::Security => "security",
        SiteControlsPage::Autoplay => "autoplay",
        SiteControlsPage::ForceDark => "force-dark",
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
        .child(force_dark_row(theme, site, apply));
    if !site.private {
        main = main.child(autoplay_row(theme, site, apply));
    }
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
        .help("Show connection security details")
        .help_side(elaris_ui::Side::Top)
        .role("button")
        .focusable(true)
        .child(icon(glyph, design::ROW_GLYPH).color(theme.icon))
        .child(title_stack(hostname(presentation), status, theme))
        .child(icon(&icons::CHEVRON_RIGHT, 11.0).color(theme.text_muted));
    let more = header_button(
        "site-controls-overflow",
        "More site actions",
        &icons::MORE,
        design::HEADER_HEIGHT,
        theme,
    );
    row()
        .key("site-controls-footer")
        .w_full()
        .h(design::HEADER_HEIGHT)
        .gap(design::ROW_GAP)
        .center_y()
        .child(press(
            chip,
            apply,
            SiteControlEvent::Page(SiteControlsPage::Security),
        ))
        .child(press(
            more,
            apply,
            SiteControlEvent::Page(SiteControlsPage::More),
        ))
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

fn autoplay_page<S: 'static>(
    theme: &Theme,
    presentation: &SiteControlPresentation,
    apply: Apply<S>,
) -> El {
    let default = format!("Default ({})", presentation.autoplay_default.label());
    let choices = std::iter::once((None, default))
        .chain(
            AutoplayPolicy::ALL
                .into_iter()
                .map(|policy| (Some(policy), policy.label().to_owned())),
        )
        .map(|(policy, label)| {
            (
                label,
                policy == presentation.autoplay,
                SiteControlEvent::Autoplay(policy),
            )
        });
    subpage(
        theme,
        presentation,
        "Autoplay",
        apply,
        choices_list(theme, "site-autoplay-choice", choices, apply),
    )
}

fn force_dark_page<S: 'static>(
    theme: &Theme,
    presentation: &SiteControlPresentation,
    apply: Apply<S>,
) -> El {
    let choices = SiteForceDark::ALL.map(|choice| {
        let label = match choice {
            SiteForceDark::FollowGlobal => "Follow global setting",
            SiteForceDark::ForceOn => "Force dark on",
            SiteForceDark::ForceOff => "Force dark off",
        };
        (
            label.to_owned(),
            choice == presentation.force_dark,
            SiteControlEvent::ForceDark(choice),
        )
    });
    subpage(
        theme,
        presentation,
        "Force dark mode",
        apply,
        choices_list(theme, "site-force-dark-choice", choices, apply),
    )
}

fn force_dark_row<S: 'static>(
    theme: &Theme,
    presentation: &SiteControlPresentation,
    apply: Apply<S>,
) -> El {
    let label = match presentation.force_dark {
        SiteForceDark::FollowGlobal => "Global setting",
        SiteForceDark::ForceOn => "On for this site",
        SiteForceDark::ForceOff => "Off for this site",
    };
    let row = setting_row(
        theme,
        "site-force-dark".to_owned(),
        &icons::CONTRAST,
        "Force dark mode",
        label,
        presentation.force_dark == SiteForceDark::ForceOn,
    )
    .help("Choose how this site follows Force Dark Mode")
    .help_side(elaris_ui::Side::Right);
    press(
        row,
        apply,
        SiteControlEvent::Page(SiteControlsPage::ForceDark),
    )
}

/// The actions on the more page.
fn more_choices(site: &SiteControlPresentation) -> Vec<(String, bool, SiteControlEvent)> {
    let mut actions = Vec::new();
    if !site.private || site.permissions_ready {
        let label = if site.private {
            "Reset private permissions for this site"
        } else {
            "Reset settings for this site"
        };
        actions.push((label.to_owned(), false, SiteControlEvent::Reset));
    }
    if site.url.is_some() {
        actions.push((
            "Copy page address".to_owned(),
            false,
            SiteControlEvent::CopyAddress,
        ));
    }
    actions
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
                    * (design::PERMISSION_ROW_HEIGHT + design::ROW_GAP)
            } else {
                design::NOTE_HEIGHT
            };
            let autoplay = if site.private {
                0.0
            } else {
                design::ROW_HEIGHT
            };
            design::ACTION_HEIGHT
                + design::SECTION_GAP / 2.0
                + design::CAPTION_HEIGHT
                + permissions
                + design::SECTION_GAP / 2.0
                + design::CAPTION_HEIGHT
                + design::ROW_HEIGHT
                + autoplay
                + rule
                + design::HEADER_HEIGHT
        }
        SiteControlsPage::Security => subpage(
            design::SECTION_GAP * 2.0
                + design::TITLE.line_height
                + design::ROW_GAP * 2.0
                + design::EXPLANATION_HEIGHT,
        ),
        SiteControlsPage::Autoplay => subpage(rows(1 + AutoplayPolicy::ALL.len())),
        SiteControlsPage::ForceDark => subpage(rows(SiteForceDark::ALL.len())),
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

/// A permission row: pressing it cycles the site's setting to the next of Default, Allowed and
/// Blocked.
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
    let (glyph_color, value_color) = match permission {
        PermissionState::Ask => (theme.icon, theme.text_muted),
        PermissionState::Allow => (theme.accent, theme.accent),
        PermissionState::Block => (theme.danger, theme.danger),
    };
    let label = permission_label(permission);
    let row = row()
        .key(format!("site-permission-{}", kind.key()))
        .w_full()
        .h(design::PERMISSION_ROW_HEIGHT)
        .px(design::INSET)
        .gap(design::ICON_GAP)
        .center_y()
        .radius(design::INNER_RADIUS)
        .hover(theme.hover)
        .press(theme.press)
        .focus_ring(theme::FOCUS_WIDTH, 1.0, theme.focus)
        .child(icon(glyph, design::ROW_GLYPH).color(glyph_color))
        .child(
            text(kind.label())
                .font(design::ROW_TITLE)
                .color(theme.text)
                .grow(1.0)
                .min_w(0.0)
                .single_line()
                .truncate(),
        )
        .child(
            text(label)
                .font(design::SUBTITLE)
                .color(value_color)
                .single_line(),
        )
        .role("button")
        .label(format!("{}, {label}", kind.label()))
        .help("Click to cycle Default, Allowed and Blocked")
        .help_side(elaris_ui::Side::Right)
        .focusable(true);
    press(
        row,
        apply,
        SiteControlEvent::Permission(kind, next_permission(permission)),
    )
}

/// The setting after `permission` in the cycle.
fn next_permission(permission: PermissionState) -> PermissionState {
    match permission {
        PermissionState::Ask => PermissionState::Allow,
        PermissionState::Allow => PermissionState::Block,
        PermissionState::Block => PermissionState::Ask,
    }
}

fn permission_label(permission: PermissionState) -> &'static str {
    match permission {
        PermissionState::Ask => "Default",
        PermissionState::Allow => "Allowed",
        PermissionState::Block => "Blocked",
    }
}

fn autoplay_row<S: 'static>(
    theme: &Theme,
    presentation: &SiteControlPresentation,
    apply: Apply<S>,
) -> El {
    let policy = presentation
        .autoplay
        .unwrap_or(presentation.autoplay_default);
    let label = match presentation.autoplay {
        Some(policy) => policy.label().to_owned(),
        None => format!("{} (default)", presentation.autoplay_default.label()),
    };
    let row = setting_row(
        theme,
        "site-autoplay".to_owned(),
        &icons::AUTOPLAY,
        "Autoplay",
        &label,
        policy == AutoplayPolicy::Allow,
    )
    .help("Choose whether this site may start media on its own")
    .help_side(elaris_ui::Side::Right);
    press(
        row,
        apply,
        SiteControlEvent::Page(SiteControlsPage::Autoplay),
    )
}

/// A site setting row: an icon, its name and current value, and a cue that it can be changed.
fn setting_row(
    theme: &Theme,
    key: String,
    glyph: &'static elaris_ui::Icon,
    title: &str,
    label: &str,
    active: bool,
) -> El {
    let glyph_color = if active { theme.accent } else { theme.icon };
    row()
        .key(key)
        .w_full()
        .h(design::ROW_HEIGHT)
        .px(design::INSET)
        .gap(design::ICON_GAP)
        .center_y()
        .radius(design::INNER_RADIUS)
        .hover(theme.hover)
        .press(theme.press)
        .focus_ring(theme::FOCUS_WIDTH, 1.0, theme.focus)
        .child(icon(glyph, design::ROW_GLYPH).color(glyph_color))
        .child(
            elaris_ui::col()
                .grow(1.0)
                .min_w(0.0)
                .gap(design::ROW_GAP)
                .child(
                    text(title.to_owned())
                        .font(design::ROW_TITLE)
                        .color(theme.text),
                )
                .child(
                    text(label.to_owned())
                        .font(design::SUBTITLE)
                        .color(theme.text_muted)
                        .single_line()
                        .truncate(),
                ),
        )
        .child(icon(&icons::CHEVRON_RIGHT, 11.0).color(theme.text_muted))
        .role("button")
        .label(format!("{title}, {label}"))
        .focusable(true)
}

fn separator(theme: &Theme) -> El {
    hairline(theme.overlay_border).key("site-controls-separator")
}
