use std::ffi::OsString;
use std::os::unix::ffi::OsStringExt;
use std::path::PathBuf;
use std::time::Duration;

use super::handoff::{DecodedMessage, KeptToken, launch, reopens};

#[test]
fn package_restart_handoff_retries_each_unserved_launch_once() {
    use std::fs;
    use std::os::unix::fs::{DirBuilderExt, PermissionsExt};
    use std::process::Command;
    use super::handoff::{defer_instance_handoffs, exited, relaunched, retry_instance_handoffs, served};

    // Run in a separate process: the instance queue is global and its executable will be replaced.
    let exe = std::env::current_exe().unwrap();
    const CHILD: &str = "RUNE_HANDOFF_TEST_CHILD";
    if std::env::var_os(CHILD).as_deref() != Some(exe.as_os_str()) {
        let dir = exe.with_extension(format!("handoff-{}", std::process::id()));
        fs::DirBuilder::new().mode(0o700).create(&dir).unwrap();
        let holder = dir.join("rune-handoff-child");
        fs::hard_link(&exe, &holder).unwrap();
        let status = Command::new(&holder).env(CHILD, &holder)
            .arg("package_restart_handoff_retries_each_unserved_launch_once").status();
        fs::remove_dir_all(dir).unwrap();
        assert!(status.unwrap().success());
        return;
    }

    let root = exe.parent().unwrap();
    let replacement = root.join("replacement");
    fs::write(&replacement, b"#!/bin/sh\nprintf '%s\\n' \"$PWD\" \"$XDG_ACTIVATION_TOKEN\" \"$@\" >> \"$0.$XDG_ACTIVATION_TOKEN\"\n").unwrap();
    fs::set_permissions(&replacement, fs::Permissions::from_mode(0o755)).unwrap();
    fs::rename(replacement, &exe).unwrap();
    assert!(std::env::current_exe().unwrap().as_os_str().as_encoded_bytes().ends_with(b" (deleted)"));

    let send = |id: &str| {
        let cwd = root.join(id);
        fs::create_dir(&cwd).unwrap();
        let args = if id == "gone" {
            vec!["  https://example.org/gone  ".into(), OsString::from_vec(b"/file-\xff".to_vec())]
        } else {
            vec![format!("https://example.org/{id}").into(), OsString::from_vec(b"file-\xff".to_vec())]
        };
        assert!(relaunched(DecodedMessage {
            id: Some(id.into()),
            token: Some(format!("token-{id}")),
            cwd: Some(cwd),
            args,
        }));
    };
    defer_instance_handoffs(true);
    send("already-open");
    defer_instance_handoffs(false);
    assert!(!retry_instance_handoffs(|| panic!("cancelled restart")));
    served();
    send("first");
    defer_instance_handoffs(true);
    send("second");
    exited();
    send("late");
    send("gone");
    fs::remove_dir(root.join("gone")).unwrap();
    served();

    let mut attempts = 0;
    assert!(retry_instance_handoffs(|| {
        attempts += 1;
        // A transient failure must retry with the original directory, raw argv and token.
        Ok(if attempts == 2 { Command::new(root.join("missing")) } else { Command::new(&exe) })
    }));
    assert_eq!(attempts, 6);
    assert!(!retry_instance_handoffs(|| panic!("launch was replayed twice")));
    let deadline = crate::time::now() + Duration::from_secs(5);
    for id in ["first", "second", "late", "gone"] {
        let receipt = exe.with_extension(format!("token-{id}"));
        let expected = if id == "gone" {
            b"/\ntoken-gone\n  https://example.org/gone  \n/file-\xff\n".to_vec()
        } else {
            let mut bytes = root.join(id).into_os_string().into_vec();
            bytes.extend_from_slice(format!("\ntoken-{id}\nhttps://example.org/{id}\n").as_bytes());
            bytes.extend_from_slice(b"file-\xff\n");
            bytes
        };
        while fs::read(&receipt).unwrap_or_default().len() < expected.len() && crate::time::now() < deadline {
            std::thread::sleep(Duration::from_millis(5));
        }
        assert_eq!(fs::read(receipt).unwrap(), expected);
    }

    defer_instance_handoffs(true);
    send("relative");
    fs::remove_dir(root.join("relative")).unwrap();
    assert!(!retry_instance_handoffs(|| Ok(Command::new(&exe))));
}

