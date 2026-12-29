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
        // Discarded anchors alone would exhaust the 1 MiB projection budget.
        let hidden = format!(r#"<a href="{}">privateLink</a>"#, "x".repeat(4096)).repeat(256);
        let oversized = "x".repeat(4097);
        let page = format!(
            r#"<!doctype html><base href="/edition/"><article>
          <h1>Lake survey</h1><p>Follow the <a href="map" onclick="privateHandler()">map</a>.</p>
          <ol start="5" reversed><li>Beach</li><li value="-9"></li><li>Ridge</li></ol>
          <a href="{oversized}">Long link</a>
          <img alt="Gravel beach" width="32" height="32" src="data:,">
          <p style="display:none">privateDisplay</p><p style="visibility:hidden">privateVisibility</p>
          <div style="visibility:hidden">privateParent<span>privateChild</span>{hidden}
            <article style="visibility:visible">Visible story</article>
            <img alt="privateImage" width="32" height="32" src="data:,">
          </div>
          <div style="opacity:0"><p style="visibility:visible">privateTransparent</p></div>
          <article contenteditable="false">Read-only story</article>
          <div contenteditable="plaintext-only">privatePlaintext</div>
          <div contenteditable>privateEditor</div><div role="textbox">privateTextbox</div>
          <p hidden>privateHidden</p><aside>privateSidebar</aside>
          <input value="privateInput"><textarea>privateField</textarea>
          <iframe srcdoc="<p>privateFrame</p>"></iframe>
          <script type="application/json">"privateScript"</script></article>"#
        );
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
            break snapshot.expect("page answered").0;
        }
    };
    assert!(
        !snapshot.is_empty(),
        "hidden hrefs exhausted the projection budget"
    );
    let json: serde_json::Value = serde_json::from_str(&snapshot).unwrap();
    assert_eq!(json["base"], format!("{origin}/edition/"));
    for expected in [
        "Lake survey",
        "Gravel beach",
        r#""href":"map""#,
        r#""href":"""#,
        "Long link",
        r#""start":5"#,
        r#""reversed":true"#,
        r#""value":-9"#,
    ] {
        assert!(snapshot.contains(expected), "{snapshot}");
    }
    assert!(
        snapshot.contains("Visible story") && snapshot.contains("Read-only story"),
        "{snapshot}"
    );
    assert!(!snapshot.contains("private") && !snapshot.contains("data:,"));

    // Cancelled and replaced requests are never answered, and don't disturb the one that follows.
    for request in [10, 0, 11, 12] {
        view.request_reader(request).unwrap();
    }
    loop {
        if let Event::Reader(request, latest) = next() {
            assert_eq!((request, latest.unwrap().0), (12, snapshot));
            break;
        }
    }

    view.request_reader(2).unwrap();
    view.devtools(0, Command::Open { context: false }).unwrap();
    let mut cancelled = false;
    let mut inspected = None;
    while !cancelled || inspected.is_none() {
        match next() {
            Event::Reader(2, snapshot) => cancelled = snapshot.is_none(),
            Event::DevTools(document, json) if json.contains(r#""kind":"tree""#) => {
                inspected = Some(document)
            }
            _ => {}
        }
    }
    view.request_reader(3).unwrap();
    while !matches!(next(), Event::Reader(3, snapshot) if snapshot.is_none()) {}
    view.devtools(
        inspected.unwrap(),
        Command::Evaluate {
            text: "document.body.append('x'.repeat(1048577)); document.title = 'oversized'".into(),
        },
    )
    .unwrap();
    while !matches!(next(), Event::Title(title) if title == "oversized") {}
    view.devtools(0, Command::Close).unwrap();

    // The earlier article must not escape as a partial result when the last node exceeds the budget.
    view.request_reader(4).unwrap();
    loop {
        if let Event::Reader(4, answer) = next() {
            assert!(answer.expect("page answered").0.is_empty());
            break;
        }
    }
}
