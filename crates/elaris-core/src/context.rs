// SPDX-License-Identifier: GPL-3.0-only

//! Identity in a single application storage namespace. Spaces never key engine state.
use std::rc::{Rc, Weak};

#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub struct ProfileId(u64);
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

/// Serialized by the Ladybird owner thread. An expired weak lease still requires
/// native reset before another generation can start, even after failed view setup.
#[derive(Default)]
pub struct Contexts {
    regular: Weak<BrowsingContextId>,
    private: Option<Weak<BrowsingContextId>>,
    generation: u64,
}

impl Contexts {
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
