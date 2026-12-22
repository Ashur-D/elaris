// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use super::{ardia::parse as ardia, firefox::parse as firefox, safari::parse as safari};
use crate::source::chromium_profile;
use std::fs;

#[test]
fn ardia_follows_main_window_order_and_excludes_private_or_orphaned_tabs() {
    let tabs = ardia(
        br#"{"windows":[{"id":"w","kind":"main","tabIds":["2","1"]},
        {"id":"p","kind":"private","tabIds":["3"]}],"tabs":[
        {"id":"1","windowId":"w","url":"https://one.test"},
        {"id":"2","windowId":"w","url":"https://two.test","customTitle":"Notes"},
        {"id":"3","windowId":"p","url":"https://private.test"},
        {"id":"4","windowId":"w","url":"https://closed.test"}]}"#,
    )
    .unwrap();
    assert_eq!(tabs.len(), 2);
    assert_eq!(tabs[0].title, "Notes");
    assert_eq!(tabs[1].url, "https://one.test/");
}

#[test]
fn dia_tabs_without_bookmarks_keep_favourites_and_split_pages_but_not_stale_sessions() {
    let home = tempfile::tempdir().unwrap();
    let data = home.path().join("User Data");
    fs::create_dir_all(data.join("Profile 7")).unwrap();
    let path = home.path().join("StorableProfileContainers.json");
    let json = r#"{"containers":[
        {"id":{"container":{"favorites":{}}},"tabs":[{"contents":[
            {"variant":{"webContent":{"_0":{"url":"https://fav.test/","title":"Favorite"}}}}]}]},
        {"id":{"container":{"window":{}},"profileID":"Profile 7"},"tabs":[{"contents":[
            {"variant":{"webContent":{"_0":{"url":"https://left.test/","title":"Left"}}}},
            {"variant":{"webContent":{"_0":{"url":"https://right.test/","title":"Right"}}}},
            {"variant":{"newTabPage":{}}}]}]},
        {"id":{"container":{"archive":{}}},"tabs":[{"contents":[
            {"variant":{"webContent":{"_0":{"url":"https://old.test/"}}}}]}]}
    ]}"#;
    fs::write(&path, json).unwrap();
    assert_eq!(dia::session(&data).unwrap(), path);
    let tabs = read_dia_export(&path).unwrap();
    assert_eq!(tabs.len(), 3);
    assert_eq!(tabs[0].kind, TabKind::Favourite);
    assert_eq!(tabs[1].title, "Left");
    assert_eq!(tabs[2].group, "Profile 7");
    fs::write(data.join("Profile 7/tabs.db"), b"").unwrap();
    assert_eq!(dia::session(&data), None);
    assert_eq!(fs::read_to_string(path).unwrap(), json);
}

#[test]
fn dia_markdown_preserves_group_names_pins_and_titles_and_only_brings_web_pages() {
    let tabs = dia::markdown(
        "# Work\n## Pinned Tabs\n- [**Rust** docs](https://docs.test/a_(b))\n## Open Tabs\n### Design\n- [Design](https://design.test)\n- [local](file:///tmp/data)\n- [internal](elaris://settings)\n- [login](https://person:password@example.test)\n- [run](javascript:alert(1))\n![Preview](https://images.test/)",
    );
    assert_eq!(tabs.len(), 2);
    assert_eq!(tabs[0].kind, TabKind::Pinned);
    assert_eq!(tabs[0].title, "Rust docs");
    assert_eq!(tabs[0].url, "https://docs.test/a_(b)");
    assert_eq!(tabs[1].kind, TabKind::Regular);
    assert_eq!(tabs[1].group, "Design");
}

#[test]
fn firefox_uses_the_current_navigation_not_closed_private_or_forward_entries() {
    let json = br#"{"windows":[{"tabs":[{"pinned":true,"index":2,"entries":[
        {"url":"https://back.test"}, {"url":"https://now.test","title":"Now"}, {"url":"https://forward.test"}]},
        {"index":0,"entries":[{"url":"https://bad.test"}]}]},
        {"isPrivate":true,"tabs":[{"entries":[{"url":"https://private.test"}]}]}],
        "_closedWindows":[{"tabs":[{"entries":[{"url":"https://closed.test"}]}]}]}"#;
    let mut bytes = b"mozLz40\0".to_vec();
    bytes.extend(lz4_flex::block::compress_prepend_size(json));
    let tabs = firefox(&bytes).unwrap();
    assert_eq!(tabs.len(), 1);
    assert_eq!(tabs[0].title, "Now");
    assert_eq!(tabs[0].kind, TabKind::Pinned);
    bytes[8..12].copy_from_slice(&u32::MAX.to_le_bytes());
    assert!(firefox(&bytes).is_err());
}

