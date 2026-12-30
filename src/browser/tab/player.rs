// SPDX-License-Identifier: GPL-3.0-only

//! Which media sessions are worth a player in the sidebar, and which are only a notification sound.

use std::time::{Duration, Instant};

use super::Tab;
use elaris::engine_api::Playback;

/// The shortest unlabelled sound that gets a player. Chrome and Firefox leave out sounds under 5
/// and 3 seconds, and Ladybird those under 5, but ringtones run a little longer: Discord's is 5.3.
const SHORTEST: Duration = Duration::from_secs(10);

/// Whether a tab's media session has shown itself to be more than a passing sound, or the user has
/// had it on screen.
#[derive(Default)]
pub(super) struct Standing {
    listed: bool,
    /// The media playing now, or paused partway, played while its tab was on screen.
    seen: bool,
    /// The session has had a sound too short to list.
    short: bool,
    /// When media of unknown length started playing.
    playing_since: Option<Instant>,
}

impl Standing {
    fn note(&mut self, previous: Option<&Playback>, playback: &Playback, now: Instant) {
        // The title says nothing: Ladybird fills in the page's own when the media has none.
        let labelled = !playback.artist.is_empty() || playback.previous || playback.next;
        let known = labelled || playback.duration.is_some();
        if known {
            self.listed = labelled
                || playback
                    .duration
                    .is_some_and(|seconds| seconds >= SHORTEST.as_secs_f64());
            self.short |= !self.listed;
        }
        // Ladybird reports no length for a sound the page dropped, a paused live stream, or two
        // sounds at once. After a short sound, take it for another of those.
        let dropped = !known && self.short && !playback.playing;
        self.seen &= previous.is_some_and(|previous| same_media(previous, playback))
            && !ended(playback)
            && !dropped;
        // A live stream never has a length. A sound lacks one while it downloads and once the page
        // drops it, when Ladybird keeps the session, so only playing on tells them apart.
        self.playing_since =
            (!known && !self.listed && playback.playing).then(|| self.playing_since.unwrap_or(now));
    }
}

/// Whether two reports in a row are about the same media. A length may change while it downloads.
fn same_media(previous: &Playback, next: &Playback) -> bool {
    if !previous.playing && next.playing {
        previous.duration == next.duration
    } else {
        previous.duration.is_none() || next.duration.is_some()
    }
}

fn ended(playback: &Playback) -> bool {
    let at_end = |(elapsed, duration)| elapsed >= duration;
    !playback.playing && playback.elapsed.zip(playback.duration).is_some_and(at_end)
}

impl Tab {
    pub(crate) fn set_playback(&mut self, playback: Option<Playback>) {
        match &playback {
            Some(next) => (self.player).note(self.playback.as_ref(), next, Instant::now()),
            None => {
                self.player = Standing::default();
                self.artwork = None;
            }
        }
        self.playback = playback;
    }

    /// The tab's media session, if it belongs in the sidebar's players.
    pub(crate) fn player(&self) -> Option<&Playback> {
        (self.playback.as_ref()).filter(|_| self.player.listed || self.player.seen)
    }

    /// Notes that the tab is on screen, so what it plays now keeps a player once it isn't.
    pub(crate) fn see_player(&mut self) {
        self.player.seen |= self.playback.as_ref().is_some_and(|media| media.playing);
    }

    /// Lists media of unknown length once it has played long enough. Returns how long that still
    /// takes, zero when it happens now, or `None` when nothing is waiting.
    pub(crate) fn settle_player(&mut self, now: Instant) -> Option<Duration> {
        let since = self.player.playing_since?;
        let left = SHORTEST.saturating_sub(now.saturating_duration_since(since));
        if left.is_zero() {
            self.player.listed = true;
            self.player.playing_since = None;
        }
        Some(left)
    }
}
