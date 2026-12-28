// SPDX-License-Identifier: GPL-3.0-only

use super::AppState;
use crate::platform::default_browser as platform;
use crate::storage;
use elaris_ui::{Latest, Tx};
use std::cell::RefCell;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

const WEEK: Duration = Duration::from_secs(7 * 24 * 60 * 60);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum DefaultBrowserBanner {
    Offer,
    Review,
}

#[derive(serde::Serialize, serde::Deserialize)]
struct Trial {
    previous: String,
    expires: SystemTime,
}

impl Trial {
    fn load(path: &Path) -> Option<Self> {
        serde_json::from_slice(&std::fs::read(path).ok()?).ok()
    }

    fn start(
        path: &Path,
        previous: String,
        now: SystemTime,
        set: impl FnOnce() -> Result<(), String>,
    ) -> Result<(), String> {
        let trial = Self {
            previous,
            expires: now + WEEK,
        };
        let bytes = serde_json::to_vec(&trial).map_err(|e| e.to_string())?;
        storage::write_private_atomic(path, &bytes, "default-browser")
            .map_err(|_| "Could not save your previous browser.".to_owned())?;
        set().inspect_err(|_| {
            let _ = std::fs::remove_file(path);
        })
    }
}

struct Answer {
    error: Option<String>,
    current: Option<bool>,
    trial: Option<Trial>,
}

impl Answer {
    fn read(result: Result<Option<bool>, String>, path: Option<&Path>) -> Self {
        let trial = path.and_then(Trial::load);
        let (current, error) = match result {
            Ok(current) => (current, None),
            Err(error) => (None, Some(error)),
        };
        Self {
            error,
            current,
            trial,
        }
    }

