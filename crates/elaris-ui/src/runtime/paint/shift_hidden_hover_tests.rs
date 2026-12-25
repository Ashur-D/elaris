//! A row like a browser tab's, with an icon and a close button that shows only under the pointer
//! (`El::group_opacity(0.0, 1.0)` on a button that tracks hover itself), is copied whole while its
//! list scrolls, and draws, hits and reveals the button as a fresh paint does.

use super::tests::assert_matches_fresh;
use super::*;
use crate::{
    Anim, Color, Curve, Cx, Easing, El, ElementInfo, Env, Key, KeyEvent, Mods, Pixels, Runtime, ScrollFade, ScrollSpec,
    TextStyle, WheelEvent, col, el, row, text,
};

const DT: f64 = 1.0 / 60.0;
const VIEW_W: f32 = 260.0;
const VIEW_H: f32 = 400.0;
const ROW_H: f32 = 28.0;
const ROWS: usize = 24;
/// Beside the rows, where a wheel scrolls the list and hovers none of them.
const GUTTER: (f32, f32) = (4.0, 200.0);

fn grey(level: f32) -> Color {
    Color { r: level, g: level, b: level, a: 1.0 }
}

#[derive(Clone, Default)]
struct Sidebar {
    icon: Pixels,
    /// Only every other row has a close button.
    even_only: bool,
    /// The buttons fade over 0.2 s instead of switching at once.
    fades: bool,
    /// This row's button takes focus, and the row two above it.
    focus: Option<usize>,
    closed: Vec<usize>,
}

fn close_button(i: usize, fades: bool, focusable: bool) -> El {
    let button = row()
        .key(format!("close-{i}"))
        .size(20.0, 20.0)
        .center()
        .hover_group_pointer()
        .hover_motion(Anim::INSTANT, Anim::INSTANT)
        .group_opacity(0.0, 1.0)
        .hover(grey(0.07))
        .focusable(focusable)
        .on_press(move |s: &mut Sidebar| s.closed.push(i))
        .child(el().key(format!("glyph-{i}")).size(12.0, 12.0).fill(grey(0.4)));
    let fade = Curve::tween(0.2, Easing::LINEAR);
    if fades { button.group_motion(fade, fade) } else { button }
}

fn sidebar(s: &Sidebar, _: &mut Cx<Sidebar>) -> El {
    let rows = (0..ROWS).map(|i| {
        let mut slot = row().key(format!("slot-{i}")).size(20.0, 20.0).center();
        if !s.even_only || i % 2 == 0 {
            slot = slot.child(close_button(i, s.fades, s.focus == Some(i)));
        }
        row()
            .key(format!("row-{i}"))
            .w_full()
            .h(ROW_H)
            .px(8.0)
            .gap(6.0)
            .center_y()
            .hover_group()
            .hover_motion(Anim::INSTANT, Anim::INSTANT)
            .focusable(s.focus.is_some_and(|focus| focus == i + 2))
            .fill(grey(0.02))
            .hover(grey(0.04))
            .child(el().key(format!("icon-{i}")).size(16.0, 16.0).pixels(&s.icon))
            .child(text(format!("Item {i}")).font(TextStyle::new(12.0, 400.0)).color(Color::WHITE).grow(1.0))
            .child(slot)
    });
    let fade = ScrollFade::strength(ROW_H).below_sticky().with_end(ScrollFade::strength(16.0));
    col().size(VIEW_W, VIEW_H).child(
        col()
            .key("list")
            .size(VIEW_W, VIEW_H)
            .scroll(ScrollSpec { stick_bottom: false })
            .scroll_fade(fade)
            .child(col().w_full().px(16.0).children(rows)),
    )
}

fn node<S: 'static>(rt: &Runtime<S>, key: &str) -> usize {
    rt.tree.nodes.iter().position(|n| n.key.as_deref() == Some(key)).unwrap_or_else(|| panic!("no node {key:?}"))
}

fn element<S: 'static>(rt: &Runtime<S>, key: &str) -> ElementInfo {
    rt.elements()
        .into_iter()
        .find(|e| e.key.as_deref() == Some(key) && !e.exiting)
        .unwrap_or_else(|| panic!("no element {key:?}"))
}

