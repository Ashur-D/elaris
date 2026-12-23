// SPDX-License-Identifier: GPL-3.0-only

//! Spaces out session writes. Each one replaces the whole file, so a page that keeps changing its
//! title must not cause one per change.

use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, Instant};

use elaris_session::Session;

use super::queue::QueueMetrics;
use super::session::write_sessions_atomic;

/// The most a crash can lose. A change after a quiet spell is still written at once.
const SESSION_SAVE_INTERVAL: Duration = Duration::from_secs(5);

pub(super) struct SessionSaves {
    path: PathBuf,
    metrics: Arc<QueueMetrics>,
    written_at: Option<Instant>,
    /// The latest snapshot, waiting for the interval to pass.
    held: Option<(Vec<Session>, bool, Instant)>,
}

impl SessionSaves {
    pub(super) fn new(path: PathBuf, metrics: Arc<QueueMetrics>) -> Self {
        Self {
            path,
            metrics,
            written_at: None,
            held: None,
        }
    }

    /// How long until the held snapshot is due, or `None` when nothing is held.
    pub(super) fn due_in(&self) -> Option<Duration> {
        self.held.as_ref()?;
        Some(self.written_at.map_or(Duration::ZERO, |at| {
            SESSION_SAVE_INTERVAL.saturating_sub(at.elapsed())
        }))
    }

    /// Keeps the latest snapshot for the next write, dropping any older one.
    pub(super) fn hold(
        &mut self,
        sessions: Vec<Session>,
        restore_on_launch: bool,
        queued_at: Instant,
    ) {
        self.held = Some((sessions, restore_on_launch, queued_at));
    }

    /// Writes now, replacing any older held snapshot, and reports the result.
    pub(super) fn commit(
        &mut self,
        sessions: &[Session],
        restore_on_launch: bool,
        queued_at: Instant,
    ) -> Result<(), String> {
        self.held = None;
        let result = write_sessions_atomic(&self.path, sessions, restore_on_launch)
            .map_err(|error| format!("cannot save session: {error}"));
        self.written_at = Some(Instant::now());
        self.metrics.session_write_finished(queued_at);
        result
    }

    pub(super) fn write_if_due(&mut self) {
        if self.due_in().is_some_and(|wait| wait.is_zero()) {
            self.write_held();
        }
    }

    pub(super) fn write_held(&mut self) {
        if let Some((sessions, restore_on_launch, queued_at)) = self.held.take()
            && let Err(error) = self.commit(&sessions, restore_on_launch, queued_at)
        {
            elaris_core::log::error!("storage", "{error}");
        }
    }
}
