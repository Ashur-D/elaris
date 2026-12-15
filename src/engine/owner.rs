// SPDX-License-Identifier: GPL-3.0-only

//! Which window owns which engine view, checked as a command is queued.
//!
//! Every window sends through its own [`Engine`](super::Engine) handle, which carries the owner it
//! was given. Opening a view registers the tab to that owner. A later command for the tab from any
//! other owner is refused before it is queued, so it cannot reach another profile's page, and a
//! view cannot open in a session its window does not belong to. Tab identities are never reused,
//! so a command for a tab that has closed finds no entry and is left for the engine to drop.

use std::collections::HashMap;
use std::sync::Mutex;

use elaris_core::context::{ContainerId, ContextKey, ProfileId};

use super::Command;
use crate::tab::TabId;

/// The profile, container and browsing mode a window's views belong to.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) struct Owner {
    pub(crate) profile: ProfileId,
    pub(crate) container: ContainerId,
    pub(crate) private: bool,
}

impl Owner {
    /// What the engine is asked to create this owner's views in.
    pub(crate) fn key(self) -> ContextKey {
        if self.private {
            ContextKey::Private(self.profile)
        } else {
            ContextKey::Persistent(self.profile, self.container)
        }
    }

    /// Whether the engine's own sessions serve this owner without being told which to use.
    pub(super) fn is_engine_default(self) -> bool {
        self.profile == ProfileId::DEFAULT && self.container == ContainerId::DEFAULT
    }

    #[cfg_attr(not(feature = "ladybird-bridge"), allow(dead_code))]
    pub(crate) const DEFAULT: Self = Self {
        profile: ProfileId::DEFAULT,
        container: ContainerId::DEFAULT,
        private: false,
    };
}

#[derive(Default)]
pub(super) struct Ownership {
    tabs: Mutex<HashMap<TabId, Owner>>,
    /// Tabs whose context has been named to the engine and whose view has not opened yet. A view
    /// of any owner the engine does not serve by default opens only after this.
    bound: Mutex<std::collections::HashSet<TabId>>,
}

impl Ownership {
    /// Whether `owner` may send `command`. Registers and forgets tabs as they open and close.
    pub(super) fn admit(&self, owner: Owner, command: &Command) -> bool {
        let mut tabs = self
            .tabs
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let owns = |tabs: &HashMap<TabId, Owner>, tab: &TabId| {
            tabs.get(tab).is_none_or(|registered| *registered == owner)
        };
        let mut bound = self
            .bound
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        match command {
            Command::BindTab(tab, key, lease) => {
                // The lease must be of the profile the context is in, or it protects another's.
                let leased = lease
                    .as_ref()
                    .is_none_or(|lease| lease.id() == key.profile());
                if *key != owner.key() || !leased || !owns(&tabs, tab) {
                    return false;
                }
                bound.insert(*tab);
                true
            }
            Command::Open(tab, _, private, ..) => {
                // An owner the engine does not serve by default must have named its context, so
                // a view can never open in the default session by omission.
                let named = owner.is_engine_default() || bound.remove(tab);
                if *private != owner.private || !owns(&tabs, tab) || !named {
                    return false;
                }
                tabs.insert(*tab, owner);
                true
            }
            Command::AdoptPopup { source, tab, .. } => {
                // A popup joins its opener's session, so the opener has to be this owner's.
                if tabs.get(source) != Some(&owner) || !owns(&tabs, tab) {
                    return false;
                }
                tabs.insert(*tab, owner);
                true
            }
            Command::Close(tab) => {
                if !owns(&tabs, tab) {
                    return false;
                }
                bound.remove(tab);
                tabs.remove(tab);
                true
            }
            // A session's downloads are for the profile whose session it is, and no other's.
            Command::InSession(scope, _) => {
                scope.key == owner.key()
                    && !owner.private
                    && !owner.is_engine_default()
                    && scope.lease.id() == owner.profile
            }
            // These act on the engine's own session or its process-wide settings. Another
            // profile's windows have no session-scoped path for them yet, so they are refused
            // rather than changing what the default profile browses with.
            command if command.engine_wide() => owner.is_engine_default(),
            Command::SetDisplay(many, _) => many.iter().all(|tab| owns(&tabs, tab)),
            other => other.tab().is_none_or(|tab| owns(&tabs, &tab)),
        }
    }
}

impl Command {
    /// Whether the command changes engine-wide state or the default session's data.
    fn engine_wide(&self) -> bool {
        match self {
            Self::StartDownload(..)
            | Self::DownloadAction(..)
            | Self::SetDownloadDirectory(_)
            | Self::SetAutoplay(..)
            | Self::SetForceDark(..)
            | Self::SetContentBlocking(..)
            | Self::SetCustomContentBlockerFilters(_)
            | Self::AddContentBlockerSubscription { .. }
            | Self::ImportContentBlockerList { .. }
            | Self::RemoveContentBlockerList { .. }
            | Self::GetContentBlockerLists(_)
            | Self::ClearBrowsingData(..)
            | Self::SetPermissionDefault(..)
            | Self::SetPermission(..) => true,
            #[cfg(feature = "ladybird-bridge")]
            Self::SetPermissions(_) | Self::ClearOnQuit(..) => true,
            _ => false,
        }
    }

    /// The one tab a command acts on, when it acts on exactly one.
    fn tab(&self) -> Option<TabId> {
        match self {
            Self::View(tab, _)
            | Self::CloseForReset(tab, _)
            | Self::ForgetSleep(tab)
            | Self::PreflightClose(tab)
            | Self::ClearCacheAndReload(tab)
            | Self::GetContentBlockerLists(tab)
            | Self::PrivateSitePermissions(tab, ..)
            | Self::PrivateSiteForceDark(tab, ..)
            | Self::Processes(tab)
            | Self::EndProcess(tab, _)
            | Self::AddContentBlockerSubscription { tab, .. }
            | Self::ImportContentBlockerList { tab, .. }
            | Self::RemoveContentBlockerList { tab, .. } => Some(*tab),
            _ => None,
        }
    }
}
