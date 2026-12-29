// SPDX-License-Identifier: GPL-3.0-only

use super::super::desktop_drag::DetachTarget;
use elaris_ui::{WindowHandle, raw_window_handle::RawWindowHandle};
use x11rb::{
    connection::Connection,
    protocol::{
        randr::ConnectionExt as _,
        xproto::{Atom, AtomEnum, ConnectionExt as _, Window},
    },
};

#[derive(Clone, Copy)]
pub(crate) struct Placement {
    pointer: (i32, i32),
    bounds: [i32; 4],
}

impl Placement {
    pub(crate) fn apply(self, window: &WindowHandle) {
        let Some(window_placement) = window.placement() else {
            return;
        };
        let [left, top, width, height] = self.bounds;
        let w = (window_placement.content_size.0 as i32).min(width);
        let h = (window_placement.content_size.1 as i32).min(height);
        let x = (self.pointer.0 - w / 4).clamp(left, left + width - w);
        let y =
            (self.pointer.1 - (48.0 * window_placement.scale) as i32).clamp(top, top + height - h);
        if (w as u32, h as u32) != window_placement.content_size {
            window.resize_instant((
                w as f32 / window_placement.scale as f32,
                h as f32 / window_placement.scale as f32,
            ));
        }
        window.set_position((x, y));
    }
}

// A window manager may wrap a client in one or more frames. Compare the
// outermost frame with the root's hit, including when another app covers it.
fn owns_hit(
    connection: &impl Connection,
    root: Window,
    hit: Window,
    window: &WindowHandle,
) -> Option<bool> {
    if hit == 0 || !window.is_ready() {
        return Some(false);
    }
    let mut id = window
        .with_raw_handle(|handle| match handle.as_raw() {
            RawWindowHandle::Xlib(handle) => Some(handle.window as Window),
            RawWindowHandle::Xcb(handle) => Some(handle.window.get()),
            _ => None,
        })
        .ok()??;
    loop {
        if id == hit {
            return Some(true);
        }
        let parent = connection.query_tree(id).ok()?.reply().ok()?.parent;
        if parent == root || parent == 0 {
            return Some(false);
        }
        id = parent;
    }
}

pub(crate) fn pointer_over(window: &WindowHandle) -> Option<bool> {
    let (connection, screen) = x11rb::connect(None).ok()?;
    let root = connection.setup().roots.get(screen)?.root;
    let pointer = connection.query_pointer(root).ok()?.reply().ok()?;
    owns_hit(&connection, root, pointer.child, window)
}

pub(crate) fn detach_target<'a>(
    window: &WindowHandle,
    mut windows: impl Iterator<Item = &'a WindowHandle>,
) -> Option<DetachTarget> {
    let (connection, screen) = x11rb::connect(None).ok()?;
    let root = connection.setup().roots.get(screen)?.root;
    let pointer = connection.query_pointer(root).ok()?.reply().ok()?;
    if !pointer.same_screen {
        return None;
    }
    if windows.any(|w| owns_hit(&connection, root, pointer.child, w) != Some(false)) {
        return None;
    }
    let point = (i32::from(pointer.root_x), i32::from(pointer.root_y));
    Some(DetachTarget {
        placement: placement(&connection, root, window, point),
    })
}

fn placement(
    connection: &impl Connection,
    root: Window,
    window: &WindowHandle,
    (x, y): (i32, i32),
) -> Option<Placement> {
    let bounds = connection
        .randr_get_monitors(root, true)
        .ok()
        .and_then(|reply| reply.reply().ok())
        .and_then(|reply| {
            reply
                .monitors
                .into_iter()
                .map(|monitor| {
                    [
                        i32::from(monitor.x),
                        i32::from(monitor.y),
                        i32::from(monitor.width),
                        i32::from(monitor.height),
                    ]
                })
                .find(|bounds| contains(*bounds, (x, y)))
        })
        .or_else(|| {
            let ((left, top), (width, height)) = window.placement()?.display?;
            let bounds = [left, top, width as i32, height as i32];
            contains(bounds, (x, y)).then_some(bounds)
        })?;
    let bounds = work_area(connection, root)
        .and_then(|work_area| intersection(bounds, work_area))
        .unwrap_or(bounds);
    contains(bounds, (x, y)).then_some(Placement {
        pointer: (x, y),
        bounds,
    })
}

fn atom(connection: &impl Connection, name: &[u8]) -> Option<Atom> {
    let atom = connection.intern_atom(true, name).ok()?.reply().ok()?.atom;
    (atom != 0).then_some(atom)
}

fn work_area(connection: &impl Connection, root: Window) -> Option<[i32; 4]> {
    let current = atom(connection, b"_NET_CURRENT_DESKTOP")?;
    let work_area = atom(connection, b"_NET_WORKAREA")?;
    let current = connection
        .get_property(false, root, current, AtomEnum::CARDINAL, 0, 1)
        .ok()?
        .reply()
        .ok()?
        .value32()?
        .next()?;
    let reply = connection
        .get_property(
            false,
            root,
            work_area,
            AtomEnum::CARDINAL,
            current.checked_mul(4)?,
            4,
        )
        .ok()?
        .reply()
        .ok()?;
    let mut values = reply.value32()?;
    Some([
        values.next()? as i32,
        values.next()? as i32,
        i32::try_from(values.next()?).ok()?,
        i32::try_from(values.next()?).ok()?,
    ])
}

fn contains([left, top, width, height]: [i32; 4], (x, y): (i32, i32)) -> bool {
    x >= left && x < left.saturating_add(width) && y >= top && y < top.saturating_add(height)
}

fn intersection([x, y, w, h]: [i32; 4], [a, b, c, d]: [i32; 4]) -> Option<[i32; 4]> {
    let left = x.max(a);
    let top = y.max(b);
    let right = x.saturating_add(w).min(a.saturating_add(c));
    let bottom = y.saturating_add(h).min(b.saturating_add(d));
    (right > left && bottom > top).then(|| [left, top, right - left, bottom - top])
}