#[test]
fn chromium_uses_one_profile_and_only_the_newest_open_session_log() {
    let root = tempfile::tempdir().unwrap();
    let data = root.path();
    let profile = data.join("Profile 2");
    fs::create_dir_all(profile.join("Sessions")).unwrap();
    fs::create_dir(data.join("Default")).unwrap();
    fs::write(
        data.join("Local State"),
        r#"{"profile":{"last_used":"Profile 2"}}"#,
    )
    .unwrap();
    for file in ["Session_12", "Session_9", "Tabs_13"] {
        fs::write(profile.join("Sessions").join(file), b"").unwrap();
    }
    fs::write(data.join("Default/Bookmarks"), b"").unwrap();
    assert_eq!(chromium_profile(data), Some(profile.clone()));
    assert_eq!(crate::source::chromium_file(data, "Bookmarks"), None);
    assert_eq!(
        chromium::session(&profile),
        Some(profile.join("Sessions/Session_12"))
    );
}

#[test]
fn chromium_replays_navigation_order_pins_and_closures() {
    let mut log = b"SNSS\x03\0\0\0".to_vec();
    let mut command = |id: u8, bytes: &[u8]| {
        log.extend(((bytes.len() + 1) as u16).to_le_bytes());
        log.push(id);
        log.extend(bytes);
    };
    let pair = |a: i32, b: i32| [a.to_le_bytes(), b.to_le_bytes()].concat();
    for tab in 1..=5 {
        command(0, &pair(if tab == 4 { 2 } else { 1 }, tab));
        command(2, &pair(tab, 5 - tab));
        for index in 0..2 {
            let url = format!("https://page.test/{tab}/{index}");
            let mut page = pair(0, tab);
            page.extend(pair(index, url.len() as i32));
            page.extend(url.as_bytes());
            page.resize(page.len().next_multiple_of(4), 0);
            page.extend(1i32.to_le_bytes());
            page.extend(0x2603u16.to_le_bytes());
            let len = (page.len() - 4) as i32;
            page[..4].copy_from_slice(&len.to_le_bytes());
            command(6, &page);
        }
        command(7, &pair(tab, 0));
    }
    command(12, &pair(5, 1));
    command(16, &pair(3, 0));
    command(17, &pair(2, 0));
    command(7, &pair(1, 1));
    command(24, &[pair(1, 0), 1i32.to_le_bytes().to_vec()].concat());
    let tabs = chromium::parse(&log).unwrap();
    assert_eq!(
        tabs.iter().map(|t| t.url.as_str()).collect::<Vec<_>>(),
        [
            "https://page.test/5/0",
            "https://page.test/2/0",
            "https://page.test/1/1"
        ]
    );
    assert_eq!(tabs[0].kind, TabKind::Pinned);
    assert_eq!(tabs[0].title, "☃");
    log.pop();
    assert!(chromium::parse(&log).is_err());
}

#[test]
fn arc_keeps_favourites_pins_and_unpinned_tabs_separate() {
    let tabs = arc::tabs(br#"{"sidebar":{"containers":[{
        "topAppsContainerIDs":["top"],
        "spaces":[{"title":"Work","containerIDs":["pinned","p","unpinned","u"]}],
        "items":[{"id":"top","childrenIds":["a"]},{"id":"p","childrenIds":["b"]},{"id":"u","childrenIds":["c"]},
          {"id":"a","data":{"tab":{"savedURL":"https://a.test"}}},
          {"id":"b","data":{"tab":{"savedURL":"https://b.test"}}},
          {"id":"c","data":{"tab":{"savedURL":"https://c.test"}}}]}]}}"#).unwrap();
    assert_eq!(
        tabs.iter().map(|t| t.kind).collect::<Vec<_>>(),
        [TabKind::Favourite, TabKind::Pinned, TabKind::Regular]
    );
    assert_eq!(tabs[2].group, "Work");
}

#[test]
fn safari_uses_web_tabs_from_session_windows() {
    let tabs = safari(br#"<?xml version="1.0" encoding="UTF-8"?><plist version="1.0"><dict>
        <key>SessionWindows</key><array><dict><key>TabStates</key><array>
        <dict><key>TabURL</key><string>https://example.test/</string><key>TabTitle</key><string>Example</string></dict>
        <dict><key>TabURL</key><string>about:blank</string></dict></array></dict></array>
        </dict></plist>"#).unwrap();
    assert_eq!(tabs.len(), 1);
    assert_eq!(tabs[0].title, "Example");
}
