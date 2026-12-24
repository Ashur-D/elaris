//! Glyph pages recycled in the middle of a frame, and glyphs no page had room for.

use super::*;
use crate::render::cpu_boot;
use crate::{Color, Cx, El, Env, Icon, LiveText, Runtime, ScrollSpec, TextStyle, col, el, icon, row, text};

const DT: f64 = 1.0 / 60.0;
const SIZE: (u32, u32) = (300, 400);
/// The rows above the ones on screen, which get a badge while they are out of view.
const ABOVE: usize = 12;

/// A drawing whose mask fills its canvas.
const fn block(name: &'static str) -> Icon {
    Icon { name, view: 16.0, body: r#"<rect x="0" y="0" width="16" height="16" fill="currentColor"/>"# }
}
static FILL: Icon = block("atlas-fill");
static MORE_FILL: Icon = block("atlas-more-fill");
static BADGE: Icon = block("atlas-badge");
static DOT: Icon =
    Icon { name: "atlas-dot", view: 16.0, body: r#"<rect x="0" y="0" width="1" height="1" fill="currentColor"/>"# };

struct Titles {
    head: &'static str,
    burst: LiveText,
    badges: bool,
}

/// A heading, a big letter that can appear without a commit, and a list of titles.
fn titles(s: &Titles, _: &mut Cx<Titles>) -> El {
    let rows = (0..60).map(|i| {
        let mut r = row().key(format!("t{i}")).w_full().h(if i < ABOVE { 74.0 } else { 28.0 }).gap(6.0).center_y();
        if s.badges && i < ABOVE {
            r = r.child(icon(&BADGE, 60.0 + i as f32).color(Color::WHITE));
        }
        r.child(el().size(16.0, 16.0).fill(Color { r: 0.5, g: 0.5, b: 0.5, a: 1.0 }))
            .child(text(format!("tab number {i}")).font(TextStyle::new(13.0, 400.0)).color(Color::WHITE))
    });
    col()
        .w_full()
        .h_full()
        .fill(Color::BLACK)
        .child(text(s.head).key("head").h(24.0).font(TextStyle::new(17.0, 600.0)).color(Color::WHITE))
        .child(text("").key("burst").size(130.0, 110.0).font(TextStyle::new(100.0, 700.0)).color(Color::WHITE).live_text(&s.burst))
        .child(col().key("list").w_full().h(266.0).scroll(ScrollSpec { stick_bottom: false }).children(rows))
}

/// The same window three times: one counts what a copy would get wrong, one copies, and one
/// paints everything.
struct Three {
    rts: [Runtime<Titles>; 3],
    began: u64,
}

impl Three {
    /// The titles on screen draw from the first glyph page and the heading from the second. Both
    /// pages are full.
    fn with_full_pages() -> Self {
        let make = || {
            let state = Titles { head: "", burst: LiveText::new(""), badges: false };
            let mut rt = Runtime::new(state, titles, (SIZE.0 as f32, SIZE.1 as f32), Env::new(true, 1.0));
            rt.set_wheel_glide(false);
            rt
        };
        let mut three = Three { rts: [make(), make(), make()], began: 0 };
        three.rts[0].core_mut().paint.keep.allow_check_mismatch = true;
        three.rts[1].core_mut().paint.keep.force_copy = true;
        three.frame();
        three.frame();
        three.each(|rt| rt.wheel(150.0, 300.0, -(ABOVE as f32 * 74.0 + 28.0)));
        three.frame();
        three.each(|rt| rt.update(|s, _| s.badges = true));
        three.frame();
        let began = three.rts[2].core().text.atlas.resets();
        three.began = began;
        three.each(|rt| {
            let ts = &mut rt.core_mut().text;
            assert_eq!((ts.atlas.page_count(), ts.atlas.resets()), (1, began), "the badges are out of view");
            for px in (900..1001).rev() {
                if ts.atlas.page_count() > 1 { break; }
                assert!(ts.icon_quad(&FILL, px, [0.0, 0.0]).is_some());
            }
        });
        three.each(|rt| rt.update(|s, _| s.head = "HEADQWXZ"));
        three.frame();
        three.each(|rt| {
            let ts = &mut rt.core_mut().text;
            for px in [1000, 990] { assert!(ts.icon_quad(&MORE_FILL, px, [0.0, 0.0]).is_some()); }
            assert_eq!((ts.atlas.page_count(), ts.atlas.resets()), (2, began));
            let rows = [ts.atlas.page_rows(0), ts.atlas.page_rows(1)];
            assert!(rows.iter().all(|&r| r > 1990), "both pages are full: {rows:?}");
        });
        for _ in 0..3 { three.frame(); }
        assert_eq!(three.recycled(), [0; 3], "nothing is recycled at rest");
        assert_eq!(three.wrong_pixels(), 0);
        assert!(three.rts[1].core().paint.keep.last_kept > 20, "the titles are copied");
        three
    }

    fn each(&mut self, act: impl FnMut(&mut Runtime<Titles>)) {
        self.rts.iter_mut().for_each(act);
    }

    fn frame(&mut self) {
        self.rts[2].core_mut().paint.keep.off_once = true;
        self.each(|rt| {
            rt.frame(DT);
        });
    }

    fn recycled(&self) -> [u64; 3] {
        self.rts.each_ref().map(|rt| rt.core().text.atlas.resets() - self.began)
    }

    /// Pixels the copying window shows unlike the one that paints everything.
    fn wrong_pixels(&self) -> usize {
        let drawn = |rt: &Runtime<Titles>| {
            let core = rt.core();
            let mut px = vec![0u8; (SIZE.0 * SIZE.1 * 4) as usize];
            let scene = cpu_boot::Scene::new(&core.instances, &core.text.atlas, &core.images, SIZE, [0.0, 0.0, 0.0, 1.0]);
            cpu_boot::paint(&scene, &mut cpu_boot::Target::new(&mut px, SIZE.0, SIZE.1), 1).expect("the CPU paints it");
            px
        };
        let (copied, fresh) = (drawn(&self.rts[1]), drawn(&self.rts[2]));
        copied.as_chunks::<4>().0.iter().zip(fresh.as_chunks::<4>().0).filter(|(a, b)| a != b).count()
    }

    /// The next frame takes the first page for a new mask, and shows what a fresh paint does.
    #[track_caller]
    fn check_recycled(mut self) {
        for frame in 0..3 {
            self.frame();
            assert_eq!(self.recycled(), [1; 3], "frame {frame}: one page is recycled");
            assert_eq!(self.wrong_pixels(), 0, "frame {frame}");
        }
        assert_eq!(self.rts[0].paint_keep_mismatches(), 0, "the check stops where a copy does");
        assert!(self.rts[1].core().paint.keep.last_kept > 20, "the titles are copied again");
    }
}

#[test]
fn rows_that_scroll_show_their_letters_when_a_new_icon_takes_their_page() {
    let mut three = Three::with_full_pages();
    three.each(|rt| rt.wheel(150.0, 300.0, 40.0));
    three.check_recycled();
}

#[test]
fn rows_at_rest_show_their_letters_when_a_text_above_takes_their_page() {
    let mut three = Three::with_full_pages();
    three.each(|rt| assert!(rt.state.burst.set("W")));
    three.check_recycled();
}

fn glyphs<S: 'static>(rt: &Runtime<S>) -> usize {
    rt.core().instances.iter().filter(|q| q.params[1] == KIND_GLYPH).count()
}

#[test]
fn transient_atlas_miss_schedules_immediate_recovery_wake_and_recovers_next_frame() {
    fn view(shown: &bool, _: &mut Cx<bool>) -> El {
        let root = col().w_full().h_full();
        if !shown { return root; }
        root.children((0..8u32).map(|p| {
            icon(&DOT, (32 + p) as f32).key(format!("anchor-{p}")).color(Color::WHITE).absolute(p as f32 * 44.0, 0.0)
        }))
        .child(text("MMMM").key("target").font(TextStyle::new(120.0, 400.0)).color(Color::WHITE).absolute(0.0, 80.0))
    }
    let mut rt = Runtime::new(false, view, (1200.0, 1200.0), Env::new(true, 1.0));
    rt.frame(0.0);

    // Every page holds a small icon this window draws and four large ones it doesn't.
    let ts = &mut rt.core_mut().text;
    for p in 0..8u32 {
        for px in [32 + p, 1000 + p, 960 + p, 1020 + p, 990 + p] {
            let quad = ts.icon_quad(&DOT, px, [0.0, 0.0]).expect("room on the page");
            assert_eq!(quad.atlas_page(), p as usize, "icon {px}");
        }
    }
    assert_eq!((ts.atlas.page_count(), ts.atlas.resets(), ts.atlas.missed()), (8, 0, 0));

    rt.update(|shown, tx| {
        *shown = true;
        tx.instant();
    });
    assert!(!rt.frame(DT), "a still view doesn't animate");
    assert!(rt.core().text.atlas.missed_this_frame());
    assert_eq!(glyphs(&rt), 8, "the letters found no room");
    assert!(rt.wake_deadline().is_some_and(|at| at <= rt.core().clock), "the next frame comes right away");

    assert!(!rt.frame(DT));
    assert!(!rt.core().text.atlas.missed_this_frame());
    assert_eq!(glyphs(&rt), 12, "and shows them");
    assert_eq!(rt.wake_deadline(), None);
}

#[test]
fn persistent_atlas_overflow_stops_rewaking_after_second_consecutive_frame() {
    fn view(icons: &u32, _: &mut Cx<u32>) -> El {
        col().w_full().h_full().children(
            (0..*icons).map(|i| icon(&FILL, (1030 + i) as f32).key(format!("big-{i}")).color(Color::WHITE).absolute(0.0, 0.0)),
        )
    }
    let mut rt = Runtime::new(9, view, (1200.0, 1200.0), Env::new(true, 1.0));
    let frame = |rt: &mut Runtime<u32>, label: &str| {
        assert!(!rt.frame(DT), "{label}");
        (glyphs(rt), rt.wake_deadline().is_some())
    };
    let show = |rt: &mut Runtime<u32>, count: u32| {
        rt.update(|icons, tx| {
            *icons = count;
            tx.instant();
        });
    };
    assert_eq!(frame(&mut rt, "nine icons on eight pages"), (8, true));
    assert_eq!(frame(&mut rt, "still nine"), (8, false));
    assert_eq!(frame(&mut rt, "nothing changed"), (8, false));
    show(&mut rt, 2);
    assert_eq!(frame(&mut rt, "room again"), (2, false));
    show(&mut rt, 9);
    assert_eq!(frame(&mut rt, "nine again"), (8, true));
}
