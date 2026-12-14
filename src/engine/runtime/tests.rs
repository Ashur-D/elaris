// SPDX-License-Identifier: GPL-3.0-only

use std::path::Path;

use super::*;

#[test]
#[ignore = "requires a built Ladybird bridge and helper processes"]
fn resetting_a_view_cancels_only_its_cache_reloads() {
    let profile = tempfile::tempdir().unwrap();
    let (mut runtime, _) = Runtime::start(profile.path().to_owned(), None).unwrap();
    let reset = TabId::from_raw(1);
    let other = TabId::from_raw(2);
    for tab in [reset, other] {
        assert!(
            runtime
                .apply(Command::Open(
                    tab,
                    Surface::default(),
                    false,
                    60.0.into(),
                    0
                ))
                .is_none()
        );
    }
    runtime
        .cache_reloads
        .extend([(2, reset), (3, other), (4, reset)]);

    assert!(matches!(
        runtime.apply(Command::CloseForReset(reset, 1)),
        Some(Update::ViewReset(id, 1)) if id == reset
    ));
    assert_eq!(runtime.cache_reloads, HashMap::from([(3, other)]));
    runtime.close();
}

#[test]
#[ignore = "requires a built Ladybird bridge and helper processes"]
fn hidden_frames_keep_two_recent_views_and_restore_idle_tabs() {
    let profile =
        std::env::temp_dir().join(format!("elaris-frame-eviction-{}", std::process::id()));
    let (mut runtime, _) = Runtime::start(profile.clone(), None).unwrap();
    runtime.hidden_order = Some(Vec::new());
    let url = format!("file://{}/benchmarks/idle.html", env!("CARGO_MANIFEST_DIR"));
    let tabs: Vec<_> = (1..=5)
        .map(|id| (TabId::from_raw(id), Surface::default()))
        .collect();
    let size = (400, 300);
    let mut previews = HashMap::new();

    for (id, surface) in &tabs {
        surface.request_preview_invalidation();
        for command in [
            Command::Open(*id, surface.clone(), false, 60.0.into(), 0),
            Command::View(
                *id,
                ViewCommand::Resize {
                    width: size.0 as i32,
                    height: size.1 as i32,
                    scale: 1.0,
                },
            ),
            Command::View(*id, ViewCommand::Load(url.clone())),
        ] {
            assert!(runtime.apply(command).is_none());
        }
    }
    let until = Instant::now() + Duration::from_secs(10);
    while previews.len() < tabs.len() && Instant::now() < until {
        runtime
            .ladybird
            .wait(Some(Duration::from_millis(100)))
            .unwrap();
        for update in runtime.handle_events() {
            if let Update::Thumbnail(id, thumbnail) = update {
                previews.insert(id, thumbnail);
            }
        }
    }
    assert_eq!(previews.len(), tabs.len());
    for (id, _) in &tabs[..3] {
        assert!(
            runtime
                .apply(Command::View(*id, ViewCommand::Visible(false)))
                .is_none()
        );
    }
    runtime.trim_hidden_frames();

    let (evicted, surface) = &tabs[0];
    assert_eq!(surface.pixels.size(), (160, 120));
    assert!(previews[evicted].get(surface).is_some());
    for (_, surface) in &tabs[1..] {
        assert_eq!(surface.pixels.size(), size);
    }
    assert!(
        runtime
            .apply(Command::View(*evicted, ViewCommand::Visible(true)))
            .is_none()
    );
    assert_eq!(surface.pixels.size(), size);
    runtime.close();
    std::fs::remove_dir_all(profile).unwrap();
}

