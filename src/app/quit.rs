// SPDX-License-Identifier: GPL-3.0-only

use super::AppState;
#[cfg(target_os = "linux")]
use crate::platform::linux::package_update::{self, RestartCheck};
use elaris_ui::Tx;
use std::cell::RefCell;
use std::collections::HashSet;

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Action {
    Quit,
    #[cfg(target_os = "linux")]
    Restart,
}

struct Pending {
    action: Action,
    windows: HashSet<u64>,
}

thread_local! {
    static PENDING: RefCell<Option<Pending>> = const { RefCell::new(None) };
}

impl AppState {
    pub(crate) fn quit_shortcut(&mut self, tx: &mut Tx) {
        if !pending() && self.toasts.confirm_quit_shortcut(tx) {
            begin(Action::Quit, Some((self, tx)));
        }
    }

    fn check_quit(&mut self, tx: &mut Tx) {
        if waiting_for(self.window_id) {
            self.quit_confirmation = false;
            self.request_window_unload(true, tx);
        }
    }
}

pub(crate) fn pending() -> bool {
    PENDING.with_borrow(Option::is_some)
}

fn waiting_for(id: u64) -> bool {
    PENDING.with_borrow(|pending| pending.as_ref().is_some_and(|p| p.windows.contains(&id)))
}

pub(crate) fn begin(action: Action, current: Option<(&mut AppState, &mut Tx)>) {
    if pending() {
        return;
    }
    let mut handles = super::registry::app_handles();
    let mut windows: HashSet<_> = handles.keys().copied().collect();
    if let Some((state, _)) = &current {
        windows.insert(state.window_id);
        handles.remove(&state.window_id);
    }
    if windows.is_empty() {
        return;
    }
    PENDING.set(Some(Pending { action, windows }));
    if let Some((state, tx)) = current {
        state.check_quit(tx);
    }
    for handle in handles.into_values() {
        handle.update(AppState::check_quit);
    }
}

#[cfg(target_os = "linux")]
pub(super) fn restarting() -> bool {
    PENDING.with_borrow(|pending| {
        pending
            .as_ref()
            .is_some_and(|p| p.action == Action::Restart)
    })
}

#[cfg(target_os = "linux")]
pub(super) fn cancel_for_download(state: &mut AppState, tx: &mut Tx) {
    cancel();
    state.refuse_restart(super::tabs::FINISH_DOWNLOADS, tx);
}

pub(super) fn approved(state: &mut AppState, tx: &mut Tx) {
    // A window that already agreed to close can have started a transfer since.
    #[cfg(target_os = "linux")]
    if restarting() && state.any_unfinished_downloads() {
        cancel_for_download(state, tx);
        return;
    }
    let finished = PENDING.with_borrow_mut(|pending| {
        let request = pending.as_mut()?;
        if request.windows.remove(&state.window_id) && request.windows.is_empty() {
            pending.take().map(|p| p.action)
        } else {
            None
        }
    });
    match finished {
        Some(Action::Quit) => {
            #[cfg(target_os = "macos")]
            crate::platform::macos::menu::quit_confirmed();
            tx.quit();
        }
        #[cfg(target_os = "linux")]
        Some(Action::Restart) => approve_restart(state, tx),
        _ => {}
    }
}

#[cfg(target_os = "linux")]
fn approve_restart(state: &mut AppState, tx: &mut Tx) {
    #[cfg(feature = "linux-updates")]
    if super::linux_updates::approve_restart() {
        return quit_after_approval(state, tx, super::linux_updates::cancel_install);
    }
    match package_update::approve_restart() {
        RestartCheck::Ready => quit_after_approval(state, tx, package_update::cancel_restart),
        RestartCheck::Updating => state.refuse_restart(super::tabs::STILL_UPDATING, tx),
        RestartCheck::Unavailable => {}
    }
}

