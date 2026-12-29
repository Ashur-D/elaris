// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use elaris::engine_api::KeyEvent;
use std::sync::atomic::Ordering;

fn static_page(profile: &Path, html: &str) -> (Runtime, TabId, Surface) {
    static_page_on(profile, html, Surface::default())
}

fn static_page_on(profile: &Path, html: &str, surface: Surface) -> (Runtime, TabId, Surface) {
    let (mut runtime, _) = Runtime::start(profile.to_owned(), None).unwrap();
    let file = profile.join("preview.html");
    std::fs::write(&file, html).unwrap();
    let tab = TabId::from_raw(1);
    surface.request_preview_invalidation();
    for command in [
        Command::Open(tab, surface.clone(), ViewContext::DEFAULT, 60.0.into(), 0),
        Command::View(
            tab,
            ViewCommand::Resize {
                width: 640,
                height: 360,
                scale: 1.0,
            },
        ),
        Command::View(tab, ViewCommand::Load(format!("file://{}", file.display()))),
    ] {
        assert!(runtime.apply(command).is_none());
    }
    (runtime, tab, surface)
}

const TWO_COLOURS: &str = "<!doctype html><style>html{scrollbar-width:none}body{margin:0;background:#0080ff;height:300vh}header{background:#ff8000;height:100vh}</style><header></header>";

const ORANGE: [u8; 3] = [255, 128, 0];
const BLUE: [u8; 3] = [0, 128, 255];

#[test]
#[ignore = "requires a built Ladybird bridge and helper processes"]
fn canvas_can_cancel_ctrl_wheel_without_scrolling_the_document() {
    let profile = tempfile::tempdir().unwrap();
    let (mut runtime, tab, _) = static_page(
        profile.path(),
        r#"<!doctype html>
        <style>body{height:300vh;margin:0}</style><canvas></canvas>
        <script>
        document.querySelector('canvas').addEventListener('wheel', e => {
            if (e.ctrlKey && !e.metaKey && e.deltaY > 0) e.preventDefault();
        }, {passive:false});
        document.addEventListener('wheel', e => {
            const result = e.defaultPrevented ? 'canvas' : 'page';
            requestAnimationFrame(() => requestAnimationFrame(() =>
                document.title = result + ':' + scrollY + ':' + innerWidth));
        }, {passive:true});
        requestAnimationFrame(() => document.title = 'ready');
        </script>"#,
    );
    for (x, precise, expected) in [
        (0.0, false, "ready"),
        (100.0, false, "canvas:0:640"),
        (400.0, true, "page:0:640"),
        (100.0, true, "canvas:0:640"),
        (400.0, false, "page:0:640"),
    ] {
        if x != 0.0 {
            let mut wheel = crate::runtime::input::wheel(
                [x, 60.0],
                [0.0, -40.0],
                precise,
                Default::default(),
                1.0,
            );
            wheel.modifiers = elaris::engine_api::modifier::CTRL;
            assert!(
                runtime
                    .apply(Command::View(tab, ViewCommand::Mouse(wheel)))
                    .is_none()
            );
        }
        let mut answered = x == 0.0;
        let mut titled = false;
        let until = Instant::now() + Duration::from_secs(8);
        while !answered || !titled {
            assert!(
                Instant::now() < until,
                "waiting for {expected}: {answered}, {titled}"
            );
            runtime
                .ladybird
                .wait(Some(Duration::from_millis(20)))
                .unwrap();
            for update in runtime.handle_events() {
                match update {
                    Update::Tab(_, TabUpdate::Title(title)) if title == expected => titled = true,
                    Update::Tab(_, TabUpdate::WheelResult { cancelled, .. }) => {
                        assert_eq!(cancelled, x == 100.0);
                        answered = true;
                    }
                    _ => {}
                }
            }
        }
    }
    runtime.close();
}

#[cfg(any(target_os = "linux", target_os = "macos"))]
#[test]
#[ignore = "requires a built Ladybird bridge and GPU frames"]
fn continuous_scroll_limits_snapshots_and_refreshes_after_stopping() {
    for hz in [60, 30] {
        for compact in [false, true] {
            check_continuous_scroll(compact, hz);
        }
    }
}

