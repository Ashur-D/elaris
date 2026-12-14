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
    engine.close_session(a).unwrap();
    assert!(engine.session_view(a, 903).is_err());
    drop(two);
    engine.close_session(b).unwrap();
}
