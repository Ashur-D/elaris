// SPDX-License-Identifier: GPL-3.0-only

use super::{
    Arc, BitmapSpare, BrowsingContextId, CLOSE_GRACE, ContextKey, Duration, Event, FrameGate,
    Instant, ProfileId, ProfileLease, Runtime, Surface, TabId, ThumbnailCapture, Timing, View,
    WebView,
};

impl Runtime {
    /// Removes a view and its UI-owned callback events before its tab ID can be reused.
    pub(super) fn close_view(&mut self, tab: TabId) {
        self.bitmap_spare = BitmapSpare::default();
        self.bindings.remove(&tab);
        let closed_private = self
            .views
            .remove(&tab)
            .is_some_and(|view| view.view.is_private());
        if closed_private && !self.views.values().any(|view| view.view.is_private()) {
            // The last private view is gone; the next private window starts empty.
            self.private_force_dark_overrides.clear();
            if let Err(error) = self.ladybird.reset_private_session() {
                elaris_core::log::warn!("engine", "could not reset the private session: {error}");
            }
        }
        // Destroying a view can raise final callbacks. Drop those with the queued ones before the
        // same tab ID can be assigned to a fresh view, while preserving browser-level events.
        self.events.borrow_mut().retain(|(view, event)| {
            *view != tab.raw()
                || matches!(
                    event,
                    Event::Download(_)
                        | Event::BrowsingDataCleared { .. }
                        | Event::PermissionSaved { .. }
                )
        });
        if let Some(order) = &mut self.hidden_order {
            order.retain(|id| *id != tab);
        }
        self.cache_reloads.retain(|_, reload| *reload != tab);
        self.previews.remove(tab);
    }

    pub(super) fn open(
        &mut self,
        tab: TabId,
        surface: Surface,
        private: bool,
        display: elaris::engine_api::DisplayMetadata,
        preview_revision: u64,
    ) -> Result<(), String> {
        // A command sent before the browser noticed a restart can name a view this engine already opened.
        if let Some(existing) = self.views.get(&tab) {
            if existing.view.is_private() != private {
                return Err("tab already belongs to another session".into());
            }
            return Ok(());
        }
        let key = match self.bindings.remove(&tab) {
            // The context that was named, or the reason it cannot open. Never another session.
            Some(bound) => bound?,
            None if private => ContextKey::Private(ProfileId::DEFAULT),
            None => ContextKey::DEFAULT,
        };
        if matches!(key, ContextKey::Private(_)) != private {
            return Err("view does not match its context".into());
        }
        let view = self.ladybird.create_view_in(tab.raw(), display, key)?;
        if !self
            .views
            .values()
            .any(|v| v.view.context() == view.context())
            && let Some(policy) = self
                .session_settings
                .get(&key)
                .and_then(|settings| settings.shields.as_ref())
        {
            view.set_shields(policy.enabled, &policy.exceptions, Some(&policy.rules))?;
        }
        self.insert_view(tab, view, surface, preview_revision)
    }

    /// Makes sure the native session of a context the engine does not serve by default is open,
    /// holding the profile's lease for as long as it stays open.
    pub(super) fn bind(
        &mut self,
        key: ContextKey,
        lease: Option<Arc<ProfileLease>>,
    ) -> Result<ContextKey, String> {
        let ContextKey::Persistent(profile, container) = key else {
            return Ok(key);
        };
        if key == ContextKey::DEFAULT {
            return Ok(key);
        }
        if self.retiring.contains(&key) {
            self.close_session_of(key)?;
        }
        let open = self.sessions.contains_key(&key);
        let lease = match self.sessions.get(&key) {
            Some(held) => Arc::clone(held),
            None => lease
                .filter(|lease| lease.id() == profile)
                .ok_or("a context outside the default needs its profile's lease")?,
        };
        // Also refuses a profile whose deletion has begun, whether or not its session is open.
        let roots = lease
            .native_roots(container)
            .map_err(|error| error.to_string())?
            .ok_or("a context outside the default needs directories of its own")?;
        if open {
            return Ok(key);
        }
        let settings = self.session_settings.entry(key).or_default();
        self.ladybird
            .open_context_with_session(key, &roots, settings.restore_session_cookies)?;
        settings.restore_session_cookies = true;
        // A session never runs without what its profile chose for it. One that cannot be set up
        // is closed again rather than left to run on the engine's own defaults.
        self.sessions.insert(key, lease);
        if let Err(error) = self.apply_session_settings(key) {
            if self.ladybird.close_context(key).is_ok() {
                self.sessions.remove(&key);
            }
            return Err(error);
        }
        Ok(key)
    }