fn centre(r: [f32; 4]) -> (f32, f32) {
    (r[0] + r[2] * 0.5, r[1] + r[3] * 0.5)
}

/// The same list painted three ways, all driven alike: one checks every copy it would make
/// against a fresh paint, one makes the copies, one always paints everything.
struct Trio<S: Clone + 'static> {
    strict: Runtime<S>,
    copy: Runtime<S>,
    fresh: Runtime<S>,
}

impl<S: Clone + 'static> Trio<S> {
    fn new(state: S, view: fn(&S, &mut Cx<S>) -> El, size: (f32, f32), scale: f32) -> Self {
        let make = || {
            let mut rt = Runtime::new(state.clone(), view, size, Env::new(true, scale));
            rt.set_wheel_glide(false);
            rt.set_system_reduced_motion(false);
            rt.set_full_keyboard_access(true);
            rt
        };
        let mut trio = Self { strict: make(), copy: make(), fresh: make() };
        trio.strict.set_paint_keep_strict(true);
        trio.copy.paint.keep.force_copy = true;
        trio.step(0.0, "the first frame", |_| {});
        trio
    }

    /// Runs `act` on each and draws a frame, which must come out the same all three ways.
    #[track_caller]
    fn step(&mut self, dt: f64, label: &str, act: impl Fn(&mut Runtime<S>)) {
        for rt in [&mut self.strict, &mut self.copy, &mut self.fresh] {
            act(rt);
        }
        self.fresh.paint.keep.off_once = true;
        for rt in [&mut self.strict, &mut self.copy, &mut self.fresh] {
            rt.frame(dt);
        }
        assert_eq!(self.strict.paint_keep_mismatches(), 0, "{label}: a copy would differ");
        assert_matches_fresh(&mut self.copy, &mut self.fresh, label);
        let pow2 = is_pow2_scale(self.copy.env.scale);
        for i in 0..self.copy.tree.nodes.len() {
            let [a, b] = [&self.copy, &self.fresh].map(|rt| rt.paint.inh_cold_of(&rt.paint.inh_scratch[i]).group_rect);
            assert!(a == b || near_rect(a, b, b, pow2), "{label}: node {i} has group rect {a:?}, not {b:?}");
        }
    }

    /// How the last paint could copy the subtree at `key`, if it could.
    fn mode(&self, key: &str) -> Option<ShiftMode> {
        let plan = self.strict.paint.keep.verify_shift.get(node(&self.strict, key)).copied().flatten();
        plan.map(|plan| plan.mode)
    }

    fn opacity(&self, key: &str) -> f32 {
        element(&self.strict, key).opacity
    }
}

fn scroll<S: 'static>(rt: &mut Runtime<S>, dy: f32) {
    rt.wheel_event(WheelEvent::new(0.0, dy).at(GUTTER.0, GUTTER.1).notch(true));
}

/// The sidebar scrolled three rows down, so both its edges fade.
fn scrolled_sidebar(state: Sidebar, scale: f32) -> Trio<Sidebar> {
    state.icon.set(16, 16, vec![200; 16 * 16 * 4]);
    let mut trio = Trio::new(state, sidebar, (VIEW_W, VIEW_H), scale);
    for step in 0..3 {
        trio.step(DT, &format!("scale {scale}, step {step} down"), |rt| scroll(rt, -ROW_H));
    }
    trio
}