#[test]
#[ignore = "requires a built Ladybird bridge and helper processes"]
fn visible_views_sample_their_own_ladybird_frames() {
    let profile = std::env::temp_dir().join(format!("elaris-thumbnails-{}", std::process::id()));
    let (mut runtime, _) = Runtime::start(profile.clone(), None).unwrap();
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("bridge/tests/smoke.html");
    let url = format!("file://{}", path.display());
    let left = TabId::from_raw(1);
    let right = TabId::from_raw(2);
    let hidden = TabId::from_raw(3);
    let left_surface = Surface::default();
    let right_surface = Surface::default();
    for (id, width, surface) in [
        (left, 640, left_surface.clone()),
        (right, 320, right_surface.clone()),
        (hidden, 480, Surface::default()),
    ] {
        assert!(
            runtime
                .apply(Command::Open(id, surface.clone(), false, 60.0.into(), 0))
                .is_none()
        );
        if id == hidden {
            assert!(
                runtime
                    .apply(Command::View(id, ViewCommand::Visible(false)))
                    .is_none()
            );
        }
        assert!(
            runtime
                .apply(Command::View(
                    id,
                    ViewCommand::Resize {
                        width,
                        height: 480,
                        scale: 1.0,
                    }
                ))
                .is_none()
        );
        surface.request_preview_invalidation();
        assert!(
            runtime
                .apply(Command::View(id, ViewCommand::Load(url.clone())))
                .is_none()
        );
    }
    let until = Instant::now() + Duration::from_secs(10);
    let mut samples = HashMap::new();
    while samples.len() < 2 && Instant::now() < until {
        runtime
            .ladybird
            .wait(Some(Duration::from_millis(100)))
            .unwrap();
        for update in runtime.handle_events() {
            if let Update::Thumbnail(id, thumbnail) = update {
                samples.insert(id, thumbnail);
            }
        }
    }
    let dimensions = |id, surface| samples.get(&id)?.get(surface).map(|pixels| pixels.size());
    let left_size = dimensions(left, &left_surface);
    let right_size = dimensions(right, &right_surface);
    assert!(dimensions(left, &right_surface).is_none());
    assert!(dimensions(right, &left_surface).is_none());

    left_surface.request_preview_invalidation();
    assert!(dimensions(left, &left_surface).is_none());
    assert!(
        runtime
            .apply(Command::View(
                left,
                ViewCommand::Load(format!("{url}?next"))
            ))
            .is_none()
    );
    let until = Instant::now() + Duration::from_secs(10);
    let mut next = None;
    while next.is_none() && Instant::now() < until {
        runtime
            .ladybird
            .wait(Some(Duration::from_millis(100)))
            .unwrap();
        for update in runtime.handle_events() {
            if let Update::Thumbnail(id, thumbnail) = update
                && id == left
            {
                next = thumbnail.get(&left_surface).map(|pixels| pixels.size());
            }
        }
    }
    runtime.close();
    std::fs::remove_dir_all(profile).unwrap();
    assert!(!samples.contains_key(&hidden));
    assert_eq!(left_size, Some((320, 180)));
    assert_eq!(right_size, Some((320, 180)));
    assert_eq!(next, left_size);
}

/// Two profiles through the real host path: engine handles, ownership checks, the runtime and
/// native sessions in roots each profile owns.
#[cfg(elaris_session_probes)]
mod two_profiles {
    use super::*;
    use crate::engine::{Engine, Owner};
    use elaris_core::context::{ContainerId, ProfileId};
    use elaris_core::paths::Paths;
    use elaris_core::profiles::{ProfileRegistry, ProfileState};

    /// Ladybird's application is one per process, so tests that start a runtime take turns.
    fn one_engine_at_a_time() -> std::sync::MutexGuard<'static, ()> {
        static ENGINE: std::sync::Mutex<()> = std::sync::Mutex::new(());
        ENGINE
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    fn open_tab(engine: &Engine, tab: TabId) {
        engine.open(tab, Surface::default(), false, 60.0.into());
    }

    fn deliver(runtime: &mut Runtime, fake: &crate::engine::FakeEngine) -> Vec<Update> {
        fake.commands
            .try_iter()
            .filter_map(|command| runtime.apply(command))
            .collect()
    }

    /// A profile whose session cannot open gets an error and no view, and never the default session.
    fn a_profile_whose_session_cannot_open_gets_an_error_and_no_view(
        runtime: &mut Runtime,
        engine: &Engine,
        fake: &crate::engine::FakeEngine,
        registry: &ProfileRegistry,
    ) {
        let other = registry.create("Other").unwrap();
        let lease = registry.acquire(other).unwrap();
        let owner = Owner {
            profile: other,
            container: ContainerId::DEFAULT,
            private: false,
        };
        // No directories were given, so the engine has nowhere to open the session.
        let tab = TabId::next();
        open_tab(&engine.owned_by(owner), tab);
        let updates = deliver(runtime, fake);
        assert!(matches!(updates.as_slice(), [Update::Tab(id, TabUpdate::Error(_))] if *id == tab));
        assert!(!runtime.views.contains_key(&tab));

        // A lease of another profile never reaches the engine, so it cannot name this context.
        let foreign = Arc::new(registry.acquire(ProfileId::DEFAULT).unwrap());
        open_tab(
            &engine.owned_by(owner).leased_by(Some(foreign)),
            TabId::next(),
        );
        assert_eq!(fake.commands.try_iter().count(), 0);
        // A working profile still opens afterwards.
        let tab = TabId::next();
        open_tab(
            &engine.owned_by(owner).leased_by(Some(Arc::new(lease))),
            tab,
        );
        assert!(deliver(runtime, fake).is_empty());
        assert!(runtime.views.contains_key(&tab));
    }

