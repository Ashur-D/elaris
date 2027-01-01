// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use elaris_core::context::ProfileId;
use elaris_core::downloads::{DownloadId, Notice, Status};
use elaris_ui::{Env, Runtime};

#[test]
fn visits_and_titles_go_to_the_history_of_the_page_profile() {
    let root = tempfile::tempdir().unwrap();
    let profiles =
        crate::profiles::Profiles::open(crate::storage::Paths::for_profile_root(root.path()))
            .unwrap();
    let work = profiles.registry().create("Work").unwrap();
    let home = profiles.services(ProfileId::DEFAULT).unwrap();
    let away = profiles.services(work).unwrap();
    let mut state = AppState::new_in(home.shared(), Some("https://home.example/"));
    state.storage = Some(std::sync::Arc::clone(home.storage()));
    state._profile = Some(std::sync::Arc::clone(&home));
    state.browser.add_profile(work, None);
    state.represented.insert(work, std::sync::Arc::clone(&away));
    let space = state
        .browser
        .create_space("Work", None, None, work)
        .unwrap();
    state.browser.focus_space(space);
    let tab = state.browser.open_tab("https://work.example/").unwrap();
    state.browser.focus_space(state.browser.spaces().first());

    let mut polled = crate::browser::Polled::default();
    let url = "https://work.example/".to_owned();
    // A popup can commit and close in one poll: its visit still goes to its own profile.
    state.browser.close_tab(tab);
    polled
        .committed
        .push((tab, work, url.clone(), "Work".into()));
    polled.titles.push((work, url.clone(), "Renamed".into()));
    record_history_updates(&state, &polled);
    for services in [&home, &away] {
        services.storage().flush_on_close().unwrap();
    }

    let titles = |services: &crate::profiles::ProfileServices| -> Vec<String> {
        let db = rusqlite::Connection::open(&services.paths().history_file).unwrap();
        // A profile that never recorded anything may not have made its table yet.
        let Ok(mut query) = db.prepare("SELECT title FROM history") else {
            return Vec::new();
        };
        query
            .query_map([], |row| row.get(0))
            .unwrap()
            .collect::<Result<_, _>>()
            .unwrap()
    };
    assert_eq!(titles(&away), ["Renamed"]);
    assert!(titles(&home).is_empty());
}

#[test]
fn a_started_download_is_named_or_counted() {
    assert_eq!(started_message(&[]), None);
    assert_eq!(
        started_message(&["report.pdf".to_owned()]).as_deref(),
        Some("Downloading report.pdf")
    );
    assert_eq!(
        started_message(&["a.zip".to_owned(), "b.zip".to_owned()]).as_deref(),
        Some("Downloading 2 files")
    );
}

#[test]
fn a_download_is_announced_even_with_the_sidebar_in_view() {
    let mut runtime = Runtime::new(
        AppState::new(Some("example.com")),
        crate::ui::view,
        (1280.0, 800.0),
        Env::new(false, 1.0),
    );
    runtime.frame(0.0);
    assert!(
        !runtime.state.sidebar.collapsed,
        "the downloads button is in view"
    );
    runtime.update(|state, tx| {
        let mut polled = crate::browser::Polled::default();
        let owner = state.browser.downloads_owner();
        polled.download_notices.insert(
            DownloadId::next().unwrap(),
            (owner, Notice::Started("report.pdf".into())),
        );
        let elsewhere = crate::profiles::other_profile_id();
        polled.download_notices.insert(
            DownloadId::next().unwrap(),
            (elsewhere, Notice::Started("payslip.pdf".into())),
        );
        announce_downloads(state, &mut polled, tx);
        assert!(state.toasts.shown.is_empty());
    });
    runtime.frame(1.0 / 60.0);
    let tree = runtime.accessibility_json();
    let mut spoken = Vec::new();
    collect(&tree, &mut spoken);
    assert!(
        spoken.iter().any(|name| name == "Downloading report.pdf"),
        "{spoken:?}"
    );
    assert!(
        !spoken.iter().any(|name| name.contains("payslip")),
        "{spoken:?}"
    );
}

