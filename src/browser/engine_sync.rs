// SPDX-License-Identifier: GPL-3.0-only

use std::time::Instant;

use super::{Browser, Polled, peek};
use crate::engine::{Command, Engine, Update, ViewCommand};
use crate::input;
use crate::tab::{Tab, TabId};
use elaris_core::internal::InternalRoute;
use elaris_core::perf::{self, Stage};

impl Browser {
    /// Forwards what changed to the engine and takes in what it reported. Rune calls it at the
    /// start of every frame; it never blocks.
    pub(crate) fn poll(&mut self) -> Polled {
        if perf::enabled() {
            let now = Instant::now();
            if let Some(last) = self.last_poll.replace(now) {
                perf::record(Stage::Poll, now - last);
            }
        }
        let mut polled = Polled::default();
        polled.committed.extend(self.promoted_visit.take());
        // Before the sync, so the tabs on screen open their views again in this same poll.
        if let Some(restarts) = self.engine.as_ref().map(Engine::restarts)
            && restarts != self.engine_restarts
        {
            self.engine_restarts = restarts;
            self.reopen_after_restart();
            polled.engine_restarted = true;
            polled.changed = true;
        }
        self.sync_engine();
        let updates: Vec<Update> = self.engine.as_ref().map_or_else(Vec::new, |engine| {
            engine.updates_for(
                || {
                    let mut tab_ids: Vec<_> = self.tabs.iter().map(Tab::id).collect();
                    if let Some(peek) = &self.peek {
                        tab_ids.push(peek.page.id());
                    }
                    tab_ids.extend(self.fetch_ids());
                    tab_ids
                },
                self.private,
            )
        });
        for update in updates {
            if let Update::ViewReset(id, epoch) = &update {
                if let Some(tab) = self.tab_mut(*id)
                    && tab.pending_view_reset == Some(*epoch)
                {
                    tab.pending_view_reset = None;
                    polled.changed = true;
                }
                continue;
            }
            let tab_index = crate::engine::update_tab(&update)
                .and_then(|id| self.tabs.iter().position(|tab| tab.id() == id));
            if tab_index.is_some_and(|index| self.tabs[index].pending_view_reset.is_some()) {
                continue;
            }
            if let Update::Tab(id, tab_update) = &update
                && self.fetch_update(*id, tab_update)
            {
                continue;
            }
            match update {
                // A tab closed since the engine reported this has nothing to show it.
                Update::Tab(
                    id,
                    crate::engine::TabUpdate::WheelResult {
                        cancelled,
                        scrolled_horizontally,
                    },
                ) => {
                    polled.changed |= self.wheel_result(id, cancelled || scrolled_horizontally);
                }
                Update::Tab(id, crate::engine::TabUpdate::Slept { kept, blockers }) => {
                    if self.finish_sleep(id, kept, blockers) {
                        polled.slept.push(id);
                    }
                    polled.changed = true;
                }
                Update::Tab(id, update) => {
                    if matches!(update, crate::engine::TabUpdate::WebFullscreen(true))
                        && self.selection.active() != Some(id)
                    {
                        self.send(id, ViewCommand::ExitWebFullscreen);
                        continue;
                    }
                    if let Some(peek) = self.peek.as_mut().filter(|peek| peek.page.id() == id) {
                        if !matches!(&update,
                            crate::engine::TabUpdate::Navigation(url)
                            | crate::engine::TabUpdate::NavigationCommitted(url)
                            if InternalRoute::is_internal_address(url))
                        {
                            if let crate::engine::TabUpdate::LoadError(error) = update {
                                peek.page.error = Some(error);
                                peek.page.loading = false;
                                polled.changed = true;
                            } else {
                                polled.changed |= peek.page.update(update);
                            }
                        }
                        continue;
                    }
                    let Some(index) = tab_index else { continue };
                    if self.tabs[index].is_internal() {
                        continue;
                    }
                    let internal_navigation = match &update {
                        crate::engine::TabUpdate::Navigation(url)
                        | crate::engine::TabUpdate::NavigationCommitted(url) => {
                            InternalRoute::is_internal_address(url)
                        }
                        _ => false,
                    };
                    if internal_navigation {
                        self.tabs[index].error =
                            Some("Internal pages can only be opened from Elaris navigation".into());
                        polled.changed = true;
                        continue;
                    }
                    if matches!(
                        &update,
                        crate::engine::TabUpdate::Navigation(_)
                            | crate::engine::TabUpdate::NavigationCommitted(_)
                    ) {
                        self.invalidate_find(id);
                    }
                    if let crate::engine::TabUpdate::FindResult { request_id, .. } = &update
                        && self.tabs[index].find.request_id() != *request_id
                    {
                        continue;
                    }
                    let tab = if matches!(&update, crate::engine::TabUpdate::PageDialog(Some(dialog))
                        if dialog.kind == elaris::ladybird::PageDialogKind::BeforeUnload)
                        && self.tabs[index].awaiting_close
                    {
                        self.dismiss_peek();
                        self.activate_tab(id);
                        // Activation can reorder tabs.
                        let Some(tab) = self.tab_mut(id) else {
                            continue;
                        };
                        tab
                    } else {
                        &mut self.tabs[index]
                    };
                    // The suggestions read each tab's address and title, so the cache
                    // must not reuse its result across these updates.
                    let details_changed = match &update {
                        crate::engine::TabUpdate::Title(title) => tab.title != *title,
                        crate::engine::TabUpdate::Favicon(favicon) => {
                            !tab.favicon_matches(favicon.as_ref())
                        }
                        _ => true,
                    };
                    let suggestions_changed = details_changed
                        && matches!(
                            &update,
                            crate::engine::TabUpdate::Title(_)
                                | crate::engine::TabUpdate::Navigation(_)
                                | crate::engine::TabUpdate::NavigationCommitted(_)
                        );
                    let session_changed = details_changed
                        && matches!(
                            &update,
                            crate::engine::TabUpdate::Title(_)
                                | crate::engine::TabUpdate::Navigation(_)
                                | crate::engine::TabUpdate::NavigationCommitted(_)
                                | crate::engine::TabUpdate::Favicon(_)
                        );
                    let navigation_committed =
                        matches!(&update, crate::engine::TabUpdate::NavigationCommitted(_));
                    if matches!(
                        update,
                        crate::engine::TabUpdate::LoadError(_)
                            | crate::engine::TabUpdate::Crashed(_)
                    ) {
                        tab.awaiting_close = false;
                    }
                    let committed = match &update {
                        crate::engine::TabUpdate::NavigationCommitted(url) => Some(url.clone()),
                        _ => None,
                    };
                    let title_reported = matches!(&update, crate::engine::TabUpdate::Title(_));
                    if let crate::engine::TabUpdate::Crashed(Some(crash)) = &update {
                        polled.crashed.push((id, crash.clone()));
                    }
                    polled.changed |= tab.update(update);
                    if let Some(url) = committed {
                        polled.committed.push((id, url, tab.title.clone()));
                    }
                    if title_reported
                        && !tab.committed_url.is_empty()
                        && tab.url == tab.committed_url
                    {
                        polled
                            .titles
                            .push((tab.committed_url.clone(), tab.title.clone()));
                    }
                    if session_changed {
                        self.mark_session_changed();
                    }
                    if navigation_committed {
                        self.apply_committed_zoom(id);
                    }
                    if suggestions_changed {
                        self.bump_tabs_revision();
                    }
                }
                Update::PermissionSaved(origin, kind, state) => {
                    polled.permission_choices.push((origin, kind, state));
                    polled.changed = true;
                }
                Update::FormPicker(id, picker) => {
                    polled.form_pickers.push((id, picker));
                    polled.changed = true;
                }
                Update::CloseDecision(id, approved) => {
                    if let Some(tab) = self.tab_mut(id)
                        && std::mem::take(&mut tab.awaiting_close)
                    {
                        polled.close_decisions.push((id, approved));
                        polled.changed = true;
                    }
                }
                Update::Thumbnail(id, thumbnail) => {
                    if let Some(tab) = self.tab_mut(id)
                        && !tab.is_internal()
                        && thumbnail.get(&tab.surface).is_some()
                    {
                        tab.thumbnail = Some(thumbnail);
                        polled.thumbnails_ready.push(id);
                    }
                }
                Update::Peek(source, url, request) => {
                    polled.changed |= self.open_peek(source, url, request);
                }
                Update::Popup(source, request, activate) => {
                    if self.page(source).is_some_and(|tab| !tab.is_internal()) {
                        // A popup is a tab unless Cmd was held for the press, which asks for a window.
                        if self.input.cmd_press {
                            polled.popups.push((source, request, activate));
                        } else {
                            self.insert_popup(source, request, activate);
                            polled.changed = true;
                        }
                    }
                }
                Update::SourceTab(source, request) => {
                    if self.page(source).is_some() {
                        self.insert_popup(source, request, true);
                        polled.changed = true;
                    }
                }
                Update::Screenshot(id, result) => {
                    polled.screenshots.push((id, result));
                    polled.changed = true;
                }
                Update::PopupClosed(id) => {
                    self.close_tab(id);
                    polled.changed = true;
                }
                Update::NewTab(source, url, request, activate) => {
                    if self.tab(source).is_some_and(|tab| !tab.is_internal())
                        && !InternalRoute::is_internal_address(&url)
                    {
                        // Ladybird already parsed and authorized this navigation. Keep its referrer
                        // and origin by transferring the descriptor instead of re-loading the URL.
                        let tab = self.insert_tab(url);
                        if let Some(tab) = self.tab_mut(tab) {
                            tab.engine.pending_load = None;
                        }
                        self.send(tab, ViewCommand::LoadPrepared { source, request });
                        self.join_source_folder(tab, source);
                        if activate {
                            self.activate_tab(tab);
                        } else if self.selection.active() != Some(tab) {
                            polled.background_tabs.push(tab);
                        }
                        polled.changed = true;
                    } else {
                        self.send(source, ViewCommand::DiscardPrepared(request));
                    }
                }
                Update::FindSelection(id, request_id, text)
                    if self.tab(id).is_some_and(|tab| !tab.is_internal()) =>
                {
                    polled.find_selections.push((id, request_id, text));
                    polled.changed = true;
                }
                Update::FindSelection(..) => {}
                Update::ContextMenu(id, menu) if self.selection.active() == Some(id) => {
                    polled.menu = Some((id, menu));
                    polled.changed = true;
                }
                Update::Clipboard(id, text) if self.input_page() == Some(id) => {
                    polled.clipboard = Some(text);
                    // A text copy is newer than an image from the same batch, so the older
                    // image must not replace it. An image arriving later still wins.
                    polled.clipboard_image = None;
                }
                Update::ContextImage(id, image) if self.page(id).is_some() => {
                    polled.clipboard_image = Some(image);
                    polled.changed = true;
                }
                Update::ContextImage(..) | Update::ContextMenu(..) | Update::Clipboard(..) => {}
                Update::Failed(_) => unreachable!("terminal failures are shared by the engine"),
                Update::Download(id, update) => {
                    polled
                        .started_downloads
                        .extend(self.apply_download_update(id, update));
                    polled.changed = true;
                }
                Update::DownloadStartFailed(id, error) => {
                    self.fail_download_start(id, error);
                    polled.changed = true;
                }
                Update::DownloadActionFailed(id, error) => {
                    self.set_download_error(id, error);
                    polled.changed = true;
                }
                Update::DownloadDirectoryFailed(error) => {
                    polled.download_directory_error = Some(error);
                    polled.changed = true;
                }
                Update::ContentBlockerLists(update) => {
                    polled.content_blocker_lists.push(update);
                    polled.changed = true;
                }
                Update::ContentBlockerRulesRejected(error) => {
                    polled.content_blocker_rules_errors.push(error);
                    polled.changed = true;
                }
                Update::Processes(id, processes) => {
                    polled.processes = Some((id, processes));
                }
                Update::EndProcessFailed(id, error) => {
                    polled.processes_error = Some((id, error));
                }
                Update::ViewReset(..) => unreachable!("view reset barriers are handled above"),
            }
        }
        if let Some((revision, error)) = self
            .engine
            .as_ref()
            .and_then(|engine| engine.failure_after(self.engine_failure_revision))
        {
            self.engine_failure_revision = revision;
            polled.engine_failed = Some(error.clone());
            self.fail(error);
            polled.changed = true;
        }
        polled.fetched = self.finish_fetches();
        polled.changed |= !polled.fetched.is_empty();
        for id in self.visible_tabs().into_iter().flatten() {
            if let Some(tab) = self.tab_mut(id) {
                let frames = tab.surface.frames();
                if frames > 0 && tab.engine.frames == 0 {
                    crate::startup_perf::mark_once("first_usable_webview_frame");
                }
                polled.animating |= std::mem::replace(&mut tab.engine.frames, frames) != frames;
            }
        }
        if let Some(peek) = &mut self.peek {
            let frames = peek.page.surface.frames();
            polled.animating |= std::mem::replace(&mut peek.page.engine.frames, frames) != frames;
        }
        if self.sync_download_snapshot() {
            polled.changed = true;
            polled.downloads_changed = true;
        }
        polled
    }

