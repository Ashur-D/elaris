// SPDX-License-Identifier: GPL-3.0-only

//! A scroll copies most of a frame from the one before it. These scroll Elaris's own lists with
//! those copies drawn, as a release build draws them, and hold every third frame to a full paint.
//! Only a debug build can paint both ways.

#![cfg(debug_assertions)]

use elaris_core::bookmarks::BookmarkId;
use elaris_ui::{Env, Runtime};

use super::*;

/// Short enough that every list here has more rows than fit.
const SIZE: (f32, f32) = (1100.0, 560.0);

/// Scrolls the viewport keyed `list` down and back up under a resting pointer. Returns how many
/// elements the scroll drew from copies, over all its frames.
fn scroll_and_check(runtime: &mut Runtime<AppState>, list: &str, scale: f32) -> usize {
    let viewport = runtime
        .elements()
        .into_iter()
        .find(|element| element.key.as_deref() == Some(list))
        .unwrap_or_else(|| panic!("no {list}"));
    let [x, y, w, h] = viewport.rect;
    runtime.pointer_move(x + w / 2.0, y + h / 2.0);
    for _ in 0..30 {
        runtime.frame(1.0 / 60.0);
    }
    let rects = |runtime: &Runtime<AppState>| {
        let elements = runtime.elements();
        elements
            .iter()
            .map(|element| element.rect)
            .collect::<Vec<_>>()
    };
    let resting = rects(runtime);
    let (mut frames_copied, mut copied) = (0, 0);
    for step in 0..36 {
        // Parts of a pixel a frame, as a trackpad scrolls.
        let to = 6.375 * if step < 18 { step + 1 } else { 35 - step } as f32;
        runtime.update_if(|_, tx| {
            tx.scroll_to_instant(list.to_owned(), 0.0, to);
            false
        });
        runtime.frame(1.0 / 60.0);
        frames_copied += usize::from(runtime.painted_scrolled_copies() > 0);
        copied += runtime.painted_scrolled_copies();
        // Not every frame, so that copies are also made from copies.
        if step % 3 == 2 {
            assert_eq!(
                runtime.check_painted_copies(),
                None,
                "{list} at {scale}x, scrolled to {to}"
            );
        }
        if step == 17 {
            assert_ne!(rects(runtime), resting, "{list} did not scroll");
        }
    }
    // The sidebar and toolbar stand still, so only copies that the scroll moved count. Far from
    // every frame has one: by parts of a pixel, what a clip cuts around a hit repaints.
    assert!(
        frames_copied >= 12,
        "{list} at {scale}x: only {frames_copied} of 36 frames drew the scroll from copies"
    );
    copied
}

fn open(state: AppState, scale: f32) -> Runtime<AppState> {
    let mut runtime = Runtime::new(state, crate::ui::view, SIZE, Env::new(true, scale));
    runtime.set_paint_copies(true);
    for _ in 0..90 {
        runtime.frame(1.0 / 60.0);
    }
    runtime
}

fn state(route: &str) -> AppState {
    let mut state = AppState::new_in(&crate::profiles::ProfileShared::detached(), Some(route));
    // Glass needs a window behind it.
    state.settings.glass_enabled = false;
    state
}

/// The Settings page beside a list of 30 more tabs.
fn settings_and_tabs(asleep: bool) -> AppState {
    let mut state = state("elaris://settings");
    let settings = state.browser.active_tab().unwrap().id();
    for index in 0..30 {
        let address = format!("https://example.com/{index}");
        let tab = state.browser.open_tab(&address).unwrap();
        state.browser.tab_mut(tab).unwrap().asleep = asleep;
    }
    state.browser.activate_tab(settings);
    state
}

#[test]
fn settings_and_the_tab_list_scroll_from_copies_as_from_a_full_paint() {
    for scale in [1.0, 1.25, 2.0] {
        let mut runtime = open(settings_and_tabs(false), scale);
        scroll_and_check(&mut runtime, "settings-scroll", scale);
        scroll_and_check(&mut runtime, "tabs-scroll", scale);
    }
}

#[test]
fn sleeping_tabs_scroll_from_copies_as_tabs_that_are_awake_do() {
    for scale in [1.0, 1.25, 2.0] {
        let [asleep, awake] = [true, false].map(|asleep| {
            let mut runtime = open(settings_and_tabs(asleep), scale);
            scroll_and_check(&mut runtime, "tabs-scroll", scale)
        });
        // A faded row that the list's edge cuts paints whole, where the icon of another is copied.
        assert!(
            10 * asleep >= 9 * awake,
            "{asleep} elements copied at {scale}x, {awake} with the tabs awake"
        );
    }
}

#[test]
fn the_bookmarks_page_scrolls_from_copies_as_from_a_full_paint() {
    for scale in [1.0, 1.25, 2.0] {
        let mut state = state("elaris://bookmarks");
        state
            .change_bookmarks(|bookmarks| {
                for index in 0..40 {
                    let (title, url) = (
                        format!("Bookmark number {index}"),
                        format!("https://example.com/{index}"),
                    );
                    bookmarks.add_link(BookmarkId::BAR, &title, &url, index)?;
                }
                Ok(())
            })
            .unwrap();
        let mut runtime = open(state, scale);
        scroll_and_check(&mut runtime, crate::ui::BOOKMARKS_SCROLL, scale);
    }
}