fn completed(filename: &str) -> elaris_core::downloads::Update {
    elaris_core::downloads::Update {
        filename: filename.into(),
        source_url: "blob:ladybird/sample".into(),
        destination: Some(filename.into()),
        status: Status::Completed,
        bytes_downloaded: 0,
        total_bytes: None,
        error: None,
        private: false,
        can_resume: false,
        retrying: false,
        announced: true,
        native_id: 1,
    }
}

#[test]
fn a_background_profile_update_leaves_completion_for_a_window_showing_it() {
    use elaris_core::context::{ContainerId, ContextKey};

    let mut background = AppState::new(Some("home.example"));
    let mut visible = AppState::new(Some("work.example"));
    let (engine, fake) = crate::engine::Engine::fake();
    background.browser.connect(engine);
    let work = crate::profiles::other_profile_id();
    background.browser.add_profile(work, None);
    let list = std::sync::Arc::default();
    background
        .browser
        .share_profile_downloads(work, std::sync::Arc::clone(&list));
    visible.browser.share_downloads(work, list);
    let id = DownloadId::next().unwrap();
    fake.updates
        .send(crate::engine::Update::Download(
            id,
            completed("work.pdf"),
            ContextKey::Persistent(work, ContainerId::DEFAULT),
        ))
        .unwrap();
    let mut tx = Tx::default();
    let mut polled = background.browser.poll();
    assert!(polled.download_notices.contains_key(&id));
    announce_downloads(&mut background, &mut polled, &mut tx);
    assert!(background.toasts.shown.is_empty());
    visible.window_active = Some(false);
    announce_downloads(&mut visible, &mut polled, &mut tx);
    assert!(visible.toasts.shown.is_empty());
    visible.window_active = Some(true);
    announce_downloads(&mut visible, &mut polled, &mut tx);
    assert_eq!(visible.toasts.shown[0].toast.download, Some((work, id)));
    assert_eq!(visible.browser.take_download_completion(), None);
}

#[test]
fn an_instant_pdf_download_has_one_completion_in_every_layout() {
    use elaris_core::settings::TabLayout::{Horizontal, Vertical};

    for (layout, collapsed) in [(Vertical, false), (Vertical, true), (Horizontal, false)] {
        let mut state = AppState::new(Some("example.com"));
        state.settings.tab_layout = layout;
        state.sidebar.collapsed = collapsed;
        let (engine, fake) = crate::engine::Engine::fake();
        state.browser.connect(engine);
        let report = |id, status| {
            fake.updates
                .send(crate::engine::Update::Download(
                    id,
                    elaris_core::downloads::Update {
                        status,
                        announced: status == Status::Downloading,
                        native_id: id.get(),
                        ..completed("sample (1).pdf")
                    },
                    elaris_core::context::ContextKey::DEFAULT,
                ))
                .unwrap();
        };
        let saved = DownloadId::next().unwrap();
        report(saved, Status::Downloading);
        report(saved, Status::Completed);
        for status in [Status::Failed, Status::Cancelled] {
            let id = DownloadId::next().unwrap();
            report(id, Status::Downloading);
            report(id, status);
        }
        let mut runtime = Runtime::new(state, crate::ui::view, (1280., 800.), Env::default());
        runtime.update(|state, tx| {
            let mut polled = state.browser.poll();
            announce_downloads(state, &mut polled, tx);
        });
        runtime.frame(0.0);
        assert_eq!(runtime.state.toasts.shown.len(), 1);
        let toast = &runtime.state.toasts.shown[0].toast;
        assert_eq!(toast.message, "Download complete");
        assert_eq!(toast.detail.as_deref(), Some("sample (1).pdf"));
        assert!(toast.icon.is_some() && toast.action.is_none() && !toast.persistent);
        let mut spoken = Vec::new();
        collect(&runtime.accessibility_json(), &mut spoken);
        let expected = "Download complete: sample (1).pdf";
        assert_eq!(spoken.iter().filter(|name| *name == expected).count(), 1);
        assert!(!spoken.iter().any(|name| name.starts_with("Downloading")));
        report(saved, Status::Completed);
        assert!(runtime.state.browser.poll().download_notices.is_empty());
    }
}

