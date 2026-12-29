// SPDX-License-Identifier: GPL-3.0-only

//! One process sample covers every window of the engine. Only the bytes per view are shared;
//! the Task Manager still gets its own fresh process list, addressed to its tab.

use std::collections::HashMap;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

use super::{Command, Engine};
use crate::tab::TabId;

#[derive(Debug, Default)]
struct Sample {
    requested: Option<Instant>,
    bytes: Arc<HashMap<u64, u64>>,
}

#[derive(Clone, Debug, Default)]
pub(crate) struct TabMemory(Arc<Mutex<Sample>>);

impl PartialEq for TabMemory {
    fn eq(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.0, &other.0)
    }
}

impl TabMemory {
    fn lock(&self) -> std::sync::MutexGuard<'_, Sample> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    #[cfg(any(test, feature = "ladybird-bridge"))]
    pub(crate) fn record(&self, bytes: HashMap<u64, u64>) {
        self.lock().bytes = Arc::new(bytes);
    }

    #[cfg(feature = "ladybird-bridge")]
    pub(super) fn reset(&self) {
        *self.lock() = Sample::default();
    }

    /// Attach the last measurement before a later scan can omit the closed view.
    #[cfg(any(test, feature = "ladybird-bridge"))]
    pub(crate) fn reported(&self, update: &mut super::Update) {
        match update {
            super::Update::Processes(_, Ok(processes)) => {
                self.record(elaris_core::processes::tab_memory(processes));
            }
            super::Update::SleepClosed(tab, Some(bytes)) => {
                *bytes = Arc::make_mut(&mut self.lock().bytes)
                    .remove(&tab.raw())
                    .unwrap_or_default();
            }
            _ => {}
        }
    }

    pub(crate) fn snapshot(&self) -> Arc<HashMap<u64, u64>> {
        self.lock().bytes.clone()
    }
}

impl Engine {
    pub(crate) fn tab_memory(&self) -> &TabMemory {
        &self.updates.tab_memory
    }

    /// Dating the request lets staggered windows share a check. A switch to
    /// higher pressure immediately uses the shorter interval.
    pub(crate) fn request_tab_memory(&self, now: Instant, interval: Duration) {
        let memory = self.tab_memory();
        let mut sample = memory.lock();
        if sample
            .requested
            .is_none_or(|last| now.saturating_duration_since(last) >= interval)
            && self.try_send(Command::MeasureMemory(memory.clone()))
        {
            sample.requested = Some(now);
        }
    }

    pub(crate) fn request_processes(&self, tab: TabId) -> bool {
        let mut sample = self.tab_memory().lock();
        if !self.try_send(Command::Processes(tab)) {
            return false;
        }
        sample.requested = Some(Instant::now());
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn diagnostics_stay_fresh_and_pressure_shortens_the_shared_interval() {
        let (engine, fake) = Engine::fake();
        let engine = engine.application();
        let other = engine.for_browser();
        let manager = TabId::next();
        assert!(engine.request_processes(manager));
        let now = Instant::now();
        let normal = Duration::from_secs(30);
        let short = Duration::from_secs(5);
        other.request_tab_memory(now, normal);
        assert_eq!(
            fake.commands.try_iter().collect::<Vec<_>>(),
            [Command::Processes(manager)]
        );

        other.request_tab_memory(now + short, short);
        engine.request_tab_memory(now + short + short, normal);
        let Command::MeasureMemory(memory) = fake.commands.try_recv().unwrap() else {
            panic!("expected a shared measurement");
        };
        assert!(fake.commands.try_recv().is_err());
        let id = TabId::next();
        memory.record([(id.raw(), 42)].into());
        assert_eq!(engine.tab_memory().snapshot()[&id.raw()], 42);
        let mut refused = crate::engine::Update::SleepClosed(id, None);
        other.tab_memory().reported(&mut refused);
        assert_eq!(engine.tab_memory().snapshot()[&id.raw()], 42);

        assert!(engine.request_processes(manager));
        assert_eq!(
            fake.commands.try_recv().unwrap(),
            Command::Processes(manager)
        );
    }
}
