// SPDX-License-Identifier: GPL-3.0-only

use std::ops::Range;

use super::*;
use crate::{GrowthSpec, ScrollSpec, col, el};

#[derive(Default)]
struct Sections {
    visible: [Option<Range<usize>>; 3],
    short: bool,
}

fn view(state: &Sections, _: &mut Cx<Sections>) -> El {
    let count = if state.short { 2 } else { 100 };
    col().key("pane").w_full().h_full().scroll(ScrollSpec { stick_bottom: false }).child(
        col().w_full().key("sections").children((0..3).map(|section| {
            col().key(format!("s{section}")).w_full().growth(GrowthSpec::default())
                .virtual_rows(count, 20.0, move |_: &Sections, i| format!("s{section}-r{i}").into(),
                    |_: &Sections, _| el().w_full().h(20.0).focusable(true).fill(Color::WHITE))
                .virtual_overscan(0.5, 0.25)
                .on_visible_rows(move |s: &mut Sections, range| {
                    s.visible[section] = Some(range);
                    false
                })
        })),
    )
}

fn sections() -> Runtime<Sections> {
    let mut rt = Runtime::new(Sections::default(), view, (320.0, 200.0), Env::new(false, 1.0));
    rt.frame(0.0);
    rt.frame(1.0);
    rt.frame(0.0);
    rt
}

#[test]
fn sibling_lists_report_only_intersecting_rows_and_release_distant_windows() {
    let mut rt = sections();
    for offset in [0, 1000, 1900, 3000, 3900, 5000, 5800, 2000, 0] {
        rt.update(|_, tx| tx.scroll_to_instant("pane", 0.0, offset as f32));
        for _ in 0..4 { rt.frame(0.016); }
        let scroll = &rt.scroll.scrolls[&rt.tree.id_of_path("pane").unwrap()];
        assert_eq!(scroll.max, 5800.0);
        for section in 0..3 {
            let list = &rt.commit.virtuals[&format!("pane/sections/s{section}")];
            let top = section * 100;
            let first = (offset / 20usize).saturating_sub(top).min(100);
            let end = (offset / 20 + 10).saturating_sub(top).min(100);
            let visible = rt.state.visible[section].as_ref().unwrap();
            assert_eq!(visible.clone(), first..end, "section {section}, offset {offset}");
            for index in first..end {
                let rect = rt.presented(&format!("s{section}-r{index}")).unwrap().0;
                assert_eq!(rect[1], ((top + index) * 20 - offset) as f32);
            }
            if offset + 400 < top * 20 || offset > (top + 110) * 20 {
                assert!(list.range.is_empty(), "section {section} kept {:?} at {offset}", list.range);
            }
        }
    }
}

#[test]
fn a_keyboard_reveal_can_cross_empty_windows_and_a_filter_can_shrink_all_sections() {
    let mut rt = sections();
    rt.set_full_keyboard_access(true);
    for key in ["s2-r99", "s0-r0", "s1-r50", "s2-r99"] {
        rt.update(|_, tx| {
            tx.scroll_into_view_in("pane", key);
            tx.focus_when_shown(key, true);
        });
        rt.frame(0.0);
        rt.frame(1.0);
        rt.frame(0.0);
        assert_eq!(rt.presented_focus_key(), Some(key));
        let rect = rt.presented(key).unwrap().0;
        assert!((0.0..=180.0).contains(&rect[1]), "{key} {rect:?}");
    }
    rt.update(|s, tx| { s.short = true; tx.instant(); });
    rt.frame(0.0);
    rt.frame(0.0);
    for section in 0..3 {
        assert_eq!(rt.state.visible[section], Some(0..2));
        assert_eq!(rt.presented(&format!("s{section}-r1")).unwrap().0[1], (section * 40 + 20) as f32);
    }
}
