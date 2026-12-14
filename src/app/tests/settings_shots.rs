// SPDX-License-Identifier: GPL-3.0-only

//! Draws browser surfaces and reusable components to PNG for visual review.
//!
//! Ignored by default, since it needs a GPU and writes files:
//!
//! ```sh
//! ELARIS_SETTINGS_SHOTS=/some/dir cargo test --locked settings_screenshots -- --ignored
//! ```
//!
//! `./elaris shots` wraps this, adds `--only` and `--baseline`, and compares with a tolerance (see `shot_diff`).

use super::*;
use elaris_ui::render::{Gpu, Offscreen, Renderer, write_png};

/// Device scale of the captures when `ELARIS_SETTINGS_SCALE` is unset.
const DEFAULT_SCALE: f32 = 2.0;
const SIZES: [(&str, (f32, f32)); 3] = [
    ("wide", (1280.0, 860.0)),
    ("narrow", (640.0, 860.0)),
    (
        "min",
        (crate::ui::WINDOW_MIN_SIZE.0, crate::ui::WINDOW_MIN_SIZE.1),
    ),
];

/// Fractional values such as 1.25 or 1.5 exercise text measurement and pixel snapping.
fn capture_scale() -> f32 {
    std::env::var("ELARIS_SETTINGS_SCALE")
        .ok()
        .and_then(|value| value.parse().ok())
        .filter(|scale: &f32| *scale >= 1.0)
        .unwrap_or(DEFAULT_SCALE)
}
#[test]
#[ignore = "writes screenshots to $ELARIS_SETTINGS_SHOTS"]
fn settings_screenshots() {
    let dir = std::path::PathBuf::from(
        std::env::var_os("ELARIS_SETTINGS_SHOTS").expect("set ELARIS_SETTINGS_SHOTS to a folder"),
    );
    std::fs::create_dir_all(&dir).unwrap();
    let only = std::env::var("ELARIS_SETTINGS_ONLY").ok();
    let baseline = std::env::var_os("ELARIS_SHOTS_BASELINE").map(std::path::PathBuf::from);
    if let Some(path) = &baseline {
        assert_ne!(
            path.canonicalize().unwrap(),
            dir.canonicalize().unwrap(),
            "write captures outside the reference directory"
        );
    }
    let mut changes = Vec::new();
    let mut captured = 0;
    let scale = capture_scale();
    let gpu = Gpu::headless();
    for dark in [false, true] {
        for (size_name, size) in SIZES {
            for key in crate::ui::internal::settings_categories().chain([
                "search-results",
                "empty-results",
                "gallery",
                "gallery-hover",
                "gallery-focus",
                "cheatsheet",
                "tabs",
                "confirm",
                "quit",
                "peek",
                "library",
                "visits",
                "transfers",
                "private",
                "horizontal",
                "commands",
                "split",
                "folders",
                "folders-nested",
                "folders-unloaded",
                "folders-panel",
                "folders-search",
                "split-menu",
                "split-drag",
                "split-picker",
                "split-undo",
                "folders-split",
                "folders-style",
                "page-downloads",
                "page-about",
                "page-processes",
                "page-privacy",
                "page-unknown",
            ]) {
                if only.as_deref().is_some_and(|only| !key.contains(only)) {
                    continue;
                }
                let state = fixture(key);
                let mut runtime = elaris_ui::Runtime::new(
                    state,
                    if key.starts_with("gallery") {
                        crate::ui::gallery::view
                    } else {
                        crate::ui::view
                    },
                    size,
                    elaris_ui::Env::new(dark, scale),
                );
                if key.starts_with("gallery") {
                    runtime.set_system_reduced_motion(true);
                    runtime.frame(0.0);
                    runtime.update(|_, tx| match key {
                        "gallery-focus" => tx.focus(crate::ui::gallery::SECONDARY_BUTTON, true),
                        _ => tx.focus(crate::ui::gallery::SEARCH, true),
                    });
                }
                // Long enough for the layout to settle after the first measurement.
                for _ in 0..90 {
                    runtime.frame(0.016);
                }
                if key.starts_with("folders-") {
                    open_folder_panel(&mut runtime, key);
                }
                if key == "gallery-hover" {
                    let ([x, y, w, h], _) = runtime
                        .presented(crate::ui::gallery::PRIMARY_BUTTON)
                        .expect("the gallery's primary button");
                    runtime.pointer_move(x + w / 2.0, y + h / 2.0);
                    for _ in 0..30 {
                        runtime.frame(0.016);
                    }
                }
                let (width, height) = (
                    (size.0 * scale).ceil() as u32,
                    (size.1 * scale).ceil() as u32,
                );
                let mut renderer = Renderer::new(&gpu.device, elaris_ui::render::OFFSCREEN_FORMAT);
                let target = Offscreen::new(&gpu.device, width, height);
                renderer.render_runtime_to_offscreen(
                    &gpu.device,
                    &gpu.queue,
                    &target,
                    &mut runtime,
                );
                let theme = if dark { "dark" } else { "light" };
                let name = format!(
                    "{}-{size_name}-{theme}.png",
                    key.trim_start_matches("settings-")
                );
                let output = dir.join(&name);
                write_png(&output, width, height, &target.read(&gpu.device)).unwrap();
                captured += 1;
                if let Some(path) = &baseline {
                    match shot_diff::compare(&path.join(&name), &output, shot_diff::tolerance()) {
                        Ok(None) => {}
                        Ok(Some(difference)) => changes.push(format!(
                            "{name} ({} of {} pixels, up to {} levels; see {})",
                            difference.changed,
                            difference.total,
                            difference.largest,
                            output.with_extension("diff.png").display()
                        )),
                        Err(error) => panic!("cannot compare {name}: {error}"),
                    }
                }
            }
        }
    }
    assert!(captured > 0, "no matching surfaces");
    assert!(changes.is_empty(), "changed screenshots: {changes:?}");
}