    #[test]
    fn views_open_in_their_own_profiles_session_and_never_the_default() {
        // Ladybird binds to the first thread that starts it, so one test runs every scenario.
        let _turn = one_engine_at_a_time();
        let home = tempfile::tempdir().unwrap();
        let base = home.path().canonicalize().unwrap();
        let registry = ProfileRegistry::open(Paths::for_profile_root(&base.join("app"))).unwrap();
        let [first, second] = ["First", "Second"].map(|name| registry.create(name).unwrap());
        let leases = [first, second].map(|id| Arc::new(registry.acquire(id).unwrap()));
        let owner = |profile| Owner {
            profile,
            container: ContainerId::DEFAULT,
            private: false,
        };

        let engine_profile = base.join("engine");
        std::fs::create_dir_all(&engine_profile).unwrap();
        let (mut runtime, _) = Runtime::start(engine_profile, None).unwrap();
        let (engine, fake) = Engine::fake();
        let [one, two] = [0, 1].map(|index| {
            let owner = owner([first, second][index]);
            engine
                .owned_by(owner)
                .leased_by(Some(Arc::clone(&leases[index])))
        });
        let (a, b, ordinary) = (TabId::next(), TabId::next(), TabId::next());

        // Interleaved: both profiles open views and the default profile opens its own.
        open_tab(&one, a);
        open_tab(&two, b);
        engine
            .owned_by(Owner::DEFAULT)
            .open(ordinary, Surface::default(), false, 60.0.into());
        assert!(deliver(&mut runtime, &fake).is_empty());

        let key = |tab| runtime.views[&tab].view.context();
        assert_ne!(key(a), key(b));
        assert_ne!(key(a), key(ordinary));
        assert_ne!(key(b), key(ordinary));
        for (tab, value) in [(a, 1), (b, 2)] {
            assert!(runtime.views[&tab].view.session_stores(value, true));
        }
        assert!(runtime.views[&a].view.session_stores(1, false));
        assert!(!runtime.views[&a].view.session_stores(2, false));
        assert!(runtime.views[&b].view.session_stores(2, false));
        assert!(!runtime.views[&b].view.session_stores(1, false));
        // The default session holds neither value.
        assert!(!runtime.views[&ordinary].view.session_stores(1, false));
        assert!(!runtime.views[&ordinary].view.session_stores(2, false));

        // A profile cannot command the other's view, and the refusal never reaches the runtime.
        two.send(Command::View(a, ViewCommand::Reload));
        assert_eq!(fake.commands.try_iter().count(), 0);

        // Closing one profile's view leaves the other's session working.
        one.send(Command::Close(a));
        assert!(deliver(&mut runtime, &fake).is_empty());
        assert!(runtime.views[&b].view.session_stores(2, false));
        a_profile_whose_session_cannot_open_gets_an_error_and_no_view(
            &mut runtime,
            &engine,
            &fake,
            &registry,
        );
        session_lifecycle(&mut runtime, &engine, &fake, &registry);
        session_downloads(&mut runtime, &engine, &fake, &registry, &base);
        session_settings(&mut runtime, &engine, &fake, &registry);
        runtime.close();
    }

    /// Whether `key`'s native session is open in the runtime, and so holds its profile's lease.
    fn is_open(runtime: &Runtime, key: ContextKey) -> bool {
        runtime.sessions.contains_key(&key)
    }

