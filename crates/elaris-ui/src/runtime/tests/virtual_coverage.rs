//! A frame's scroll step can pass the rows picked before it: the frame mounts them and draws again.

use std::collections::HashSet;

use super::*;
use crate::el::{GrowthSpec, ScrollSpec};
use crate::frame::clock::advance_by;
use crate::{GesturePhase, Live, WheelEvent};

/// The mounted rows whose `El::on_mount` ran.
type Told = HashSet<String>;

/// Every mounted row was told. Forgets the others, which have to be told again when they are back.
#[track_caller]
fn assert_told<S: 'static>(rt: &mut Runtime<S>, told: fn(&mut S) -> &mut Told, case: &str) {
    let mounted: Told = rt.elements().into_iter().filter_map(|e| e.key).filter(|key| key.starts_with("row-")).collect();
    let told = told(&mut rt.state);
    told.retain(|key| mounted.contains(key));
    assert_eq!(*told, mounted, "{case}");
}

fn view(_: &Told, _: &mut Cx<Told>) -> El {
    list(TIGHT, |_: &Told, i| el().w_full().h(20.0).on_mount(move |told: &mut Told, tx| {
        told.insert(format!("row-{i}"));
        tx.live_only();
    }))
}

/// As tightly as an app's long lists may be windowed.
const TIGHT: f32 = 0.4;

/// 400 rows a tenth of their estimate, windowed a viewport ahead once less than `edge` is left.
fn list<S: 'static>(edge: f32, row: impl Fn(&S, usize) -> El + 'static) -> El {
    let rows = col().key("rows").w_full().growth(GrowthSpec::default())
        .virtual_rows(400, 200.0, |_: &S, i| format!("row-{i}").into(), row)
        .virtual_overscan(1.0, edge);
    col().w_full().h_full().child(
        col().key("scroll").w_full().h_full().scroll(ScrollSpec { stick_bottom: false }).child(rows),
    )
}

/// Scrolls the list in every way that outruns its rows and looks at it after each frame.
fn scroll_far<S: 'static>(state: S, view: fn(&S, &mut Cx<S>) -> El, mut look: impl FnMut(&mut Runtime<S>, usize)) {
    let mut rt = Runtime::new(state, view, (300.0, 300.0), Env::new(true, 2.0));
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
        look(&mut rt, frame);
    }
}

#[test]
fn a_moving_list_of_rows_far_under_their_estimate_keeps_its_viewport_filled() {
    scroll_far(Told::new(), view, |rt, frame| assert!(!rt.core().virtual_viewport_uncovered(), "frame {frame}"));
}

#[test]
fn rows_mounted_by_the_scroll_step_are_told_before_they_are_drawn() {
    scroll_far(Told::new(), view, |rt, frame| {
        assert_told(rt, |told| told, &format!("frame {frame}"));
    });
}

/// The rows told, how tall they are, and where the next one to be told scrolls the list.
struct Jumping { told: Told, height: f32, jump: Option<f32> }

#[test]
fn rows_a_newly_mounted_row_scrolls_to_are_told_before_they_are_drawn() {
    // No rows are kept ready past the viewport, so the fling's own step is what uncovers new ones.
    fn view(_: &Jumping, _: &mut Cx<Jumping>) -> El {
        list(0.0, |state: &Jumping, i| el().w_full().h(state.height).on_mount(move |state: &mut Jumping, tx| {
            state.told.insert(format!("row-{i}"));
            if let Some(y) = state.jump.take() { tx.scroll_to_instant("scroll", 0.0, y); }
            tx.live_only();
        }))
    }
    // The fling's step mounts the row that jumps.
    for after in 6..24 {
        scroll_far(Jumping { told: Told::new(), height: 20.0, jump: None }, view, |rt, frame| {
            assert_told(rt, |state| &mut state.told, &format!("a jump after frame {after}, frame {frame}"));
            if frame == after { rt.state.jump = Some(0.0); }
        });
    }
    // A scroll request mounts it, and rows as tall as their estimate fill the viewport it jumps to.
    let mut rt = Runtime::new(Jumping { told: Told::new(), height: 200.0, jump: None }, view, (300.0, 300.0), Env::new(true, 2.0));
    for _ in 0..30 {
        rt.frame(1.0 / 120.0);
    }
    // Nothing the view reads changes, so no commit mounts rows ahead of the request.
    rt.update_if(|state, tx| {
        state.jump = Some(40_000.0);
        tx.scroll_to_instant("scroll", 0.0, 12_000.0);
        false
    });
    rt.frame(1.0 / 120.0);
    assert_eq!(rt.state.jump, None);
    assert_told(&mut rt, |state| &mut state.told, "a jump from a scroll request");
}

/// How many rows were mounted, and a value they set as they are.
struct Counted { mounted: usize, shown: Live<f32> }

#[test]
fn a_value_rows_set_as_the_scroll_step_mounts_them_shows_in_that_frame() {
    fn view(state: &Counted, _: &mut Cx<Counted>) -> El {
        let rows = list(TIGHT, |_: &Counted, _| el().w_full().h(20.0).on_mount(|state: &mut Counted, tx| {
            state.mounted += 1;
            state.shown.set(1.0 / (state.mounted + 1) as f32);
            tx.live_only();
        }));
        col().key("shown").w_full().h_full().live_opacity(&state.shown).child(rows)
    }
    scroll_far(Counted { mounted: 0, shown: Live::new(1.0) }, view, |rt, frame| {
        let id = rt.tree.nodes.iter().find(|n| n.named("shown")).unwrap().id;
        assert_eq!(rt.scene.get(id, prop::OPACITY), Some(rt.state.shown.get()), "frame {frame}");
    });
}
