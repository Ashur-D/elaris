// SPDX-License-Identifier: GPL-3.0-only

use elaris_ui::{El, col, icon, row, text};

use super::content::{Apply, note, press, row_icon, title_stack};
use crate::shields::{Action, Site};
use crate::site_controls::{SiteControlEvent, SiteControlPresentation, SiteControlsPage};
use crate::ui::components::rule::hairline;
use crate::ui::theme::{self, Theme};
use crate::ui::{icons, site_control_style as design};

const GAP: f32 = design::SECTION_GAP / 2.0;
const RECENT_HOSTS: usize = 4;

fn status(site: &Site) -> (&'static str, String) {
    if !site.enabled {
        ("Off for all sites", "Turn on in Settings".into())
    } else if site.excluded {
        ("Off for this site", "Saved exception".into())
    } else if site.paused {
        ("Paused until restart", "Protection is paused here".into())
    } else {
        let mode = if site.aggressive {
            "Aggressive"
        } else {
            "Standard"
        };
        let count = match site.blocked {
            Some(1) => "1 request blocked".into(),
            Some(count) => format!("{count} requests blocked"),
            None => "Count unavailable".into(),
        };
        (mode, count)
    }
}

fn card(theme: &Theme, site: &Site, title: &str, detail: &str) -> El {
    let (ink, well) = if site.enabled && !site.excluded && !site.paused {
        (theme.accent, theme.accent.alpha(0.14))
    } else {
        (theme.icon, theme.overlay_control)
    };
    row()
        .w_full()
        .h(design::FOOTER_HEIGHT)
        .gap(design::ICON_GAP)
        .center_y()
        .radius(design::INNER_RADIUS)
        .label(format!("{title}, {detail}"))
        .child(row_icon(&icons::SHIELD, ink, well))
        .child(title_stack(title, detail, theme))
}

pub(super) fn summary<S: 'static>(theme: &Theme, site: &Site, apply: Apply<S>) -> El {
    let (status, _) = status(site);
    let detail = match site.blocked {
        Some(count) if site.enabled && !site.excluded && !site.paused => {
            format!("{status} · {count} blocked")
        }
        _ => status.into(),
    };
    let button = card(theme, site, "Elaris Shields", &detail)
        .key("site-shields")
        .pr(design::INSET / 2.0)
        .hover(theme.hover)
        .press(theme.press)
        .focus_ring(theme::FOCUS_WIDTH, 1.0, theme.focus)
        .role("button")
        .focusable(true)
        .child(icon(&icons::CHEVRON_RIGHT, design::ROW_GLYPH).color(theme.icon));
    press(
        button,
        apply,
        SiteControlEvent::Page(SiteControlsPage::Shields),
    )
}

fn actions(private: bool) -> impl Iterator<Item = Action> {
    [
        Action::ToggleSite,
        Action::TogglePause,
        Action::Pick,
        Action::ToggleLog,
    ]
    .into_iter()
    .filter(move |a| !private || !matches!(a, Action::ToggleSite | Action::ToggleLog))
}

