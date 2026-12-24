//! A frame's scroll step can pass the rows picked before it: the frame mounts them and draws again.

use std::collections::HashSet;

use super::*;
use crate::el::{GrowthSpec, ScrollSpec};
use crate::frame::clock::advance_by;
use crate::{GesturePhase, WheelEvent};

/// The rows whose `El::on_mount` ran.
type Told = HashSet<String>;

/// 400 rows a tenth of their estimate, windowed as tightly as an app's long lists may be.
fn view(_: &Told, _: &mut Cx<Told>) -> El {
    let row = |i: usize| el().w_full().h(20.0).on_mount(move |told: &mut Told, tx| {
        told.insert(format!("row-{i}"));
        tx.live_only();
    });
    let rows = col().key("rows").w_full().growth(GrowthSpec::default())
        .virtual_rows(400, 200.0, |_: &Told, i| format!("row-{i}").into(), move |_: &Told, i| row(i))
        .virtual_overscan(1.0, 0.4);
    col().w_full().h_full().child(
        col().key("scroll").w_full().h_full().scroll(ScrollSpec { stick_bottom: false }).child(rows),
    )
}

/// Scrolls the list in every way that outruns its rows and looks at it after each frame.
fn scroll_far(look: impl Fn(&Runtime<Told>, usize)) {
    let mut rt = Runtime::new(Told::new(), view, (300.0, 300.0), Env::new(true, 2.0));
    rt.set_trackpad_momentum(true);
    rt.frame(0.0);
    rt.update(|_, tx| tx.scroll_to_instant("scroll", 0.0, 40_000.0));
    for _ in 0..30 {
        advance_by(&mut rt, 1.0 / 60.0);
    }
    rt.pointer_move(150.0, 150.0);
    let swipe = |dy: f32, phase: GesturePhase| WheelEvent::new(0.0, dy).at(150.0, 150.0).phase(phase).precise(true);
    // A fast swipe and its fling, with one late frame, then far jumps.
    for frame in 0..60 {
        match frame {
            0 => rt.wheel_event(swipe(-150.0, GesturePhase::Began)),
            1..=6 => rt.wheel_event(swipe(-150.0, GesturePhase::Moved)),
            7 => rt.wheel_event(swipe(0.0, GesturePhase::Ended)),
            30 => rt.update(|_, tx| tx.scroll_to_instant("scroll", 0.0, 0.0)),
            40 => rt.update(|_, tx| tx.scroll_to_instant("scroll", 0.0, 12_000.0)),
            _ => {}
        }
        advance_by(&mut rt, if frame == 9 { 0.049 } else { 1.0 / 60.0 });
        look(&rt, frame);
    }
}

#[test]
fn a_moving_list_of_rows_far_under_their_estimate_keeps_its_viewport_filled() {
    scroll_far(|rt, frame| assert!(!rt.core().virtual_viewport_uncovered(), "frame {frame}"));
}

#[test]
fn rows_mounted_by_the_scroll_step_are_told_before_they_are_drawn() {
    scroll_far(|rt, frame| {
        for key in rt.elements().into_iter().filter_map(|e| e.key).filter(|key| key.starts_with("row-")) {
            assert!(rt.state.contains(&key), "{key} on frame {frame}");
        }
    });
}
