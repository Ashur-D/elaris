// SPDX-License-Identifier: GPL-3.0-only

#![cfg(feature = "ladybird-bridge")]

use elaris::engine_api::devtools::{Command, Event, NetworkEvent};
use elaris::ladybird::{self, Ladybird};
use std::io::{BufRead, BufReader, Write};
use std::net::TcpListener;
use std::sync::mpsc::channel;
use std::time::{Duration, Instant};

#[test]
fn inspect_pick_edit_evaluate_and_read_script() {
    let profile = tempfile::tempdir().unwrap();
    let page = profile.path().join("devtools.html");
    std::fs::write(
        &page,
        r#"<!DOCTYPE html><style>main { height: 125px; }</style>
        <main id="example">Hello</main><script>document.title = "ready"</script>"#,
    )
    .unwrap();
    let resources =
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("vendor/ladybird/Base/res");
    let (tx, rx) = channel();
    let mut app = Ladybird::new(Some(&resources), profile.path(), move |_, event| {
        tx.send(event).unwrap();
    })
    .unwrap();
    let mut view = app.create_view(1, 60.0).unwrap();
    view.resize(800, 600, 1.0).unwrap();
    view.load(&format!("file://{}", page.display())).unwrap();
    let deadline = Instant::now() + Duration::from_secs(20);
    let mut next = || loop {
        assert!(Instant::now() < deadline, "Timed out waiting for Ladybird");
        if let Ok(event) = rx.try_recv() {
            break event;
        }
        app.wait(Some(Duration::from_millis(10))).unwrap();
    };
    while !matches!(next(), ladybird::Event::Title(title) if title == "ready") {}
    view.devtools(0, Command::Open { context: false }).unwrap();
    let mut receive = || loop {
        if let ladybird::Event::DevTools(document, json) = next() {
            let event: Event = serde_json::from_str(&json).unwrap();
            assert!(
                !matches!(event, Event::Error { .. } | Event::Unavailable),
                "{event:?}"
            );
            break (document, event);
        }
    };
    let (document, Event::Reset) = receive() else {
        panic!("missing reset")
    };
    let mut send = |command| view.devtools(document, command).unwrap();
    let node = loop {
        if let (_, Event::Tree { nodes }) = receive()
            && let Some(node) = nodes
                .iter()
                .find(|n| n.attributes.get("id").is_some_and(|id| id == "example"))
        {
            break node.id;
        }
    };
    send(Command::Evaluate {
        text: r#"(() => {
            const list = document.createElement('section');
            list.innerHTML = '<span>item</span>'.repeat(3000);
            document.body.append(list);
            let tick = 0;
            const timer = setInterval(() => document.body.dataset.tick = ++tick, 30);
            setTimeout(() => {
                clearInterval(timer);
                console.warn('finished');
            }, 1600);
        })()"#
            .into(),
    });
    let mut snapshots = 0;
    loop {
        match receive().1 {
            Event::Tree { .. } => snapshots += 1,
            Event::Console(message) if message.args.iter().any(|arg| arg == "finished") => break,
            _ => {}
        }
    }
    assert!((1..=2).contains(&snapshots), "{snapshots} snapshots");
    send(Command::Elements { visible: false });
    send(Command::Evaluate {
        text: "document.body.dataset.hidden = 'yes'; setTimeout(() => console.warn('idle'), 2100)"
            .into(),
    });
    loop {
        match receive().1 {
            Event::Tree { .. } => panic!("received a snapshot outside Elements"),
            Event::Console(message) if message.args.iter().any(|arg| arg == "idle") => break,
            _ => {}
        }
    }
    send(Command::Elements { visible: true });
    while !matches!(receive().1, Event::Tree { nodes } if nodes.iter().any(|n| n.attributes.contains_key("data-hidden")))
    {
    }
    send(Command::Evaluate {
        text: "document.body.dataset.updated = 'yes'".into(),
    });
    while !matches!(receive().1, Event::Tree { nodes } if nodes.iter().any(|n| n.attributes.contains_key("data-updated")))
    {
    }
    send(Command::Hover { x: 35, y: 40 });
    loop {
        if let Event::Hover {
            node: hovered,
            value,
        } = receive().1
        {
            assert_eq!(hovered, node);
            assert!(value.top);
            assert_eq!(value.height, 125.0);
            assert_eq!(value.role, "main");
            break;
        }
    }
    send(Command::Pick { x: 35, y: 40 });
    while !matches!(receive().1, Event::Picked { node: picked } if picked == node) {}
    send(Command::Inspect { node });
    while !matches!(receive().1, Event::Styles { value, .. } if value.to_string().contains("125px"))
    {
    }
    while !matches!(receive().1, Event::Computed { value, .. } if value["display"] == "block") {}
    while !matches!(receive().1, Event::Layout { value, .. } if value["height"].as_f64() == Some(125.0))
    {
    }
    send(Command::Attribute {
        node,
        name: "style".into(),
        text: "height: 60px".into(),
    });
    while !matches!(receive().1, Event::Edited) {}
    send(Command::Evaluate {
        text: "console.warn('fixture'); document.querySelector('main').offsetHeight".into(),
    });
    let mut warned = false;
    let mut evaluated = false;
    while !warned || !evaluated {
        if let Event::Console(message) = receive().1 {
            warned |= message.level == "warn" && message.args.iter().any(|arg| arg == "fixture");
            evaluated |= message.level == "result" && message.message == "60";
        }
    }
    send(Command::Sources);
    let sources = loop {
        if let Event::Sources { sources } = receive().1 {
            break sources;
        }
    };
    let source = sources.iter().find(|s| s.inline).expect("inline script");
    send(Command::Source {
        document: source.document,
        script: source.script,
    });
    while !matches!(receive().1, Event::Source { text, .. } if (0..text.row_count()).any(|i| text.row(i).1.contains("ready")))
    {
    }
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let origin = format!("http://{}", listener.local_addr().unwrap());
    let server = std::thread::spawn(move || {
        let large = "a".repeat(40 * 1024);
        for stream in listener.incoming() {
            let mut stream = stream.unwrap();
            let mut lines = BufReader::new(&stream).lines();
            let Some(Ok(request)) = lines.next() else {
                continue;
            };
            while matches!(lines.next(), Some(Ok(line)) if !line.is_empty()) {}
            let (mime, body) = if request.contains(" /page ") {
                ("text/html", "<script>fetch('/entry.json')</script>")
            } else if request.contains(" /resumed ") {
                ("text/plain", large.as_str())
            } else {
                ("application/json", r#"{"entry":"coast"}"#)
            };
            write!(stream, "HTTP/1.1 200 OK\r\nContent-Type: {mime}\r\nSet-Cookie: fixture=test\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}", body.len()).unwrap();
            if request.contains(" /resumed ") {
                break;
            }
        }
    });
    view.load(&format!("{origin}/page")).unwrap();
    let (document, id) = loop {
        if let (document, Event::Network(NetworkEvent::Start(request))) = receive()
            && request.url == format!("{origin}/entry.json")
        {
            assert_eq!(request.method, "GET");
            break (document, request.id);
        }
    };
    loop {
        match receive().1 {
            Event::Network(NetworkEvent::Headers(response)) if response.id == id => {
                assert_eq!(response.status, 200);
                assert!(
                    response
                        .headers
                        .iter()
                        .any(|(k, v)| k.eq_ignore_ascii_case("set-cookie") && v == "[redacted]")
                );
                break;
            }
            Event::Network(NetworkEvent::Finish(done)) if done.id == id => {
                panic!("missing headers")
            }
            _ => {}
        }
    }
    loop {
        if let Event::Network(NetworkEvent::Finish(done)) = receive().1
            && done.id == id
        {
            assert_eq!(done.preview.as_deref(), Some(r#"{"entry":"coast"}"#));
            assert!(done.size > 0 && done.elapsed > 0);
            break;
        }
    }
    let mut send = |command| view.devtools(document, command).unwrap();
    send(Command::Record { enabled: false });
    send(Command::Evaluate {
        text: "fetch('/paused').then(() => console.log('paused-done'))".into(),
    });
    loop {
        match receive().1 {
            Event::Network(NetworkEvent::Start(request)) => {
                assert!(!request.url.ends_with("/paused"))
            }
            Event::Console(message) if message.args.iter().any(|v| v == "paused-done") => break,
            _ => {}
        }
    }
    send(Command::Record { enabled: true });
    send(Command::Evaluate {
        text: "fetch('/resumed')".into(),
    });
    let resumed = loop {
        if let Event::Network(NetworkEvent::Start(r)) = receive().1
            && r.url.ends_with("/resumed")
        {
            break r.id;
        }
    };
    loop {
        if let Event::Network(NetworkEvent::Finish(t)) = receive().1
            && t.id == resumed
        {
            assert!(
                t.truncated,
                "resumed response: size={}, error={:?}, preview bytes={:?}",
                t.size,
                t.error,
                t.preview.as_ref().map(String::len),
            );
            assert_eq!(t.preview.unwrap().len(), 32 * 1024);
            break;
        }
    }
    server.join().unwrap();
    send(Command::Close);
}
