// SPDX-License-Identifier: GPL-3.0-only

use super::*;

/// Clearing the cache and reloading a tab acts on that tab's own session. Another profile's
/// cache, the default session's and the private session's keep what they hold, and their
/// views are neither reloaded nor interrupted.
pub(super) fn session_cache_reload(
    runtime: &mut Runtime,
    engine: &Engine,
    fake: &crate::engine::FakeEngine,
    registry: &ProfileRegistry,
) {
    let [x, y] = ["Cache X", "Cache Y"].map(|name| registry.create(name).unwrap());
    let second = ContainerId::from_raw(2).unwrap();
    let handle = |profile, container| {
        engine
            .owned_by(Owner {
                profile,
                container,
                private: false,
            })
            .leased_by(Some(Arc::new(registry.acquire(profile).unwrap())))
    };
    let (hx, hx2, hy) = (
        handle(x, ContainerId::DEFAULT),
        handle(x, second),
        handle(y, ContainerId::DEFAULT),
    );
    let ordinary = engine.owned_by(Owner::DEFAULT);
    let private = ordinary.in_mode(true);
    let server = CacheServer::start();
    let pages = ["x", "x2", "y", "default", "private"];
    let tabs = pages.map(|_| TabId::next());
    let [tx, tx2, ty, td, tp] = tabs;
    open_tab(&hx, tx);
    open_tab(&hx2, tx2);
    open_tab(&hy, ty);
    open_tab(&ordinary, td);
    private.open(tp, Surface::default(), true, 60.0.into());
    assert!(deliver(runtime, fake).is_empty());
    let load = |runtime: &mut Runtime, handle: &Engine, tab, page: &str| {
        handle.send(Command::View(tab, ViewCommand::Load(server.url(page))));
        let _ = runtime;
    };
    for ((handle, tab), page) in [
        (&hx, tx),
        (&hx2, tx2),
        (&hy, ty),
        (&ordinary, td),
        (&private, tp),
    ]
    .into_iter()
    .zip(pages)
    {
        handle.send(Command::View(
            tab,
            ViewCommand::Resize {
                width: 320,
                height: 240,
                scale: 1.0,
            },
        ));
        load(runtime, handle, tab, page);
    }
    assert!(deliver(runtime, fake).is_empty());
    pump_until(runtime, "every page to load once", || {
        pages.iter().all(|page| server.hits(page) == 1)
    });
    // Settle, so a late duplicate request would be seen.
    pump_until(runtime, "the caches to settle", {
        let until = Instant::now() + Duration::from_millis(500);
        move || Instant::now() >= until
    });
    let hits = || pages.map(|page| server.hits(page));
    assert_eq!(hits(), [1; 5]);
    let keys = [
        ContextKey::Persistent(x, ContainerId::DEFAULT),
        ContextKey::Persistent(x, second),
        ContextKey::Persistent(y, ContainerId::DEFAULT),
    ];
    assert!(keys.iter().all(|key| is_open(runtime, *key)));

    // Each session in turn, by a command only that session's own window can send.
    for (index, (handle, tab)) in [
        (&hx, tx),
        (&hx2, tx2),
        (&hy, ty),
        (&ordinary, td),
        (&private, tp),
    ]
    .into_iter()
    .enumerate()
    {
        let before = hits();
        handle.send(Command::ClearCacheAndReload(tab));
        assert!(deliver(runtime, fake).is_empty());
        pump_until(runtime, "the reload to reach the network", || {
            server.hits(pages[index]) == before[index] + 1
        });
        pump_until(runtime, "late requests", {
            let until = Instant::now() + Duration::from_millis(500);
            move || Instant::now() >= until
        });
        let mut expected = before;
        expected[index] += 1;
        assert_eq!(
            hits(),
            expected,
            "only {} went back to the network",
            pages[index]
        );
        // Every other session's cache still answers a fresh visit without the network.
        for (other, ((handle, tab), page)) in [(&hx, tx), (&hx2, tx2), (&hy, ty), (&ordinary, td)]
            .into_iter()
            .zip(pages)
            .enumerate()
            .filter(|(other, _)| *other != index)
        {
            let _ = other;
            load(runtime, handle, tab, page);
        }
        assert!(deliver(runtime, fake).is_empty());
        pump_until(runtime, "revisits", {
            let until = Instant::now() + Duration::from_millis(800);
            move || Instant::now() >= until
        });
        assert_eq!(
            hits(),
            expected,
            "clearing {} emptied another session's cache",
            pages[index]
        );
    }
    // Every view survived, in the context it opened in.
    for (tab, key) in tabs.iter().zip([
        BrowsingContextId::Persistent(x, ContainerId::DEFAULT),
        BrowsingContextId::Persistent(x, second),
        BrowsingContextId::Persistent(y, ContainerId::DEFAULT),
        BrowsingContextId::Persistent(ProfileId::DEFAULT, ContainerId::DEFAULT),
    ]) {
        assert_eq!(runtime.views[tab].view.context(), key);
    }
    assert!(runtime.views[&tp].view.is_private());

    for (handle, tab) in [
        (&hx, tx),
        (&hx2, tx2),
        (&hy, ty),
        (&ordinary, td),
        (&private, tp),
    ] {
        handle.send(Command::Close(tab));
    }
    assert!(deliver(runtime, fake).is_empty());
    runtime.handle_events();
    drop((hx, hx2, hy));
    for profile in [x, y] {
        registry.delete(profile).unwrap();
    }
}