    fn forget_trial(&mut self, path: Option<&Path>) {
        if let Some(path) = path
            && let Err(error) = std::fs::remove_file(path)
            && error.kind() != std::io::ErrorKind::NotFound
        {
            self.error = Some("Could not clear the default browser reminder.".into());
            return;
        }
        self.trial = None;
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Change {
    Permanent,
    Trial,
    Restore,
}

#[derive(Default)]
struct Session {
    path: Option<PathBuf>,
    work: Latest<Answer>,
    setting: Option<Change>,
    dismissed: bool,
    answer: Option<Answer>,
}

thread_local! {
    static SESSION: RefCell<Session> = RefCell::new(Session {
        work: Latest::new(std::sync::Arc::new(crate::engine::wake_all_windows)),
        ..Default::default()
    });
}

impl Session {
    fn accept(&mut self, mut answer: Answer) -> Option<Change> {
        let change = self.setting.take();
        if change.is_none() {
            answer.error = self.answer.take().and_then(|a| a.error);
        } else if answer.error.is_none() {
            if change == Some(Change::Restore) {
                self.dismissed = true;
            } else if answer.current != Some(true) {
                answer.error = Some("Could not confirm Elaris as your default browser.".into());
            }
        }
        let clear = answer.trial.is_some()
            && (answer.current == Some(false)
                || (change == Some(Change::Permanent) && answer.current == Some(true)));
        if clear {
            answer.forget_trial(self.path.as_deref());
        }
        self.answer = Some(answer);
        change
    }

    fn banner(&self, now: SystemTime) -> Option<DefaultBrowserBanner> {
        if self.dismissed || self.setting.is_some() {
            return None;
        }
        let answer = self.answer.as_ref()?;
        if answer.current.is_none() && answer.error.is_none() {
            return None;
        }
        if let Some(trial) = &answer.trial
            && answer.current != Some(false)
        {
            return (now >= trial.expires).then_some(DefaultBrowserBanner::Review);
        }
        (answer.current != Some(true)).then_some(DefaultBrowserBanner::Offer)
    }
}

impl AppState {
    pub(super) fn start_default_browser(&mut self) {
        SESSION.with_borrow_mut(|session| {
            session.path = storage::Paths::resolve()
                .ok()
                .map(|paths| paths.application_dir.join("default-browser-trial.json"));
        });
        self.refresh_default_browser();
    }

    pub(crate) fn refresh_default_browser(&mut self) {
        self.query_default_browser(platform::is_default);
    }

    pub(crate) fn make_default_browser(&mut self) {
        self.change_default_browser(platform::make_default, platform::is_default);
    }

    pub(crate) fn try_default_browser(&mut self) {
        let path = SESSION.with_borrow(|session| session.path.clone());
        self.request_default_browser(
            Change::Trial,
            move || {
                let path = path.ok_or("Could not save your previous browser.")?;
                Trial::start(
                    &path,
                    platform::previous_browser()?,
                    SystemTime::now(),
                    platform::make_default,
                )
            },
            platform::is_default,
        );
    }

    pub(crate) fn restore_default_browser(&mut self) {
        self.restore_browser_with(platform::restore);
    }

    fn restore_browser_with(
        &mut self,
        restore: impl FnOnce(&str) -> Result<(), String> + Send + 'static,
    ) {
        let previous = SESSION
            .with_borrow(|session| Some(session.answer.as_ref()?.trial.as_ref()?.previous.clone()));
        if let Some(previous) = previous {
            self.request_default_browser(
                Change::Restore,
                move || restore(&previous),
                || Some(false),
            );
        }
    }

    pub(crate) fn keep_default_browser(&mut self) {
        SESSION.with_borrow_mut(|session| {
            if session.setting.is_none()
                && let Some(answer) = &mut session.answer
            {
                session.work.cancel();
                answer.error = None;
                answer.forget_trial(session.path.as_deref());
            }
        });
        self.poll_default_browser();
        crate::engine::wake_all_windows();
    }

    pub(crate) fn dismiss_default_browser(&mut self) {
        SESSION.with_borrow_mut(|session| session.dismissed = true);
        self.default_browser_banner = None;
        crate::engine::wake_all_windows();
    }

    pub(super) fn query_default_browser(
        &mut self,
        query: impl FnOnce() -> Option<bool> + Send + 'static,
    ) {
        SESSION.with_borrow(|session| {
            if session.setting.is_some() || session.work.is_pending() {
                return;
            }
            session.work.request(session.path.clone(), move |path| {
                Answer::read(Ok(query()), path.as_deref())
            });
        });
    }

    pub(super) fn change_default_browser(
        &mut self,
        set: impl FnOnce() -> Result<(), String> + Send + 'static,
        query: impl FnOnce() -> Option<bool> + Send + 'static,
    ) {
        self.request_default_browser(Change::Permanent, set, query);
    }

    fn request_default_browser(
        &mut self,
        change: Change,
        set: impl FnOnce() -> Result<(), String> + Send + 'static,
        query: impl FnOnce() -> Option<bool> + Send + 'static,
    ) {
        SESSION.with_borrow_mut(|session| {
            if session.setting.is_some() {
                return;
            }
            session.setting = Some(change);
            session.work.request(session.path.clone(), move |path| {
                Answer::read(set().map(|()| query()), path.as_deref())
            });
        });
        self.default_browser_banner = None;
        crate::engine::wake_all_windows();
    }

    pub(super) fn poll_default_browser(&mut self) -> bool {
        self.poll_default_browser_prompt(&mut Tx::default())
    }

    pub(super) fn poll_default_browser_prompt(&mut self, tx: &mut Tx) -> bool {
        SESSION.with_borrow_mut(|session| {
            let result = session.work.take();
            let updated = result.is_some();
            let change = result.and_then(|answer| session.accept(answer));
            let Some(answer) = &session.answer else {
                return false;
            };
            let now = SystemTime::now();
            if updated
                && let Some(trial) = &answer.trial
                && let Ok(remaining) = trial.expires.duration_since(now)
            {
                tx.wake_after(remaining);
            }
            if change == Some(Change::Trial) && answer.current == Some(true) {
                self.toasts
                    .show(tx, "Elaris is your default. We’ll ask again in a week.");
            }
            let banner = session.banner(now);
            if !updated
                && self.default_browser == answer.current
                && self.default_browser_error == answer.error
                && self.default_browser_banner == banner
            {
                return false;
            }
            self.default_browser = answer.current;
            self.default_browser_error.clone_from(&answer.error);
            self.default_browser_banner = banner;
            true
        })
    }

    pub(crate) fn is_known_default_browser(&self) -> bool {
        self.default_browser == Some(true)
            && SESSION
                .with_borrow(|session| session.setting.is_none() && !session.work.is_pending())
    }
}

#[cfg(test)]
mod tests {
    use super::DefaultBrowserBanner::{Offer, Review};
    use super::*;
    use elaris_ui::{Env, Runtime};

    fn launch(path: &Path, current: Option<bool>) -> AppState {
        let mut state = AppState::new(Some("elaris://newtab"));
        SESSION.with_borrow_mut(|session| {
            *session = Session {
                path: Some(path.to_owned()),
                ..Default::default()
            };
            session.accept(Answer::read(Ok(current), Some(path)));
        });
        state.poll_default_browser();
        state
    }

    #[test]
    fn dismiss_hides_the_banner_in_every_window_until_relaunch() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("trial");
        let mut ui = Runtime::new(
            launch(&path, Some(false)),
            crate::ui::view,
            (960.0, 640.0),
            Env::default(),
        );
        ui.set_system_reduced_motion(true);
        ui.frame(0.0);
        let ([x, y, w, h], _) = ui.presented("default-browser-dismiss").unwrap();
        ui.pointer_move(x + w / 2.0, y + h / 2.0);
        ui.pointer_down(x + w / 2.0, y + h / 2.0);
        ui.pointer_up(x + w / 2.0, y + h / 2.0);
        ui.frame(0.016);
        assert!(ui.find("default-browser-banner").is_none());
        let mut other = AppState::new(None);
        other.poll_default_browser();
        assert_eq!(other.default_browser_banner, None);
        assert_eq!(
            launch(&path, Some(false)).default_browser_banner,
            Some(Offer)
        );
        assert_eq!(launch(&path, Some(true)).default_browser_banner, None);
        assert_eq!(launch(&path, None).default_browser_banner, None);
    }

    #[test]
    fn private_tabs_never_show_the_offer() {
        let mut state = AppState::new_private_window();
        state.default_browser_banner = Some(Offer);
        let mut ui = Runtime::new(state, crate::ui::view, (960.0, 640.0), Env::default());
        ui.frame(0.0);
        assert!(ui.find("new-tab-page").is_some());
        assert!(ui.find("default-browser-banner").is_none());
        crate::app::unregister_window(ui.state.window_id);
    }

    #[test]
    fn trial_survives_relaunch_and_offers_a_choice_only_after_seven_days() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("trial");
        let start = SystemTime::UNIX_EPOCH + Duration::from_secs(1000);
        Trial::start(&path, "other.browser".into(), start, || Ok(())).unwrap();
        let mut state = launch(&path, Some(true));
        SESSION.with_borrow(|session| {
            assert_eq!(session.banner(start + Duration::from_secs(604_799)), None);
            assert_eq!(
                session.banner(start + Duration::from_secs(604_800)),
                Some(Review)
            );
        });
        assert_eq!(state.default_browser_banner, Some(Review));
        state.dismiss_default_browser();
        assert_eq!(state.default_browser_banner, None);
        let mut state = launch(&path, Some(true));
        assert_eq!(state.default_browser_banner, Some(Review));
        state.keep_default_browser();
        assert!(!path.exists());
        assert_eq!(launch(&path, Some(true)).default_browser_banner, None);
    }