    /// Opens, retires and reopens independent profiles in one runtime, and checks that deletion
    /// stays fenced for exactly as long as native resources exist.
    fn session_lifecycle(
        runtime: &mut Runtime,
        engine: &Engine,
        fake: &crate::engine::FakeEngine,
        registry: &ProfileRegistry,
    ) {
        let [a, b] = ["Lifecycle A", "Lifecycle B"].map(|name| registry.create(name).unwrap());
        let owner = |profile| Owner {
            profile,
            container: ContainerId::DEFAULT,
            private: false,
        };
        let handle = |profile| {
            let lease = Arc::new(registry.acquire(profile).unwrap());
            engine.owned_by(owner(profile)).leased_by(Some(lease))
        };
        let key = |profile| ContextKey::Persistent(profile, ContainerId::DEFAULT);
        let (mut handle_a, handle_b) = (Some(handle(a)), handle(b));
        let (tab_a, tab_b) = (TabId::next(), TabId::next());

        // 1. Two independent profiles open lazily and both operate.
        assert!(!is_open(runtime, key(a)) && !is_open(runtime, key(b)));
        open_tab(handle_a.as_ref().unwrap(), tab_a);
        open_tab(&handle_b, tab_b);
        assert!(deliver(runtime, fake).is_empty());
        assert!(is_open(runtime, key(a)) && is_open(runtime, key(b)));
        assert!(runtime.views[&tab_a].view.session_stores(1, true));
        assert!(runtime.views[&tab_b].view.session_stores(2, true));

        // 10. A session in use is not retired.
        runtime.handle_events();
        assert!(is_open(runtime, key(a)) && is_open(runtime, key(b)));

        // 2. Closing profile A retires its session and releases its lease.
        handle_a.as_ref().unwrap().send(Command::Close(tab_a));
        assert!(deliver(runtime, fake).is_empty());
        runtime.handle_events();
        assert!(!is_open(runtime, key(a)));
        // 8. Nothing can create a view in the retired session, by engine call or by command.
        assert!(runtime.ladybird.create_view_in(900, 60.0, key(a)).is_err());
        handle_a
            .as_ref()
            .unwrap()
            .send(Command::View(tab_a, ViewCommand::Reload));
        assert!(deliver(runtime, fake).is_empty());
        assert!(!runtime.views.contains_key(&tab_a));

        // 3. Profile B carried on throughout.
        assert!(is_open(runtime, key(b)));
        assert!(runtime.views[&tab_b].view.session_stores(2, false));

        // 4. Reopening A on first use brings back what it stored, and none of B's.
        let again = TabId::next();
        open_tab(handle_a.as_ref().unwrap(), again);
        assert!(deliver(runtime, fake).is_empty());
        assert!(is_open(runtime, key(a)));
        assert!(runtime.views[&again].view.session_stores(1, false));
        assert!(!runtime.views[&again].view.session_stores(2, false));

        // 5. Deleting A while its session is open fails and fences the profile.
        let stale = handle_a.take().unwrap();
        assert_eq!(
            registry.delete(a).unwrap_err().kind(),
            std::io::ErrorKind::WouldBlock
        );
        assert_eq!(registry.get(a).unwrap().state, ProfileState::Deleting);
        assert!(registry.acquire(a).is_err());
        // The fence refuses a new view in the open session too, not just a new session.
        let late = TabId::next();
        open_tab(&stale, late);
        assert!(matches!(
            deliver(runtime, fake).as_slice(),
            [Update::Tab(id, TabUpdate::Error(_))] if *id == late
        ));
        assert!(!runtime.views.contains_key(&late));

        // 6. Deletion completes only once native retirement has.
        stale.send(Command::Close(again));
        drop(stale);
        assert!(deliver(runtime, fake).is_empty());
        assert_eq!(
            registry.delete(a).unwrap_err().kind(),
            std::io::ErrorKind::WouldBlock,
            "the runtime still holds the session until its next pass"
        );
        runtime.handle_events();
        assert!(!is_open(runtime, key(a)));
        registry.delete(a).unwrap();
        assert!(registry.get(a).is_err());
        // Retiring A never touched B.
        assert!(runtime.views[&tab_b].view.session_stores(2, false));

        // 7. A retirement that fails keeps the session, its lease and the fence.
        let held = runtime.ladybird.hold_context(key(b)).unwrap();
        handle_b.send(Command::Close(tab_b));
        assert!(deliver(runtime, fake).is_empty());
        runtime.handle_events();
        assert!(is_open(runtime, key(b)), "close failed, so it stays open");
        drop(handle_b);
        assert_eq!(
            registry.delete(b).unwrap_err().kind(),
            std::io::ErrorKind::WouldBlock
        );
        assert!(registry.acquire(b).is_err());
        // Once whatever held it lets go, the next pass retires it and deletion finishes.
        drop(held);
        runtime.handle_events();
        assert!(!is_open(runtime, key(b)));
        registry.delete(b).unwrap();
        assert!(registry.get(b).is_err());
        // Nothing of either profile is left in the runtime.
        assert!(
            !runtime
                .sessions
                .keys()
                .any(|key| [a, b].contains(&key.profile()))
        );
    }

