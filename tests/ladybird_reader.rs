// SPDX-License-Identifier: GPL-3.0-only

#![cfg(feature = "ladybird-bridge")]

use elaris::engine_api::devtools::Command;
use elaris::ladybird::{Event, Ladybird};
use std::io::{BufRead, BufReader, Write};
use std::net::TcpListener;
use std::sync::mpsc::channel;
use std::time::{Duration, Instant};

#[test]
fn reader_projects_only_the_visible_document_and_yields_to_the_inspector() {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let origin = format!("http://{}", listener.local_addr().unwrap());
    let server = std::thread::spawn(move || {
        let (mut stream, _) = listener.accept().unwrap();
        let mut lines = BufReader::new(&stream).lines();
        while matches!(lines.next(), Some(Ok(line)) if !line.is_empty()) {}
        let page = r#"<!doctype html><base href="/edition/"><article>
          <h1>Lake survey</h1><p>Follow the <a href="map" onclick="privateHandler()">map</a>.</p>
          <img alt="Gravel beach" width="32" height="32" src="data:,">
          <p hidden>privateHidden</p><aside>privateSidebar</aside>
          <input value="privateInput"><textarea>privateField</textarea>
          <iframe srcdoc="<p>privateFrame</p>"></iframe>
          <script type="application/json">"privateScript"</script></article>"#;
        write!(
            stream,
            "HTTP/1.1 200 OK\r\nContent-Type: text/html\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{page}",
            page.len()
        )
        .unwrap();
    });
    let profile = tempfile::tempdir().unwrap();
    let resources =
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("vendor/ladybird/Base/res");
    let (tx, rx) = channel();
    let mut app = Ladybird::new(Some(&resources), profile.path(), move |_, event| {
        tx.send(event).unwrap();
    })
    .unwrap();
    let mut view = app.create_view(1, 60.0).unwrap();
    view.resize(800, 600, 1.0).unwrap();
    view.set_visible(true).unwrap();
    let url = format!("{origin}/story");
    view.load(&url).unwrap();
    let deadline = Instant::now() + Duration::from_secs(20);
    let mut next = || loop {
        assert!(Instant::now() < deadline, "Timed out waiting for Ladybird");
        if let Ok(event) = rx.try_recv() {
            break event;
        }
        app.wait(Some(Duration::from_millis(10))).unwrap();
    };
    while !matches!(next(), Event::NavigationCommitted(page) if page == url) {}
    while !matches!(next(), Event::Loading(false)) {}
    server.join().unwrap();
    view.request_reader(1).unwrap();
    let snapshot = loop {
        if let Event::Reader(1, snapshot) = next() {
            break snapshot.0;
        }
    };
    let json: serde_json::Value = serde_json::from_str(&snapshot).unwrap();
    assert_eq!(json["base"], format!("{origin}/edition/"));
    for expected in ["Lake survey", "Gravel beach", r#""href":"map""#] {
        assert!(snapshot.contains(expected), "{snapshot}");
    }
    assert!(!snapshot.contains("private") && !snapshot.contains("data:,"));

    // The heading, paragraph and alternative text are all the page shows.
    view.measure_text().unwrap();
    let length = loop {
        if let Event::PageText(length) = next() {
            break length;
        }
    };
    assert!((27..60).contains(&length), "{length}");

    // Cancelled and replaced requests are never answered, and don't disturb the one that follows.
    for request in [10, 0, 11, 12] {
        view.request_reader(request).unwrap();
    }
    loop {
        if let Event::Reader(request, latest) = next() {
            assert_eq!((request, latest.0), (12, snapshot));
            break;
        }
    }

    view.request_reader(2).unwrap();
    view.devtools(0, Command::Open { context: false }).unwrap();
    let mut cancelled = false;
    let mut inspected = false;
    while !cancelled || !inspected {
        match next() {
            Event::Reader(2, snapshot) => cancelled = snapshot.0.is_empty(),
            Event::DevTools(_, json) => inspected |= json.contains(r#""kind":"tree""#),
            _ => {}
        }
    }
    view.request_reader(3).unwrap();
    while !matches!(next(), Event::Reader(3, snapshot) if snapshot.0.is_empty()) {}
    view.devtools(0, Command::Close).unwrap();
}
