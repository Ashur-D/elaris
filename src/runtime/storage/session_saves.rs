// SPDX-License-Identifier: GPL-3.0-only

//! Session writes. The latest snapshot that failed, or that can wait its turn, is kept until it or a
//! newer one is saved.

use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use elaris_session::WindowSessions;

use super::queue::QueueMetrics;
use super::session::write_sessions_atomic;

/// Bound how far a crash can roll back tab selection during a run of switches.
const SELECTION_INTERVAL: Duration = Duration::from_secs(1);

/// How long a failed write waits for another attempt, and new titles and icons for their turn.
#[cfg(not(test))]
const RETRY_INTERVAL: Duration = Duration::from_secs(5);
#[cfg(test)]
const RETRY_INTERVAL: Duration = Duration::from_millis(20);

#[derive(Clone)]
pub(super) struct Snapshot {
    pub(super) sessions: WindowSessions,
    pub(super) queued_at: Instant,
}

struct Unsaved {
    snapshot: Snapshot,
    retry_at: Instant,
    /// Its write failed and was reported, rather than still waiting for its turn.
    failed: bool,
}

pub(super) struct SessionSaves {
    path: PathBuf,
    /// Cleared while running when the file must stay as it is, which also stops retries.
    writable: Arc<AtomicBool>,
    metrics: Arc<QueueMetrics>,
    /// What this run last wrote, and when.
    saved: Option<(Snapshot, Instant)>,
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
            saved: None,
            unsaved: None,
        }
    }

    /// Writes an ordinary snapshot in place of any unsaved one, and keeps it to retry on failure.
    ///
    /// Every write replaces the whole file. Measure the wait from the last successful write,
    /// so more switches cannot push the deadline back. A switch can bring a waiting title forward.
    pub(super) fn save(&mut self, snapshot: Snapshot) -> Result<(), String> {
        let Some((saved, saved_at)) = &self.saved else {
            return self.write(snapshot);
        };
        if !snapshot
            .sessions
            .differs_only_in_labels_or_selection(&saved.sessions)
        {
            return self.write(snapshot);
        }
        let switched = snapshot
            .sessions
            .open()
            .zip(saved.sessions.open())
            .any(|(a, b)| a.active_tab != b.active_tab);
        let retry_at = *saved_at
            + if switched {
                SELECTION_INTERVAL
            } else {
                RETRY_INTERVAL
            };
        if let Some(unsaved) = &mut self.unsaved {
            unsaved.snapshot = snapshot;
            if !unsaved.failed {
                unsaved.retry_at = unsaved.retry_at.min(retry_at);
            }
        } else {
            self.unsaved = Some(Unsaved {
                snapshot,
                retry_at,
                failed: false,
            });
        }
        Ok(())
    }

    fn write(&mut self, snapshot: Snapshot) -> Result<(), String> {
        let result = self.commit(&snapshot);
        if result.is_err() {
            self.unsaved = Some(Unsaved {
                snapshot,
                retry_at: Instant::now() + RETRY_INTERVAL,
                failed: true,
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
        let result = write_sessions_atomic(&self.path, &snapshot.sessions)
            .map_err(|error| format!("cannot save session: {error}"));
        self.metrics.session_write_finished(snapshot.queued_at);
        if result.is_ok() {
            self.saved = Some((snapshot.clone(), Instant::now()));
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

    /// Tries the unsaved snapshot now. `Ok` means no ordinary snapshot is left unsaved.
    pub(super) fn retry(&mut self) -> Result<(), String> {
        let Some(mut unsaved) = self.unsaved.take() else {
            return Ok(());
        };
        if !unsaved.failed {
            // Timed from now, since it waited on purpose.
            unsaved.snapshot.queued_at = Instant::now();
        }
        self.write(unsaved.snapshot)
    }

    /// Tries the unsaved snapshot if it is due. A failure is returned only the first time.
    pub(super) fn retry_if_due(&mut self) -> Result<(), String> {
        let Some(unsaved) = &self.unsaved else {
            return Ok(());
        };
        if unsaved.retry_at > Instant::now() {
            return Ok(());
        }
        let reported = unsaved.failed;
        match self.retry() {
            Err(_) if reported => Ok(()),
            result => result,
        }
    }
}
