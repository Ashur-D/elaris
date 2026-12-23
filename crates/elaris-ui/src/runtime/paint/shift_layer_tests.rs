//! Rows that composite as one, scrolled: a copy moves their layers along, matches a full paint,
//! and copies about as much as it would of rows that don't fade, in sight and out of it.

use crate::render::Kind;
use crate::{Color, Cx, El, Env, Runtime, ScrollSpec, TextStyle, col, el, row, text};

const SIZE: (f32, f32) = (420.0, 420.0);

#[derive(Clone, Copy, Debug, PartialEq)]
enum Rows {
    /// Filled, with an icon and a label.
    Filled,
    /// Filled, and faded by `El::layer_opacity`.
    LayerOpacity,
    /// Filled, in a rounded viewport.
    Rounded,
    /// Filled, with clips of their own, one of them rounded.
    Clipped,
    /// One box, which fades without a layer.
    Single,
    /// An icon and a title that keep clear, as a sleeping tab's do, and fade without a layer.
    Tab,
    /// Under a rounded clip whose corners the viewport cuts.
    CutCorners,
    /// With a hole.
    Hole,
    /// Under a scale.
    Scaled,
    /// Blurred, which spreads what the layer holds.
    Blurred,
}

#[derive(Clone, Copy)]
struct Page {
    rows: Rows,
    /// Whether the rows fade.
    faded: bool,
}

fn rgb(r: f32, g: f32, b: f32) -> Color {
    Color { r, g, b, a: 1.0 }
}

fn label(words: String) -> El {
    text(words).font(TextStyle::new(12.0, 400.0)).color(Color::WHITE)
}

fn page(&Page { rows, faded }: &Page, _: &mut Cx<Page>) -> El {
    let alpha = if faded { 0.6 } else { 1.0 };
    let list = (0..24).fold(col().w_full().gap(8.0).py(20.0), |list, at| {
        let bare = || row().key(format!("row-{at}")).size(300.0, 32.0).gap(6.0).center_y();
        let filled = bare().fill(rgb(0.18, 0.22, 0.3));
        let icon = el().size(18.0, 18.0).fill(rgb(0.9, 0.4, 0.3));
        let bar = el().size(60.0, 18.0).fill(rgb(0.3, 0.9, 0.6));
        let title = label(format!("a title too long for row {at}")).truncate().w(70.0);
        list.child(match rows {
            Rows::Filled | Rows::Scaled => filled.opacity(alpha).child(icon).child(label(format!("row {at}"))),
            Rows::LayerOpacity => filled.layer_opacity(alpha).child(icon).child(bar),
            Rows::Rounded => filled.opacity(alpha).child(icon).child(bar),
            Rows::Clipped => {
                let dot = el().size(8.0, 8.0).clip_rounded(3.0).fill(rgb(0.2, 0.2, 0.9));
                filled.opacity(alpha).child(col().size(50.0, 24.0).clip_soft(0.0).child(bar.child(dot))).child(title)
            }
            // A little taller than its row, so that the row's own edges count for nothing.
            Rows::Single => bare().opacity(alpha).child(el().size(120.0, 36.0).fill(rgb(0.5, 0.6, 0.7))),
            Rows::Tab => bare().opacity(alpha).child(icon).child(title),
            Rows::CutCorners => filled.child(title),
            Rows::Hole => filled.opacity(alpha).child(icon).cutout_circle([20.0, 18.0], 4.0, 8.0),
            Rows::Blurred => filled.opacity(alpha).child(icon).blur(6.0),
        })
    });
    let viewport = |list: El| list.key("list").size(400.0, 380.0).scroll(ScrollSpec { stick_bottom: false });
    match rows {
        Rows::Rounded => viewport(col().child(list)).clip_rounded(14.0),
        // Right in the viewport, whose clip meets the corners: around the rows, one element would
        // open the layer for all of them.
        Rows::CutCorners => el().size(408.0, 388.0).clip_rounded(24.0).child(el().absolute(4.0, 4.0).child(viewport(list))),
        Rows::Scaled => col().scale(1.25).child(viewport(col().child(list))),
        _ => viewport(col().child(list)),
    }
}

