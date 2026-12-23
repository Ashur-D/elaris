//! White-box runtime tests for `El::virtual_sticky_headers`:
//! `CommitKind::Remount` fast path, pinned-header reuse, and `PaintKeep` / `PaintShift` parity.
use std::borrow::Cow;
use std::cell::{Cell, RefCell};

use super::*;
use crate::{Cx, Env, GrowthSpec, Runtime, ScrollSpec, col, oklch, row, text};

thread_local! {
    static STICKY_VIEWS: Cell<u32> = const { Cell::new(0) };
    static STICKY_BUILT: RefCell<Vec<usize>> = const { RefCell::new(Vec::new()) };
}

fn sticky_remount_view(_: &(), _: &mut Cx<()>) -> El {
    STICKY_VIEWS.set(STICKY_VIEWS.get() + 1);
    col().w_full().h_full().child(
        col()
            .key("scroll")
            .w(320.0)
            .h(200.0)
            .scroll(ScrollSpec { stick_bottom: false })
            .child(
                col()
                    .key("rows")
                    .w_full()
                    .px(8.0)
                    .growth(GrowthSpec::default())
                    .virtual_rows(
                        300,
                        24.0,
                        |_: &(), i| Cow::Owned(format!("r{i}")),
                        |_: &(), i| {
                            STICKY_BUILT.with_borrow_mut(|b| b.push(i));
                            if i % 100 == 0 {
                                row()
                                    .w_full()
                                    .h(30.0)
                                    .fill(oklch(0.26, 0.02, 260.0))
                                    .sticky_top(0.0)
                                    .child(text(format!("Section {}", i / 100)))
                            } else {
                                row()
                                    .w_full()
                                    .h(24.0)
                                    .fill(oklch(0.18, 0.01, 260.0))
                                    .child(text(format!("Row {i}")))
                            }
                        },
                    )
                    .virtual_sticky_headers([0, 100, 200])
                    .virtual_overscan(0.5, 0.25),
            ),
    )
}

fn shown_elements<S>(rt: &Runtime<S>) -> Vec<(String, [i32; 4], Option<String>)> {
    let mut out: Vec<_> = rt
        .elements()
        .into_iter()
        .filter(|e| e.visible[2] > 0.0 && e.visible[3] > 0.0 && !e.virtual_extent)
        .map(|e| (e.path, e.rect.map(|x| (x * 100.0).round() as i32), e.text))
        .collect();
    out.sort_by(|a, b| a.0.cmp(&b.0));
    out
}

#[test]
fn kept_virtual_row_enters_and_leaves_flow_without_moving_its_neighbours() {
    fn view(keep: &Option<usize>, _: &mut Cx<Option<usize>>) -> El {
        col().key("scroll").w_full().h_full().scroll(ScrollSpec { stick_bottom: false }).child(
            col().key("rows").w_full().px(8.0).gap(4.0).growth(GrowthSpec::default())
                .virtual_rows(200, 20.0, |_: &Option<usize>, i| format!("r{i}").into(), |_: &Option<usize>, _| row().w_full().h(20.0))
                .virtual_overscan(0.5, 0.25)
                .virtual_sticky_headers([0, 100])
                .virtual_keep_row(*keep),
        )
    }
    let make = |keep| Runtime::new(keep, view, (320.0, 200.0), Env::new(false, 1.0));
    let mut saved = make(Some(30));
    let mut plain = make(None);
    for rt in [&mut saved, &mut plain] {
        rt.frame(0.0);
        rt.frame(1.0);
    }
    let rebuilds = saved.stats.rebuilds;
    let mut seen_in_flow = false;
    for dy in [-72.0; 22].into_iter().chain([72.0; 22]) {
        for rt in [&mut saved, &mut plain] {
            rt.wheel(160.0, 100.0, dy);
            rt.frame(1.0 / 60.0);
        }
        assert_eq!(shown_elements(&saved), shown_elements(&plain));
        let list = &saved.commit.virtuals["scroll/rows"];
        seen_in_flow |= list.range.contains(&30);
        let row = saved.presented("r30").expect("the held row stays mounted").0;
        let scroll = saved.scroll.scrolls.values().next().unwrap();
        assert_eq!(scroll.max, plain.scroll.scrolls.values().next().unwrap().max);
        assert!((row[1] + scroll.offset as f32 - 30.0 * 24.0).abs() < 0.5, "held {row:?}, offset {}", scroll.offset);
        assert_eq!([row[0], row[2]], [8.0, 304.0]);
    }
    assert!(seen_in_flow);
    assert_eq!(saved.stats.rebuilds, rebuilds);
    saved.update(|keep, _| *keep = None);
    saved.frame(1.0);
    assert!(saved.presented("r30").is_none());
    assert_eq!(shown_elements(&saved), shown_elements(&plain));
}

