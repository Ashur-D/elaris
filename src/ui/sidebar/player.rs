// SPDX-License-Identifier: GPL-3.0-only

use elaris::engine_api::PlaybackAction;
use elaris_ui::tok::type_;
use elaris_ui::{El, Key, Phase, col, el, row, text};

use crate::app::AppState;
use crate::engine::ViewCommand;
use crate::tab::TabId;
use crate::ui::components::controls::{icon_button, keyboard_reachable};
use crate::ui::icons;
use crate::ui::theme::{self, Theme};

pub(super) fn view(state: &AppState, theme: &Theme) -> Option<El> {
    let (tab, session) = state.browser.background_player()?;
    let id = tab.id();
    let title = match session.title.trim() {
        "" => tab.sidebar_title(),
        title => title,
    };
    let artist = match session.artist.trim() {
        "" => elaris_core::address::compact_address(&tab.url),
        artist => artist,
    };
    let size = theme::ICON_BUTTON;
    let tile = el()
        .size(size, size)
        .center()
        .radius(theme::COMPACT_BUTTON_RADIUS)
        .continuous_corners();
    let artwork = match &tab.artwork {
        Some(image) => tile.clip_soft(theme::COMPACT_BUTTON_RADIUS).pixels(image),
        None => tile.fill(theme.hover).child(super::tabs::tab_icon(
            state,
            tab,
            false,
            theme::ICON,
            theme,
        )),
    };
    let source = keyboard_reachable(row())
        .key("player-source")
        .role("button")
        .label(format!("Go to tab: {title}"))
        .help(tab.label())
        .grow(1.0)
        .min_w(0.0)
        .center_y()
        .gap(theme::SIDEBAR_GAP)
        .radius(theme::COMPACT_BUTTON_RADIUS)
        .continuous_corners()
        .hover(theme.hover)
        .focus_ring(theme::FOCUS_WIDTH, 1.0, theme.focus)
        .child(artwork)
        .child(
            col()
                .grow(1.0)
                .min_w(0.0)
                .child(
                    text(title)
                        .font(type_::LABEL)
                        .color(theme.text)
                        .single_line()
                        .truncate(),
                )
                .child(
                    text(artist)
                        .font(theme::PLAYER_ARTIST)
                        .color(theme.text_muted)
                        .single_line()
                        .truncate(),
                ),
        )
        .on_press(move |state: &mut AppState| state.activate(id));
    let button = |key, label, glyph, action| {
        icon_button(key, label, glyph, size, theme).on_press(move |state: &mut AppState| {
            state.browser.send(id, ViewCommand::Playback(action))
        })
    };
    let toggle = if session.playing {
        button(
            "player-pause",
            "Pause",
            &icons::PAUSE_FILLED,
            PlaybackAction::Pause,
        )
    } else {
        button("player-play", "Play", &icons::PLAY, PlaybackAction::Play)
    };
    let controls = row()
        .w_full()
        .center_y()
        .child(source)
        .children(session.previous.then(|| {
            button(
                "player-previous",
                "Previous track",
                &icons::PREVIOUS_TRACK,
                PlaybackAction::Previous,
            )
        }))
        .child(toggle)
        .children(session.next.then(|| {
            button(
                "player-next",
                "Next track",
                &icons::NEXT_TRACK,
                PlaybackAction::Next,
            )
        }));
    let padding = theme::SIDEBAR_GAP;
    let player = col()
        .key("sidebar-player")
        .w_full()
        .px(padding)
        .pt(padding)
        .radius(state.chrome_radius())
        .continuous_corners()
        .fill(theme.address_field)
        .child(controls);
    Some(match session.elapsed.zip(session.duration) {
        Some((elapsed, duration)) if duration > 0.0 => {
            player.child(scrubber(state, theme, id, elapsed, duration))
        }
        _ => player.pb(padding),
    })
}

fn scrubber(state: &AppState, theme: &Theme, id: TabId, elapsed: f64, duration: f64) -> El {
    let position = state
        .sidebar
        .scrub
        .filter(|(tab, _)| *tab == id)
        .map_or(elapsed, |(_, seconds)| seconds)
        .clamp(0.0, duration);
    let height = theme::PLAYER_TRACK_HEIGHT;
    let track = el()
        .w_full()
        .h(height)
        .radius(height / 2.0)
        .fill(theme.overlay_border)
        .child(
            el().h_full()
                .w_frac((position / duration) as f32)
                .radius(height / 2.0)
                .fill(theme.icon),
        );
    el().key(format!("player-seek-{}", id.raw()))
        .role("slider")
        .label("Playback position in seconds")
        .range_value(position, 0.0, duration)
        .focusable(true)
        .focus_ring(theme::FOCUS_WIDTH, 1.0, theme.focus)
        .w_full()
        .h(theme::AUDIO_ICON)
        .center_y()
        .child(track)
        .on_drag(move |state: &mut AppState, drag, tx| {
            let seconds = f64::from((drag.x / drag.w.max(1.0)).clamp(0.0, 1.0)) * duration;
            tx.instant();
            if drag.phase == Phase::Up {
                state.sidebar.scrub = None;
                state
                    .browser
                    .send(id, ViewCommand::Playback(PlaybackAction::Seek(seconds)));
            } else {
                state.sidebar.scrub = Some((id, seconds));
            }
        })
        .on_key(move |state: &mut AppState, event, _| {
            let seconds = match event.key {
                Key::Left | Key::Down => position - 5.0,
                Key::Right | Key::Up => position + 5.0,
                _ => return false,
            };
            state.browser.send(
                id,
                ViewCommand::Playback(PlaybackAction::Seek(seconds.clamp(0.0, duration))),
            );
            true
        })
}