    /// Two profiles download a file of the same name at the same time, each in its own session and
    /// directory. Neither can act on the other's transfer, and a session lives exactly as long as
    /// its transfer.
    fn session_downloads(
        runtime: &mut Runtime,
        engine: &Engine,
        fake: &crate::engine::FakeEngine,
        registry: &ProfileRegistry,
        base: &std::path::Path,
    ) {
        use crate::engine::{SessionCommand, Update};
        use elaris_core::downloads::{DownloadId, Request, Status};
        use std::io::{ErrorKind, Read, Write};

        let profiles = ["Download X", "Download Y"].map(|name| registry.create(name).unwrap());
        let handles = profiles.map(|profile| {
            let lease = Arc::new(registry.acquire(profile).unwrap());
            engine
                .owned_by(Owner {
                    profile,
                    container: ContainerId::DEFAULT,
                    private: false,
                })
                .leased_by(Some(lease))
        });
        let keys = profiles.map(|profile| ContextKey::Persistent(profile, ContainerId::DEFAULT));
        let directories = ["x", "y"].map(|name| base.join(format!("downloads-{name}")));
        for (handle, directory) in handles.iter().zip(&directories) {
            let scope = handle.session_scope().unwrap();
            handle.send(Command::InSession(
                scope,
                SessionCommand::Directory(Some(directory.clone())),
            ));
        }
        assert!(deliver(runtime, fake).is_empty());
        // A directory is only a setting: it opens no session.
        assert!(keys.iter().all(|key| !is_open(runtime, *key)));

        // Each profile's own server, so a transfer that crossed sessions would be seen.
        let bodies = [b"xxxxxxxxxx", b"yyyyyyyyyy"];
        let servers = [0, 1].map(|_| {
            let listener = std::net::TcpListener::bind(("127.0.0.1", 0)).unwrap();
            listener.set_nonblocking(true).unwrap();
            listener
        });
        let ids = [0, 1].map(|_| DownloadId::next().unwrap());
        for index in 0..2 {
            let url = format!("http://{}/same", servers[index].local_addr().unwrap());
            handles[index].send(Command::InSession(
                handles[index].session_scope().unwrap(),
                SessionCommand::Start(ids[index], Request::new(url).suggested_filename("same.bin")),
            ));
        }
        // The first use of each profile's session is its download.
        assert!(deliver(runtime, fake).is_empty());
        assert!(keys.iter().all(|key| is_open(runtime, *key)));

        let deadline = std::time::Instant::now() + Duration::from_secs(20);
        let mut updates: Vec<Update> = Vec::new();
        let pump = |runtime: &mut Runtime, updates: &mut Vec<Update>| {
            assert!(
                std::time::Instant::now() < deadline,
                "timed out waiting for a download"
            );
            runtime
                .ladybird
                .wait(Some(Duration::from_millis(4)))
                .unwrap();
            updates.extend(runtime.handle_events());
        };
        let mut streams = Vec::new();
        for (index, server) in servers.iter().enumerate() {
            let mut stream = loop {
                match server.accept() {
                    Ok((stream, _)) => break stream,
                    Err(error) if error.kind() == ErrorKind::WouldBlock => {
                        pump(runtime, &mut updates)
                    }
                    Err(error) => panic!("{error}"),
                }
            };
            stream.set_nonblocking(true).unwrap();
            let mut request = Vec::new();
            while !request.ends_with(b"\r\n\r\n") {
                let mut bytes = [0; 2048];
                match stream.read(&mut bytes) {
                    Ok(0) => panic!("unexpected EOF"),
                    Ok(n) => request.extend_from_slice(&bytes[..n]),
                    Err(error) if error.kind() == ErrorKind::WouldBlock => {
                        pump(runtime, &mut updates)
                    }
                    Err(error) => panic!("{error}"),
                }
            }
            stream.set_nonblocking(false).unwrap();
            stream
                .write_all(
                    b"HTTP/1.1 200 OK\r\nContent-Type: application/octet-stream\r\nContent-Length: 10\r\nConnection: close\r\n\r\n",
                )
                .unwrap();
            stream.write_all(&bodies[index][..5]).unwrap();
            streams.push(stream);
        }
        let running = |updates: &[Update], id| {
            updates.iter().any(|update| {
                matches!(update, Update::Download(got, download)
                    if *got == id && download.status == Status::Downloading)
            })
        };
        while !(running(&updates, ids[0]) && running(&updates, ids[1])) {
            pump(runtime, &mut updates);
        }

        // Transfers in flight keep their sessions open, and each keeps its own profile's lease.
        runtime.handle_events();
        assert!(keys.iter().all(|key| is_open(runtime, *key)));
        for profile in profiles {
            assert_eq!(
                registry.delete(profile).unwrap_err().kind(),
                std::io::ErrorKind::WouldBlock
            );
        }

        // Y cannot pause X's transfer, and cancelling it by X's identifier does nothing.
        updates.clear();
        handles[1].send(Command::InSession(
            handles[1].session_scope().unwrap(),
            SessionCommand::Action(ids[0], crate::engine::DownloadAction::Pause),
        ));
        handles[1].send(Command::InSession(
            handles[1].session_scope().unwrap(),
            SessionCommand::Action(ids[0], crate::engine::DownloadAction::Cancel),
        ));
        updates.extend(deliver(runtime, fake));
        assert!(matches!(
            updates.as_slice(),
            [Update::DownloadActionFailed(id, _)] if *id == ids[0]
        ));
        // And a profile cannot send another's session scope at all.
        handles[1].send(Command::InSession(
            handles[0].session_scope().unwrap(),
            SessionCommand::Action(ids[0], crate::engine::DownloadAction::Cancel),
        ));
        assert_eq!(fake.commands.try_iter().count(), 0);

        // Both finish, and each file lands in its own profile's directory.
        for (index, stream) in streams.iter_mut().enumerate() {
            stream.write_all(&bodies[index][5..]).unwrap();
        }
        let done = |updates: &[Update], id| {
            updates.iter().any(|update| {
                matches!(update, Update::Download(got, download)
                    if *got == id && download.status == Status::Completed)
            })
        };
        while !(done(&updates, ids[0]) && done(&updates, ids[1])) {
            pump(runtime, &mut updates);
        }
        for index in 0..2 {
            assert_eq!(
                std::fs::read(directories[index].join("same.bin")).unwrap(),
                bodies[index]
            );
        }

        // With nothing left running, the sessions retire and their profiles can be deleted.
        runtime.handle_events();
        assert!(keys.iter().all(|key| !is_open(runtime, *key)));
        drop(handles);
        for profile in profiles {
            registry.delete(profile).unwrap();
        }
    }

