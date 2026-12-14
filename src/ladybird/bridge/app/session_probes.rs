// SPDX-License-Identifier: GPL-3.0-only

//! Only linked against a bridge built with ELARIS_BUILD_SMOKE_TESTS.
use super::*;
use elaris_core::context::NativeSessionId;
use std::time::Instant;

unsafe extern "C" {
    fn elaris_ladybird_test_open_session(bridge: *mut RawBridge, key: u64, id: *mut u64) -> i32;
    fn elaris_ladybird_test_session_view(
        bridge: *mut RawBridge,
        id: u64,
        tab: u64,
        out: *mut *mut RawView,
    ) -> i32;
    fn elaris_ladybird_test_session_child(
        view: *mut RawView,
        network: bool,
        terminate: bool,
    ) -> u64;
    fn elaris_ladybird_test_close_session(bridge: *mut RawBridge, id: u64) -> i32;
}

impl Ladybird {
    fn open_session(&mut self, key: u64) -> Result<NativeSessionId, String> {
        let session = self.contexts.open_persistent(key, |key| {
            let mut id = 0;
            // SAFETY: Owner thread, live bridge and writable ID.
            status_result(unsafe {
                elaris_ladybird_test_open_session(self.owner.raw.as_ptr(), key, &mut id)
            })?;
            Ok(NativeSessionId(
                id.try_into().map_err(|_| "invalid native ID")?,
            ))
        })?;
        let lease = self.contexts.persistent_lease(session)?;
        // SAFETY: No callback can run outside a bridge call on the owner thread.
        let state = unsafe { &mut *self.owner.callback.as_ptr() };
        state
            .downloads
            .owners
            .insert(session, Rc::downgrade(&lease));
        Ok(session)
    }

    fn session_view(&self, session: NativeSessionId, id: u64) -> Result<WebView, String> {
        let context = self.contexts.persistent_lease(session)?;
        let mut raw = std::ptr::null_mut();
        // SAFETY: The native session belongs to this live bridge and the output is writable.
        status_result(unsafe {
            elaris_ladybird_test_session_view(
                self.owner.raw.as_ptr(),
                session.0.get(),
                id,
                &mut raw,
            )
        })?;
        let view = WebView {
            raw: NonNull::new(raw).ok_or("missing view")?,
            id,
            context,
            _owner: self.owner.clone(),
        };
        view.set_display_metadata(60.0.into())?;
        Ok(view)
    }

    fn close_session(&mut self, session: NativeSessionId) -> Result<(), String> {
        self.contexts.close_persistent(session, || {
            let deadline = Instant::now() + Duration::from_secs(5);
            loop {
                // SAFETY: This session has no remaining Rust leases. The bridge remains live.
                let status = unsafe {
                    elaris_ladybird_test_close_session(self.owner.raw.as_ptr(), session.0.get())
                };
                if status != 1 {
                    return status_result(status);
                }
                if Instant::now() >= deadline {
                    return Err("session still draining".into());
                }
                self.owner.pump()?;
                std::thread::sleep(Duration::from_millis(4));
            }
        })?;
        // SAFETY: The close call and its callbacks have returned.
        let state = unsafe { &mut *self.owner.callback.as_ptr() };
        state.downloads.owners.remove(&session);
        Ok(())
    }
}

#[test]
fn native_session_leases() {
    let profile = tempfile::tempdir().unwrap();
    let resources = Path::new(env!("CARGO_MANIFEST_DIR")).join("vendor/ladybird/Base/res");
    let mut engine = Ladybird::new(
        Some(&resources),
        &profile.path().canonicalize().unwrap(),
        |_, _| {},
    )
    .unwrap();
    let a = engine.open_session(2).unwrap();
    let b = engine.open_session(3).unwrap();
    let one = engine.session_view(a, 901).unwrap();
    let two = engine.session_view(b, 902).unwrap();
    assert_ne!(one.context, two.context);
    let child = |view: &WebView, terminate| {
        // SAFETY: Both secondary views remain owned by this thread until recovery completes.
        unsafe { elaris_ladybird_test_session_child(view.raw.as_ptr(), false, terminate) }
    };
    let previous = child(&one, true);
    let other = child(&two, false);
    assert_ne!(previous, 0);
    assert_ne!(other, 0);
    let deadline = Instant::now() + Duration::from_secs(10);
    while matches!(child(&one,false), current if current == 0 || current == previous) {
        assert!(Instant::now() < deadline, "renderer did not recover");
        engine.pump().unwrap();
        std::thread::sleep(Duration::from_millis(4));
    }
    assert_eq!(child(&two, false), other);
    assert!(Rc::ptr_eq(
        &one.context,
        &engine.contexts.persistent_lease(a).unwrap()
    ));
    assert!(engine.close_session(a).is_err());
    drop(one);
    verify_download_lease(&mut engine, a, profile.path());
    assert!(engine.session_view(a, 903).is_err());
    drop(two);
    engine.close_session(b).unwrap();
}

fn verify_download_lease(engine: &mut Ladybird, a: NativeSessionId, profile: &Path) {
    // Keep the response open across view destruction. The transfer must pin the Rust
    // lease even though its initiating tab is gone, then release it at completion.
    use std::io::{ErrorKind, Read, Write};
    let mut one = engine.session_view(a, 904).unwrap();
    let destination = profile.canonicalize().unwrap().join("Downloads");
    std::fs::create_dir_all(&destination).unwrap();
    engine.set_download_directory(&destination).unwrap();
    let fixture = std::net::TcpListener::bind(("127.0.0.1", 0)).unwrap();
    fixture.set_nonblocking(true).unwrap();
    one.load(&format!(
        "http://{}/transfer",
        fixture.local_addr().unwrap()
    ))
    .unwrap();
    let deadline = Instant::now() + Duration::from_secs(10);
    let pump = |engine: &mut Ladybird| {
        assert!(Instant::now() < deadline, "timed out waiting for download");
        engine.pump().unwrap();
        std::thread::sleep(Duration::from_millis(4));
    };
    let mut stream = loop {
        match fixture.accept() {
            Ok((stream, _)) => break stream,
            Err(error) if error.kind() == ErrorKind::WouldBlock => pump(engine),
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
            Err(error) if error.kind() == ErrorKind::WouldBlock => pump(engine),
            Err(error) => panic!("{error}"),
        }
    }
    assert!(request.starts_with(b"GET /transfer "));
    stream.set_nonblocking(false).unwrap();
    stream
        .set_write_timeout(Some(Duration::from_secs(5)))
        .unwrap();
    stream
        .write_all(
            concat!(
                "HTTP/1.1 200 OK\r\n",
                "Content-Type: application/octet-stream\r\n",
                "Content-Disposition: attachment; filename=lease.bin\r\n",
                "Content-Length: 65539\r\nConnection: close\r\n\r\n"
            )
            .as_bytes(),
        )
        .unwrap();
    let mut payload = vec![b'a'; 65536];
    stream.write_all(&payload).unwrap();
    let lease = Rc::downgrade(&one.context);
    // Registry, WebView and active download each hold a reference.
    while lease.strong_count() < 3 {
        pump(engine);
    }
    drop(one);
    assert_eq!(engine.close_session(a).unwrap_err(), "session in use");
    stream.write_all(b"def").unwrap();
    payload.extend_from_slice(b"def");
    while lease.strong_count() > 1 {
        pump(engine);
    }
    engine.close_session(a).unwrap();
    assert_eq!(
        std::fs::read(destination.join("lease.bin")).unwrap(),
        payload
    );
    assert!(lease.upgrade().is_none());
}
