// SPDX-License-Identifier: GPL-3.0-only

//! Profile-owned services and the host that hands them out by identity.
//!
//! Nothing here picks a profile for its caller. A window, a background job or an internal page asks
//! for the services of the profile it belongs to and keeps the handle. The default profile stays
//! loaded for the life of the process. Any other profile loads on first use and retires its storage
//! worker when the last handle drops. The worker finishes its queued writes first, and the profile
//! is not opened again or deleted until it has.

mod shared;

use std::collections::HashMap;
use std::convert::Infallible;
use std::io;
use std::sync::mpsc::{self, Receiver, RecvTimeoutError};
use std::sync::{Arc, Mutex, MutexGuard, OnceLock, PoisonError, Weak};
use std::time::Duration;

use elaris_core::context::ProfileId;
use elaris_core::profiles::{ProfileInfo, ProfileLease, ProfileRegistry};

use crate::storage::{Paths, Storage};
pub(crate) use shared::ProfileShared;

const RETIREMENT_TIMEOUT: Duration = Duration::from_secs(30);

/// Everything one profile owns for as long as a window or job holds this handle.
pub(crate) struct ProfileServices {
    #[cfg(feature = "ladybird-bridge")]
    pub(crate) engine_root: std::path::PathBuf,
    // Declared before the storage, whose worker holds the lease too, so that a retired worker means
    // these services no longer hold it either.
    _lease: Arc<ProfileLease>,
    #[cfg_attr(test, allow(dead_code))]
    storage: Arc<Storage>,
    shared: Arc<ProfileShared>,
}

impl ProfileServices {
    #[cfg_attr(not(feature = "ladybird-bridge"), allow(dead_code))]
    pub(crate) fn id(&self) -> ProfileId {
        self._lease.id()
    }

    /// The lease that keeps this profile's storage from deletion. The engine holds it for as long
    /// as native sessions of the profile exist, which can be longer than any window does.
    #[cfg_attr(not(feature = "ladybird-bridge"), allow(dead_code))]
    pub(crate) fn lease(&self) -> Arc<ProfileLease> {
        Arc::clone(&self._lease)
    }

    #[cfg_attr(test, allow(dead_code))]
    pub(crate) fn storage(&self) -> &Arc<Storage> {
        &self.storage
    }

    pub(crate) fn shared(&self) -> &Arc<ProfileShared> {
        &self.shared
    }

    pub(crate) fn paths(&self) -> &Paths {
        self._lease.paths()
    }
}

#[derive(Default)]
enum Slot {
    #[default]
    Empty,
    Resident(Arc<ProfileServices>),
    Loaded {
        services: Weak<ProfileServices>,
        /// Disconnects once the storage worker has finished its writes and released its lease.
        retired: Receiver<Infallible>,
    },
}

impl Slot {
    fn services(&self) -> Option<Arc<ProfileServices>> {
        match self {
            Self::Empty => None,
            Self::Resident(services) => Some(Arc::clone(services)),
            Self::Loaded { services, .. } => services.upgrade(),
        }
    }

    /// Waits for the worker of services that have been dropped.
    fn wait_retired(&self) -> io::Result<()> {
        let Self::Loaded { retired, .. } = self else {
            return Ok(());
        };
        match retired.recv_timeout(RETIREMENT_TIMEOUT) {
            Err(RecvTimeoutError::Disconnected) => Ok(()),
            Err(RecvTimeoutError::Timeout) => Err(io::Error::new(
                io::ErrorKind::WouldBlock,
                "profile is still saving",
            )),
        }
    }
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

pub(crate) struct Profiles {
    registry: ProfileRegistry,
    #[cfg_attr(test, allow(dead_code))]
    default_paths: Paths,
    /// Locked only to find a slot. Opening and deleting hold that profile's own lock, so one
    /// profile waiting for its storage never holds up another.
    slots: Mutex<HashMap<ProfileId, Arc<Mutex<Slot>>>>,
}

impl Profiles {
    pub(crate) fn open(default_paths: Paths) -> io::Result<Self> {
        // The registry lives in the data directory, so that has to be private first.
        default_paths.create_directories()?;
        Ok(Self {
            registry: ProfileRegistry::open(default_paths.clone())?,
            default_paths,
            slots: Mutex::default(),
        })
    }

