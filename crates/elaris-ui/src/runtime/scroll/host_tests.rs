//! Rows that join or leave a list while a trackpad pan holds it, flings it or lets it return.
use std::borrow::Cow;

use crate::el::{GrowthSpec, ScrollSpec};
use crate::{Cx, El, Env, GesturePhase, Runtime, WheelEvent, col, el, row};

const DT: f64 = 1.0 / 60.0;

struct List {
    ids: Vec<u32>,
    across: bool,
}

fn key(s: &List, i: usize) -> Cow<'_, str> {
    format!("row-{}", s.ids[i]).into()
}

/// Rows of 40 points along the axis the list scrolls.
fn view(s: &List, _: &mut Cx<List>) -> El {
    let list = if s.across {
        let rows = row().key("rows").h_full()
            .virtual_cols(s.ids.len(), 40.0, key, |_: &List, _| el().h_full().w(40.0));
        row().key("scroll").size(300.0, 300.0).scroll_x().child(rows)
    } else {
        let rows = col().key("rows").w_full().growth(GrowthSpec::default())
            .virtual_rows(s.ids.len(), 40.0, key, |_: &List, _| el().w_full().h(40.0));
        col().key("scroll").size(300.0, 300.0).scroll(ScrollSpec { stick_bottom: false }).child(rows)
    };
    col().size(300.0, 300.0).child(list)
}

/// 50 rows, so the end is 1,700 points along, scrolled to `at`.
fn list_at(at: f32, across: bool) -> Runtime<List> {
    let mut rt = Runtime::new(List { ids: (0..50).collect(), across }, view, (300.0, 300.0), Env::new(true, 2.0));
    rt.core_mut().enable_host_trackpad();
    rt.frame(0.0);
    rt.update(|s, tx| if s.across { tx.scroll_to_instant("scroll", at, 0.0) } else { tx.scroll_to_instant("scroll", 0.0, at) });
    for _ in 0..60 { rt.frame(DT); }
    rt
}

/// The fingers (or, as `momentum`, the fling after them) move the content by `by` points.
fn swipe(rt: &mut Runtime<List>, by: f32, phase: GesturePhase, momentum: bool) {
    let (dx, dy) = if rt.state.across { (by, 0.0) } else { (0.0, by) };
    rt.wheel_event(WheelEvent::new(dx, dy).at(150.0, 150.0).phase(phase).precise(true).momentum(momentum));
}

/// Where a list stands: its offset, the most it may be, and the rows in view as `(id, start)`.
#[derive(Clone, Debug)]
struct At {
    offset: f64,
    max: f64,
    rows: Vec<(u32, f32)>,
}

fn at(rt: &Runtime<List>) -> At {
    let st = rt.scroll.scrolls.values().next().expect("one viewport");
    let axis = usize::from(!rt.state.across);
    let mut rows: Vec<(u32, f32)> = rt.elements().into_iter()
        .filter(|e| !e.exiting)
        .filter_map(|e| Some((e.key.as_deref()?.strip_prefix("row-")?.parse().ok()?, e.rect[axis])))
        .filter(|&(_, start)| start > -39.5 && start < 299.5)
        .collect();
    rows.sort_by(|a, b| a.1.total_cmp(&b.1));
    let (offset, max) = if rt.state.across { (st.x.offset, st.x.max) } else { (st.offset, st.max) };
    At { offset, max, rows }
}

#[test]
fn reversing_a_stretch_scrolls_from_the_edge_on_the_first_delta() {
    for across in [false, true] {
        for (edge, outward) in [(0.0, 1.0), (1_700.0, -1.0)] {
            for frames in [0, 1, 2, 6] {
                let mut rt = list_at(edge, across);
                swipe(&mut rt, 200.0 * outward, GesturePhase::Began, false);
                if frames > 0 {
                    swipe(&mut rt, 0.0, GesturePhase::Ended, false);
                    for _ in 0..frames { rt.frame(DT); }
                }
                let edge = f64::from(edge);
                assert!((at(&rt).offset - edge) * f64::from(outward) < 0.0);
                let phase = match frames {
                    0 => GesturePhase::Moved,
                    2 => {
                        swipe(&mut rt, 0.0, GesturePhase::Began, false);
                        GesturePhase::Moved
                    }
                    _ => GesturePhase::Began,
                };
                swipe(&mut rt, -4.0 * outward, phase, false);
                let expected = edge + 4.0 * f64::from(outward);
                assert_eq!(at(&rt).offset, expected, "across {across}, edge {edge}, frames {frames}");
                rt.frame(DT);
                assert_eq!(at(&rt).offset, expected);
                swipe(&mut rt, 0.0, GesturePhase::Ended, false);
                swipe(&mut rt, -3.0 * outward, GesturePhase::Began, true);
                assert_eq!(at(&rt).offset, expected + 3.0 * f64::from(outward));
            }
        }
    }
}