#[test]
fn a_launch_token_and_cwd_preserve_os_args_including_non_utf8() {
    let raw_file = OsString::from_vec(b"/tmp/caf\xe9-\xff.txt".to_vec());
    let cwd = PathBuf::from(OsString::from_vec(b"/home/user/dir-\xfe".to_vec()));
    let got = launch(DecodedMessage {
        id: Some("id-1".into()),
        token: Some("compositor-token".into()),
        cwd: Some(cwd.clone()),
        args: vec![OsString::from("myapp://open?id=1"), OsString::from("--flag"), raw_file.clone()],
    });
    assert_eq!(got.token.as_deref(), Some("compositor-token"));
    assert_eq!(got.cwd.as_ref(), Some(&cwd));
    assert_eq!(
        got.args,
        [OsString::from("myapp://open?id=1"), OsString::from("--flag"), raw_file],
        "non-UTF-8 args and flags stay intact for on_open_args and relaunch"
    );
    assert_eq!(got.links, ["myapp://open?id=1"]);
    assert!(got.files.is_empty());
    assert!(got.deliver_args);

    let file = launch(DecodedMessage {
        id: None,
        token: None,
        cwd: None,
        args: vec![OsString::from("file:///tmp/a.torrent")],
    });
    assert_eq!(
        (file.links.len(), file.files.as_slice()),
        (0, &[PathBuf::from("/tmp/a.torrent")][..]),
        "a later launch's %U file reaches on_open_files"
    );
    assert!(!reopens(&file.links, &file.files));
}

#[test]
fn a_kept_token_is_used_once_and_lapses() {
    let now = crate::time::now();
    let mut kept = KeptToken::default();
    kept.keep(Some(String::new()), now);
    assert!(!kept.waiting(now), "an empty token isn't kept");

    kept.keep(Some("t1".into()), now);
    assert!(kept.waiting(now + Duration::from_secs(19)));
    assert_eq!(kept.take(now + Duration::from_secs(1)).as_deref(), Some("t1"));
    assert_eq!(kept.take(now + Duration::from_secs(1)), None, "used once");

    kept.keep(Some("t2".into()), now);
    assert!(!kept.waiting(now + Duration::from_secs(20)), "lapsed");
    assert_eq!(kept.take(now + Duration::from_secs(20)), None);
}

#[test]
fn files_alone_dont_reopen() {
    let files = [PathBuf::from("/tmp/a.torrent")];
    assert!(!reopens(&[], &files), "files go to on_open_files, not a reopen");
    assert!(!reopens(&["myapp://open".to_owned()], &[]), "links go to on_open_url");
    assert!(reopens(&[], &[]), "a launch with neither reopens");
}

#[test]
fn unix_socket_read_round_trips_non_utf8_args_and_cwd() {
    use std::io::Write;
    use std::os::unix::net::UnixStream;

    let (mut client, mut server) = UnixStream::pair().expect("unix stream pair");
    let raw_cwd = PathBuf::from(OsString::from_vec(b"/tmp/cwd-\xff\xfe".to_vec()));
    let raw_arg = OsString::from_vec(b"./file-\x80\xff.bin".to_vec());
    let wire = super::frame::encode_v3(
        "sock-id",
        Some("xdg-tok"),
        Some(&raw_cwd),
        &[OsString::from("--new-window"), raw_arg.clone()],
    );
    client.write_all(&wire).expect("write v3 frame");
    drop(client);

    let got = super::linux::read(&mut server).expect("read v3 frame");
    assert_eq!(got.id.as_deref(), Some("sock-id"));
    assert_eq!(got.token.as_deref(), Some("xdg-tok"));
    assert_eq!(got.cwd.as_ref(), Some(&raw_cwd));
    assert_eq!(got.args, vec![OsString::from("--new-window"), raw_arg]);
}