#[test]
fn virtual_sticky_headers_use_remount_fast_path_and_reuse_pinned_header() {
    let mut rt = Runtime::new((), sticky_remount_view, (320.0, 200.0), Env::new(true, 1.0));
    let mut full = Runtime::new((), sticky_remount_view, (320.0, 200.0), Env::new(true, 1.0));
    rt.frame(0.0);
    full.frame(0.0);
    while rt.frame(1.0 / 120.0) {}
    while full.frame(1.0 / 120.0) {}

    let list_path = "#0/scroll/rows";
    let initial_rebuilds = rt.stats.rebuilds;
    let mut steady_pinned_remounts = 0u32;
    let mut saw_sec0_pinned = false;
    let mut saw_sec1_pinned = false;

    // Scroll down across section 0 into section 1 (40 steps * 80pt = 3200pt).
    for step in 0..40 {
        let views0 = STICKY_VIEWS.get();
        STICKY_BUILT.with_borrow_mut(Vec::clear);
        let remounts0 = rt.stats.remounts;
        let was_pinned = rt.commit.virtuals[list_path].pinned_header;

        rt.wheel(160.0, 100.0, -80.0);
        rt.frame(1.0 / 120.0);

        assert_eq!(STICKY_VIEWS.get() - views0, 0, "down step {step}: scroll must not re-run view");
        assert_eq!(rt.stats.rebuilds, initial_rebuilds, "down step {step}: must stay on Remount fast path");
        let built = STICKY_BUILT.with_borrow_mut(std::mem::take);
        let v = &rt.commit.virtuals[list_path];
        if v.pinned_header == Some(0) {
            saw_sec0_pinned = true;
        }
        if v.pinned_header == Some(100) {
            saw_sec1_pinned = true;
        }
        if rt.stats.remounts > remounts0
            && let Some(pinned) = was_pinned
            && was_pinned == v.pinned_header
        {
            steady_pinned_remounts += 1;
            assert!(
                !built.contains(&pinned),
                "down step {step}: staying pinned header {pinned} must move in place without rebuilding (built={built:?})"
            );
        }

        // Reference runtime forces a full rebuild; visible elements and rects must match identically.
        full.commit.set_reuse_scale(f32::NAN);
        full.wheel(160.0, 100.0, -80.0);
        full.frame(1.0 / 120.0);
        assert_eq!(shown_elements(&rt), shown_elements(&full), "down step {step}: remount vs rebuild parity");
    }

    assert!(saw_sec0_pinned, "must have pinned header 0 out-of-window");
    assert!(saw_sec1_pinned, "must have pinned header 100 out-of-window");
    assert!(steady_pinned_remounts >= 5, "expected steady pinned remounts, got {steady_pinned_remounts}");
    assert!(rt.stats.remounts >= 10, "expected virtual remounts, got {}", rt.stats.remounts);

    // Scroll all the way back up to offset 0, still without a single view rebuild.
    for step in 0..40 {
        let views0 = STICKY_VIEWS.get();
        rt.wheel(160.0, 100.0, 80.0);
        rt.frame(1.0 / 120.0);
        assert_eq!(STICKY_VIEWS.get() - views0, 0, "up step {step}: scroll up must not re-run view");
        assert_eq!(rt.stats.rebuilds, initial_rebuilds, "up step {step}: must stay on Remount fast path");

        full.commit.set_reuse_scale(f32::NAN);
        full.wheel(160.0, 100.0, 80.0);
        full.frame(1.0 / 120.0);
        assert_eq!(shown_elements(&rt), shown_elements(&full), "up step {step}: remount vs rebuild parity");
    }
    assert_eq!(rt.commit.virtuals[list_path].pinned_header, None, "back at top, header 0 is in range");
}

#[test]
fn virtual_sticky_headers_paint_keep_and_shift_are_bit_exact() {
    let mut rt = Runtime::new((), sticky_remount_view, (320.0, 200.0), Env::new(true, 1.0));
    rt.set_paint_keep_strict(true);
    rt.frame(0.0);
    while rt.frame(1.0 / 120.0) {}

    // Exercise small and large scroll steps through pinned, push-out, section switch, and return.
    for delta in [-15.0, -15.0, -300.0, -300.0, -15.0, -15.0, -1750.0, -10.0, -10.0, -10.0, -300.0, 300.0, 10.0, 10.0, 1750.0, 600.0] {
        rt.wheel(160.0, 100.0, delta);
        rt.frame(1.0 / 120.0);
    }
    assert_eq!(rt.paint_keep_mismatches(), 0, "PaintKeep / PaintShift check mismatches");

    // Also exercise actual PaintKeep/PaintShift copies (not just debug verify).
    let mut copy_rt = Runtime::new((), sticky_remount_view, (320.0, 200.0), Env::new(true, 1.0));
    let mut fresh_rt = Runtime::new((), sticky_remount_view, (320.0, 200.0), Env::new(true, 1.0));
    copy_rt.core_mut().paint.keep_mut().force_copy = true;
    copy_rt.frame(0.0);
    fresh_rt.frame(0.0);
    while copy_rt.frame(1.0 / 120.0) {}
    while fresh_rt.frame(1.0 / 120.0) {}
    for step in 0..12 {
        fresh_rt.core_mut().paint.keep_mut().off_once = true;
        copy_rt.wheel(160.0, 100.0, -40.0);
        fresh_rt.wheel(160.0, 100.0, -40.0);
        copy_rt.frame(1.0 / 120.0);
        fresh_rt.frame(1.0 / 120.0);
        assert_eq!(copy_rt.instances.len(), fresh_rt.instances.len(), "step {step}: instance count parity");
        assert_eq!(shown_elements(&copy_rt), shown_elements(&fresh_rt), "step {step}: drawn rects parity");
    }
}