#[test]
fn explicit_momentum_cannot_interrupt_an_edge_return() {
    let mut rt = list_at(0.0, false);
    swipe(&mut rt, 200.0, GesturePhase::Began, false);
    swipe(&mut rt, 0.0, GesturePhase::Ended, false);
    rt.frame(DT);
    let returning = at(&rt).offset;
    swipe(&mut rt, -4.0, GesturePhase::Began, true);
    assert_eq!(at(&rt).offset, returning);
}

/// What the pan is doing when the rows change.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Stage {
    /// Fingers down, moving the content `f32` points a frame.
    Held(f32),
    /// Fingers up, the fling moving it `f32` points a frame.
    Flung(f32),
    /// Fingers up past an edge, springing back to it.
    Returning,
}

/// Starts a pan at `from` that first moves the content by `by`, changes the rows before the
/// fourth frame, and follows the list to rest.
fn follow(across: bool, from: f32, by: f32, stage: Stage, change: impl Fn(&mut Vec<u32>)) -> Vec<At> {
    let mut rt = list_at(from, across);
    swipe(&mut rt, by, GesturePhase::Began, false);
    rt.frame(DT);
    if !matches!(stage, Stage::Held(_)) { swipe(&mut rt, 0.0, GesturePhase::Ended, false); }
    (0..120).map(|frame| {
        if frame == 3 { rt.update(|s, _| change(&mut s.ids)); }
        match stage {
            Stage::Held(by) if frame < 10 && by != 0.0 => swipe(&mut rt, by, GesturePhase::Moved, false),
            Stage::Held(_) if frame == 30 => swipe(&mut rt, 0.0, GesturePhase::Ended, false),
            Stage::Flung(by) if frame < 10 => {
                let phase = if frame == 0 { GesturePhase::Began } else { GesturePhase::Moved };
                swipe(&mut rt, by, phase, true);
            }
            Stage::Flung(_) if frame == 10 => swipe(&mut rt, 0.0, GesturePhase::Ended, true),
            _ => {}
        }
        rt.frame(DT);
        at(&rt)
    }).collect()
}

#[test]
fn rows_joining_or_leaving_above_a_pan_move_the_offset_and_nothing_in_view() {
    let cases = [
        // In the middle, short of the end, across the end, and past it by 10.5 points.
        (800.0, -10.0, Stage::Held(-4.0)),
        (1_650.0, -10.0, Stage::Held(-2.0)),
        (1_660.0, -10.0, Stage::Held(-30.0)),
        (1_700.0, -210.0, Stage::Held(0.0)),
        (1_700.0, -210.0, Stage::Returning),
        (800.0, -10.0, Stage::Flung(-20.0)),
        (1_640.0, -10.0, Stage::Flung(-3.0)),
        (1_600.0, -10.0, Stage::Flung(-30.0)),
    ];
    for across in [false, true] {
        for (from, by, stage) in cases {
            let still = follow(across, from, by, stage, |_| {});
            let joined = follow(across, from, by, stage, |ids| { ids.splice(0..0, 1_000..1_010); });
            let left = follow(across, from, by, stage, |ids| { ids.drain(0..10); });
            for (name, changed, shift) in [("joined", joined, 400.0), ("left", left, -400.0)] {
                for (frame, (a, b)) in still.iter().zip(&changed).enumerate() {
                    let shift = if frame < 3 { 0.0 } else { shift };
                    let case = format!("across {across}, from {from}, {stage:?}, {name}, frame {frame}: {b:?}, without it {a:?}");
                    assert!((b.offset - a.offset - shift).abs() < 0.05, "{case}");
                    assert!((b.max - a.max - shift).abs() < 0.05, "{case}");
                    assert_eq!(a.rows.iter().map(|r| r.0).collect::<Vec<_>>(), b.rows.iter().map(|r| r.0).collect::<Vec<_>>(), "{case}");
                    assert!(a.rows.iter().zip(&b.rows).all(|(a, b)| (a.1 - b.1).abs() <= 0.5), "{case}");
                }
            }
        }
    }
}

#[test]
fn an_end_that_comes_closer_takes_a_pan_with_it() {
    for (from, by, stage) in [(1_600.0, -10.0, Stage::Held(0.0)), (1_700.0, -210.0, Stage::Held(0.0)), (1_700.0, -210.0, Stage::Returning)] {
        let seen = follow(false, from, by, stage, |ids| ids.truncate(40));
        let past = (seen[2].offset - seen[2].max).max(0.0);
        for (frame, now) in seen.iter().enumerate().skip(3) {
            assert!(now.offset <= now.max + past + 0.05, "{from}, {stage:?}, frame {frame}: {now:?}");
        }
        let last = &seen[119];
        assert!((last.max - 1_300.0).abs() < 0.05 && (last.offset - 1_300.0).abs() < 0.05, "{from}, {stage:?}: {last:?}");
    }
}
