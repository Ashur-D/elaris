// SPDX-License-Identifier: GPL-3.0-only

use super::{AppState, native_window};
use crate::engine::Command;
use crate::tab::{Tab, TabId, TabSection};
use elaris::ladybird::{WindowAction, WindowReport, WindowRequest};
use elaris_ui::Tx;

#[derive(Default)]
pub(super) struct Window {
    last: Option<WindowReport>,
    pub(super) opening: Option<(u64, Box<WindowRequest>)>,
    removing: Option<u64>,
    moving: Option<(u64, TabId)>,
    resizing: Vec<(u64, Option<u64>)>,
}

impl AppState {
    fn report_window(&mut self, closing: bool, moved: Option<u64>) {
        let tabs = self.browser.shown_tabs();
        let active = self.browser.selection.active();
        let mut report = WindowReport {
            key: self.window_id,
            popup: self.is_mini(),
            focused: !closing && self.browser.window_focused(),
            closing,
            private: self.browser.private,
            ..Default::default()
        };
        if let Some(p) = native_window(self.window_id).and_then(|w| w.placement()) {
            let logical = |value: f64| (value / p.scale).round() as i32;
            report.bounds = [
                logical(p.position.0.into()),
                logical(p.position.1.into()),
                logical(p.content_size.0.into()),
                logical(p.content_size.1.into()),
            ];
            report.state = if p.minimized {
                1
            } else if p.full_screen {
                3
            } else if p.maximized {
                2
            } else {
                0
            };
        }
        let ids = || {
            tabs.iter()
                .take(10_000)
                .map(|tab| if tab.engine.opened { tab.id().raw() } else { 0 })
        };
        report.pinned = tabs.partition_point(|tab| tab.section() != TabSection::Regular);
        report.current = tabs.iter().position(|tab| Some(tab.id()) == active);
        if moved.is_none()
            && let Some(last) = &self.extension_window.last
            && last.bounds == report.bounds
            && last.state == report.state
            && last.focused == report.focused
            && last.closing == closing
            && last.pinned == report.pinned
            && last.current == report.current
            && ids().eq(last.tabs.iter().copied())
        {
            return;
        }
        report.tabs = ids().collect();
        self.extension_window.last = Some(report.clone());
        report.moved = moved;
        self.browser
            .send_application(Command::ReportWindow(Box::new(report)));
    }

    pub(super) fn answer_window(&self, id: u64, result: Result<Option<u64>, &'static str>) {
        self.browser
            .send_application(Command::WindowRequestDone(id, result));
    }

    pub(super) fn close_extension_window(&mut self) {
        if self
            .extension_window
            .last
            .as_ref()
            .is_some_and(|last| !last.closing)
        {
            self.report_window(true, None);
        }
        if let Some(id) = self.extension_window.removing.take() {
            self.answer_window(id, Ok(None));
        }
        if let Some((id, _)) = self.extension_window.opening.take() {
            self.answer_window(id, Err("Window closed before opening"));
        }
        if let Some((id, _)) = self.extension_window.moving.take() {
            self.answer_window(id, Err("Window closed during tab transfer"));
        }
        for (id, _) in std::mem::take(&mut self.extension_window.resizing) {
            self.answer_window(id, Err("Window closed during resize"));
        }
    }

    pub(super) fn cancel_extension_close(&mut self) {
        if let Some(id) = self.extension_window.removing.take() {
            self.answer_window(id, Err("Window close cancelled"));
        }
    }