#[cfg(target_os = "linux")]
fn quit_after_approval(state: &mut AppState, tx: &mut Tx, revoke: impl FnOnce()) {
    // The engine can report a download while the final package inspection reads the disk.
    if state.any_unfinished_downloads() {
        revoke();
        state.refuse_restart(super::tabs::FINISH_DOWNLOADS, tx);
    } else {
        tx.quit();
    }
}

pub(super) fn window_closed(id: u64) {
    if waiting_for(id) {
        cancel();
    }
}

pub(super) fn cancel() {
    #[cfg(target_os = "macos")]
    if pending() {
        crate::platform::macos::menu::quit_cancelled();
    }
    #[cfg(target_os = "linux")]
    package_update::cancel_restart();
    PENDING.set(None);
}

#[cfg(all(test, target_os = "linux"))]
mod tests {
    use super::*;
    use crate::app::tabs::FINISH_DOWNLOADS;
    use crate::engine::Update::{CloseDecision, DownloadPrompt};
    use crate::engine::{Engine, FakeEngine};
    use crate::platform::linux::package_update::{Status as PackageStatus, with_test_status};
    use crate::tab::TabId;
    use elaris_core::context::ProfileId;
    use elaris_core::downloads::{DownloadId, Status, Update};
    use std::path::PathBuf;

    fn window_with_page() -> (AppState, FakeEngine, TabId) {
        let mut state = AppState::new(Some("example.com"));
        let (engine, fake) = Engine::fake();
        state.browser.connect(engine);
        let tab = state.browser.active_tab().unwrap().id();
        state.browser.tab_mut(tab).unwrap().engine.pending_load = None;
        (state, fake, tab)
    }

    #[test]
    fn a_save_request_during_final_inspection_revokes_restart_approval() {
        let (mut state, fake, tab) = window_with_page();
        let mut tx = Tx::default();
        assert!(state.update_can_restart(&mut tx));
        fake.updates
            .send(DownloadPrompt(tab, 1, "report.pdf".into()))
            .unwrap();

        let mut approved = true;
        quit_after_approval(&mut state, &mut tx, || approved = false);
        assert!(!approved);
        assert_eq!(
            state.toasts.shown.last().unwrap().toast.message,
            FINISH_DOWNLOADS
        );
        state.browser.poll();
        let (_, _, reply) = state.browser.take_download_prompt().unwrap();
        reply.send(None);
        quit_after_approval(&mut state, &mut tx, || panic!("retry was revoked"));
    }

    #[test]
    fn accepted_save_as_blocks_restart_across_windows_until_each_reply_is_processed() {
        use crate::engine::{Command, ViewCommand};

        let (mut first, fake, tab) = window_with_page();
        let mut second = AppState::new(Some("other.example"));
        second
            .browser
            .connect(first.browser.engine().unwrap().clone());
        let mut tx = Tx::default();
        for request in 1..=2 {
            fake.updates
                .send(DownloadPrompt(tab, request, "report.pdf".into()))
                .unwrap();
            first.browser.poll();
            let (_, _, reply) = first.browser.take_download_prompt().unwrap();
            reply.send(Some(format!("/tmp/report-{request}.pdf").into()));
            assert!(!first.browser.choosing_download_path());
            assert!(!second.update_can_restart(&mut tx));
        }

        // Discarding the first reply must not clear the second.
        let first_reply = fake.commands.try_iter().find(|command| {
            matches!(
                command,
                Command::View(_, ViewCommand::ReplyToDownload { request_id: 1, .. })
            )
        });
        drop(first_reply.unwrap());
        let mut approved = true;
        quit_after_approval(&mut second, &mut tx, || approved = false);
        assert!(!approved);
        drop(fake.commands);
        assert!(second.update_can_restart(&mut tx));
    }

