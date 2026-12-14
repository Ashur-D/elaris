// SPDX-License-Identifier: GPL-3.0-only

//! Profile-owned services and the host that hands them out by identity.
//!
//! Nothing here picks a profile for its caller. A window, a background job or an internal page asks
//! for the services of the profile it belongs to and keeps the handle. The default profile stays
//! loaded for the life of the process. Any other profile loads on first use and releases its
//! database connections and worker when the last handle drops.

mod shared;

use std::collections::HashMap;
use std::io;
use std::sync::{Arc, Mutex, OnceLock, Weak};

use elaris_core::context::ProfileId;
use elaris_core::profiles::{ProfileLease, ProfileRegistry};

use crate::storage::{Paths, Storage};
pub(crate) use shared::ProfileShared;

/// Everything one profile owns for as long as a window or job holds this handle.
pub(crate) struct ProfileServices {
    #[cfg_attr(test, allow(dead_code))]
    storage: Arc<Storage>,
    shared: Arc<ProfileShared>,
    // Declared last so the lease outlives the storage that uses its directory.
    _lease: ProfileLease,
}

impl ProfileServices {
    #[cfg_attr(not(feature = "ladybird-bridge"), allow(dead_code))]
    pub(crate) fn id(&self) -> ProfileId {
        self._lease.id()
    }

    /// Where this profile's native session for `container` keeps its data. `None` is the engine's
    /// own session, which serves only the default profile's default container.
    #[cfg_attr(not(feature = "ladybird-bridge"), allow(dead_code))]
    pub(crate) fn native_roots(
        &self,
        container: elaris_core::context::ContainerId,
    ) -> io::Result<Option<elaris_core::profiles::NativeRoots>> {
        self._lease.native_roots(container)
    }

    #[cfg_attr(test, allow(dead_code))]
    pub(crate) fn storage(&self) -> &Arc<Storage> {
        &self.storage
    }

    pub(crate) fn shared(&self) -> &Arc<ProfileShared> {
        &self.shared
    }

    #[cfg(test)]
    pub(crate) fn paths(&self) -> &Paths {
        self._lease.paths()
    }
}

enum Slot {
    Resident(Arc<ProfileServices>),
    Loaded(Weak<ProfileServices>),
}

pub(crate) struct Profiles {
    registry: ProfileRegistry,
    #[cfg_attr(test, allow(dead_code))]
    default_paths: Paths,
    slots: Mutex<HashMap<ProfileId, Slot>>,
}

impl Profiles {
    fn open(default_paths: Paths) -> io::Result<Self> {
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
        let mut slots = self
            .slots
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let loaded = match slots.get(&id) {
            Some(Slot::Resident(services)) => Some(Arc::clone(services)),
            Some(Slot::Loaded(weak)) => weak.upgrade(),
            None => None,
        };
        if let Some(services) = loaded {
            return Ok(services);
        }
        let lease = self.registry.acquire(id)?;
        let storage = Arc::new(Storage::open(lease.paths().clone())?);
        let services = Arc::new(ProfileServices {
            storage,
            shared: Arc::default(),
            _lease: lease,
        });
        slots.insert(
            id,
            if id == ProfileId::DEFAULT {
                Slot::Resident(Arc::clone(&services))
            } else {
                Slot::Loaded(Arc::downgrade(&services))
            },
        );
        Ok(services)
    }

    #[allow(dead_code)]
    pub(crate) fn registry(&self) -> &ProfileRegistry {
        &self.registry
    }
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

/// The default profile's quit confirmation, which is application behaviour until configuration is
/// split into application and profile settings. Answers yes before the host exists.
#[cfg(target_os = "macos")]
pub(crate) fn quit_confirmation_enabled() -> bool {
    let Some(Ok(profiles)) = HOST.get() else {
        return true;
    };
    let slots = profiles
        .slots
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    match slots.get(&ProfileId::DEFAULT) {
        Some(Slot::Resident(services)) => services.shared.confirm_quit(),
        _ => true,
    }
}

#[cfg(test)]
mod tests;
