// SPDX-License-Identifier: GPL-3.0-only

#![cfg(feature = "ladybird-bridge")]

use elaris::engine_api::devtools::{Command, Event};
use elaris::ladybird::{self, Ladybird};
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
    send(Command::Close);
}