fn fixture(key: &'static str) -> AppState {
    let route = match key {
        "library" => "elaris://bookmarks",
        "visits" | "confirm" => "elaris://history",
        "page-downloads" => "elaris://downloads",
        "page-about" => "elaris://about",
        "page-processes" => "elaris://processes",
        "page-privacy" => "elaris://privacy",
        "page-unknown" => "elaris://nothing-here",
        "peek" => "example.com",
        "private" | "transfers" | "horizontal" | "commands" | "folders" | "folders-nested"
        | "folders-unloaded" | "folders-panel" | "folders-search" | "folders-split"
        | "folders-style" => "elaris://newtab",
        _ => "elaris://settings",
    };
    let mut state = AppState::new(Some(route));
    // Glass over an empty offscreen target only greys the window.
    state.settings.glass_enabled = false;
    match key {
        "gallery" => state.settings_search.insert("tabs"),
        "cheatsheet" => state.shortcut_cheatsheet_open = true,
        "quit" => state.quit_confirmation = true,
        "confirm" => state.history_page.confirming = Some(crate::app::HistoryConfirm::Clear),
        "peek" => {
            state.browser.peek = Some(crate::browser::peek::PeekState {
                page: crate::tab::Tab::new(
                    crate::tab::TabId::next(),
                    "https://preview.example/".into(),
                ),
                source: state.browser.active_tab().unwrap().id(),
                origin: [120., 100.],
            })
        }
        "tabs" => {
            use crate::tab::TabSection;
            let settings = state.browser.active_tab().unwrap().id();
            for (route, section) in [
                ("elaris://history", TabSection::Pinned),
                ("elaris://bookmarks", TabSection::Favourite),
                ("elaris://about", TabSection::Favourite),
            ] {
                let id = state.browser.open_tab(route).unwrap();
                state.browser.move_tab_to(id, section, 0).unwrap();
            }
            state.browser.activate_tab(settings);
        }
        "library" | "page-downloads" | "page-about" | "page-processes" | "page-privacy"
        | "page-unknown" => (),
        "visits" => {
            state.history_page.page = Some(elaris_core::history::Page {
                entries: vec![],
                next: None,
                today: String::new(),
                yesterday: String::new(),
                next_midnight: u64::MAX,
            })
        }
        "transfers" => state.downloads_open = true,
        "private" => state.browser.private = true,
        "commands" => {
            state.open_omnibox(crate::omnibox::Mode::New);
            state.omnibox.input.insert(">");
            state.omnibox_edited();
        }
        "horizontal" => {
            state.set_tab_layout(elaris_core::settings::TabLayout::Horizontal);
            state.browser.open_tab("elaris://history").unwrap();
        }
        "split" => {
            let first = state.browser.active_tab().unwrap().id();
            let second = state.browser.open_tab("elaris://bookmarks").unwrap();
            state.browser.place_split(first, 0);
            state.browser.place_split(second, 1);
        }
        "folders" => {
            use crate::tab::TabSection;
            // A pinned folder, an open folder, and a collapsed one that still shows its active tab.
            let docs = state.browser.open_tab("elaris://history").unwrap();
            state
                .browser
                .move_tab_to(docs, TabSection::Pinned, 0)
                .unwrap();
            state.browser.create_folder(&[docs], "Docs").unwrap();
            let reading = [
                state.browser.open_tab("elaris://bookmarks").unwrap(),
                state.browser.open_tab("elaris://about").unwrap(),
            ];
            state.browser.create_folder(&reading, "Reading").unwrap();
            let work = [
                state.browser.open_tab("elaris://settings").unwrap(),
                state.browser.open_tab("elaris://downloads").unwrap(),
            ];
            let folder = state.browser.create_folder(&work, "Work").unwrap();
            state.browser.set_folder_collapsed(folder, true);
            state.browser.activate_tab(work[0]);
        }
        "folders-nested" => {
            use crate::tab::TabSection;
            // An empty pinned folder, three levels of regular folders, and an empty one inside.
            state
                .browser
                .create_empty_folder(TabSection::Pinned, None, "Later")
                .unwrap();
            let research = [
                state.browser.open_tab("elaris://bookmarks").unwrap(),
                state.browser.open_tab("elaris://about").unwrap(),
            ];
            let outer = state.browser.create_folder(&research, "Research").unwrap();
            let papers = state
                .browser
                .create_empty_folder(TabSection::Regular, Some(outer), "Papers")
                .unwrap();
            let drafts = state
                .browser
                .create_empty_folder(TabSection::Regular, Some(papers), "Drafts")
                .unwrap();
            let history = state.browser.open_tab("elaris://history").unwrap();
            state.browser.move_into_folder(&[history], drafts);
            state
                .browser
                .create_empty_folder(TabSection::Regular, Some(papers), "Empty")
                .unwrap();
            state.browser.activate_tab(history);
        }
        "folders-unloaded" => {
            // Unload All slept the folder's pages and closed it; opening it again wakes none.
            let pages = [
                state.browser.open_tab("https://mail.example.org/").unwrap(),
                state.browser.open_tab("https://news.example.com/").unwrap(),
                state.browser.open_tab("https://docs.example.net/").unwrap(),
            ];
            for tab in pages {
                let found = state.browser.tab_mut(tab).unwrap();
                found.asleep = true;
                found.title = found
                    .url
                    .trim_start_matches("https://")
                    .trim_end_matches('/')
                    .into();
            }
            state.browser.create_folder(&pages, "Inbox").unwrap();
            let newtab = state.browser.tabs()[0].id();
            state.browser.activate_tab(newtab);
        }
        "folders-panel" | "folders-search" => {
            // A closed folder with five pages, two of them asleep, used in this order.
            let pages = [
                ("https://docs.example.net/guide", "Getting started guide"),
                ("https://mail.example.org/inbox", "Inbox"),
                ("https://news.example.com/", "Morning news"),
                ("https://docs.example.net/api", "API reference"),
                ("https://board.example.io/sprint", "Sprint board"),
            ]
            .map(|(url, title)| {
                let tab = state.browser.open_tab(url).unwrap();
                state.browser.tab_mut(tab).unwrap().title = title.into();
                tab
            });
            for tab in [pages[2], pages[3]] {
                state.browser.tab_mut(tab).unwrap().asleep = true;
            }
            let folder = state.browser.create_folder(&pages, "Research").unwrap();
            state.browser.set_folder_collapsed(folder, true);
            for tab in [pages[3], pages[2], pages[4], pages[0], pages[1]] {
                state.browser.activate_tab(tab);
            }
            let newtab = state.browser.tabs()[0].id();
            state.browser.activate_tab(newtab);
        }
        "split-menu" | "split-drag" | "split-undo" => {
            use crate::browser::split::{PaneDrop, Split};
            let first = state.browser.active_tab().unwrap().id();
            let second = state.browser.open_tab("elaris://bookmarks").unwrap();
            let third = state.browser.open_tab("elaris://history").unwrap();
            state.set_split_view_limit(3);
            state.browser.split = Split::of(&[first, second, third], 0.5);
            state.browser.activate_tab(second);
            match key {
                "split-menu" => state.pane_menu = Some(second),
                "split-drag" => {
                    state.pane_drag = Some(crate::ui::viewport::PaneDrag {
                        from: 2,
                        tab: third,
                        target: Some((0, PaneDrop::Before)),
                        onto: Some(first),
                    });
                    state.pane_drag_card.set([300.0, 500.0]);
                }
                _ => {
                    let toast = crate::toast::Toast::new("Removed from split")
                        .icon(&crate::ui::icons::SPLIT_VIEW)
                        .action("Undo", |_, _| {});
                    state.toasts.show(&mut elaris_ui::Tx::default(), toast);
                }
            }
        }
        "folders-split" => {
            use crate::browser::split::{MAX_PANES, Split};
            use crate::tab::TabSection;
            // A three-pane split with a row below, inside a subfolder, beside an empty folder.
            let tabs = [
                state.browser.open_tab("elaris://bookmarks").unwrap(),
                state.browser.open_tab("elaris://history").unwrap(),
                state.browser.open_tab("elaris://about").unwrap(),
            ];
            let outer = state.browser.create_folder(&tabs, "Project").unwrap();
            let inner = state
                .browser
                .create_empty_folder(TabSection::Regular, Some(outer), "Side by side")
                .unwrap();
            state.browser.move_into_folder(&tabs, inner);
            state
                .browser
                .create_empty_folder(TabSection::Regular, None, "Later")
                .unwrap();
            state.set_split_view_limit(3);
            let mut split = Split::of(&tabs, 0.5).unwrap();
            let mut rows = [0; MAX_PANES];
            rows[2] = 1;
            split.rows = Some(rows);
            state.browser.split = Some(split);
            state.browser.activate_tab(tabs[1]);
        }
        "folders-style" => {
            use crate::tab::TabSection;
            use elaris_session::folder_style::{FolderColor, FolderIcon};
            // Each mix of icon and colour, nested, with the picker open on the coloured folder.
            let mail = state.browser.open_tab("elaris://history").unwrap();
            state
                .browser
                .move_tab_to(mail, TabSection::Pinned, 0)
                .unwrap();
            let pinned = state.browser.create_folder(&[mail], "Inbox").unwrap();
            state
                .browser
                .set_folder_icon(pinned, Some(FolderIcon::Home));
            let work = [
                state.browser.open_tab("elaris://bookmarks").unwrap(),
                state.browser.open_tab("elaris://about").unwrap(),
            ];
            let outer = state.browser.create_folder(&work, "Work").unwrap();
            state.browser.set_folder_icon(outer, Some(FolderIcon::Work));
            state
                .browser
                .set_folder_color(outer, Some(FolderColor::Blue));
            let dev = state
                .browser
                .create_empty_folder(TabSection::Regular, Some(outer), "Dev")
                .unwrap();
            state.browser.set_folder_color(dev, Some(FolderColor::Teal));
            state
                .browser
                .create_empty_folder(TabSection::Regular, None, "Later")
                .unwrap();
            state.folder_style_picker = Some((dev, elaris_ui::PointerPress { x: 140.0, y: 160.0 }));
        }
        "split-picker" => {
            let first = state.browser.active_tab().unwrap().id();
            state.browser.open_tab("elaris://bookmarks").unwrap();
            state.browser.open_tab("elaris://history").unwrap();
            state.browser.activate_tab(first);
            state.begin_split_picker(first, 1);
        }
        "search-results" => state.settings_search.text = "tab".into(),
        "empty-results" => state.settings_search.text = "zzzz".into(),
        _ => state.page_category = Some(key),
    }
    state
}

/// Opens the "Research" folder's panel: by resting the pointer on it, or from its menu with a
/// query typed.
fn open_folder_panel(runtime: &mut elaris_ui::Runtime<AppState>, key: &str) {
    let Some(folder) = runtime
        .state
        .browser
        .folders()
        .iter()
        .find(|folder| folder.name == "Research")
        .map(|folder| folder.id)
    else {
        return;
    };
    if key == "folders-search" {
        runtime.update(move |state, tx| crate::ui::search_folder(state, folder, tx));
        runtime.frame(0.016);
        runtime.key(elaris_ui::KeyEvent {
            key: elaris_ui::Key::Text("docs".into()),
            mods: elaris_ui::Mods::default(),
        });
    } else {
        let ([x, y, w, h], _) = runtime
            .presented(&format!("folder-{}", folder.raw()))
            .unwrap();
        runtime.pointer_move(x + w / 2.0, y + h / 2.0);
    }
    for _ in 0..60 {
        runtime.frame(0.016);
        // Only the panel's poll: the app's would open the new tab's address field.
        runtime.update(|state, tx| {
            crate::ui::poll_folder_panel(state, tx.clock(), tx);
        });
    }
}
