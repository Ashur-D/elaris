use crate::render::Kind;
use crate::runtime::{RuntimeCore, SubtreeCapture};

const WINDOW_BYTES: usize = 1024 * 1024;
const PANEL_BYTES: usize = 64 * 1024;

pub(super) struct PresentedContent {
    captured: SubtreeCapture,
    glyphs: Option<(u64, u64)>,
}

fn glyph_state(rt: &RuntimeCore) -> Option<(u64, u64)> {
    let atlas = &rt.text.atlas;
    (atlas.dirty.is_none() && atlas.pages.iter().all(|page| page.dirty.is_none())
        && !atlas.has_pending_fills()).then(|| (atlas.rasterized(), atlas.resets()))
}

fn fits(capture: &SubtreeCapture, rt: &RuntimeCore) -> bool {
    let limit = PANEL_BYTES.min(WINDOW_BYTES / rt.native_glass().len().max(1));
    !capture.has_surfaces && capture.instances.capacity() * size_of::<crate::render::Instance>() <= limit
}

impl PresentedContent {
    pub(super) fn retain(captured: SubtreeCapture, rt: &RuntimeCore) -> Option<Self> {
        if !fits(&captured, rt) { return None; }
        let mut text = false;
        for instance in &captured.instances {
            match instance.kind()? {
                Kind::Glyph => text = true,
                Kind::Rect | Kind::Shadow | Kind::Inset | Kind::Gradient | Kind::Segment
                    | Kind::Triangle | Kind::Dashed | Kind::Radial => {}
                Kind::Image | Kind::Layer | Kind::LayerEnd | Kind::Effect | Kind::BackdropBlur => return None,
            }
        }
        let glyphs = if text { Some(glyph_state(rt)?) } else { None };
        Some(Self { captured, glyphs })
    }

    pub(super) fn matches(&self, next: &SubtreeCapture, rt: &RuntimeCore) -> bool {
        let old = &self.captured;
        fits(old, rt) && !next.has_surfaces && old.size == next.size
            && old.srgb_blend == next.srgb_blend && old.fade_stops == next.fade_stops
            && old.font_smoothing == next.font_smoothing
            && self.glyphs.is_none_or(|stamp| glyph_state(rt) == Some(stamp))
            && bytemuck::cast_slice::<_, u8>(&old.instances) == bytemuck::cast_slice::<_, u8>(&next.instances)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Color, Env, Runtime, el};

    #[test]
    fn moving_preserves_local_content_but_paint_or_scale_changes_do_not() {
        let mut rt = Runtime::new((), |_, _| {
            el().size(200.0, 100.0).child(el().key("panel").size(120.0, 32.0).fill(Color::WHITE))
        }, (200.0, 100.0), Env::new(true, 2.0));
        rt.frame(0.0);
        let core = rt.core_mut();
        let capture = core.prepare_subtree_capture("panel").unwrap();
        let cached = PresentedContent::retain(capture, core).unwrap();
        let mut next = core.prepare_subtree_capture("panel").unwrap();
        assert!(!next.instances.is_empty());
        next.origin_px[1] += 10.0;
        assert!(cached.matches(&next, core));
        next.size.0 += 1;
        assert!(!cached.matches(&next, core));
        next.size.0 -= 1;
        next.instances[0].fill[3] = 0.5;
        assert!(!cached.matches(&next, core));
    }

    #[test]
    fn external_or_large_captures_are_not_retained() {
        let mut rt = Runtime::new((), |_, _| {
            el().key("panel").size(120.0, 32.0).fill(Color::WHITE)
        }, (120.0, 32.0), Env::new(true, 2.0));
        rt.frame(0.0);
        let core = rt.core_mut();
        for kind in [Kind::Image, Kind::Effect, Kind::BackdropBlur, Kind::Layer] {
            let mut capture = core.prepare_subtree_capture("panel").unwrap();
            capture.instances[0].params[1] = kind.as_f32();
            assert!(PresentedContent::retain(capture, core).is_none());
        }
        let mut capture = core.prepare_subtree_capture("panel").unwrap();
        capture.has_surfaces = true;
        assert!(PresentedContent::retain(capture, core).is_none());
        let mut capture = core.prepare_subtree_capture("panel").unwrap();
        capture.instances.reserve(PANEL_BYTES / size_of::<crate::render::Instance>() + 1);
        assert!(PresentedContent::retain(capture, core).is_none());
    }
}