/// Scrolls a window that draws what it can from copies along with one that paints everything, and
/// compares each frame. A third checks each copy it would make, and panics where one is wrong.
/// Returns how many elements the first copied: moved in sight, and any others.
#[track_caller]
fn scroll(rows: Rows, faded: bool, scale: f32) -> [usize; 2] {
    let mut rts = [(); 3].map(|_| {
        let mut rt = Runtime::new(Page { rows, faded }, page, SIZE, Env::new(true, scale));
        for _ in 0..4 {
            rt.frame(1.0 / 60.0);
        }
        rt
    });
    rts[0].paint.keep.force_copy = true;
    // A mouse wheel's whole points, and a trackpad's parts of a pixel.
    let steps = [4.0f32, 3.640625].into_iter().flat_map(|by| (0..16u8).map(move |step| 60.0 + by * f32::from(step.min(16 - step))));
    let mut copied = [0; 2];
    for to in steps {
        for (rt, full) in rts.iter_mut().zip([false, true, false]) {
            rt.update_if(|_, tx| {
                tx.scroll_to_instant("list", 0.0, to);
                false
            });
            rt.paint.keep.off_once = full;
            rt.frame(1.0 / 60.0);
        }
        assert_eq!(rts[1].core().differs_from(&rts[0].core().painted()), None, "{rows:?} at {scale}x, scrolled to {to}");
        let keep = &rts[0].paint.keep;
        copied[0] += keep.last_shifted;
        copied[1] += keep.last_kept - keep.last_shifted;
    }
    copied
}

/// Scrolls `rows` with and without their fade, and checks that both copy about as much. A row that
/// the list's edge cuts is painted again, and more or less of what it holds with it.
#[track_caller]
fn copies_as_solid_rows_do(rows: Rows, scale: f32) {
    let [faded, solid] = [true, false].map(|faded| scroll(rows, faded, scale));
    let enough = |at: usize| solid[at] > 0 && 10 * faded[at] >= 9 * solid[at];
    assert!(enough(0) && enough(1), "{rows:?} at {scale}x: {faded:?} elements copied in sight and out of it, {solid:?} of solid rows");
}

#[test]
fn rows_that_composite_as_one_scroll_from_copies() {
    for (rows, layers) in [(Rows::Filled, true), (Rows::LayerOpacity, true), (Rows::Single, false), (Rows::Tab, false)] {
        let mut rt = Runtime::new(Page { rows, faded: true }, page, SIZE, Env::new(true, 1.0));
        rt.frame(0.0);
        assert_eq!(rt.instances.iter().any(|draw| draw.kind() == Some(Kind::Layer)), layers, "{rows:?}");
        for scale in [1.0, 1.25, 1.5, 2.0] {
            copies_as_solid_rows_do(rows, scale);
        }
    }
}

#[test]
fn rows_with_layers_scroll_from_copies_in_a_rounded_viewport() {
    for scale in [1.0, 2.0] {
        copies_as_solid_rows_do(Rows::Rounded, scale);
    }
}

#[test]
fn what_is_clipped_inside_a_layer_scrolls_with_it() {
    for scale in [1.0, 1.5, 2.0] {
        copies_as_solid_rows_do(Rows::Clipped, scale);
    }
}

#[test]
fn rows_that_must_paint_as_they_scroll_match() {
    for rows in [Rows::Hole, Rows::Scaled, Rows::Blurred] {
        scroll(rows, true, 1.0);
    }
    let mut rt = Runtime::new(Page { rows: Rows::CutCorners, faded: false }, page, SIZE, Env::new(true, 1.0));
    rt.frame(0.0);
    let layers = rt.instances.iter().filter(|draw| draw.kind() == Some(Kind::Layer)).count();
    assert!(layers > 5, "each row at cut corners takes a layer: {layers}");
    for scale in [1.0, 2.0] {
        scroll(Rows::CutCorners, false, scale);
    }
}