fn action_row<S: 'static>(
    theme: &Theme,
    presentation: &SiteControlPresentation,
    site: &Site,
    action: Action,
    apply: Apply<S>,
) -> El {
    let (key, glyph, label) = match action {
        Action::ToggleSite => (
            "site-shields-site",
            &icons::SHIELD,
            if site.excluded {
                "Turn on for this site"
            } else {
                "Turn off for this site"
            },
        ),
        Action::TogglePause => (
            "site-shields-pause",
            if site.paused {
                &icons::RESUME
            } else {
                &icons::PAUSE
            },
            if site.paused {
                "Resume protection"
            } else {
                "Pause until restart"
            },
        ),
        Action::Pick => ("site-shields-pick", &icons::SEARCH, "Block an element…"),
        Action::ToggleLog => ("site-shields-log", &icons::ACTIVITY, "Log blocked hosts"),
        Action::Settings => (
            "site-shields-settings",
            &icons::SETTINGS,
            "Settings and rules",
        ),
    };
    let mut button = row()
        .key(key)
        .w_full()
        .h(design::ROW_HEIGHT)
        .px(design::INSET)
        .gap(design::ICON_GAP)
        .center_y()
        .radius(design::INNER_RADIUS)
        .role("button")
        .label(label)
        .child(icon(glyph, design::ROW_GLYPH).color(theme.icon))
        .child(
            text(label)
                .font(design::ROW_TITLE)
                .color(theme.text)
                .grow(1.0)
                .min_w(0.0)
                .single_line()
                .truncate(),
        );
    if action == Action::ToggleLog {
        button = button.role("switch").checked(site.logging).child(
            text(if site.logging { "On" } else { "Off" })
                .font(design::SUBTITLE)
                .color(theme.text_muted),
        );
    }
    if action == Action::Settings {
        button = button.child(icon(&icons::OPEN, design::ROW_GLYPH).color(theme.icon));
    }
    if !presentation.allows_shields(action) {
        return button
            .disabled(true)
            .opacity(theme.disabled_opacity)
            .help("Unavailable on this page");
    }
    press(
        button
            .hover(theme.hover)
            .press(theme.press)
            .focus_ring(theme::FOCUS_WIDTH, 1.0, theme.focus)
            .focusable(true),
        apply,
        SiteControlEvent::Shields(action),
    )
}

fn log_lines(site: &Site) -> impl Iterator<Item = &str> {
    site.log
        .iter()
        .take(RECENT_HOSTS)
        .map(String::as_str)
        .chain(site.log.is_empty().then_some("No blocked hosts yet"))
}

pub(super) fn body<S: 'static>(
    theme: &Theme,
    presentation: &SiteControlPresentation,
    apply: Apply<S>,
) -> El {
    let Some(site) = &presentation.shields else {
        return note("Shields are unavailable on this page.", theme);
    };
    let (title, detail) = status(site);
    let action = |a| action_row(theme, presentation, site, a, apply);
    let mut body = col()
        .w_full()
        .gap(0.0)
        .child(
            card(theme, site, title, &detail)
                .key("site-shields-status")
                .px(design::INSET)
                .fill(theme.overlay_control),
        )
        .child(
            col()
                .w_full()
                .mt(GAP)
                .gap(design::ROW_GAP)
                .children(actions(presentation.private).map(action)),
        );
    if !presentation.private && site.logging {
        body = body.child(
            col()
                .key("site-shields-hosts")
                .w_full()
                .mt(GAP)
                .px(design::INSET)
                .py(GAP)
                .radius(design::INNER_RADIUS)
                .fill(theme.overlay_control)
                .gap(design::ROW_GAP)
                .children(log_lines(site).map(|line| {
                    text(line.to_owned())
                        .font(design::SUBTITLE)
                        .h(design::SUBTITLE.line_height)
                        .color(theme.text_muted)
                        .help(line.to_owned())
                        .single_line()
                        .truncate_middle()
                })),
        );
    }
    body.child(hairline(theme.overlay_border).my(GAP))
        .child(action(Action::Settings))
}

#[cfg(any(elaris_ui = "macos", test))]
pub(super) fn height(presentation: &SiteControlPresentation) -> f32 {
    let Some(site) = &presentation.shields else {
        return design::NOTE_HEIGHT;
    };
    let rows = |count: usize, height: f32| {
        count as f32 * height + count.saturating_sub(1) as f32 * design::ROW_GAP
    };
    let log = if !presentation.private && site.logging {
        GAP * 3.0 + rows(log_lines(site).count(), design::SUBTITLE.line_height)
    } else {
        0.0
    };
    design::FOOTER_HEIGHT
        + GAP
        + rows(actions(presentation.private).count(), design::ROW_HEIGHT)
        + log
        + crate::ui::components::rule::HAIRLINE
        + GAP * 2.0
        + design::ROW_HEIGHT
}
