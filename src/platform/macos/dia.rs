// SPDX-License-Identifier: GPL-3.0-only

use std::io::Read;
use std::process::{Command, Stdio};
use std::time::Duration;

use elaris_bookmark_import::{OpenTab, TabKind};
use elaris_ui::{MessageButton, MessageDialog};
use serde_json::Value;

pub(crate) fn confirm() -> bool {
    MessageDialog::info("Bring over open Dia tabs?")
        .detail("Close any private Dia windows first. Dia shares tabs from all open windows and profiles, including private ones. Elaris will open Dia if needed.")
        .button(MessageButton::default_action("Import Open Tabs"))
        .button(MessageButton::cancel("Skip Tabs"))
        .show() == Some(0)
}

pub(crate) fn open_tabs() -> Option<Vec<OpenTab>> {
    run("readTabs(Application('company.thebrowser.dia'))")
}

fn run(script: &str) -> Option<Vec<OpenTab>> {
    const LIMIT: u64 = 16 * 1024 * 1024;
    let mut child = Command::new("/usr/bin/osascript")
        .args([
            "-l",
            "JavaScript",
            "-e",
            include_str!("dia.js"),
            "-e",
            script,
        ])
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .ok()?;
    let stdout = child.stdout.take()?;
    let (send, receive) = std::sync::mpsc::channel();
    let bytes = std::thread::scope(|scope| {
        scope.spawn(move || {
            let mut bytes = Vec::new();
            let result = stdout
                .take(LIMIT + 1)
                .read_to_end(&mut bytes)
                .ok()
                .filter(|&size| size <= LIMIT as usize)
                .map(|_| bytes);
            let _ = send.send(result);
        });
        let result = receive.recv_timeout(Duration::from_secs(60)).ok().flatten();
        if result.is_none() {
            let _ = child.kill();
        }
        if !child.wait().ok()?.success() {
            return None;
        }
        result
    })?;
    parse(&bytes)
}

fn parse(bytes: &[u8]) -> Option<Vec<OpenTab>> {
    let rows: Vec<Value> = serde_json::from_slice(bytes).ok()?;
    Some(
        rows.iter()
            .filter_map(|row| {
                let kind = if row["pinned"] == true {
                    TabKind::Pinned
                } else {
                    TabKind::Regular
                };
                let mut tab = OpenTab::new(
                    row["url"].as_str()?,
                    row["title"].as_str().unwrap_or_default(),
                    kind,
                    row["profile"].as_str().unwrap_or_default(),
                )?;
                tab.window = row["window"].as_str().unwrap_or_default().to_owned();
                Some(tab)
            })
            .collect(),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dia_script_launches_if_needed_and_reads_each_tab_id_once() {
        let tabs = run(r#"
            let launched = false;
            const tab = id => ({properties: () => ({id, url:"https://page.test", ispinned:true})});
            const profile = {name: () => "Work", tabs: () => [tab("a"), tab("b")]};
            const win = {profiles: () => [profile]};
            readTabs({running: () => false, launch: () => { launched = true; },
                      windows: () => launched ? [win, win] : []})
        "#)
        .unwrap();
        assert_eq!(tabs.len(), 2);
        assert_eq!(tabs[0].folders[0].name, "Work");
        assert_eq!(tabs[0].kind, TabKind::Pinned);
    }

    #[test]
    fn dia_automation_keeps_pins_and_profile_names_but_not_local_pages() {
        let tabs = parse(br#"[{"url":"https://pin.test","title":"Pin","pinned":true,"profile":"Work"},
            {"url":"dia://settings"},{"url":"file:///tmp/private"},{"url":"https://regular.test"}]"#).unwrap();
        assert_eq!(tabs.len(), 2);
        assert_eq!(tabs[0].kind, TabKind::Pinned);
        assert_eq!(tabs[0].folders[0].name, "Work");
        assert_eq!(tabs[1].kind, TabKind::Regular);
        assert!(parse(b"not JSON").is_none());
    }
}