#[test]
fn a_page_notice_gets_its_turn_before_a_simultaneous_completion() {
    let mut state = AppState::new(Some("example.com"));
    state.settings.tab_layout = elaris_core::settings::TabLayout::Vertical;
    state.sidebar.collapsed = true;
    let mut tx = Tx::default();
    let mut polled = crate::browser::Polled::default();
    let owner = state.browser.downloads_owner();
    let id = DownloadId::next().unwrap();
    let list = std::sync::Arc::default();
    state
        .browser
        .share_downloads(owner, std::sync::Arc::clone(&list));
    assert_eq!(
        list.lock().unwrap().apply(id, completed("file.pdf"), false),
        Some(Notice::Completed)
    );
    polled.validation_message = Some("Enter a name".into());
    polled.download_notices.insert(
        DownloadId::next().unwrap(),
        (owner, Notice::Started("other.pdf".into())),
    );
    apply_page_updates(&mut state, &mut polled, &mut tx);
    announce_downloads(&mut state, &mut polled, &mut tx);
    assert_eq!(state.toasts.shown.len(), 2);
    assert_eq!(state.toasts.shown[0].toast.message, "Downloading");
    assert_eq!(state.toasts.shown[1].toast.message, "Check this field");
    state.toasts.settle(f64::INFINITY);
    announce_downloads(&mut state, &mut polled, &mut tx);
    assert_eq!(state.toasts.shown[0].toast.download, Some((owner, id)));
}

#[test]
fn an_interrupted_completion_waits_behind_undo_without_displacing_it() {
    use crate::toast::{MAX_VISIBLE, Toast};

    let mut state = AppState::new(Some("example.com"));
    let mut tx = Tx::default();
    let mut polled = crate::browser::Polled::default();
    let owner = state.browser.downloads_owner();
    let id = DownloadId::next().unwrap();
    let list = std::sync::Arc::default();
    state
        .browser
        .share_downloads(owner, std::sync::Arc::clone(&list));
    assert_eq!(
        list.lock().unwrap().apply(id, completed("work.pdf"), false),
        Some(Notice::Completed)
    );
    for _ in 1..MAX_VISIBLE {
        let notice = Toast::new("Keep").action("Undo", |_, _| {}).persistent();
        state.toasts.show(&mut tx, notice);
    }
    for notice in [
        Toast::new("Closed tab").action("Undo", |_, _| {}),
        Toast::new("Copied"),
    ] {
        announce_downloads(&mut state, &mut polled, &mut tx);
        assert_eq!(
            state.toasts.shown.last().unwrap().toast.download,
            Some((owner, id))
        );
        state.toasts.show(&mut tx, notice);
        announce_downloads(&mut state, &mut polled, &mut tx);
        assert_eq!(state.toasts.shown.len(), MAX_VISIBLE);
        assert!(state.toasts.shown.last().unwrap().toast.download.is_none());
        state.toasts.settle(f64::INFINITY);
        assert_eq!(state.toasts.shown.len(), MAX_VISIBLE - 1);
    }
    announce_downloads(&mut state, &mut polled, &mut tx);
    assert_eq!(
        state.toasts.shown.last().unwrap().toast.download,
        Some((owner, id))
    );
    assert_eq!(state.browser.take_download_completion(), None);
}

#[test]
fn a_burst_of_completions_waits_for_space_and_each_gets_a_turn() {
    use crate::toast::{MAX_VISIBLE, Toast};

    let mut state = AppState::new(Some("example.com"));
    let mut tx = Tx::default();
    let mut polled = crate::browser::Polled::default();
    let owner = state.browser.downloads_owner();
    let list = std::sync::Arc::default();
    state
        .browser
        .share_downloads(owner, std::sync::Arc::clone(&list));
    for _ in 0..MAX_VISIBLE {
        state.toasts.show(&mut tx, Toast::new("Keep").persistent());
    }
    let ids: Vec<_> = (0..=MAX_VISIBLE)
        .map(|_| DownloadId::next().unwrap())
        .collect();
    for &id in &ids {
        assert_eq!(
            list.lock().unwrap().apply(id, completed("x.pdf"), false),
            Some(Notice::Completed)
        );
    }
    announce_downloads(&mut state, &mut polled, &mut tx);
    assert!(state.toasts.shown.iter().all(|s| s.toast.persistent));
    let first = state.toasts.shown[0].id;
    state.toasts.dismiss(first);
    for id in ids {
        announce_downloads(&mut state, &mut polled, &mut tx);
        announce_downloads(&mut state, &mut polled, &mut tx);
        assert_eq!(state.toasts.shown.len(), MAX_VISIBLE);
        assert_eq!(
            state.toasts.shown.last().unwrap().toast.download,
            Some((owner, id))
        );
        state.toasts.settle(f64::INFINITY);
    }
    assert_eq!(state.browser.take_download_completion(), None);
}

