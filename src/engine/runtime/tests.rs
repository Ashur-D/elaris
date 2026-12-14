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
    use elaris_core::profiles::ProfileRegistry;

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
        base: &std::path::Path,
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

        // Unusable directories fail the same way, and the default session stays unused.
        let blocked = base.join("blocked");
        std::fs::write(&blocked, b"a file where a directory should be").unwrap();
        let roots = elaris_core::profiles::NativeRoots {
            data: blocked.join("data").join("Identity-1"),
            cache: blocked.join("cache").join("Identity-1"),
        };
        let tab = TabId::next();
        open_tab(&engine.owned_by(owner).rooted_in(Some(roots)), tab);
        assert!(matches!(
            deliver(runtime, fake).as_slice(),
            [Update::Tab(id, TabUpdate::Error(_))] if *id == tab
        ));
        assert!(!runtime.views.contains_key(&tab));
        // A working profile still opens afterwards.
        let roots = lease.native_roots(owner.container).unwrap();
        let tab = TabId::next();
        open_tab(&engine.owned_by(owner).rooted_in(roots), tab);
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
        let leases = [
            registry.acquire(first).unwrap(),
            registry.acquire(second).unwrap(),
        ];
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
                .rooted_in(leases[index].native_roots(owner.container).unwrap())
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
            &base,
        );
        runtime.close();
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
