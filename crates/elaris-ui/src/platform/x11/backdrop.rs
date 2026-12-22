use super::{query, window_ids};
use x11rb::connection::Connection as _;
use x11rb::errors::ReplyError;
use x11rb::protocol::Event;
use x11rb::protocol::xproto::{AtomEnum, ChangeWindowAttributesAux, ConnectionExt as _, EventMask, PropMode};
use x11rb::wrapper::ConnectionExt as _;

const BLUR: &[u8] = b"_KDE_NET_WM_BLUR_BEHIND_REGION";

pub(crate) fn watch(wake: impl Fn() -> bool + Send + 'static) {
    static WATCH: std::sync::Once = std::sync::Once::new();
    WATCH.call_once(|| {
        let Ok((conn, _)) = x11rb::connect(None) else { return };
        let mask = ChangeWindowAttributesAux::new().event_mask(EventMask::PROPERTY_CHANGE);
        for screen in &conn.setup().roots {
            if conn.change_window_attributes(screen.root, &mask).is_err() { return; }
        }
        let Some(atom) = conn.intern_atom(false, BLUR).ok().and_then(|c| c.reply().ok()) else { return };
        std::thread::Builder::new().name("kwin-blur".into()).spawn(move || {
            while let Ok(event) = conn.wait_for_event() {
                if matches!(event, Event::PropertyNotify(p) if p.atom == atom.atom) && !wake() {
                    break;
                }
            }
        }).ok();
    });
}

pub(crate) fn sync(window: &winit::window::Window, eligible: bool, requested: bool, active: bool) -> bool {
    let Some((id, screen)) = window_ids(window) else { return false };
    query::with_connection(|q| {
        query::classify_reply((|| -> Result<Option<bool>, ReplyError> {
            let Some(root) = q.screen_info(screen).map(|s| s.root) else { return Ok(None) };
            let conn = &q.connection;
            let atom = conn.intern_atom(true, BLUR)?.reply()?.atom;
            if atom == 0 { return Ok(None); }
            let supported = if eligible {
                let selection = format!("_NET_WM_CM_S{}", screen.unwrap_or(q.screen));
                let cm = conn.intern_atom(true, selection.as_bytes())?;
                let effect = conn.get_property(false, root, atom, AtomEnum::ANY, 0, 0)?;
                let geometry = conn.get_geometry(id)?;
                let cm = cm.reply()?.atom;
                cm != 0 && effect.reply()?.type_ != 0 && geometry.reply()?.depth == 32
                    && conn.get_selection_owner(cm)?.reply()?.owner != 0
            } else {
                false
            };
            if supported && requested && !active {
                conn.change_property32(PropMode::REPLACE, id, atom, AtomEnum::CARDINAL, &[])?.check()?;
            } else if active && !(supported && requested) {
                conn.delete_property(id, atom)?.check()?;
            }
            Ok(Some(supported))
        })())
    }).unwrap_or(false)
}
