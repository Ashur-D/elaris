// SPDX-License-Identifier: GPL-3.0-only

use super::*;

/// Sessions of independent profiles are saved by real windows, the application is started
/// again over the same directories, and each profile restores its own tabs into its own native
/// session with its own website storage. Sessions of identities that cannot be restored are
/// refused whole and kept, a session from before profiles restores as the default profile's,
/// and a private window leaves nothing to restore.
pub(super) fn session_restoration(
    runtime: &mut Runtime,
    engine: &Engine,
    fake: &crate::engine::FakeEngine,
) {
    use crate::app::AppState;
    use crate::profiles::Profiles;
    use elaris_session::{Session, SessionIdentity, SessionTab};

    let home = tempfile::tempdir().unwrap();
    let base = home.path().canonicalize().unwrap();
    let default_paths = Paths::for_profile_root(&base.join("app"));
    let server = CacheServer::start();
    // Views other scenarios left open are not this one's.
    let before: std::collections::HashSet<TabId> = runtime.views.keys().copied().collect();
    let fresh = |runtime: &Runtime| -> Vec<TabId> {
        runtime
            .views
            .keys()
            .filter(|tab| !before.contains(tab))
            .copied()
            .collect()
    };
    let context = |profile| BrowsingContextId::Persistent(profile, ContainerId::DEFAULT);
    let urls =
        |name: &str| [format!("r{name}1"), format!("r{name}2")].map(|page| server.url(&page));

    // The application's first run: two profiles with a window each, and a third that is deleted
    // afterwards. Each stores a value of its own in its native session.
    let (x, y, gone, saved) = {
        let profiles = Profiles::open(default_paths.clone()).unwrap();
        let [x, y, gone] = ["Restore X", "Restore Y", "Restore Gone"]
            .map(|name| profiles.registry().create(name).unwrap());
        let mut saved = Vec::new();
        for (profile, name, value) in [(x, "x", 1), (y, "y", 2)] {
            let services = profiles.services(profile).unwrap();
            let mut window = AppState::for_profile(&services);
            for url in urls(name) {
                window.browser.open_tab(&url).unwrap();
            }
            let handle = window.engine_handle(engine);
            window.browser.connect(handle.clone());
            assert!(deliver(runtime, fake).is_empty());
            let tabs = window.page_tabs();
            assert_eq!(tabs.len(), 2);
            for (tab, _) in &tabs {
                assert_eq!(runtime.views[tab].view.context(), context(profile));
            }
            assert!(runtime.views[&tabs[0].0].view.session_stores(value, true));
            window.save_session_now().unwrap();
            saved.push((
                profile,
                std::fs::read(services.paths().session_file.clone()).unwrap(),
            ));
            for (tab, _) in tabs {
                handle.send(Command::Close(tab));
            }
            assert!(deliver(runtime, fake).is_empty());
            runtime.handle_events();
        }
        // A private window of the same profile saves nothing, whatever it shows.
        let services = profiles.services(x).unwrap();
        let before = std::fs::read(services.paths().session_file.clone()).unwrap();
        let mut private = AppState::new_in(services.shared(), None);
        private.make_private();
        private
            .browser
            .open_tab(&server.url("private-only"))
            .unwrap();
        let handle = private.engine_handle(engine);
        private.browser.connect(handle.clone());
        assert!(deliver(runtime, fake).is_empty());
        assert!(runtime.views.values().any(|view| view.view.is_private()));
        private.persist_session_if_changed();
        services.storage().flush_on_close().unwrap();
        assert_eq!(
            std::fs::read(services.paths().session_file.clone()).unwrap(),
            before
        );
        for (tab, _) in private.page_tabs() {
            handle.send(Command::Close(tab));
        }
        assert!(deliver(runtime, fake).is_empty());
        runtime.handle_events();
        drop(private);
        profiles.registry().delete(gone).unwrap();
        (x, y, gone, saved)
    };
    assert!(fresh(runtime).is_empty());

    // The application starts again. A session from before profiles is the default profile's.
    let legacy = format!(
        r#"{{"version":5,"tabs":[{{"url":"{}","title":""}}],"active_tab":0}}"#,
        server.url("legacy")
    );
    Paths::for_profile_root(&base.join("app"))
        .create_directories()
        .unwrap();
    std::fs::write(&default_paths.session_file, legacy).unwrap();
    let profiles = Profiles::open(default_paths.clone()).unwrap();
    let start = |profile, runtime: &mut Runtime| {
        let services = profiles.services(profile).unwrap();
        let mut window = AppState::for_profile(&services);
        window.browser.connect(window.engine_handle(engine));
        assert!(deliver(runtime, fake).is_empty());
        (services, window)
    };

    let (_services, window) = start(ProfileId::DEFAULT, runtime);
    let tabs = window.page_tabs();
    assert_eq!(
        tabs.len(),
        1,
        "the legacy session restores into the default profile"
    );
    assert_eq!(
        runtime.views[&tabs[0].0].view.context(),
        context(ProfileId::DEFAULT)
    );
    let handle = window.engine_handle(engine);
    handle.send(Command::Close(tabs[0].0));
    assert!(deliver(runtime, fake).is_empty());
    runtime.handle_events();
    drop(window);

    // Each profile restores its own tabs, in its own native context, with its own storage.
    for (profile, name, value, other) in [(x, "x", 1, 2), (y, "y", 2, 1)] {
        let (services, mut window) = start(profile, runtime);
        window.wake_tabs();
        assert!(deliver(runtime, fake).is_empty());
        let tabs = window.page_tabs();
        let expected = urls(name).to_vec();
        assert_eq!(
            tabs.iter().map(|(_, url)| url.clone()).collect::<Vec<_>>(),
            expected,
            "{name} restores exactly its own tabs"
        );
        for (tab, _) in &tabs {
            let view = &runtime.views[tab].view;
            assert_eq!(view.context(), context(profile));
            assert!(view.session_stores(value, false));
            assert!(
                !view.session_stores(other, false),
                "{name} sees the other's storage"
            );
        }
        assert!(
            fresh(runtime)
                .iter()
                .all(|tab| !runtime.views[tab].view.is_private())
        );
        let handle = window.engine_handle(engine);
        for (tab, _) in tabs {
            handle.send(Command::Close(tab));
        }
        assert!(deliver(runtime, fake).is_empty());
        runtime.handle_events();
        drop((window, services));
    }

    // Another profile's session, a deleted profile's, an unknown one and another container's
    // are refused whole by a window of X, which opens nothing, and the file is kept as written.
    let services = profiles.services(x).unwrap();
    let own = saved
        .iter()
        .find(|(profile, _)| *profile == x)
        .unwrap()
        .1
        .clone();
    let other = saved
        .iter()
        .find(|(profile, _)| *profile == y)
        .unwrap()
        .1
        .clone();
    let foreign = |identity: SessionIdentity| {
        let mut session = Session::new(
            vec![SessionTab {
                url: server.url("foreign"),
                title: String::new(),
                favicon: None,
                pinned_page: None,
                custom_title: None,
            }],
            0,
        );
        session.set_identity(identity);
        elaris_session::encode(&[session], true).unwrap()
    };
    let refused = [
        other,
        foreign(SessionIdentity {
            profile: gone.raw(),
            container: 1,
        }),
        foreign(SessionIdentity {
            profile: 9_999,
            container: 1,
        }),
        foreign(SessionIdentity {
            profile: x.raw(),
            container: 2,
        }),
    ];
    drop(services);
    for bytes in refused {
        let services = profiles.services(x).unwrap();
        std::fs::write(&services.paths().session_file, &bytes).unwrap();
        drop(services);
        // A fresh storage reads the planted file, as a restarted application would.
        let profiles = Profiles::open(default_paths.clone()).unwrap();
        let services = profiles.services(x).unwrap();
        let mut window = AppState::for_profile(&services);
        window.browser.connect(window.engine_handle(engine));
        assert!(deliver(runtime, fake).is_empty());
        assert!(
            window.page_tabs().is_empty(),
            "a refused session opens nothing"
        );
        assert!(fresh(runtime).is_empty());
        window
            .browser
            .open_tab(&server.url("after-refusal"))
            .unwrap();
        // Whatever the window saves from here on, the refused file stays as it was written.
        let _ = window.save_session_now();
        assert_eq!(
            std::fs::read(&services.paths().session_file).unwrap(),
            bytes
        );
        // Put away what the window opened, so the next one starts from nothing.
        window.browser.poll();
        let handle = window.engine_handle(engine);
        assert!(deliver(runtime, fake).is_empty());
        for (tab, _) in window.page_tabs() {
            handle.send(Command::Close(tab));
        }
        assert!(deliver(runtime, fake).is_empty());
        runtime.handle_events();
    }
    // Negative control: with its own file back, the same window restores.
    let profiles = Profiles::open(default_paths.clone()).unwrap();
    std::fs::write(&profiles.services(x).unwrap().paths().session_file, &own).unwrap();
    let profiles = Profiles::open(default_paths).unwrap();
    let services = profiles.services(x).unwrap();
    let window = AppState::for_profile(&services);
    assert_eq!(window.page_tabs().len(), 2);
    drop((window, services));

    for profile in [x, y] {
        profiles.registry().delete(profile).ok();
    }
}
