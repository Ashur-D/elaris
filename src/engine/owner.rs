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

use elaris_core::context::ProfileId;

use super::Command;
use crate::tab::TabId;

/// The profile and browsing mode a window's views belong to.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) struct Owner {
    pub(crate) profile: ProfileId,
    pub(crate) private: bool,
}

impl Owner {
    #[cfg_attr(not(feature = "ladybird-bridge"), allow(dead_code))]
    pub(crate) const DEFAULT: Self = Self {
        profile: ProfileId::DEFAULT,
        private: false,
    };
}

#[derive(Default)]
pub(super) struct Ownership {
    tabs: Mutex<HashMap<TabId, Owner>>,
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
        match command {
            Command::Open(tab, _, private, ..) => {
                if *private != owner.private || !owns(&tabs, tab) {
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
                tabs.remove(tab);
                true
            }
            Command::SetDisplay(many, _) => many.iter().all(|tab| owns(&tabs, tab)),
            other => other.tab().is_none_or(|tab| owns(&tabs, &tab)),
        }
    }
}

impl Command {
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