#[test]
fn rows_with_a_hidden_button_are_copied_whole_while_they_scroll() {
    for scale in [1.0_f32, 1.5, 2.0] {
        let mut trio = scrolled_sidebar(Sidebar::default(), scale);
        assert_eq!(trio.opacity("close-8"), 0.0, "scale {scale}: the button rests hidden");
        for (step, dy) in [-ROW_H, -ROW_H, ROW_H].into_iter().enumerate() {
            let label = format!("scale {scale}, step {step}");
            trio.step(DT, &label, |rt| scroll(rt, dy));

            let row = node(&trio.copy, "row-8");
            let keep = &trio.copy.paint.keep;
            let nodes = keep.recs[row].end as usize - row;
            assert!(keep.last_kept >= 8 * nodes, "{label}: {} nodes copied, {nodes} a row", keep.last_kept);
            if cfg!(debug_assertions) {
                for key in ["row-8", "row-9", "row-10"] {
                    assert!(trio.mode(key) == Some(ShiftMode::Visible), "{label}: {key} moves as one");
                }
                assert!(trio.mode("row-22") == Some(ShiftMode::Offscreen), "{label}: row-22 stays out of view");
                let edge = if step == 0 { "row-4" } else { "row-5" };
                assert!(trio.mode(edge).is_none(), "{label}: {edge} crosses the faded edge");
            }
        }
    }
}

#[test]
fn a_button_moved_by_a_copy_shows_and_takes_presses_where_it_is_now() {
    for scale in [1.0_f32, 2.0] {
        let mut trio = scrolled_sidebar(Sidebar { even_only: true, ..Sidebar::default() }, scale);
        let before = element(&trio.copy, "close-8").rect;
        trio.step(DT, "the last step down", |rt| scroll(rt, -ROW_H));
        let now = element(&trio.copy, "close-8").rect;
        assert_eq!((now[0], now[1]), (before[0], before[1] - ROW_H), "scale {scale}: the button went up a row");
        assert_eq!(trio.opacity("close-8"), 0.0);

        // Pressed in the frame the pointer arrives: where it was is row 9, which has no button.
        let press = |rt: &mut Runtime<Sidebar>, (x, y): (f32, f32)| {
            rt.pointer_move(x, y);
            rt.pointer_down(x, y);
            rt.pointer_up(x, y);
        };
        trio.step(DT, "a press where it was", |rt| press(rt, centre(before)));
        assert!(trio.copy.state.closed.is_empty(), "scale {scale}: nothing is there any more");
        trio.step(DT, "a press where it is", |rt| press(rt, centre(now)));
        assert_eq!(trio.copy.state.closed, [8], "scale {scale}: the button takes it");
        assert_eq!(trio.opacity("close-8"), 1.0, "scale {scale}: and shows under the pointer");

        let row = element(&trio.copy, "row-6").rect;
        trio.step(DT, "over another row", |rt| rt.pointer_move(row[0] + 40.0, row[1] + 5.0));
        assert_eq!((trio.opacity("close-6"), trio.opacity("close-8")), (1.0, 0.0), "scale {scale}");
        trio.step(DT, "off the list", |rt| rt.pointer_leave());
        assert_eq!(trio.opacity("close-6"), 0.0, "scale {scale}: it hides again");
    }
}

