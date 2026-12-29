//! A fast release can beat the next UI frame. Negotiate our own offer on the
//! existing display reader, then forward every event to the normal queue in
//! order. Only that queue can validate a window or deliver a drop.

use std::os::fd::OwnedFd;
use std::sync::Mutex;

use wayland_backend::client::{ObjectData, ObjectId};
use wayland_backend::protocol::{Argument, Message};
use wayland_client::protocol::wl_data_device_manager::Request;

use super::*;

#[derive(Clone, Default)]
pub(super) struct Handshake(Arc<Mutex<Option<Marker>>>);

struct Marker {
    mime: String,
    offer: Option<ObjectId>,
}

impl Handshake {
    pub(super) fn bind(&self, manager: &WlDataDeviceManager, seat: &WlSeat, name: u32, qh: &QueueHandle<QueueState>) -> Option<WlDataDevice> {
        let data = Reader { queue: qh.make_data::<WlDataDevice, _>(name), handshake: self.clone() };
        manager.send_constructor(Request::GetDataDevice { seat: seat.clone() }, Arc::new(data)).ok()
    }

    pub(super) fn set(&self, mime: Option<String>) {
        *self.0.lock().unwrap_or_else(|e| e.into_inner()) = mime.map(|mime| Marker { mime, offer: None });
    }

    fn observe(&self, backend: &Backend, msg: &Message<ObjectId, OwnedFd>) {
        use Argument::{Fixed, Object, Str, Uint};
        match (msg.opcode, msg.args.as_slice()) {
            (wl_data_offer::EVT_OFFER_OPCODE, [Str(Some(mime))]) => {
                let mut active = self.0.lock().unwrap_or_else(|e| e.into_inner());
                if let Some(marker) = active.as_mut().filter(|m| m.mime.as_bytes() == mime.as_bytes()) {
                    marker.offer = Some(msg.sender_id.clone());
                }
            }
            (wl_data_device::EVT_ENTER_OPCODE, [Uint(serial), Object(_), Fixed(_), Fixed(_), Object(id)]) => {
                let mime = {
                    let mut active = self.0.lock().unwrap_or_else(|e| e.into_inner());
                    let Some(marker) = active.as_mut().filter(|m| m.offer.as_ref() == Some(id)) else { return };
                    marker.offer = None;
                    marker.mime.clone()
                };
                let conn = Connection::from_backend(backend.clone());
                if let Ok(offer) = WlDataOffer::from_id(&conn, id.clone()) {
                    offer.accept(*serial, Some(mime));
                    offer.set_actions(DndAction::Move, DndAction::Move);
                    conn.flush().ok();
                }
            }
            _ => {}
        }
    }
}

// The queue's own ObjectData still decodes and dispatches the device and its
// child offers. No browser state or UI-thread callbacks cross this boundary.
struct Reader {
    queue: Arc<dyn ObjectData>,
    handshake: Handshake,
}

impl ObjectData for Reader {
    fn event(self: Arc<Self>, backend: &Backend, msg: Message<ObjectId, OwnedFd>) -> Option<Arc<dyn ObjectData>> {
        self.handshake.observe(backend, &msg);
        let queue = self.queue.clone().event(backend, msg)?;
        Some(Arc::new(Self { queue, handshake: self.handshake.clone() }))
    }

    fn destroyed(&self, id: ObjectId) { self.queue.destroyed(id); }

    fn data_as_any(&self) -> &dyn std::any::Any { self.queue.data_as_any() }
}
