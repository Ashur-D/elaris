// SPDX-License-Identifier: GPL-3.0-only

//! Pointer coordinates and placement for drags between desktop windows.
//! X11 previews use window geometry. Wayland delivers surface-local coordinates.

#[cfg(not(target_os = "macos"))]
use elaris_ui::{Drag, WindowHandle};

#[cfg(target_os = "linux")]
pub(crate) use super::linux::x11::{Placement, pointer_over};
#[cfg(target_os = "macos")]
pub(crate) use super::macos::desktop_drag::{DesktopPointer, Placement, placement};

#[cfg(not(any(target_os = "macos", target_os = "linux")))]
#[derive(Clone, Copy)]
pub(crate) struct Placement;

#[cfg(not(any(target_os = "macos", target_os = "linux")))]
impl Placement {
    pub(crate) fn apply(self, _: &WindowHandle) {}
}

pub(crate) struct DetachTarget {
    pub(crate) placement: Option<Placement>,
}

#[cfg(target_os = "linux")]
const MARGIN: f32 = 28.;

/// A layer surface has a different origin. Count only real motion from its
/// first sample, continuing out across the edge the source saw us cross.
#[cfg(target_os = "linux")]
pub(crate) fn crossed_margin(exit: [f32; 2], travel: [f32; 2], size: [f32; 2]) -> bool {
    (0..2).any(|axis| {
        let (p, delta, end) = (exit[axis], travel[axis], size[axis]);
        end > 0.
            && p.is_finite()
            && delta.is_finite()
            && ((p <= 0. && delta < -MARGIN) || (p >= end && delta > MARGIN))
    })
}

#[cfg(target_os = "linux")]
pub(crate) fn beyond_margin([x, y]: [f32; 2], [w, h]: [f32; 2]) -> bool {
    w > 0.
        && h > 0.
        && x.is_finite()
        && y.is_finite()
        && (x < -MARGIN || y < -MARGIN || x > w + MARGIN || y > h + MARGIN)
}

#[cfg(target_os = "linux")]
pub(crate) fn detach_target<'a>(
    source: &WindowHandle,
    windows: impl Iterator<Item = &'a WindowHandle>,
    drag: &Drag,
    size: [f32; 2],
) -> Option<DetachTarget> {
    use super::linux::x11;
    use elaris_ui::raw_window_handle::RawWindowHandle;
    if !beyond_margin(drag.window_point(), size) {
        return None;
    }
    match source.with_raw_handle(|handle| handle.as_raw()).ok()? {
        RawWindowHandle::Xlib(_) | RawWindowHandle::Xcb(_) => x11::detach_target(source, windows),
        _ => None,
    }
}

#[cfg(not(target_os = "macos"))]
pub(crate) struct DesktopPointer((i32, i32));

#[cfg(not(target_os = "macos"))]
impl DesktopPointer {
    pub(crate) fn from_drag(drag: &Drag) -> Option<Self> {
        drag.screen_point().map(Self)
    }

    pub(crate) fn in_window(&self, window: &WindowHandle) -> Option<[f32; 2]> {
        if !window.is_ready() {
            return None;
        }
        let placement = window.placement()?;
        if placement.minimized {
            return None;
        }
        content_point(
            self.0,
            placement.content_position,
            placement.content_size,
            placement.scale,
        )
    }
}

#[cfg(any(test, not(target_os = "macos")))]
fn content_point(
    point: (i32, i32),
    origin: (i32, i32),
    size: (u32, u32),
    scale: f64,
) -> Option<[f32; 2]> {
    let x = f64::from(point.0) - f64::from(origin.0);
    let y = f64::from(point.1) - f64::from(origin.1);
    (scale.is_finite()
        && scale > 0.0
        && x >= 0.0
        && y >= 0.0
        && x < f64::from(size.0)
        && y < f64::from(size.1))
    .then(|| [(x / scale) as f32, (y / scale) as f32])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(target_os = "linux")]
    #[test]
    fn a_background_drop_requires_outward_travel_on_the_crossed_axis() {
        let size = [900., 600.];
        for (exit, travel) in [
            ([-4., 135.], [-29., 0.]),
            ([901., 0.], [29., 0.]),
            ([55., -1.], [0., -29.]),
            ([700., 602.], [0., 29.]),
        ] {
            assert!(crossed_margin(exit, travel, size));
        }
        let exit = [-4., 135.];
        for travel in [[-28., 0.], [0., 90.], [40., 0.], [f32::NAN, 0.]] {
            assert!(!crossed_margin(exit, travel, size));
        }
        assert!(!crossed_margin([110., 105.], [-200., 0.], size));
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn linux_detach_requires_a_drop_beyond_the_source_margin() {
        let size = [900., 600.];
        for point in [[-29., 50.], [929., 60.], [40., -29.], [40., 629.]] {
            assert!(beyond_margin(point, size));
        }
        for point in [
            [300., 200.],
            [-28., 10.],
            [928., 40.],
            [20., -28.],
            [20., 628.],
        ] {
            assert!(!beyond_margin(point, size));
        }
        assert!(!beyond_margin([950., 0.], [0., 0.]));
    }

    #[test]
    fn converts_negative_desktop_coordinates_using_destination_scale() {
        assert_eq!(
            content_point((-1000, 100), (-1200, 0), (800, 600), 2.0),
            Some([100.0, 50.0])
        );
        assert_eq!(
            content_point((-400, 100), (-1200, 0), (800, 600), 2.0),
            None
        );
    }
}