    pub(super) fn poll_extension_windows(&mut self, restarted: bool, tx: &mut Tx) -> bool {
        if !self.extension_actions_allowed()
            || !self.browser.engine_ready()
            || self.window_was_closed
        {
            return false;
        }
        if restarted {
            self.extension_window = Window::default();
        }
        self.report_window(false, None);
        for (id, key) in std::mem::take(&mut self.extension_window.resizing) {
            self.answer_window(id, Ok(key));
        }
        if !super::transfer::in_progress()
            && let Some((id, tab)) = self.extension_window.moving.take()
        {
            self.answer_window(
                id,
                if self.browser.tab(tab).is_none() {
                    Ok(None)
                } else {
                    Err("Tab transfer failed")
                },
            );
        }
        let mut changed = false;
        if let Some((id, request)) = self.extension_window.opening.take() {
            self.change_extension_window(id, &request, tx);
            changed = true;
        }
        while let Some((id, request)) = self.browser.take_window_request(|request| {
            request.window == self.window_id
                || (request.window == 0 && (!self.browser.private || request.private))
                || (request.window != 0 && native_window(request.window).is_none())
        }) {
            if request.window != 0 && request.window != self.window_id {
                self.answer_window(id, Err("Window not found"));
                continue;
            }
            changed = true;
            match request.kind {
                WindowAction::OpenWindow if request.tab.is_some() => {
                    let tab = self.extension_tab(request.tab.unwrap_or_default());
                    if super::detach::pending()
                        || super::transfer::in_progress()
                        || self.browser.private != request.private
                    {
                        self.answer_window(id, Err("Cannot detach this tab"));
                    } else if let Ok(tab) = tab
                        && let Ok(window) = self.new_extension_window(&request)
                    {
                        super::detach::begin(
                            self,
                            tab,
                            window,
                            vec![Some(tab)],
                            None,
                            Some((id, request)),
                        );
                        tx.wake_after(std::time::Duration::ZERO);
                    } else {
                        self.answer_window(id, Err("Could not create window for tab"));
                    }
                }
                WindowAction::OpenWindow => match self.new_extension_window(&request) {
                    Ok(mut window) => {
                        window.extension_window.opening = Some((id, request));
                        crate::queue_browser_window(window, None);
                    }
                    Err(error) => self.answer_window(id, Err(error)),
                },
                WindowAction::RemoveWindow if self.extension_window.removing.is_none() => {
                    self.extension_window.removing = Some(id);
                    self.request_window_unload(false, tx);
                }
                WindowAction::RemoveWindow => self.answer_window(id, Err("Window already closing")),
                WindowAction::ChangeWindow => {
                    self.change_extension_window(id, &request, tx);
                }
                WindowAction::MoveTabs
                    if request.moves.len() == 1 && request.moves[0].1 != self.window_id =>
                {
                    let (raw, destination, index) = request.moves[0];
                    if let Ok(tab) = self.extension_tab(raw)
                        && self.request_extension_transfer(tab, destination, index)
                    {
                        self.extension_window.moving = Some((id, tab));
                    } else {
                        self.answer_window(id, Err("Could not transfer tab"));
                    }
                }
                _ => {
                    let result = self.change_extension_tabs(&request);
                    self.report_window(false, request.moves.last().map(|step| step.0));
                    self.answer_window(id, result.map(|()| None));
                }
            }
        }
        changed
    }

