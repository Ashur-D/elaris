// SPDX-License-Identifier: GPL-3.0-only

//! Which media sessions are worth a player in the sidebar, and which are only a notification sound.

use std::time::{Duration, Instant};

use super::Tab;
use elaris::engine_api::Playback;

/// The shortest unlabelled sound that gets a player. Chrome and Firefox leave out sounds under 5
/// and 3 seconds, and Ladybird those under 5, but ringtones run a little longer: Discord's is 5.3.
const SHORTEST: Duration = Duration::from_secs(10);

/// Whether a tab's media session has shown itself to be more than a passing sound.
#[derive(Default)]
pub(super) struct Standing {
    listed: bool,
    /// When media of unknown length started playing.
    playing_since: Option<Instant>,
}

impl Standing {
    fn note(&mut self, playback: &Playback, now: Instant) {
        // The title says nothing: Ladybird fills in the page's own when the media has none.
        let labelled = !playback.artist.is_empty() || playback.previous || playback.next;
        let known = labelled || playback.duration.is_some();
        if known {
            self.listed = labelled
                || playback
                    .duration
                    .is_some_and(|seconds| seconds >= SHORTEST.as_secs_f64());
        }
        // A live stream never has a length. A sound lacks one while it downloads and once the page
        // drops it, when Ladybird keeps the session, so only playing on tells them apart.
        self.playing_since =
            (!known && !self.listed && playback.playing).then(|| self.playing_since.unwrap_or(now));
    }
}

impl Tab {
    pub(crate) fn set_playback(&mut self, playback: Option<Playback>) {
        match &playback {
            Some(playback) => self.player.note(playback, Instant::now()),
            None => {
                self.player = Standing::default();
                self.artwork = None;
            }
        }
        self.playback = playback;
    }

    /// The tab's media session, if it belongs in the sidebar's players.
    pub(crate) fn player(&self) -> Option<&Playback> {
        self.playback.as_ref().filter(|_| self.player.listed)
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