#[cfg(any(target_os = "linux", target_os = "macos"))]
fn check_continuous_scroll(compact: bool, hz: u32) {
    use elaris_core::settings::AddressBarPosition;

    #[cfg(target_os = "linux")]
    if let Some(path) = std::env::var_os("LADYBIRD_RENDER_DEVICE") {
        use std::os::unix::fs::MetadataExt;
        let device = std::fs::metadata(path).unwrap();
        elaris::ladybird::set_presentation_device(device.rdev(), &[]);
        assert!(elaris::ladybird::gpu_frames_supported());
    }
    let profile = tempfile::tempdir().unwrap();
    let surface = Surface {
        gpu: Some(crate::engine::gpu::GpuSurface::new()),
        ..Surface::default()
    };
    let (mut runtime, tab, surface) = static_page_on(profile.path(), TWO_COLOURS, surface);
    #[cfg(target_os = "macos")]
    assert!(
        runtime
            .apply(Command::View(tab, ViewCommand::HostLayer(true)))
            .is_none()
    );
    let mut state = crate::app::AppState::new(Some("https://scroll.example"));
    state.settings.address_bar = if compact {
        AddressBarPosition::CompactToolbar
    } else {
        AddressBarPosition::Sidebar
    };
    let id = state.browser.active_tab().unwrap().id();
    *state.browser.tab_mut(id).unwrap().surface = surface.clone();
    let mut ui = elaris_ui::Runtime::new(
        state,
        crate::ui::view,
        (960.0, 640.0),
        elaris_ui::Env::new(false, 1.0),
    );
    ui.frame(0.0);
    ui.frame(1.0);
    assert_eq!(
        ui.elements()
            .iter()
            .any(|el| el.key.as_deref() == Some("compact-toolbar-background")),
        compact
    );
    let top = || surface.top_edge.load(Ordering::Relaxed).to_be_bytes()[1..].to_vec();
    let until = Instant::now() + Duration::from_secs(8);
    // Load completion also advances the capture generation. Count only requests.
    let mut loaded = false;
    while !loaded || top() != ORANGE {
        assert!(Instant::now() < until);
        runtime
            .ladybird
            .wait(Some(Duration::from_millis(20)))
            .unwrap();
        loaded |= runtime
            .handle_events()
            .iter()
            .any(|update| matches!(update, Update::Tab(_, TabUpdate::Loading(false))));
    }
    let generation = runtime.views[&tab].thumbnail_capture.generation;
    #[cfg(target_os = "linux")]
    let frames = surface.frames();
    let period = Duration::from_secs_f64(1.0 / f64::from(hz));
    let start = Instant::now();
    let mut sent = 0;
    let mut snapshots = 0;
    let mut paints = 0;
    // Only the last delta crosses the orange header.
    const DELTAS: u32 = 210;
    while sent < DELTAS {
        let next = start + period * sent;
        if Instant::now() >= next {
            let dy = if sent + 1 == DELTAS {
                assert_eq!(top(), ORANGE);
                -330.0
            } else {
                -1.0
            };
            let event = crate::runtime::input::wheel(
                [120.0, 120.0],
                [0.0, dy],
                true,
                elaris::engine_api::WheelPhase::Ongoing,
                1.0,
            );
            assert!(
                runtime
                    .apply(Command::View(tab, ViewCommand::Mouse(event)))
                    .is_none()
            );
            sent += 1;
        }
        let wait = (start + period * sent).saturating_duration_since(Instant::now());
        runtime.ladybird.wait(Some(wait)).unwrap();
        for (_, event) in runtime.events.borrow().iter() {
            snapshots += usize::from(matches!(event, Event::Snapshot { .. }));
            paints += usize::from(matches!(event, Event::ReadyToPaint));
        }
        runtime.handle_events();
    }
    let elapsed = start.elapsed();
    let requests = runtime.views[&tab].thumbnail_capture.generation - generation;
    assert!(runtime.views[&tab].uses_snapshots());
    eprintln!(
        "compact={compact} {hz} Hz, {sent} deltas in {elapsed:.2?}, {paints} paints, {requests} requests, {snapshots} snapshots"
    );
    assert!(paints > 60);
    #[cfg(target_os = "linux")]
    {
        assert!(surface.frames() - frames > 60);
        assert!(surface.gpu.as_ref().unwrap().native().latest().is_some());
    }
    // The host may take longer than the target cadence to deliver all the deltas.
    assert!(if compact {
        (3..=1 + elapsed.as_secs()).contains(&requests)
    } else {
        // The first paint can precede load completion, leaving both initial captures due.
        requests <= 2 + elapsed.as_secs() / 10
    });
    let until = Instant::now() + Duration::from_secs(1);
    while top() != BLUE {
        assert!(Instant::now() < until);
        runtime
            .ladybird
            .wait(Some(Duration::from_millis(20)))
            .unwrap();
        runtime.handle_events();
    }
    runtime.close();
}

fn press(key: Key) -> ViewCommand {
    ViewCommand::Key(KeyEvent {
        key,
        pressed: true,
        modifiers: 0,
        repeat: false,
    })
}