    pub(crate) fn set_hosted_pages_allowed(&mut self, allowed: bool) {
        self.hosted_pages_allowed = allowed;
    }

    /// Asks the engine to describe its processes for the Task Manager in `tab`. Returns false
    /// without an engine, which has no processes to describe.
    pub(crate) fn request_processes(&self, tab: TabId) -> bool {
        self.engine
            .as_ref()
            .map(|engine| engine.send(Command::Processes(tab)))
            .is_some()
    }

    /// Ends the engine process with Ladybird's child ID `id`, for the Task Manager in `tab`.
    pub(crate) fn end_process(&self, tab: TabId, id: u64) {
        if let Some(engine) = &self.engine {
            engine.send(Command::EndProcess(tab, id));
        }
    }

    pub(super) fn send_color_scheme(&self) {
        if let Some(engine) = &self.engine
            && let Some(command) = self.color_scheme_command()
        {
            engine.send(command);
        }
    }

    fn color_scheme_command(&self) -> Option<Command> {
        let dark = self.window.dark.get()?;
        (self.window.applied_dark.replace(Some(dark)) != Some(dark))
            .then_some(Command::ColorScheme(dark))
    }

    /// Tells the engine what changed about each tab: whether it is shown and focused, the
    /// viewport it lays out in, and its first page.
    pub(super) fn sync_engine(&mut self) {
        let Some(engine) = &self.engine else {
            return;
        };
        let engine = engine.batch();
        // Before any first load, so the first page lays out in the right scheme.
        if let Some(command) = self.color_scheme_command() {
            engine.send(command);
        }
        let window = &self.window;
        let scale = window.scale.get();
        let split = self.displayed_split();
        let selected = self.selection.active();
        let input_page = self.input_page();
        let peek_id = self.peek.as_ref().map(|peek| peek.page.id());
        let hosted_pages_allowed = self.hosted_pages_allowed;
        // Release the old focus before granting it to a different view.
        for tab in self
            .tabs
            .iter_mut()
            .chain(self.peek.iter_mut().map(|peek| &mut peek.page))
        {
            if tab.engine.focused && input_page != Some(tab.id()) {
                tab.engine.focused = false;
                engine.send(Command::View(tab.id(), ViewCommand::Focus(false)));
            }
        }
        let scheme_known = window.applied_dark.get().is_some();
        let (private, accessibility) = (self.private, self.accessibility);
        let (default_zoom, display) = (self.default_zoom, self.display);
        let now = Instant::now();
        for tab in self
            .tabs
            .iter_mut()
            .chain(self.peek.iter_mut().map(|peek| &mut peek.page))
        {
            if tab.is_internal() {
                continue;
            }
            let id = tab.id();
            let active = input_page == Some(id);
            let side = match &split {
                Some(split) => split.panes().iter().position(|pane| *pane == Some(id)),
                None => (selected == Some(id)).then_some(0),
            };
            let is_peek = peek_id == Some(id);
            let on_screen = !window.suspended && (is_peek || side.is_some());
            if on_screen {
                tab.last_seen = now;
                tab.kept_awake.clear();
                if tab.asleep {
                    wake_with(
                        |command| engine.send(command),
                        tab,
                        private,
                        accessibility,
                        default_zoom,
                        display,
                    );
                }
            }
            if tab.asleep {
                continue;
            }
            let applied = &mut tab.engine;
            let send = |command| engine.send(Command::View(id, command));
            if !applied.opened {
                if applied.deferred_load && !on_screen {
                    continue;
                }
                engine.open(id, tab.surface.clone(), private, display);
                applied.opened = true;
                let zoom = tab.zoom_override.unwrap_or(default_zoom);
                if zoom != 100 {
                    send(ViewCommand::SetZoom(zoom));
                }
                if accessibility {
                    send(ViewCommand::SetAccessibility(true));
                }
                if tab.muted {
                    send(ViewCommand::SetMuted(true));
                }
            }
            if applied.hidden == on_screen {
                applied.hidden = !on_screen;
                send(ViewCommand::Visible(on_screen));
            }
            // A Peek card scales its page, which a layer of its own can't follow; once promoted
            // to a tab, the page moves to one.
            let hosted = should_host_layer(
                hosted_pages_allowed,
                is_peek,
                tab.surface.hosts_layer(),
                window.suspended,
            );
            if applied.hosted != hosted {
                applied.hosted = hosted;
                send(ViewCommand::HostLayer(hosted));
            }
            // Hidden tabs keep their last layout, unless they have yet to load their first page.
            if on_screen || (applied.pending_load.is_some() && !applied.deferred_load) {
                let size = if is_peek {
                    peek::geometry(window.viewport).page_size()
                } else {
                    side.zip(split).map_or(window.viewport, |(side, split)| {
                        let [width, height] = window.viewport;
                        let [_, _, width, height] =
                            split.pane_rect([0.0, 0.0, width, height], side);
                        [width, height]
                    })
                };
                let [width, height] = size.map(|points| input::device(points, scale));
                let scale = f64::from(scale);
                let wanted = (width, height, scale);
                if width > 0 && height > 0 && applied.viewport != Some(wanted) {
                    send(ViewCommand::Resize {
                        width,
                        height,
                        scale,
                    });
                    applied.viewport = Some(wanted);
                }
            }
            // The first load waits for a viewport and the colour scheme, so the page lays out
            // at its real size and never starts in the wrong scheme.
            if applied.viewport.is_some()
                && scheme_known
                && (on_screen || !applied.deferred_load)
                && let Some(url) = applied.pending_load.take()
            {
                tab.surface.request_preview_invalidation();
                send(if std::mem::take(&mut applied.restore) {
                    ViewCommand::Restore(url)
                } else {
                    ViewCommand::Load(url)
                });
            }
            let focused = !window.suspended && active && window.focused && window.viewport_focused;
            if applied.focused != focused {
                applied.focused = focused;
                send(ViewCommand::Focus(focused));
            }
        }
    }
}