#[test]
fn completion_replaces_progress_only_for_the_same_transfer() {
    let mut state = AppState::new(Some("example.com"));
    state.settings.tab_layout = elaris_core::settings::TabLayout::Vertical;
    state.sidebar.collapsed = true;
    let owner = state.browser.downloads_owner();
    let first = DownloadId::next().unwrap();
    let second = DownloadId::next().unwrap();
    let mut polled = crate::browser::Polled::default();
    let mut tx = Tx::default();
    for id in [first, second] {
        polled
            .download_notices
            .insert(id, (owner, Notice::Started("file.zip".into())));
    }
    announce_downloads(&mut state, &mut polled, &mut tx);
    let list = std::sync::Arc::default();
    state
        .browser
        .share_downloads(owner, std::sync::Arc::clone(&list));
    assert_eq!(
        list.lock()
            .unwrap()
            .apply(first, completed("file.zip"), false),
        Some(Notice::Completed)
    );
    announce_downloads(&mut state, &mut polled, &mut tx);
    let shown = &state.toasts.shown;
    assert_eq!(shown.len(), 2);
    assert_eq!(shown[0].toast.download, Some((owner, second)));
    assert_eq!(shown[0].toast.message, "Downloading");
    assert_eq!(shown[1].toast.message, "Download complete");
}

#[test]
fn a_screenshot_opens_the_downloads_panel_only_for_the_profile_it_lists() {
    let mut runtime = Runtime::new(
        AppState::new(Some("example.com")),
        crate::ui::view,
        (1280.0, 800.0),
        Env::new(false, 1.0),
    );
    runtime.frame(0.0);
    let own = runtime.state.browser.downloads_owner();
    for (owner, opens) in [(crate::profiles::other_profile_id(), false), (own, true)] {
        runtime.update(|state, tx| {
            state.omnibox.close();
            let polled = crate::browser::Polled {
                screenshots: vec![(owner, true)],
                ..Default::default()
            };
            present_screenshots(state, &polled, tx);
        });
        assert_eq!(runtime.state.downloads_open, opens);
    }
}

fn collect(node: &serde_json::Value, out: &mut Vec<String>) {
    if node["role"] == "status"
        && let Some(name) = node["name"].as_str()
    {
        out.push(name.to_owned());
    }
    for child in node["children"].as_array().into_iter().flatten() {
        collect(child, out);
    }
}

#[cfg(target_os = "linux")]
#[test]
fn active_download_blocks_restart_and_preserves_package_update_toast() {
    let mut state = AppState::new(Some("example.com"));
    let mut tx = Tx::default();
    let owner = state.browser.downloads_owner();
    let list = std::sync::Arc::default();
    state
        .browser
        .share_downloads(owner, std::sync::Arc::clone(&list));
    let id = DownloadId::next().unwrap();
    let active = elaris_core::downloads::Update {
        status: Status::Downloading,
        ..completed("video.mp4")
    };
    list.lock().unwrap().apply(id, active, false);

    use crate::platform::linux::package_update::{Status as PackageStatus, with_test_status};
    with_test_status(PackageStatus::RestartRequired, || {
        assert!(state.sync_package_update_toast(false, &mut tx));
        assert!(!state.update_can_restart(&mut tx));
    });
    let messages: Vec<_> = state
        .toasts
        .shown
        .iter()
        .map(|shown| shown.toast.message.as_str())
        .collect();
    assert_eq!(
        messages,
        [
            "Elaris needs a restart",
            "Finish active downloads before restarting to update",
        ]
    );
    // Once the temporary warning fades, the persistent update reminder stays visible.
    assert!(state.toasts.settle(f64::INFINITY));
    assert_eq!(state.toasts.shown.len(), 1);
    assert_eq!(
        state.toasts.shown[0].toast.message,
        "Elaris needs a restart"
    );

    list.lock()
        .unwrap()
        .apply(id, completed("video.mp4"), false);
    assert!(state.update_can_restart(&mut tx));
}