    /// Closes the native sessions nothing uses: no view, no tab about to open one. A session a
    /// download still holds, or one that fails to close, stays open with its lease, so its profile
    /// cannot be deleted under it, and is tried again at the next pass.
    pub(super) fn retire_idle(&mut self) {
        let wanted = |key: ContextKey| {
            let ContextKey::Persistent(profile, container) = key else {
                return true;
            };
            let id = BrowsingContextId::Persistent(profile, container);
            self.views.values().any(|view| view.view.context() == id)
                || self
                    .native_download_ids
                    .keys()
                    .any(|(session, _)| *session == Some(key))
                || self
                    .bindings
                    .values()
                    .any(|bound| bound.as_ref() == Ok(&key))
        };
        let idle: Vec<ContextKey> = self
            .sessions
            .keys()
            .copied()
            .filter(|key| !wanted(*key))
            .collect();
        for key in idle {
            match self.close_session_of(key) {
                Ok(()) => {}
                // A download or a late callback still holds it. Not a failure to report.
                Err(error)
                    if error == "session in use" || error == "session still owns downloads" => {}
                Err(error) => {
                    if error == "session still draining" {
                        self.retiring.insert(key);
                    }
                    elaris_core::log::warn!("engine", "could not retire a session: {error}");
                }
            }
        }
    }

    /// Closes a context's native session and forgets everything kept for it. It stays registered,
    /// with its lease, if Ladybird cannot close it yet.
    fn close_session_of(&mut self, key: ContextKey) -> Result<(), String> {
        self.ladybird.close_context(key)?;
        self.sessions.remove(&key);
        self.retiring.remove(&key);
        // A reopened session numbers its transfers again from the start.
        self.native_download_ids
            .retain(|(session, _), _| *session != Some(key));
        self.native_ids_by_download.retain(|id, (session, _)| {
            if *session != Some(key) {
                return true;
            }
            self.downloads.remove(id);
            false
        });
        Ok(())
    }

    /// Starts showing `view`'s frames in `surface`, in the GPU's memory where it can.
    pub(super) fn insert_view(
        &mut self,
        tab: TabId,
        #[cfg_attr(not(any(target_os = "macos", target_os = "linux")), allow(unused_mut))] mut view: WebView,
        surface: Surface,
        preview_revision: u64,
    ) -> Result<(), String> {
        if view.is_private() {
            let sites = self.private_force_dark_engine_sites();
            self.ladybird
                .set_private_force_dark(self.force_dark && self.dark, &sites)?;
        }
        #[cfg(any(target_os = "macos", target_os = "linux"))]
        if let Some(gpu) = &surface.gpu {
            #[cfg(target_os = "linux")]
            gpu.begin_view();
            view.set_gpu_frames(true)?;
            let waker = match &self.gpu_waker {
                Some(waker) => std::sync::Arc::clone(waker),
                None => {
                    let waker = std::sync::Arc::new(self.ladybird.waker()?);
                    self.gpu_waker = Some(std::sync::Arc::clone(&waker));
                    waker
                }
            };
            gpu.on_completed(move || waker.wake());
        }
        self.views.insert(
            tab,
            View {
                view,
                surface,
                gate: FrameGate::default(),
                visible: true,
                showing_fallback: false,
                preview_revision,
                preview_committed: false,
                thumbnail_capture: ThumbnailCapture::default(),
                timing: Timing::default(),
                #[cfg(any(target_os = "macos", target_os = "linux"))]
                released_serial: 0,
                #[cfg(any(target_os = "macos", target_os = "linux"))]
                gpu_waiting: false,
                #[cfg(target_os = "linux")]
                bitmap_requested: false,
                hosted: false,
                laying_out: None,
                laid_out: None,
            },
        );
        Ok(())
    }

    /// Stop page activity before erasing persistent data. Only the engine thread pumps Ladybird.
    pub(super) fn clear_on_quit(
        &mut self,
        lease: Arc<ProfileLease>,
        data: elaris::engine_api::BrowsingData,
    ) -> Result<(), String> {
        const REQUEST: u64 = 1; // Manual clears use request zero.
        self.views.clear();
        self.ladybird.suspend_downloads()?;
        let close_deadline = Instant::now() + CLOSE_GRACE;
        while let Some(left) = close_deadline.checked_duration_since(Instant::now()) {
            self.ladybird.wait(Some(left))?;
        }
        let key = ContextKey::Persistent(lease.id(), elaris_core::context::ContainerId::DEFAULT);
        if key == ContextKey::DEFAULT {
            self.ladybird.clear_browsing_data(None, data, REQUEST)?;
        } else {
            self.bind(key, Some(lease))?;
            self.ladybird.clear_context_data(key, None, data, REQUEST)?;
        }
        let deadline = Instant::now() + Duration::from_secs(4);
        loop {
            let events = std::mem::take(&mut *self.events.borrow_mut());
            for (_, event) in events {
                if let Event::BrowsingDataCleared {
                    request: REQUEST,
                    cleared,
                } = event
                {
                    return if cleared {
                        Ok(())
                    } else {
                        Err("Ladybird could not clear the selected data".to_owned())
                    };
                }
            }
            let left = deadline
                .checked_duration_since(Instant::now())
                .ok_or_else(|| "Ladybird did not confirm the cleanup in time".to_owned())?;
            self.ladybird.wait(Some(left))?;
        }
    }
}
