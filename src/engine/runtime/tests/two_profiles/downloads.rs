// SPDX-License-Identifier: GPL-3.0-only

use super::*;

/// Two profiles download a file of the same name at the same time, each in its own session and
/// directory. Neither can act on the other's transfer, and a session lives exactly as long as
/// its transfer.
pub(super) fn session_downloads(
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
                Err(error) if error.kind() == ErrorKind::WouldBlock => pump(runtime, &mut updates),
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
                Err(error) if error.kind() == ErrorKind::WouldBlock => pump(runtime, &mut updates),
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
            matches!(update, Update::Download(got, download, _)
                if *got == id && download.status == Status::Downloading)
        })
    };
    while !(running(&updates, ids[0]) && running(&updates, ids[1])) {
        pump(runtime, &mut updates);
    }

    // Transfers in flight keep their sessions open, and each keeps its own profile's lease.
    runtime.handle_events();
    assert!(keys.iter().all(|key| is_open(runtime, *key)));
    let live: Vec<_> = (1..256)
        .filter_map(|raw| std::num::NonZeroU64::new(raw).map(elaris_core::context::NativeSessionId))
        .filter(|native| {
            runtime
                .ladybird
                .context_of(*native)
                .is_some_and(|key| keys.contains(&key))
        })
        .collect();
    assert_eq!(live.len(), 2);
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
        [Update::DownloadActionFailed(id, _, _)] if *id == ids[0]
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
            matches!(update, Update::Download(got, download, _)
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

    // Every update names the context of the session its transfer ran in, and only the windows
    // of that context receive it, whatever the native or browser identifier.
    for (index, id) in ids.iter().enumerate() {
        let own = updates.iter().filter(|update| {
            matches!(update, Update::Download(got, ..)
                | Update::DownloadActionFailed(got, ..) if got == id)
        });
        assert!(own.clone().count() > 0);
        assert!(
            own.map(Update::origin)
                .all(|origin| origin == Some(keys[index]) || origin == Some(keys[1]))
        );
    }
    let mut sent = 0;
    for update in updates.drain(..) {
        fake.updates.send(update).unwrap();
        sent += 1;
    }
    assert!(sent > 0);
    let delivered = [0, 1].map(|index| handles[index].updates_for(Vec::new, false));
    let [one, other] = &delivered;
    let about = |updates: &[Update], id: DownloadId| {
        updates.iter().any(|update| {
            matches!(update, Update::Download(got, ..) | Update::DownloadActionFailed(got, ..)
                if *got == id)
        })
    };
    assert!(about(one, ids[0]) && about(other, ids[1]));
    assert!(!about(one, ids[1]));
    // Of X's transfer, Y hears only of its own refused attempt, never its progress.
    assert!(
        !other
            .iter()
            .any(|update| matches!(update, Update::Download(got, ..) if *got == ids[0]))
    );
    // X never hears of Y's transfer, nor of the refused attempt on its own.
    assert!(
        !one.iter()
            .any(|update| matches!(update, Update::DownloadActionFailed(..)))
    );
    assert!(
        !one.iter()
            .any(|update| matches!(update, Update::Download(got, ..) if *got == ids[1]))
    );
    // Negative control: the attempt's failure reached only its sender.
    assert!(other.iter().any(
        |update| matches!(update, Update::DownloadActionFailed(got, _, key)
        if *got == ids[0] && *key == keys[1])
    ));
    // The default and private windows hear nothing of either profile's transfers.
    assert!(
        engine
            .owned_by(Owner::DEFAULT)
            .updates_for(Vec::new, false)
            .is_empty()
    );
    assert!(
        engine
            .owned_by(Owner::DEFAULT)
            .updates_for(Vec::new, true)
            .is_empty()
    );

    // With nothing left running, the sessions retire and their profiles can be deleted.
    runtime.handle_events();
    assert!(keys.iter().all(|key| !is_open(runtime, *key)));
    // A late callback of a retired session finds nothing: no record, no identifier, no update.
    let stale = || elaris_core::downloads::Update {
        filename: "late.bin".into(),
        source_url: "http://127.0.0.1/late".into(),
        destination: None,
        status: Status::Downloading,
        bytes_downloaded: 1,
        total_bytes: None,
        error: None,
        private: false,
        can_resume: false,
        retrying: false,
        announced: false,
        native_id: 1,
    };
    let known = runtime.downloads.len();
    for native in live {
        assert!(runtime.session_download_update(native, stale()).is_none());
    }
    assert_eq!(runtime.downloads.len(), known);
    // An action on the engine's own transfers needs the window kind that owns them: a private
    // download is out of reach of an ordinary window, and an ordinary one of a private window.
    for private in [false, true] {
        let id = DownloadId::next().unwrap();
        runtime.downloads.insert(
            id,
            elaris_core::downloads::Update { private, ..stale() }.into_download(id),
        );
        let cancel = || crate::engine::DownloadAction::Cancel;
        assert!(
            runtime
                .engine_download_action(id, cancel(), !private)
                .is_err()
        );
        assert!(
            runtime
                .engine_download_action(id, cancel(), private)
                .is_ok()
        );
    }
    drop(handles);
    for profile in profiles {
        registry.delete(profile).unwrap();
    }
}