fn check_scrolls(
    steps: impl IntoIterator<Item = (&'static str, ViewCommand, [u8; 3])>,
    after_idle: bool,
) {
    let profile = tempfile::tempdir().unwrap();
    let (mut runtime, tab, surface) = static_page(profile.path(), TWO_COLOURS);
    let mut preview = None;
    let mut queued = false;
    let (done, signal) = std::sync::mpsc::channel::<()>();
    let wake = runtime.waker().unwrap();
    let until = Instant::now() + Duration::from_secs(6);
    let guard = std::thread::spawn(move || {
        if signal.recv_timeout(until.saturating_duration_since(Instant::now()))
            == Err(std::sync::mpsc::RecvTimeoutError::Timeout)
        {
            wake.wake();
        }
    });
    let collect = |runtime: &mut Runtime, preview: &mut Option<Thumbnail>| {
        for update in runtime.handle_events() {
            if let Update::Thumbnail(id, thumbnail) = update {
                assert_eq!(id, tab);
                *preview = Some(thumbnail);
            }
        }
    };
    let steps = steps
        .into_iter()
        .map(|(step, command, rgb)| (step, Some(command), rgb));
    for (step, command, rgb) in std::iter::once(("initial", None, ORANGE)).chain(steps) {
        if let Some(command) = command {
            if after_idle {
                let settled = Instant::now() + Duration::from_millis(300);
                while Instant::now() < settled {
                    runtime
                        .ladybird
                        .wait(Some(Duration::from_millis(25)))
                        .unwrap();
                    collect(&mut runtime, &mut preview);
                }
                assert!(runtime.previews.refresh_timeout().is_none());
                runtime
                    .events
                    .borrow_mut()
                    .push((tab.raw(), Event::ReadyToPaint));
            }
            assert!(runtime.apply(Command::View(tab, command)).is_none());
            if after_idle {
                collect(&mut runtime, &mut preview);
                queued |= runtime.previews.refresh_timeout().is_some();
            }
        }
        let [r, g, b] = rgb;
        loop {
            assert!(Instant::now() < until, "timed out before {step}");
            runtime.wait().unwrap();
            collect(&mut runtime, &mut preview);
            queued |= runtime.previews.refresh_timeout().is_some();
            let top = surface.top_edge.load(Ordering::Relaxed).to_be_bytes();
            let edge = surface.background.load(Ordering::Relaxed).to_be_bytes();
            let pixels = preview
                .as_ref()
                .and_then(|thumbnail| thumbnail.get(&surface))
                .and_then(|pixels| {
                    pixels.with_rgba(|w, h, rgba| {
                        let mid = ((h / 2) * w + w / 2) as usize * 4;
                        [0, mid].map(|i| [rgba[i], rgba[i + 1], rgba[i + 2]])
                    })
                });
            if Instant::now() >= until {
                let view = &mut runtime.views.get_mut(&tab).unwrap().view;
                let frame = view.frame().unwrap().unwrap();
                let data = view.copy_frame(&frame).unwrap();
                panic!(
                    "{step}: expected {rgb:?}, page {:?}, preview {pixels:?}, top {top:?}, edge {edge:?}, queued {:?}",
                    &data[..4],
                    runtime.previews.refresh_timeout(),
                );
            }
            if pixels == Some([rgb; 2]) && top == [1, r, g, b] && edge == top {
                assert!(runtime.previews.refresh_timeout().is_none());
                break;
            }
        }
    }
    drop(done);
    guard.join().unwrap();
    assert!(queued);
    runtime.close();
}

#[test]
#[ignore = "requires a built Ladybird bridge and helper processes"]
fn a_paint_queued_before_a_scroll_after_idle_does_not_consume_its_preview() {
    check_scrolls(
        [
            ("End", press(Key::End), BLUE),
            ("Home", press(Key::Home), ORANGE),
        ],
        true,
    );
}

#[test]
#[ignore = "requires a built Ladybird bridge and helper processes"]
fn a_short_scroll_refreshes_the_preview_and_both_page_edges_on_a_static_page() {
    let wheel = |dy| {
        ViewCommand::Mouse(crate::runtime::input::wheel(
            [120.0, 120.0],
            [0.0, dy],
            true,
            Default::default(),
            1.0,
        ))
    };
    check_scrolls(
        [
            ("wheel down", wheel(-630.0), BLUE),
            ("wheel up", wheel(630.0), ORANGE),
            ("End", press(Key::End), BLUE),
            ("Home", press(Key::Home), ORANGE),
        ],
        false,
    );
}

fn take_snapshot(runtime: &mut Runtime, tab: TabId) -> Event {
    runtime
        .views
        .get_mut(&tab)
        .unwrap()
        .request_snapshot()
        .unwrap();
    let until = Instant::now() + Duration::from_secs(3);
    loop {
        runtime
            .ladybird
            .wait(Some(Duration::from_millis(25)))
            .unwrap();
        let mut events = runtime.events.borrow_mut();
        if let Some(i) = events.iter().position(|(id, e)| {
            *id == tab.raw() && matches!(e, Event::Snapshot { frame: Some(_), .. })
        }) {
            return events.remove(i).1;
        }
        assert!(Instant::now() < until, "no pre-resize snapshot");
    }
}

const RESPONSIVE: &str = "<!doctype html><style>html{background:#ff8000}@media(min-width:800px){html{background:#0080ff}}</style>";

#[cfg(target_os = "macos")]
#[test]
#[ignore = "requires a built Ladybird bridge and CoreAnimation remote layers"]
fn remote_layer_previews_follow_resize_even_with_an_older_paint_in_the_queue() {
    let profile = tempfile::tempdir().unwrap();
    let (mut runtime, tab, surface) = static_page(profile.path(), RESPONSIVE);
    assert!(surface.gpu.is_some());
    assert!(
        runtime
            .apply(Command::View(tab, ViewCommand::HostLayer(true)))
            .is_none()
    );
    let mut hosted = false;
    for (width, rgb) in [(640, ORANGE), (960, BLUE), (720, ORANGE)] {
        if width != 640 {
            runtime
                .events
                .borrow_mut()
                .push((tab.raw(), Event::ReadyToPaint));
            let size = ViewCommand::Resize {
                width,
                height: 360,
                scale: 1.0,
            };
            assert!(runtime.apply(Command::View(tab, size)).is_none());
            runtime.handle_events();
        }
        let until = Instant::now() + Duration::from_secs(if width == 640 { 8 } else { 2 });
        loop {
            runtime
                .ladybird
                .wait(Some(Duration::from_millis(25)))
                .unwrap();
            for update in runtime.handle_events() {
                if let Update::Tab(_, TabUpdate::RemoteLayer(id)) = update {
                    hosted = id != 0;
                }
            }
            let top = surface.top_edge.load(Ordering::Relaxed).to_be_bytes();
            let edge = surface.background.load(Ordering::Relaxed).to_be_bytes();
            if hosted && top[1..] == rgb && edge == top {
                break;
            }
            if Instant::now() >= until {
                let snapshot = take_snapshot(&mut runtime, tab);
                let Event::Snapshot { edge_color, .. } = snapshot else {
                    unreachable!()
                };
                panic!(
                    "{width}: hosted {hosted}, snapshot {edge_color:?}, top {top:?}, edge {edge:?}"
                );
            }
        }
    }
    runtime.close();
}

#[test]
#[ignore = "requires a built Ladybird bridge and helper processes"]
fn a_queued_paint_from_before_resize_cannot_consume_the_new_preview() {
    let profile = tempfile::tempdir().unwrap();
    let (mut runtime, tab, surface) = static_page(profile.path(), RESPONSIVE);
    for (width, scale, rgb) in [
        (640, 1.0, ORANGE),
        (1760, 2.0, BLUE),
        (960, 2.0, ORANGE),
        (1800, 2.0, BLUE),
        (1120, 2.0, ORANGE),
    ] {
        let delayed = (width == 1760).then(|| take_snapshot(&mut runtime, tab));
        if width != 640 {
            runtime
                .events
                .borrow_mut()
                .push((tab.raw(), Event::ReadyToPaint));
            let resize = ViewCommand::Resize {
                width,
                height: 720,
                scale,
            };
            assert!(runtime.apply(Command::View(tab, resize)).is_none());
            runtime.handle_events();
        }
        let [r, g, b] = rgb;
        let mut until = Instant::now() + Duration::from_secs(8);
        loop {
            runtime
                .ladybird
                .wait(Some(Duration::from_millis(50)))
                .unwrap();
            runtime.handle_events();
            let view = &mut runtime.views.get_mut(&tab).unwrap().view;
            let top = surface.top_edge.load(Ordering::Relaxed).to_be_bytes();
            let edge = surface.background.load(Ordering::Relaxed).to_be_bytes();
            let frame = view.frame().unwrap();
            if frame
                .as_ref()
                .is_some_and(|frame| frame.width == width as u32 && frame.scale == scale)
            {
                if top == [1, r, g, b] && edge == top {
                    break;
                }
                until = until.min(Instant::now() + Duration::from_secs(2));
            }
            if Instant::now() >= until {
                let frame = frame.unwrap();
                let bytes = view.copy_frame(&frame).unwrap();
                panic!(
                    "{width} at {scale}x: got {} at {}x, page {:?}, top {top:?}, edge {edge:?}",
                    frame.width,
                    frame.scale,
                    &bytes[..4]
                );
            }
        }
        if let Some(event) = delayed {
            runtime.events.borrow_mut().push((tab.raw(), event));
            runtime.handle_events();
            for edge in [&surface.top_edge, &surface.background] {
                assert_eq!(edge.load(Ordering::Relaxed).to_be_bytes(), [1, r, g, b]);
            }
        }
    }
    runtime.close();
}
