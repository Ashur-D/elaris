use super::*;
use crate::runtime::gesture_dispatch::WheelStart;

#[derive(Default)]
pub(super) struct HostScroll {
    pub(super) enabled: bool,
    pan: Option<Pan>,
    released: Option<(NodeId, bool)>,
    suppress_tail: bool,
}

struct Pan {
    id: NodeId,
    horizontal: bool,
    excess: f64,
    /// How far past an edge it left the viewport (points), negative past the start.
    past: f64,
    last: f64,
    velocity: f64,
    returning: bool,
}

fn stretch(offset: f64, max: f64, delta: f64, excess: &mut f64) -> f64 {
    let edge = offset.clamp(0.0, max);
    let past = offset - edge;
    let reversing = max > 0.0 && past * delta < 0.0;
    let raw = if reversing { edge + delta } else { edge + past * 20.0 + delta };
    let boundary = raw.clamp(0.0, max);
    let mut over = raw - boundary;
    if over * *excess > 0.0 { over += *excess; }
    *excess = 0.0;
    if over.abs() < 10.0 && past * over <= 0.0 {
        *excess = over;
        boundary
    } else {
        boundary + over / 20.0
    }
}

impl RuntimeCore {
    #[cfg(any(target_os = "macos", test))]
    pub(crate) fn enable_host_trackpad(&mut self) {
        self.scroll.host.enabled = true;
    }

    pub(in crate::runtime) fn cancel_host_scroll(&mut self) {
        self.scroll.host.released = None;
        if let Some(pan) = self.scroll.host.pan.take() {
            if let Some(st) = self.scroll.scrolls.get_mut(&pan.id) {
                let (offset, max) = st.axis(pan.horizontal);
                *offset = offset.clamp(0.0, max);
            }
            self.scroll.host.suppress_tail = true;
        }
    }

    pub(super) fn interrupt_host_scroll(&mut self, target: Option<(NodeId, bool)>) {
        if self.scroll.host.released.is_some_and(|axis| target.is_none_or(|t| t == axis)) {
            self.scroll.host.released = None;
            self.scroll.host.suppress_tail = true;
        }
        if self.scroll.host.pan.as_ref().is_some_and(|pan| target.is_none_or(|axis| axis == (pan.id, pan.horizontal))) {
            self.cancel_host_scroll();
        }
    }

    /// A request to show something found viewport `id` where it wants it. The fingers of a flick
    /// that are off the trackpad already can't say otherwise, so what is left of it ends there
    /// rather than carrying the list on. A swipe under way goes on.
    pub(super) fn end_host_tail(&mut self, id: NodeId) {
        if self.scroll.host.released == Some((id, false)) || self.scroll.wheel_momentum() {
            self.interrupt_host_scroll(Some((id, false)));
        }
    }

    pub(super) fn host_begin(&mut self, momentum: bool) {
        if !momentum {
            self.scroll.host.released = None;
            self.scroll.host.suppress_tail = false;
            if let Some(pan) = &mut self.scroll.host.pan { pan.excess = 0.0; }
        }
    }

    pub(in crate::runtime) fn reverses_host_return(&self, dx: f32, dy: f32) -> bool {
        let Some(pan) = self.scroll.host.pan.as_ref().filter(|p| p.returning) else { return false };
        let Some(st) = self.scroll.scrolls.get(&pan.id) else { return false };
        if pan.horizontal {
            st.x.max > 0.0 && st.x.toward(f64::from(dx)) * pan.past < 0.0
        } else {
            st.max > 0.0 && f64::from(dy) * pan.past > 0.0
        }
    }

    pub(in crate::runtime) fn host_end(&mut self) {
        let now = self.now_clock();
        let Some(pan) = self.scroll.host.pan.as_mut() else { return };
        if pan.returning { return; }
        let Some(st) = self.scroll.scrolls.get_mut(&pan.id) else {
            self.scroll.host.pan = None;
            return;
        };
        let (offset, max) = st.axis(pan.horizontal);
        let displacement = *offset - offset.clamp(0.0, max);
        if displacement == 0.0 {
            self.scroll.host.released = Some((pan.id, pan.horizontal));
            self.scroll.host.pan = None;
            return;
        }
        let outward = if now - pan.last < 0.06 && pan.velocity * displacement > 0.0 { pan.velocity } else { 0.0 };
        pan.velocity = 0.31 * outward - 12.5 * displacement;
        pan.returning = true;
        self.scroll.host.suppress_tail = true;
    }