    /// Each profile's permissions and force dark live in its own session, outlive its retirement,
    /// and never leak from the engine's own session or from another profile.
    fn session_settings(
        runtime: &mut Runtime,
        engine: &Engine,
        fake: &crate::engine::FakeEngine,
        registry: &ProfileRegistry,
    ) {
        use elaris_core::permissions::{PermissionKind, PermissionState};

        let [chosen, unchosen] =
            ["Settings P", "Settings Q"].map(|name| registry.create(name).unwrap());
        let handle = |profile| {
            engine
                .owned_by(Owner {
                    profile,
                    container: ContainerId::DEFAULT,
                    private: false,
                })
                .leased_by(Some(Arc::new(registry.acquire(profile).unwrap())))
        };
        let [p, q] = [handle(chosen), handle(unchosen)];
        let key = ContextKey::Persistent(chosen, ContainerId::DEFAULT);
        let site = "https://example.com";

        // The engine's own session is dark; a profile's settings are about its own session.
        let ordinary = engine.owned_by(Owner::DEFAULT);
        ordinary.send(Command::ColorScheme(true));
        ordinary.send(Command::SetForceDark(true, Vec::new()));
        ordinary.send(Command::SetPermissionDefault(
            PermissionKind::Microphone,
            true,
        ));
        p.send(Command::SetForceDark(
            true,
            vec![("kept.example".into(), false)],
        ));
        p.send(Command::SetPermissionDefault(PermissionKind::Camera, true));
        p.send(Command::SetPermission(
            site.into(),
            PermissionKind::Camera,
            PermissionState::Allow,
        ));
        assert!(deliver(runtime, fake).is_empty());
        // Choosing a setting opens nothing.
        assert!(!is_open(runtime, key));

        let tabs = [TabId::next(), TabId::next()];
        open_tab(&p, tabs[0]);
        open_tab(&q, tabs[1]);
        assert!(deliver(runtime, fake).is_empty());
        let view =
            |runtime: &Runtime, tab| runtime.views[&tab].view.session_permission(site, "camera");
        let ready = |runtime: &Runtime, tab| {
            let view = &runtime.views[&tab].view;
            (
                view.session_permission(site, "camera").unwrap(),
                view.session_permission(site, "microphone").unwrap(),
                view.session_force_dark().unwrap(),
            )
        };
        // The profile's own choices, as soon as its session opened: camera blocked by default
        // with this site allowed, microphone (blocked only for the engine) left to prompt, and
        // force dark on with its one host override.
        assert_eq!(
            ready(runtime, tabs[0]),
            ((true, Some(true)), (false, None), (true, 1))
        );
        // A profile that chose nothing fails closed, and never takes the engine's force dark.
        assert_eq!(
            ready(runtime, tabs[1]),
            ((true, None), (true, None), (false, 0))
        );

        // A change while the session is open reaches it, and only it.
        p.send(Command::SetPermissionDefault(PermissionKind::Camera, false));
        p.send(Command::SetPermission(
            site.into(),
            PermissionKind::Camera,
            PermissionState::Block,
        ));
        assert!(deliver(runtime, fake).is_empty());
        assert_eq!(view(runtime, tabs[0]).unwrap(), (false, Some(false)));
        assert_eq!(view(runtime, tabs[1]).unwrap(), (true, None));
        // Force dark only applies while pages see a dark scheme.
        ordinary.send(Command::ColorScheme(false));
        assert!(deliver(runtime, fake).is_empty());
        assert!(!runtime.views[&tabs[0]].view.session_force_dark().unwrap().0);
        ordinary.send(Command::ColorScheme(true));
        assert!(deliver(runtime, fake).is_empty());
        assert!(runtime.views[&tabs[0]].view.session_force_dark().unwrap().0);

        // Retire the profile's session, and reopening brings every choice back.
        p.send(Command::Close(tabs[0]));
        assert!(deliver(runtime, fake).is_empty());
        runtime.handle_events();
        assert!(!is_open(runtime, key));
        let again = TabId::next();
        open_tab(&p, again);
        assert!(deliver(runtime, fake).is_empty());
        assert_eq!(
            ready(runtime, again),
            ((false, Some(false)), (false, None), (true, 1))
        );

        // A profile cannot reach the engine's session through its own settings commands.
        let before = ready(runtime, tabs[1]);
        q.send(Command::SetAutoplay(Default::default(), Vec::new()));
        q.send(Command::SetContentBlocking(true, Vec::new()));
        assert_eq!(fake.commands.try_iter().count(), 0);
        assert_eq!(ready(runtime, tabs[1]), before);

        for (handle, tab) in [(&p, again), (&q, tabs[1])] {
            handle.send(Command::Close(tab));
        }
        assert!(deliver(runtime, fake).is_empty());
        runtime.handle_events();
        drop((p, q));
        for profile in [chosen, unchosen] {
            registry.delete(profile).unwrap();
        }
        // The engine's own session kept its settings throughout.
        ordinary.send(Command::SetForceDark(false, Vec::new()));
        assert!(deliver(runtime, fake).is_empty());
    }

    #[test]
    fn a_tab_of_a_profile_the_engine_does_not_serve_cannot_open_without_naming_its_context() {
        let (engine, fake) = Engine::fake();
        let owner = Owner {
            profile: {
                let home = tempfile::tempdir().unwrap();
                let registry = ProfileRegistry::open(Paths::for_profile_root(home.path())).unwrap();
                registry.create("Other").unwrap()
            },
            container: ContainerId::DEFAULT,
            private: false,
        };
        let handle = engine.owned_by(owner);
        // Sent by hand, bypassing the binding the handle sends: refused at the host.
        handle.send(Command::Open(
            TabId::next(),
            Surface::default(),
            false,
            60.0.into(),
            0,
        ));
        assert_eq!(fake.commands.try_iter().count(), 0);
        assert_ne!(owner.profile, ProfileId::DEFAULT);
    }
}
