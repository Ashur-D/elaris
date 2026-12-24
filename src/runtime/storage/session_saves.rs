// SPDX-License-Identifier: GPL-3.0-only

//! Session writes, keeping the latest snapshot that failed until it or a newer one is saved.

use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use elaris_session::Session;

use super::queue::QueueMetrics;
use super::session::write_sessions_atomic;

#[cfg(not(test))]
const RETRY_INTERVAL: Duration = Duration::from_secs(5);
#[cfg(test)]
const RETRY_INTERVAL: Duration = Duration::from_millis(20);

pub(super) struct Snapshot {
    pub(super) sessions: Vec<Session>,
    pub(super) restore_on_launch: bool,
    pub(super) queued_at: Instant,
}

struct Unsaved {
    snapshot: Snapshot,
    retry_at: Instant,
}

pub(super) struct SessionSaves {
    path: PathBuf,
    /// Cleared while running when the file must stay as it is, which also stops retries.
    writable: Arc<AtomicBool>,
    metrics: Arc<QueueMetrics>,
    unsaved: Option<Unsaved>,
}

impl SessionSaves {
    pub(super) fn new(
        path: PathBuf,
        writable: Arc<AtomicBool>,
        metrics: Arc<QueueMetrics>,
    ) -> Self {
        Self {
            path,
            writable,
            metrics,
            unsaved: None,
        }
    }

    /// Writes an ordinary snapshot in place of any unsaved one, and keeps it to retry on failure.
    pub(super) fn save(&mut self, snapshot: Snapshot) -> Result<(), String> {
        let result = self.commit(&snapshot);
        if result.is_err() {
            self.unsaved = Some(Unsaved {
                snapshot,
                retry_at: Instant::now() + RETRY_INTERVAL,
            });
        }
        result
    }

    /// Writes a snapshot whose caller undoes its change on failure. A failed one is therefore
    /// never retried, and an older unsaved snapshot stays the latest.
    pub(super) fn commit(&mut self, snapshot: &Snapshot) -> Result<(), String> {
        if !self.writable.load(Ordering::Acquire) {
            return Err("cannot save session: the existing session file is being kept".to_owned());
        }
        let result =
            write_sessions_atomic(&self.path, &snapshot.sessions, snapshot.restore_on_launch)
                .map_err(|error| format!("cannot save session: {error}"));
        self.metrics.session_write_finished(snapshot.queued_at);
        if result.is_ok() {
            self.unsaved = None;
        }
        result
    }

    /// How long until the unsaved snapshot is due another attempt, or `None` when all is saved.
    pub(super) fn retry_in(&self) -> Option<Duration> {
        self.unsaved
            .as_ref()
            .map(|unsaved| unsaved.retry_at.saturating_duration_since(Instant::now()))
    }

    /// Tries the unsaved snapshot again now. `Ok` means no ordinary snapshot is left unsaved.
    pub(super) fn retry(&mut self) -> Result<(), String> {
        let Some(unsaved) = self.unsaved.take() else {
            return Ok(());
        };
        self.save(unsaved.snapshot)
    }
}
