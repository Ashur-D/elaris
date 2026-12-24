// SPDX-License-Identifier: GPL-3.0-only

use super::*;

/// Each profile's permissions and force dark live in its own session, outlive its retirement,
/// and never leak from the engine's own session or from another profile.
pub(super) fn session_settings(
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
    let view = |runtime: &Runtime, tab| runtime.views[&tab].view.session_permission(site, "camera");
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

    // A profile's autoplay and content blocking commands become its own session's, never the
    // engine's: each reaches the runtime as a session command for that profile's context.
    let before = ready(runtime, tabs[1]);
    q.send(Command::SetAutoplay(Default::default(), Vec::new()));
    q.send(Command::Shields(
        q.owner.key(),
        crate::shields::Policy {
            enabled: true,
            ..Default::default()
        },
    ));
    let queued: Vec<_> = fake.commands.try_iter().collect();
    assert_eq!(queued.len(), 2);
    assert!(queued.iter().all(|command| matches!(
        command,
        Command::InSession(scope, _) if scope.key == ContextKey::Persistent(unchosen, ContainerId::DEFAULT)
    )));
    drop(queued);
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