    #[test]
    fn a_save_request_in_the_close_poll_blocks_restart_until_answered() {
        let (mut state, fake, tab) = window_with_page();
        let mut tx = Tx::default();
        begin(Action::Restart, Some((&mut state, &mut tx)));
        assert!(waiting_for(state.window_id));
        fake.updates.send(CloseDecision(tab, true)).unwrap();
        fake.updates
            .send(DownloadPrompt(tab, 1, "report.pdf".into()))
            .unwrap();
        let polled = state.browser.poll();
        state.poll_tab_close(&polled, &mut tx);
        assert!(!pending());
        assert_eq!(
            state.toasts.shown.last().unwrap().toast.message,
            FINISH_DOWNLOADS
        );
        assert!(!state.update_can_restart(&mut tx));
        let (_, _, reply) = state.browser.take_download_prompt().unwrap();
        reply.send(None);
        assert!(state.update_can_restart(&mut tx));
    }

    #[test]
    fn a_save_request_for_an_approved_window_blocks_final_restart() {
        let (mut second, fake, tab) = window_with_page();
        let mut first = AppState::new(Some("other.example"));
        first
            .browser
            .connect(second.browser.engine().unwrap().clone());
        let source = first.browser.active_tab().unwrap().id();
        let mut tx = Tx::default();
        PENDING.set(Some(Pending {
            action: Action::Restart,
            windows: HashSet::from([first.window_id, second.window_id]),
        }));
        approved(&mut first, &mut tx);
        second.check_quit(&mut tx);
        assert!(waiting_for(second.window_id));

        // The last window polls first, leaving the other window's prompt in the engine queue.
        fake.updates
            .send(DownloadPrompt(source, 1, "report.pdf".into()))
            .unwrap();
        fake.updates.send(CloseDecision(tab, true)).unwrap();
        let polled = second.browser.poll();
        second.poll_tab_close(&polled, &mut tx);
        assert!(!pending());
        assert!(
            second
                .toasts
                .shown
                .iter()
                .any(|shown| shown.toast.message == FINISH_DOWNLOADS)
        );

        first.browser.poll();
        let (_, _, reply) = first.browser.take_download_prompt().unwrap();
        reply.send(None);
        assert!(second.update_can_restart(&mut tx));

        // A request can also arrive between polls. Closing its source makes it obsolete.
        fake.updates
            .send(DownloadPrompt(source, 2, "next.pdf".into()))
            .unwrap();
        assert!(!second.update_can_restart(&mut tx));
        first.browser.close_tab(source);
        assert!(second.update_can_restart(&mut tx));
    }

    #[test]
    fn a_save_request_behind_a_picker_in_an_approved_window_cancels_only_restart() {
        for action in [Action::Quit, Action::Restart] {
            let (mut state, fake, tab) = window_with_page();
            let mut tx = Tx::default();
            let other = state.window_id + 1;
            PENDING.set(Some(Pending {
                action,
                windows: HashSet::from([other]),
            }));
            tx.open_file(Default::default(), |_: &mut AppState, _, _| {});
            fake.updates
                .send(DownloadPrompt(tab, 1, "report.pdf".into()))
                .unwrap();
            let mut polled = state.browser.poll();
            state.poll_download_prompts(&mut polled, &mut tx);
            assert_eq!(waiting_for(other), action == Action::Quit);
            assert!(!state.download_dialog_open);
            cancel();
        }
    }

    #[test]
    fn a_save_dialog_blocks_restart_but_does_not_cancel_an_ordinary_quit() {
        let mut state = AppState::new(Some("example.com"));
        state.download_dialog_open = true;
        let mut tx = Tx::default();
        assert!(!state.update_can_restart(&mut tx));
        for action in [Action::Quit, Action::Restart] {
            PENDING.set(Some(Pending {
                action,
                windows: HashSet::from([state.window_id, state.window_id + 1]),
            }));
            approved(&mut state, &mut tx);
            assert_eq!(pending(), action == Action::Quit);
            cancel();
        }
    }

