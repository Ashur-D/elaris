// SPDX-License-Identifier: GPL-3.0-only

//! Identity in a single application storage namespace. Spaces never key engine state.
use std::collections::HashMap;
use std::num::NonZeroU64;
use std::rc::{Rc, Weak};

#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub struct ProfileId(u64);

impl ProfileId {
    /// The profile that adopted the legacy storage layout in place.
    pub const DEFAULT: Self = Self(1);

    /// The number the profile registry stores. Never a path component a caller may build alone.
    pub fn raw(self) -> u64 {
        self.0
    }

    /// Only the registry mints identities, and only for numbers it allocated.
    pub(crate) fn from_raw(raw: u64) -> Option<Self> {
        (raw != 0).then_some(Self(raw))
    }
}
#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub struct SpaceId(u64);
#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub struct ContainerId(u64);
#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub struct EphemeralSessionId(u64);

#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub enum BrowsingContextId {
    Persistent(ProfileId, ContainerId),
    Ephemeral(ProfileId, EphemeralSessionId),
}

pub const INITIAL_SPACE: SpaceId = SpaceId(1);
pub const INITIAL_CONTEXT: BrowsingContextId =
    BrowsingContextId::Persistent(ProfileId(1), ContainerId(1));

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SessionKind {
    Regular,
    Private,
}

impl BrowsingContextId {
    pub fn kind(self) -> SessionKind {
        match self {
            Self::Persistent(..) => SessionKind::Regular,
            Self::Ephemeral(..) => SessionKind::Private,
        }
    }
}

/// A process-local handle returned by the native engine. Never a storage key.
#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub struct NativeSessionId(pub NonZeroU64);

/// Serialized by the Ladybird owner thread. An expired weak lease still requires
/// native reset before another generation can start, even after failed view setup.
#[derive(Default)]
pub struct Contexts {
    persistent: HashMap<NativeSessionId, Rc<BrowsingContextId>>,
    regular: Weak<BrowsingContextId>,
    private: Option<Weak<BrowsingContextId>>,
    generation: u64,
}

impl Contexts {
    /// Reserve a secondary container only after its native stores opened successfully.
    pub fn open_persistent(
        &mut self,
        key: u64,
        open: impl FnOnce(u64) -> Result<NativeSessionId, String>,
    ) -> Result<NativeSessionId, String> {
        if key <= 1 {
            return Err("reserved container ID".into());
        }
        let id = BrowsingContextId::Persistent(ProfileId(1), ContainerId(key));
        if self.persistent.values().any(|lease| **lease == id) {
            return Err("container already open".into());
        }
        let native = open(key)?;
        if self.persistent.contains_key(&native) {
            return Err("duplicate native session".into());
        }
        self.persistent.insert(native, Rc::new(id));
        Ok(native)
    }

    pub fn persistent_lease(
        &self,
        native: NativeSessionId,
    ) -> Result<Rc<BrowsingContextId>, String> {
        self.persistent
            .get(&native)
            .cloned()
            .ok_or_else(|| "unknown session".into())
    }

    pub fn close_persistent(
        &mut self,
        native: NativeSessionId,
        close: impl FnOnce() -> Result<(), String>,
    ) -> Result<(), String> {
        let lease = self.persistent.get(&native).ok_or("unknown session")?;
        if Rc::strong_count(lease) != 1 {
            return Err("session in use".into());
        }
        close()?;
        self.persistent.remove(&native);
        Ok(())
    }

    pub fn acquire(
        &mut self,
        kind: SessionKind,
        reset: impl FnOnce() -> Result<(), String>,
    ) -> Result<Rc<BrowsingContextId>, String> {
        if kind == SessionKind::Regular {
            return Ok(self.regular.upgrade().unwrap_or_else(|| {
                let lease = Rc::new(INITIAL_CONTEXT);
                self.regular = Rc::downgrade(&lease);
                lease
            }));
        }
        if let Some(lease) = self.private.as_ref().and_then(Weak::upgrade) {
            return Ok(lease);
        }
        self.end_private(reset)?;
        self.generation = self
            .generation
            .checked_add(1)
            .ok_or("private session IDs exhausted")?;
        let lease = Rc::new(BrowsingContextId::Ephemeral(
            ProfileId(1),
            EphemeralSessionId(self.generation),
        ));
        self.private = Some(Rc::downgrade(&lease));
        Ok(lease)
    }

    pub fn end_private(
        &mut self,
        reset: impl FnOnce() -> Result<(), String>,
    ) -> Result<(), String> {
        if let Some(active) = &self.private {
            if active.strong_count() != 0 {
                return Err("private views still active".into());
            }
            reset()?;
            self.private = None;
        }
        Ok(())
    }
}

/// Bind the original platform paths to the reserved persistent identity.
pub fn adopt_storage(
    paths: &crate::paths::Paths,
    create: impl FnOnce(&std::path::Path, &[u8]) -> std::io::Result<()>,
) -> std::io::Result<()> {
    elaris_migrator::adopt_initial_layout(&paths.application_dir, create)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn persistent_registration_requires_success_and_drained_leases() {
        let mut contexts = Contexts::default();
        let native = NativeSessionId(NonZeroU64::new(9).unwrap());
        assert!(contexts.open_persistent(2, |_| Err("busy".into())).is_err());
        assert!(contexts.persistent_lease(native).is_err());
        contexts.open_persistent(2, |_| Ok(native)).unwrap();
        assert!(contexts.open_persistent(2, |_| unreachable!()).is_err());
        let lease = contexts.persistent_lease(native).unwrap();
        assert!(
            contexts
                .close_persistent(native, || unreachable!())
                .is_err()
        );
        drop(lease);
        contexts.close_persistent(native, || Ok(())).unwrap();
        assert!(contexts.persistent_lease(native).is_err());
    }

    #[test]
    fn private_leases_require_successful_retirement() {
        let mut contexts = Contexts::default();
        let regular = contexts
            .acquire(SessionKind::Regular, || unreachable!())
            .unwrap();
        let first = contexts
            .acquire(SessionKind::Private, || unreachable!())
            .unwrap();
        let id = *first;
        let second = contexts
            .acquire(SessionKind::Private, || unreachable!())
            .unwrap();
        assert!(Rc::ptr_eq(&first, &second));
        drop(first);
        assert!(contexts.end_private(|| unreachable!()).is_err());
        drop(second);
        assert!(
            contexts
                .acquire(SessionKind::Private, || Err("busy".into()))
                .is_err()
        );
        let fresh = contexts.acquire(SessionKind::Private, || Ok(())).unwrap();
        assert_ne!(id, *fresh);
        assert_eq!(*regular, INITIAL_CONTEXT);
    }
}
