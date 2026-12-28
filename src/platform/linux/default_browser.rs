// SPDX-License-Identifier: GPL-3.0-only

//! Default web browser through `xdg-settings`, which every desktop-file-based Linux session reads.

use std::io;
use std::os::unix::process::CommandExt;
use std::process::{Command, Output, Stdio};
use std::sync::mpsc;
use std::time::Duration;

/// The desktop entry that Elaris installs. It must match `bridge/src/external_url_handler_linux.cpp`.
const DESKTOP_ID: &str = "org.elarisbrowser.Elaris.desktop";

/// How long the helper may take. It asks the desktop, which can hang, and the thread that waits
/// for it is one of the few that all background work shares.
const TIMEOUT: Duration = Duration::from_secs(20);

fn current() -> Option<String> {
    let output = xdg_settings(&["get", "default-web-browser"]).ok()?;
    let id = String::from_utf8(output.stdout).ok()?;
    output.status.success().then(|| id.trim().to_owned())
}

pub(crate) fn is_default() -> Option<bool> {
    Some(current()? == DESKTOP_ID)
}

fn valid_id(id: &str) -> bool {
    id.ends_with(".desktop") && !id.starts_with('-') && !id.contains('/')
}

pub(crate) fn other_browser() -> Option<String> {
    current().filter(|id| id != DESKTOP_ID && valid_id(id))
}

pub(crate) fn set_default(browser: Option<&str>) -> Result<(), String> {
    let id = browser.unwrap_or(DESKTOP_ID);
    if !valid_id(id) {
        return Err("The browser’s desktop entry is invalid.".into());
    }
    let output = xdg_settings(&["set", "default-web-browser", id]).map_err(|error| {
        if error.kind() == io::ErrorKind::TimedOut {
            "xdg-settings did not respond".to_owned()
        } else {
            format!("xdg-settings could not run: {error}")
        }
    })?;
    if output.status.success() {
        Ok(())
    } else if browser.is_some() {
        Err("Could not restore your previous default browser.".into())
    } else {
        Err(failure(
            String::from_utf8_lossy(&output.stderr).trim(),
            output.status.code(),
        ))
    }
}

/// Why `xdg-settings` failed: what it printed, or else what its exit status means, since it
/// often prints nothing and an empty message reads as no error at all.
fn failure(stderr: &str, code: Option<i32>) -> String {
    if !stderr.is_empty() {
        return stderr.to_owned();
    }
    // The exit statuses every xdg-utils script shares.
    match code {
        Some(2) => format!("Elaris could not be made the default: {DESKTOP_ID} was not found."),
        Some(3) => "This desktop does not let apps change the default browser.".to_owned(),
        _ => "Elaris could not be made the default browser.".to_owned(),
    }
}

fn xdg_settings(args: &[&str]) -> io::Result<Output> {
    output_within(Command::new("xdg-settings").args(args), TIMEOUT)
}

/// Runs `command` as [`Command::output`] does, but kills it, and all it started, after `timeout`.
fn output_within(command: &mut Command, timeout: Duration) -> io::Result<Output> {
    let child = command
        .process_group(0)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()?;
    let group = child.id().cast_signed();
    let (sender, output) = mpsc::channel();
    std::thread::Builder::new()
        .name("elaris-xdg-settings".into())
        .spawn(move || sender.send(child.wait_with_output()))?;
    output.recv_timeout(timeout).unwrap_or_else(|_| {
        // SAFETY: killpg only sends a signal. The group is the child's own, and the child isn't
        // reaped while its output is open, which is what a timeout finds.
        unsafe { libc::killpg(group, libc::SIGKILL) };
        Err(io::ErrorKind::TimedOut.into())
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sh(script: &str, timeout: Duration) -> io::Result<Output> {
        output_within(Command::new("sh").args(["-c", script]), timeout)
    }

    #[test]
    fn a_silent_failure_still_says_what_went_wrong() {
        assert_eq!(failure("xdg-settings: no", Some(4)), "xdg-settings: no");
        assert!(failure("", Some(2)).contains(DESKTOP_ID));
        for code in [Some(1), Some(3), Some(4), None] {
            assert!(!failure("", code).is_empty());
        }
    }

    #[test]
    fn a_helper_that_answers_is_read_in_full() {
        let output = sh("echo out; echo err >&2; exit 3", Duration::from_secs(20)).unwrap();
        assert_eq!(output.stdout, b"out\n");
        assert_eq!(output.stderr, b"err\n");
        assert_eq!(output.status.code(), Some(3));
    }

    #[test]
    fn a_hung_helper_is_not_waited_for() {
        let started = std::time::Instant::now();
        let error = sh("exec sleep 60", Duration::from_secs(1)).unwrap_err();
        assert_eq!(error.kind(), io::ErrorKind::TimedOut);
        assert!(started.elapsed() < Duration::from_secs(30));
    }

    #[test]
    fn a_hung_helper_is_killed_with_what_it_started() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("pid");
        // The shell exits, and what it started keeps its output open.
        let script = format!("sleep 60 & echo $! > '{}'", file.display());
        let error = sh(&script, Duration::from_secs(1)).unwrap_err();
        assert_eq!(error.kind(), io::ErrorKind::TimedOut);

        let pid = std::fs::read_to_string(&file).unwrap();
        let stat = format!("/proc/{}/stat", pid.trim());
        let gone = || std::fs::read_to_string(&stat).map_or(true, |stat| stat.contains(") Z "));
        let started = std::time::Instant::now();
        while !gone() {
            assert!(started.elapsed() < Duration::from_secs(10));
            std::thread::sleep(Duration::from_millis(10));
        }
    }
}
