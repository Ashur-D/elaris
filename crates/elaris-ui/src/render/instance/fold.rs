//! Folding a scope that holds several draws into the draws themselves (`end_layer`).
//!
//! A scope composites once so that, where its draws overlap, the one on top hides the one beneath
//! as it would unfaded. Draws that keep clear of each other look the same when each takes the
//! scope's opacity and clip, which saves the layer's texture and passes. Most faded rows are like
//! that: an icon and a line of text on nothing of their own.

use super::{Instance, Kind, NO_CLIP};

/// The most shapes compared with each other. A group of more keeps its layer.
const MOST_SHAPES: usize = 16;

/// Folds `scope` into its `draws` if that looks the same, else changes nothing.
pub(super) fn fold_group(scope: &Instance, draws: &mut [Instance]) -> bool {
    // A blur, an additive, cached or shaded composite, a turn, a hole and rounded corners take the
    // finished layer.
    let plain = scope.params[0] == 0.0
        && scope.params[2] == 0.0
        && scope.params[3] == 0.0
        && scope.border[1] == 0.0
        && scope.radii == [0.0; 4]
        && scope.fade[3] == 0;
    let clips = scope.clip != NO_CLIP || scope.fade != [0; 4];
    if !plain || (clips && draws.iter().any(clipped)) || !apart(draws) {
        return false;
    }
    for draw in draws {
        if clips {
            draw.clip = scope.clip;
            draw.fade = scope.fade;
        }
        draw.scale_opacity(scope.fill[3]);
    }
    true
}

/// Whether `draw` has a clip of its own inside the scope. A record holds one, so it can't take the
/// scope's too.
fn clipped(draw: &Instance) -> bool {
    draw.clip != NO_CLIP || draw.fade != [0; 4]
}

/// Whether no two of `draws` can share a pixel. A line of letters that go on from one another
/// (`Instance::goes_on`) counts as one shape, whose letters fade alike one by one.
fn apart(draws: &[Instance]) -> bool {
    let mut shapes = [[0.0f32; 4]; MOST_SHAPES];
    let mut count = 0;
    // The last draw, if it was a letter (or an icon) of the last shape.
    let mut letter: Option<[f32; 4]> = None;
    for draw in draws {
        if matches!(draw.kind(), None | Some(Kind::Layer | Kind::LayerEnd | Kind::Effect | Kind::BackdropBlur)) {
            return false;
        }
        let at = reach(draw);
        if at[0] >= at[2] || at[1] >= at[3] {
            // Nothing of it shows. If it began a text, the next letters don't go on from another.
            letter = letter.filter(|_| draw.goes_on());
            continue;
        }
        if draw.goes_on() && letter.is_some_and(|last| continues(shapes[count - 1], last, at)) {
            let line = &mut shapes[count - 1];
            *line = [line[0].min(at[0]), line[1].min(at[1]), line[2].max(at[2]), line[3].max(at[3])];
        } else {
            if count == MOST_SHAPES || shapes[..count].iter().any(|shape| meet(*shape, at)) {
                return false;
            }
            shapes[count] = at;
            count += 1;
        }
        letter = (draw.kind() == Some(Kind::Glyph)).then_some(at);
    }
    // A line has grown since it was compared.
    (1..count).all(|k| shapes[..k].iter().all(|shape| !meet(*shape, shapes[k])))
}

/// The pixels `draw` may touch: a clip of its own that ends inside a pixel leaves part of it.
fn reach(draw: &Instance) -> [f32; 4] {
    let at = draw.layer_bounds();
    if clipped(draw) { [at[0].floor(), at[1].floor(), at[2].ceil(), at[3].ceil()] } else { at }
}

/// Whether the next letter of a text, at `at`, is on the line `line`, whose last letter is at
/// `last`: no further along than a gap between words, and sharing at most half the two letters'
/// mean width (a kerned pair, an italic) or height (an accent).
fn continues(line: [f32; 4], last: [f32; 4], at: [f32; 4]) -> bool {
    let shared = |k: usize| last[k + 2].min(at[k + 2]) - last[k].max(at[k]);
    let little = |k: usize| shared(k) * 4.0 <= (last[k + 2] - last[k]) + (at[k + 2] - at[k]);
    at[0] >= last[0] && -shared(0) <= line[3] - line[1] && (little(0) || little(1))
}

fn meet(a: [f32; 4], b: [f32; 4]) -> bool {
    a[0] < b[2] && b[0] < a[2] && a[1] < b[3] && b[1] < a[3]
}

#[cfg(test)]
#[path = "fold_tests.rs"]
mod tests;