    fn new_extension_window(&self, request: &WindowRequest) -> Result<Self, &'static str> {
        if self.browser.private && !request.private {
            return Err("Cannot open an ordinary window from this private session");
        }
        let mut window = self
            .empty_related_window()
            .ok_or("Could not open a related window")?;
        if request.private && !window.browser.private {
            window.make_private();
        }
        if request.popup {
            window.make_mini();
        }
        if request.tab.is_some() {
            return Ok(window);
        }
        if request.urls.is_empty() {
            window.browser.insert_tab(
                self.browser
                    .extension_new_tab()
                    .filter(|_| !request.private)
                    .unwrap_or_else(|| "about:blank".into()),
            );
        } else {
            for url in &request.urls {
                window.browser.insert_tab(url.clone());
            }
        }
        Ok(window)
    }

    fn change_extension_window(&mut self, id: u64, request: &WindowRequest, tx: &mut Tx) {
        let (Some(window), Some(report)) =
            (native_window(self.window_id), &self.extension_window.last)
        else {
            self.answer_window(id, Err("Window not found"));
            return;
        };
        let [x, y, width, height] = report.bounds;
        if request.width.is_some() || request.height.is_some() {
            window.resize((
                request.width.unwrap_or(width).max(1) as f32,
                request.height.unwrap_or(height).max(1) as f32,
            ));
        }
        if request.left.is_some() || request.top.is_some() {
            window.set_logical_position((
                request.left.unwrap_or(x).into(),
                request.top.unwrap_or(y).into(),
            ));
        }
        if let Some(state) = request.state
            && state != report.state
        {
            if report.state == 3 || state == 3 {
                tx.set_full_screen(state == 3);
            }
            if state == 1 {
                tx.minimize();
            } else if state == 2 || (state == 0 && report.state == 2) {
                tx.toggle_maximized();
            } else if report.state == 1 {
                window.show();
            }
        }
        if request.focused == Some(true) {
            window.focus();
        }
        if request.attention {
            window.flash(true);
        }
        let key = (request.kind == WindowAction::OpenWindow).then_some(self.window_id);
        self.extension_window.resizing.push((id, key));
        tx.wake_after(std::time::Duration::from_millis(32));
    }

    fn extension_tab(&self, raw: u64) -> Result<TabId, &'static str> {
        self.browser
            .shown_tabs()
            .iter()
            .find(|tab| tab.engine.opened && tab.id().raw() == raw)
            .map(Tab::id)
            .ok_or("Tab not found")
    }

    fn change_extension_tabs(&mut self, request: &WindowRequest) -> Result<(), &'static str> {
        if request.kind == WindowAction::MoveTabs {
            let moves = request
                .moves
                .iter()
                .map(|&(raw, window, index)| {
                    if window != self.window_id {
                        return Err("Cannot move tabs across windows");
                    }
                    let id = self.extension_tab(raw)?;
                    let tab = self.browser.tab(id).ok_or("Tab not found")?;
                    let section = tab.section();
                    let range = section.range(self.browser.shown_tabs(), Tab::section);
                    if !range.contains(&index) || tab.folder().is_some() {
                        return Err("Cannot move a tab outside its section or folder");
                    }
                    Ok((id, section, index - range.start))
                })
                .collect::<Result<Vec<_>, _>>()?;
            for (id, section, index) in moves {
                self.browser
                    .move_tab_to(id, section, index)
                    .map_err(|_| "Could not move tab")?;
            }
        } else {
            let id = self.extension_tab(request.tab.ok_or("Missing tab")?)?;
            if request.kind == WindowAction::ActivateTab {
                self.browser.dismiss_peek();
                self.activate(id);
            } else {
                let section = if request.pinned {
                    TabSection::Pinned
                } else {
                    TabSection::Regular
                };
                let index = if request.pinned {
                    self.browser.section_tabs(section).count()
                } else {
                    0
                };
                self.browser
                    .move_tab_to(id, section, index)
                    .map_err(|_| "Could not change pinned state")?;
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engine::{Engine, Update};

    fn request(kind: WindowAction) -> WindowRequest {
        WindowRequest {
            kind,
            window: 0,
            tab: None,
            moves: vec![],
            pinned: false,
            private: false,
            popup: false,
            urls: vec![],
            focused: None,
            attention: false,
            state: None,
            left: None,
            top: None,
            width: None,
            height: None,
        }
    }

    #[test]
    fn extension_popout_preserves_the_engine_url_and_profile_without_restoring_tabs() {
        let source = AppState::new(Some("https://example.org"));
        let mut request = request(WindowAction::OpenWindow);
        request.popup = true;
        request.urls.push(
            "moz-extension://00000000-0000-4000-8000-000000000001/popout.html#settings".into(),
        );
        let window = source.new_extension_window(&request).unwrap();
        assert!(window.is_mini());
        assert!(std::sync::Arc::ptr_eq(&source.shared, &window.shared));
        assert_eq!(window.browser.tabs().len(), 1);
        assert_eq!(window.browser.active_tab().unwrap().url, request.urls[0]);
        super::super::unregister_window(window.window_id);
    }

    #[test]
    fn extension_window_remove_waits_for_the_page_and_rejects_a_cancelled_close() {
        let mut state = AppState::new(Some("https://example.org"));
        let tab = state.browser.active_tab().unwrap().id();
        let (engine, fake) = Engine::fake();
        state.browser.connect(engine);
        state.browser.tab_mut(tab).unwrap().engine.pending_load = None;
        let mut remove = request(WindowAction::RemoveWindow);
        remove.window = state.window_id;
        fake.updates
            .send(Update::WindowRequest(17, Box::new(remove)))
            .unwrap();
        let mut tx = Tx::default();
        state.browser.poll();
        assert!(state.poll_extension_windows(false, &mut tx));
        let sent = fake.commands.try_iter().collect::<Vec<_>>();
        assert!(sent.contains(&Command::PreflightClose(tab)));
        assert!(
            !sent
                .iter()
                .any(|c| matches!(c, Command::WindowRequestDone(..)))
        );
        fake.updates
            .send(Update::CloseDecision(tab, false))
            .unwrap();
        let polled = state.browser.poll();
        state.poll_tab_close(&polled, &mut tx);
        assert!(
            fake.commands
                .try_iter()
                .any(|c| matches!(c, Command::WindowRequestDone(17, Err(_))))
        );
        assert!(state.browser.tab(tab).is_some());
    }

    #[test]
    fn extension_requests_report_tab_changes_before_answering_once() {
        let mut state = AppState::new(Some("https://example.org"));
        let second = state.browser.open_tab("https://example.net").unwrap();
        let (engine, fake) = Engine::fake();
        state.browser.connect(engine);
        let mut tx = Tx::default();
        state.poll_extension_windows(false, &mut tx);
        fake.commands.try_iter().for_each(drop);
        for (id, kind) in [
            (1, WindowAction::ActivateTab),
            (2, WindowAction::MoveTabs),
            (3, WindowAction::SetTabPinned),
        ] {
            let mut request = request(kind);
            request.window = state.window_id;
            request.tab = Some(second.raw());
            request.pinned = true;
            if kind == WindowAction::MoveTabs {
                request.moves.push((second.raw(), state.window_id, 0));
            }
            fake.updates
                .send(Update::WindowRequest(id, Box::new(request)))
                .unwrap();
            state.browser.poll();
            assert!(state.poll_extension_windows(false, &mut tx));
            assert!(!state.poll_extension_windows(false, &mut tx));
            let sent = fake
                .commands
                .try_iter()
                .filter(|c| matches!(c, Command::ReportWindow(_) | Command::WindowRequestDone(..)))
                .collect::<Vec<_>>();
            assert!(
                matches!(sent.as_slice(), [Command::ReportWindow(_), Command::WindowRequestDone(done, Ok(None))] if *done == id),
                "{sent:?}"
            );
        }
        assert_eq!(state.browser.selection.active(), Some(second));
        assert_eq!(state.browser.tabs()[0].id(), second);
        assert_eq!(state.browser.tabs()[0].section(), TabSection::Pinned);
        state.close_extension_window();
        state.close_extension_window();
        assert_eq!(
            fake.commands
                .try_iter()
                .filter(|c| matches!(c, Command::ReportWindow(report) if report.closing))
                .count(),
            1
        );
    }
}