    #[test]
    fn a_save_dialog_opened_after_window_approval_cancels_only_a_restart() {
        for action in [Action::Quit, Action::Restart] {
            let mut first = AppState::new(Some("example.com"));
            let second = AppState::new(Some("other.example"));
            let mut tx = Tx::default();
            PENDING.set(Some(Pending {
                action,
                windows: HashSet::from([first.window_id, second.window_id]),
            }));
            approved(&mut first, &mut tx);
            assert!(waiting_for(second.window_id));
            first.choose_download_path(
                ProfileId::DEFAULT,
                "retry.zip".into(),
                &mut tx,
                |_, _, _| {},
            );
            assert!(first.download_dialog_open);
            assert_eq!(waiting_for(second.window_id), action == Action::Quit);
            cancel();
        }
    }

    #[test]
    fn download_started_in_previously_approved_window_blocks_final_restart() {
        let mut first = AppState::new(Some("example.com"));
        let mut second = AppState::new(Some("example.com"));
        let root = tempfile::tempdir().unwrap();
        let host = crate::profiles::host(crate::storage::Paths::for_profile_root(root.path()));
        let host = host.unwrap();
        let services = host.services(ProfileId::DEFAULT).unwrap();
        PENDING.set(Some(Pending {
            action: Action::Restart,
            windows: HashSet::from([first.window_id, second.window_id]),
        }));

        let mut tx_a = Tx::default();
        approved(&mut first, &mut tx_a);
        assert!(pending());

        // A download begins in window A after it already approved, while window B is still open.
        let id = DownloadId::next().unwrap();
        services.shared().downloads().lock().unwrap().apply(
            id,
            Update {
                source_url: "https://example.com/archive.tar.gz".into(),
                filename: "archive.tar.gz".into(),
                destination: Some(PathBuf::from("/tmp/archive.tar.gz")),
                bytes_downloaded: 512,
                total_bytes: Some(1024),
                status: Status::Downloading,
                error: None,
                private: false,
                can_resume: false,
                retrying: false,
                announced: true,
                native_id: 1,
            },
            false,
        );

        let mut tx_b = Tx::default();
        approved(&mut second, &mut tx_b);
        assert!(
            !pending(),
            "restart should be cancelled when A starts a download"
        );
        assert!(
            second
                .toasts
                .shown
                .iter()
                .any(|shown| shown.toast.message.contains("Finish active downloads")),
            "expected download-blocking toast on B"
        );
    }

    #[test]
    fn toast_action_during_pending_quit_puts_the_notice_back() {
        with_test_status(PackageStatus::RestartRequired, || {
            let mut state = AppState::new(Some("example.com"));
            let mut tx = Tx::default();
            assert!(state.sync_package_update_toast(false, &mut tx));
            let used = state.package_update_toast.expect("tracked toast id");
            PENDING.set(Some(Pending {
                action: Action::Quit,
                windows: HashSet::from([state.window_id]),
            }));

            crate::runtime::toast::Toasts::run_action(&mut state, used, &mut tx);
            assert!(pending());
            assert_eq!(state.toasts.shown.len(), 1);
            assert_ne!(state.toasts.shown[0].id, used);
            assert_eq!(
                state.package_update_toast,
                Some(state.toasts.shown[0].id),
                "the notice on screen must be the tracked one"
            );
            cancel();
        });
    }

    #[test]
    fn unavailable_restart_from_sidebar_dismisses_existing_toast_card() {
        let mut state = AppState::new(Some("example.com"));
        let mut tx = Tx::default();
        with_test_status(PackageStatus::RestartRequired, || {
            assert!(state.sync_package_update_toast(false, &mut tx));
        });
        assert_eq!(state.toasts.shown.len(), 1);

        // Unit tests run from no native installation, so there is nothing to restart into.
        state.restart_for_package_update(&mut tx);
        assert!(state.package_update_toast.is_none());
        assert!(state.toasts.shown.is_empty());
    }
}