    pub(super) fn host_delta(&mut self, ev: crate::WheelEvent, horizontal: bool, delta: f32, start: WheelStart) {
        if !delta.is_finite() || delta == 0.0 || (ev.momentum && self.scroll.host.suppress_tail) { return; }
        let now = self.now_clock();
        let held = self.scroll.host.pan.as_ref().filter(|p| {
            !p.returning && p.horizontal == horizontal && (ev.momentum || ev.phase != crate::GesturePhase::Began)
                && self.tree.node_index.get(&p.id).is_some_and(|&i| self.is_scroll_viewport(i, horizontal))
        }).map(|p| p.id);
        let released = self.scroll.host.released.filter(|&(id, axis)| {
            ev.momentum && axis == horizontal
                && self.tree.node_index.get(&id).is_some_and(|&i| self.is_scroll_viewport(i, axis))
        });
        if ev.momentum && held.is_none() && released.is_none() {
            // What is left of a flick belongs to the list the fingers scrolled. Once that is gone,
            // it moves nothing that takes its place under the pointer.
            if self.scroll.host.pan.as_ref().is_some_and(|pan| !pan.returning) { self.scroll.host.pan = None; }
            self.scroll.host.released = None;
            self.scroll.host.suppress_tail = true;
            return;
        }
        let target = held.or_else(|| released.map(|(id, _)| id)).or_else(|| if horizontal {
            self.wheel_x_target(ev.x, ev.y, delta, start)
        } else {
            self.wheel_target(ev.x, ev.y, delta, start)
                .or_else(|| self.scroll_at_axis_from(ev.x, ev.y, false, start))
                .or_else(|| self.bounce_target(ev.x, ev.y, start))
        });
        let Some(id) = target else { return };
        if held.is_none() {
            let caught = self.scroll.host.pan.as_ref().is_some_and(|p| p.id == id && p.horizontal == horizontal);
            if !caught {
                self.cancel_host_scroll();
                self.interrupt_scroll_coast(Some((id, horizontal)));
            }
            self.scroll.host.suppress_tail = false;
            self.scroll.host.pan = Some(Pan { id, horizontal, excess: 0.0, past: 0.0, last: now, velocity: 0.0, returning: false });
        }
        self.scroll_input_begins();
        let elastic = self.allows_rubber_band(id, horizontal) && !self.reduced_motion && !self.settled;
        let bounces = self.always_bounces(id, horizontal);
        let Some(st) = self.scroll.scrolls.get_mut(&id) else { return };
        let Some(pan) = self.scroll.host.pan.as_mut() else { return };
        let travel = if horizontal {
            st.x.motion = XMotion::Rest;
            st.x.toward(f64::from(delta))
        } else {
            st.fold_slack();
            st.halt();
            -f64::from(delta)
        };
        let (offset, max) = st.axis(horizontal);
        let before = *offset;
        let elapsed = now - pan.last;
        if elapsed >= 0.001 { pan.velocity = (travel / elapsed).clamp(-8000.0, 8000.0); }
        pan.last = now;
        *offset = if elastic && (max > 0.0 || bounces) {
            stretch(before, max, travel, &mut pan.excess)
        } else {
            (before + travel).clamp(0.0, max)
        };
        pan.past = *offset - offset.clamp(0.0, max);
        let hit = pan.past != 0.0;
        if *offset != before {
            st.moved();
            st.note_source(if ev.momentum { crate::ScrollSource::Momentum } else { crate::ScrollSource::Direct });
            self.pointer.scroll_cancels_press(&self.tree, id);
        }
        if ev.momentum && hit { self.host_end(); }
    }

    /// Steps the viewport a trackpad pan holds or lets return, whose content now reaches
    /// `overflow` past it. Rows that joined or left above the reader have moved the offset
    /// already (`ScrollState::shift_anchor`), so only what is left past an edge counts here.
    pub(super) fn step_host_scroll(&mut self, id: NodeId, horizontal: bool, overflow: f64, dt: f32) -> Option<bool> {
        let pan = self.scroll.host.pan.as_ref()?;
        if pan.id != id || pan.horizontal != horizontal { return None; }
        let elastic = self.allows_rubber_band(id, horizontal) && !self.reduced_motion && !self.settled
            && (overflow > 0.0 || self.always_bounces(id, horizontal));
        let sticks = !horizontal && self.tree.node_index.get(&id)
            .and_then(|&i| self.tree.nodes[i].scroll).is_some_and(|s| s.stick_bottom);
        let st = self.scroll.scrolls.get_mut(&id)?;
        let pan = self.scroll.host.pan.as_mut()?;
        let max = overflow.max(0.0);
        let pinned = sticks && st.pinned();
        let (offset, old_max) = st.axis(horizontal);
        let before = *offset;
        // An end that came closer takes the viewport with it, as far past it as the pan had it,
        // and so does any end the viewport follows. Rows that join below leave it where it is,
        // as they do under a finger (`TouchEffect::Hold`).
        let end = max + pan.past.max(0.0);
        if before > end || (pinned && before >= old_max) { *offset = end; }
        let edge = offset.clamp(0.0, max);
        let displacement = *offset - edge;
        if !elastic || (displacement == 0.0 && (pan.returning || *offset < before)) {
            *offset = edge;
            pan.velocity = 0.0;
        } else if pan.returning && dt > 0.0 {
            let t = f64::from(dt);
            let b = pan.velocity + 12.5 * displacement;
            let decay = (-12.5 * t).exp();
            *offset = edge + (displacement + b * t) * decay;
            pan.velocity = (pan.velocity - 12.5 * b * t) * decay;
            let left = *offset - edge;
            // Rows that joined under a return leave it less to cover than its speed was for: it
            // ends at the edge.
            if left * displacement <= 0.0 || (left.abs() < 0.1 && pan.velocity.abs() < 1.0) { *offset = edge; }
        }
        pan.past = *offset - edge;
        let moving = pan.returning && *offset != edge;
        let moved = *offset != before;
        if horizontal { st.x.max = max; } else { st.max = max; }
        if pan.returning {
            let source = if moved { crate::ScrollSource::EdgeReturn } else { crate::ScrollSource::None };
            let _ = mode::step(&mut st.mode, mode::Event::Coast { moving, source });
        } else {
            let _ = mode::step(&mut st.mode, mode::Event::Hold);
        }
        if pan.returning && !moving { self.scroll.host.pan = None; }
        Some(moving)
    }
}

#[cfg(test)]
#[path = "host_tests.rs"]
mod tests;