    #[test]
    fn a_failed_request_does_not_start_a_trial_or_change_without_a_saved_browser() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("trial");
        let start = SystemTime::now();
        let result = Trial::start(&path, "other.browser".into(), start, || {
            Err("refused".into())
        });
        assert!(result.is_err());
        assert!(!path.exists());
        let result = Trial::start(
            &path.join("missing"),
            "other.browser".into(),
            start,
            || unreachable!(),
        );
        assert!(result.is_err());
    }

    #[test]
    fn a_manual_default_change_ends_the_trial_without_restoring_anything() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("trial");
        Trial::start(&path, "other.browser".into(), SystemTime::now(), || Ok(())).unwrap();
        assert_eq!(launch(&path, Some(true)).default_browser_banner, None);
        assert_eq!(launch(&path, None).default_browser_banner, None);
        assert!(path.exists());
        assert_eq!(
            launch(&path, Some(false)).default_browser_banner,
            Some(Offer)
        );
        assert!(!path.exists());
    }

    #[test]
    fn switching_back_retries_a_refusal_then_restores_the_saved_browser() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("trial");
        Trial::start(
            &path,
            "other.browser".into(),
            SystemTime::UNIX_EPOCH,
            || Ok(()),
        )
        .unwrap();
        let mut state = launch(&path, Some(true));
        let finish = |state: &mut AppState| {
            let deadline = std::time::Instant::now() + Duration::from_secs(10);
            while !state.poll_default_browser() {
                assert!(std::time::Instant::now() < deadline);
                std::thread::sleep(Duration::from_millis(1));
            }
        };
        state.restore_browser_with(|_| Err("refused".into()));
        finish(&mut state);
        assert_eq!(state.default_browser_error.as_deref(), Some("refused"));
        assert_eq!(state.default_browser_banner, Some(Review));
        assert!(path.exists());
        state.restore_browser_with(|id| {
            assert_eq!(id, "other.browser");
            Ok(())
        });
        finish(&mut state);
        assert_eq!(state.default_browser, Some(false));
        assert_eq!(state.default_browser_banner, None);
        assert!(!path.exists());
    }
}