fn should_host_layer(
    hosted_pages_allowed: bool,
    is_peek: bool,
    surface_can_host: bool,
    window_suspended: bool,
) -> bool {
    hosted_pages_allowed
        && !is_peek
        && surface_can_host
        // A macOS CALayerHost holds the page's only visible frame. Keep it attached while a
        // native popup temporarily makes the window resign key; visibility still pauses painting.
        && (cfg!(target_os = "macos") || !window_suspended)
}

/// Opens a sleeping tab's view again, as it was set up before it slept. Its page loads once the
/// view has a viewport, as a first page does.
pub(super) fn wake(
    engine: &crate::engine::Engine,
    tab: &mut Tab,
    private: bool,
    accessibility: bool,
    zoom: u16,
    display: elaris::ladybird::DisplayMetadata,
) {
    wake_with(
        |command| engine.send(command),
        tab,
        private,
        accessibility,
        zoom,
        display,
    );
}

fn wake_with(
    send: impl Fn(Command),
    tab: &mut Tab,
    private: bool,
    accessibility: bool,
    zoom: u16,
    display: elaris::ladybird::DisplayMetadata,
) {
    let id = tab.id();
    tab.asleep = false;
    let revision = tab.surface.preview_source.revision();
    send(Command::Open(
        id,
        tab.surface.clone(),
        private,
        display,
        revision,
    ));
    tab.engine.opened = true;
    let zoom = tab.zoom_override.unwrap_or(zoom);
    if zoom != 100 {
        send(Command::View(id, ViewCommand::SetZoom(zoom)));
    }
    if accessibility {
        send(Command::View(id, ViewCommand::SetAccessibility(true)));
    }
    if tab.muted {
        send(Command::View(id, ViewCommand::SetMuted(true)));
    }
    tab.engine.deferred_load = false;
}

#[cfg(test)]
mod tests {
    use super::should_host_layer;

    #[test]
    fn process_samples_do_not_request_a_browser_rebuild() {
        let mut browser = crate::browser::Browser::default();
        let (engine, fake) = crate::engine::Engine::fake();
        browser.connect(engine);
        let tab = browser.open_tab("example.com").unwrap();
        browser.poll();
        fake.updates
            .send(crate::engine::Update::Processes(tab, Ok(Vec::new())))
            .unwrap();
        let polled = browser.poll();
        assert!(polled.processes.is_some());
        assert!(!polled.changed);
    }

    #[test]
    fn suspension_keeps_a_mac_page_layer_attached() {
        assert_eq!(
            should_host_layer(true, false, true, true),
            cfg!(target_os = "macos")
        );
    }

    #[test]
    fn page_layer_requirements_still_apply_while_suspended() {
        assert!(!should_host_layer(false, false, true, true));
        assert!(!should_host_layer(true, true, true, true));
        assert!(!should_host_layer(true, false, false, true));
    }
}