    /// The services of `id`, opened now if no one holds them. A deleted, fenced or unknown profile
    /// is an error and never falls back to another.
    pub(crate) fn services(&self, id: ProfileId) -> io::Result<Arc<ProfileServices>> {
        let slot = self.slot(id);
        let mut slot = lock(&slot);
        // Taken first so a fenced profile fails at once, even while someone still holds it.
        let lease = self.registry.acquire(id)?;
        if let Some(services) = slot.services() {
            return Ok(services);
        }
        slot.wait_retired()?;
        let paths = lease.paths().clone();
        let lease = Arc::new(lease);
        let (retiring, retired) = mpsc::channel();
        // Fields drop in order, so the lease is released before the slot hears of it.
        let storage = Storage::open_holding(paths, (Arc::clone(&lease), retiring))?;
        let services = Arc::new(ProfileServices {
            #[cfg(feature = "ladybird-bridge")]
            engine_root: self.default_paths.profile_dir.clone(),
            _lease: lease,
            storage: Arc::new(storage),
            shared: Arc::default(),
        });
        *slot = if id == ProfileId::DEFAULT {
            Slot::Resident(Arc::clone(&services))
        } else {
            Slot::Loaded {
                services: Arc::downgrade(&services),
                retired,
            }
        };
        Ok(services)
    }

    fn slot(&self, id: ProfileId) -> Arc<Mutex<Slot>> {
        Arc::clone(lock(&self.slots).entry(id).or_default())
    }

    #[allow(dead_code)]
    pub(crate) fn registry(&self) -> &ProfileRegistry {
        &self.registry
    }

    /// Every profile, the default first.
    #[allow(dead_code)]
    pub(crate) fn list(&self) -> io::Result<Vec<ProfileInfo>> {
        self.registry.list()
    }

    /// Makes a profile.
    #[allow(dead_code)]
    pub(crate) fn create(&self, name: &str) -> io::Result<ProfileId> {
        let created = self.registry.create(name);
        directory_changed();
        created
    }

    /// Renames a profile. The default one may be renamed like any other.
    #[allow(dead_code)]
    pub(crate) fn rename(&self, id: ProfileId, name: &str) -> io::Result<()> {
        let renamed = self.registry.rename(id, name);
        directory_changed();
        renamed
    }

    pub(crate) fn save_details(
        &self,
        id: Option<ProfileId>,
        name: &str,
        color: Option<&str>,
        icon: Option<&str>,
    ) -> io::Result<()> {
        let changed = match id {
            Some(id) => self.registry.update_details(id, Some(name), color, icon),
            None => self.registry.create_styled(name, color, icon).map(|_| ()),
        };
        directory_changed();
        changed
    }

    /// Deletes a profile once no window, session or job holds it. The registry refuses the default
    /// profile and one that is still leased.
    #[allow(dead_code)]
    pub(crate) fn delete(&self, id: ProfileId) -> io::Result<()> {
        if id == ProfileId::DEFAULT {
            return Err(io::Error::new(
                io::ErrorKind::PermissionDenied,
                "the default profile cannot be deleted",
            ));
        }
        let slot = self.slot(id);
        let slot = lock(&slot);
        // While services are held the registry refuses, and there is no worker to wait for.
        if slot.services().is_none() {
            slot.wait_retired()?;
        }
        let deleted = self.registry.delete(id);
        if deleted.is_ok() {
            lock(&self.slots).remove(&id);
        }
        directory_changed();
        deleted
    }
}

static DIRECTORY_REVISION: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);

/// Changes whenever a profile is made, renamed, restyled or deleted, in any window. Windows keep
/// the revision they last read and read the directory again when it moves.
pub(crate) fn directory_revision() -> u64 {
    DIRECTORY_REVISION.load(std::sync::atomic::Ordering::Acquire)
}

fn directory_changed() {
    DIRECTORY_REVISION.fetch_add(1, std::sync::atomic::Ordering::Release);
    crate::engine::wake_all_windows();
}

static HOST: OnceLock<Result<Profiles, String>> = OnceLock::new();

/// The process's profiles, opened beside the default profile's paths on first use. This holds every
/// profile. It does not say which one is current, and nothing may ask it that.
#[cfg_attr(test, allow(dead_code))]
pub(crate) fn host(default_paths: Paths) -> io::Result<&'static Profiles> {
    match HOST.get_or_init(|| Profiles::open(default_paths.clone()).map_err(|e| e.to_string())) {
        Ok(profiles) if profiles.default_paths == default_paths => Ok(profiles),
        Ok(_) => Err(io::Error::other(
            "profiles already bound to different storage paths",
        )),
        Err(error) => Err(io::Error::other(error.clone())),
    }
}

/// The profiles of this process once a window has opened them, else none.
pub(crate) fn opened() -> Option<&'static Profiles> {
    HOST.get().and_then(|host| host.as_ref().ok())
}

/// The default profile's quit confirmation, which is application behaviour until configuration is
/// split into application and profile settings. Answers yes before the host exists.
#[cfg(target_os = "macos")]
pub(crate) fn quit_confirmation_enabled() -> bool {
    let Some(Ok(profiles)) = HOST.get() else {
        return true;
    };
    let slot = profiles.slot(ProfileId::DEFAULT);
    let services = lock(&slot).services();
    services.is_none_or(|services| services.shared.confirm_quit())
}

#[cfg(test)]
mod tests;