#[test]
fn a_row_whose_button_shows_or_hides_as_it_scrolls_is_painted_again() {
    let over = |trio: &Trio<Sidebar>, key: &str| centre(element(&trio.strict, key).rect);
    let refused = |trio: &Trio<Sidebar>, key: &str, label: &str| {
        assert!(trio.mode(key).is_none(), "{label}: {key} changed, so it can't be a copy");
    };

    // Halfway through a fade.
    let mut trio = scrolled_sidebar(Sidebar { fades: true, ..Sidebar::default() }, 1.0);
    let (x, y) = over(&trio, "row-8");
    trio.step(DT, "a fade begins", |rt| rt.pointer_move(x, y));
    trio.step(DT, "a fade goes on", |_| {});
    let faded = trio.opacity("close-8");
    assert!(faded > 0.0 && faded < 1.0, "expected a fade, got {faded}");
    trio.step(DT, "a scroll during the fade", |rt| scroll(rt, -ROW_H));
    refused(&trio, "row-8", "a scroll during the fade");
    for frame in 0..20 {
        trio.step(DT, &format!("frame {frame} after it"), |_| {});
    }

    // The pointer comes, stays as the list moves under it, and goes, each as the list scrolls.
    let mut trio = scrolled_sidebar(Sidebar { focus: Some(8), ..Sidebar::default() }, 1.0);
    let (x, y) = over(&trio, "close-8");
    let mut changed = 0;
    let steps: [(&str, &dyn Fn(&mut Runtime<Sidebar>)); 6] = [
        ("the pointer comes", &|rt| {
            rt.pointer_move(x, y - ROW_H);
            scroll(rt, -ROW_H);
        }),
        ("the list moves under it", &|rt| scroll(rt, -ROW_H)),
        ("and back", &|rt| scroll(rt, ROW_H)),
        ("nothing moves", &|_| {}),
        ("the pointer moves on", &|rt| {
            scroll(rt, ROW_H);
            rt.pointer_move(x, y + ROW_H);
        }),
        ("the pointer goes", &|rt| {
            rt.pointer_leave();
            scroll(rt, -ROW_H);
        }),
    ];
    for (label, act) in steps {
        let before: Vec<f32> = (6..13).map(|i| trio.opacity(&format!("close-{i}"))).collect();
        trio.step(DT, label, act);
        for (i, before) in (6..13).zip(before) {
            if trio.opacity(&format!("close-{i}")) != before {
                refused(&trio, &format!("row-{i}"), label);
                changed += 1;
            }
        }
    }
    assert!(changed >= 6, "only {changed} buttons showed or hid as the list scrolled");

    // Focus moves to a hidden button as the list scrolls.
    let tab = |rt: &mut Runtime<Sidebar>| rt.key(KeyEvent { key: Key::Tab, mods: Mods::default() });
    trio.step(DT, "focus on a row", tab);
    trio.step(DT, "focus on a button", |rt| {
        tab(rt);
        scroll(rt, -ROW_H);
    });
    assert!(element(&trio.strict, "close-8").focused, "the button has focus");
    assert_eq!(trio.opacity("close-8"), 1.0, "and shows for it");
    refused(&trio, "row-8", "focus on a button");
    trio.step(DT, "a scroll with focus on it", |rt| scroll(rt, -ROW_H));
}

/// A list taller than the hover group around it: what the group hides takes presses only inside
/// the group, which doesn't move with the list.
#[test]
fn a_hidden_button_cut_off_by_a_group_that_stays_put_is_painted_again() {
    #[derive(Clone)]
    struct Card {
        /// The button is a group of its own, rather than only shown by the card's.
        hovers: bool,
    }
    fn view(s: &Card, _: &mut Cx<Card>) -> El {
        let mut button = row()
            .key("button")
            .size(120.0, 20.0)
            .fill(grey(0.5))
            .group_opacity(0.0, 1.0)
            .on_press(|_: &mut Card| {})
            .child(el().key("glyph").size(10.0, 10.0).fill(Color::WHITE));
        if s.hovers {
            button = button.hover_group_pointer();
        }
        let list = col()
            .w_full()
            .child(el().size(200.0, 70.0))
            .child(row().key("holder").child(button))
            .child(el().key("plain").size(120.0, 20.0).fill(grey(0.3)))
            .child(el().size(200.0, 120.0));
        let scroll = col()
            .key("list")
            .absolute(0.0, 0.0)
            .size(260.0, 140.0)
            .scroll(ScrollSpec { stick_bottom: false })
            .child(list);
        col().size(300.0, 200.0).child(col().key("card").size(260.0, 80.0).hover_group().child(scroll))
    }

    for hovers in [true, false] {
        for scale in [1.0_f32, 2.0] {
            let mut trio = Trio::new(Card { hovers }, view, (300.0, 200.0), scale);
            for step in 0..3 {
                let label = format!("hovers {hovers}, scale {scale}, step {step}");
                // Below the card, so nothing in it is hovered.
                trio.step(DT, &label, |rt| rt.wheel(130.0, 100.0, -5.0));
                if cfg!(debug_assertions) {
                    assert!(trio.mode("button").is_none(), "{label}: more of the button is inside the card");
                    assert!(trio.mode("holder").is_none(), "{label}: and so of what holds it");
                    assert!(trio.mode("plain").is_some(), "{label}: what isn't hidden still moves as one");
                }
            }
        }
    }
}
