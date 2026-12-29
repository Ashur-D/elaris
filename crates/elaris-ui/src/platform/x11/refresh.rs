//! Winit caches the X11 monitor at the last move. A RandR mode change can leave its
//! refresh rate stale even though the window is still on the right CRTC.

use std::collections::HashMap;
use x11rb::connection::Connection;
use x11rb::errors::ReplyError;
use x11rb::protocol::{Event, randr::{ConnectionExt, ModeFlag, ModeInfo, NotifyMask, SetConfig}};

use super::query::{classify_reply, with_connection};

#[derive(Default)]
pub(super) enum Rates {
    #[default]
    Uninitialized,
    Unavailable,
    Watching(HashMap<u32, Option<u32>>),
}

pub(crate) fn millihertz(crtc: u32, fallback: Option<u32>) -> Option<u32> {
    with_connection(|q| classify_reply(q.rates.read(&q.connection, q.root, crtc, fallback).map(Some))).unwrap_or(fallback)
}

impl Rates {
    fn read(&mut self, conn: &impl Connection, root: u32, crtc: u32, fallback: Option<u32>) -> Result<Option<u32>, ReplyError> {
        if matches!(self, Self::Uninitialized) {
            *self = Self::Unavailable;
            let version = conn.randr_query_version(1, 3)?.reply()?;
            if (version.major_version, version.minor_version) >= (1, 3) {
                conn.randr_select_input(root, NotifyMask::CRTC_CHANGE | NotifyMask::SCREEN_CHANGE)?.check()?;
                *self = Self::Watching(HashMap::new());
            }
        }
        let Self::Watching(by_crtc) = self else { return Ok(fallback) };
        while let Some(event) = conn.poll_for_event()? {
            if matches!(event, Event::RandrNotify(_) | Event::RandrScreenChangeNotify(_)) {
                by_crtc.clear();
            }
        }
        if let Some(&rate) = by_crtc.get(&crtc) { return Ok(rate); }
        let resources = conn.randr_get_screen_resources_current(root)?;
        let info = conn.randr_get_crtc_info(crtc, x11rb::CURRENT_TIME)?.reply()?;
        let modes = resources.reply()?.modes;
        if info.status != SetConfig::SUCCESS { return Ok(fallback); }
        let rate = modes.iter().find(|mode| mode.id == info.mode).and_then(mode_millihertz);
        by_crtc.insert(crtc, rate);
        Ok(rate)
    }
}

fn mode_millihertz(mode: &ModeInfo) -> Option<u32> {
    let mut clock = u64::from(mode.dot_clock) * 1000;
    let mut pixels = u64::from(mode.htotal) * u64::from(mode.vtotal);
    if mode.mode_flags.contains(ModeFlag::INTERLACE) { clock *= 2; }
    if mode.mode_flags.contains(ModeFlag::DOUBLE_SCAN) { pixels *= 2; }
    u32::try_from(clock.checked_div(pixels)?).ok().filter(|&rate| rate > 0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn active_mode_preserves_fractional_rates_and_scan_flags() {
        let mut mode = ModeInfo { dot_clock: 80_000_000, htotal: 1056, vtotal: 628, ..Default::default() };
        assert_eq!(mode_millihertz(&mode), Some(120_633));
        mode.mode_flags = ModeFlag::DOUBLE_SCAN;
        assert_eq!(mode_millihertz(&mode), Some(60_316));
        mode.mode_flags = ModeFlag::INTERLACE;
        assert_eq!(mode_millihertz(&mode), Some(241_266));
        mode.dot_clock = 0;
        assert_eq!(mode_millihertz(&mode), None);
        mode.dot_clock = 80_000_000;
        mode.vtotal = 0;
        assert_eq!(mode_millihertz(&mode), None);
    }
}
