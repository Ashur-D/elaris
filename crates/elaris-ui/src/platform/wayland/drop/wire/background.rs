//! Only an actual drop on this gesture's background surface can distinguish
//! desktop release from Escape or rejection by another client.

use super::*;
use wayland_client::protocol::wl_output::WlOutput;
use wayland_protocols::wp::single_pixel_buffer::v1::client::wp_single_pixel_buffer_manager_v1::WpSinglePixelBufferManagerV1;
use wayland_protocols::wp::viewporter::client::{wp_viewport::WpViewport, wp_viewporter::WpViewporter};
use wayland_protocols_wlr::layer_shell::v1::client::{
    zwlr_layer_shell_v1::{Layer, ZwlrLayerShellV1},
    zwlr_layer_surface_v1::{self, Anchor, KeyboardInteractivity, ZwlrLayerSurfaceV1},
};

wayland_client::delegate_noop!(QueueState: ignore WlOutput);
wayland_client::delegate_noop!(QueueState: ignore ZwlrLayerShellV1);
wayland_client::delegate_noop!(QueueState: ignore WpSinglePixelBufferManagerV1);
wayland_client::delegate_noop!(QueueState: ignore WpViewporter);
wayland_client::delegate_noop!(QueueState: ignore WpViewport);

pub(super) struct Background {
    surface: WlSurface,
    role: ZwlrLayerSurfaceV1,
    viewport: WpViewport,
    pixel: WlBuffer,
}

impl Background {
    pub(super) fn create(c: &Controller) -> Vec<Self> {
        let Some(globals) = &c.globals else { return Vec::new() };
        let Some(compositor) = &c.state.drag_source.compositor else { return Vec::new() };
        let qh = &c.queue.handle();
        let Ok(shell) = globals.bind::<ZwlrLayerShellV1, _, _>(qh, 3..=4, ()) else { return Vec::new() };
        let Ok(viewporter) = globals.bind::<WpViewporter, _, _>(qh, 1..=1, ()) else {
            shell.destroy();
            return Vec::new();
        };
        let Ok(pixels) = globals.bind::<WpSinglePixelBufferManagerV1, _, _>(qh, 1..=1, ()) else {
            viewporter.destroy();
            shell.destroy();
            return Vec::new();
        };
        // Each output has its own coordinate space. Its first real motion,
        // never an enter coordinate or a position from another output, starts the measurement.
        let backgrounds = globals.contents().with_list(|list| list.iter()
            .filter(|g| g.interface == WlOutput::interface().name && g.version >= 3)
            .map(|g| {
                let output = globals.registry().bind::<WlOutput, _, _>(g.name, 3, qh, ());
                let surface = compositor.create_surface(qh, ());
                let viewport = viewporter.get_viewport(&surface, qh, ());
                let pixel = pixels.create_u32_rgba_buffer(0, 0, 0, 0, qh, ());
                let role = shell.get_layer_surface(&surface, Some(&output), Layer::Background, "elaris-tab-drop".into(), qh, ());
                output.release();
                role.set_anchor(Anchor::Top | Anchor::Right | Anchor::Bottom | Anchor::Left);
                role.set_size(0, 0);
                role.set_exclusive_zone(-1);
                role.set_keyboard_interactivity(KeyboardInteractivity::None);
                surface.commit();
                Self { surface, role, viewport, pixel }
            }).collect());
        pixels.destroy();
        viewporter.destroy();
        shell.destroy();
        c.queue.flush().ok();
        backgrounds
    }

    pub(super) fn id(&self) -> SurfaceId {
        self.surface.id().protocol_id()
    }
}

impl Drop for Background {
    fn drop(&mut self) {
        self.viewport.destroy();
        self.role.destroy();
        self.surface.destroy();
        self.pixel.destroy();
    }
}

impl Dispatch<ZwlrLayerSurfaceV1, ()> for QueueState {
    fn event(state: &mut Self, role: &ZwlrLayerSurfaceV1, event: zwlr_layer_surface_v1::Event,
             _: &(), _: &Connection, _: &QueueHandle<Self>) {
        let Some(drag) = &mut state.local else { return };
        let Some(bg) = drag.backgrounds.iter().find(|bg| bg.role == *role) else { return };
        match event {
            zwlr_layer_surface_v1::Event::Configure { serial, width, height }
                if (1..=i32::MAX as u32).contains(&width) && (1..=i32::MAX as u32).contains(&height) => {
                role.ack_configure(serial);
                bg.viewport.set_destination(width as i32, height as i32);
                bg.surface.attach(Some(&bg.pixel), 0, 0);
                bg.surface.damage(0, 0, i32::MAX, i32::MAX);
                bg.surface.commit();
            }
            zwlr_layer_surface_v1::Event::Closed => drag.backgrounds.retain(|bg| bg.role != *role),
            _ => return,
        }
        state.needs_flush = true;
    }
}
