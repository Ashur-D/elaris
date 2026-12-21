// SPDX-License-Identifier: GPL-3.0-only

//! Another browser's logo, for importing from it: the installed app's own icon, else a vendored
//! logo (see `assets/browser-logos/README.md`), else a badge with its initial.

use std::collections::HashMap;

use elaris_bookmark_import::Source;
use elaris_ui::{Color, El, Pixels, el, text};

/// Rasterised large enough for the transfer stage on a 2× display.
const RASTER_PX: u32 = 256;

fn svg(source: Source) -> Option<&'static [u8]> {
    macro_rules! logo {
        ($name:literal) => {
            Some(
                include_bytes!(concat!("../../../assets/browser-logos/", $name, ".svg")).as_slice(),
            )
        };
    }
    match source {
        Source::Brave => logo!("brave"),
        Source::Chrome => logo!("chrome"),
        Source::Chromium => logo!("chromium"),
        Source::Edge => logo!("edge"),
        Source::Firefox => logo!("firefox"),
        Source::Opera => logo!("opera"),
        Source::Safari => logo!("safari"),
        Source::Vivaldi => logo!("vivaldi"),
        _ => None,
    }
}

/// The badge colour for a browser without a logo, close to its own brand colour.
fn badge(source: Source) -> Color {
    let hex = match source {
        Source::Arc => "#3139fb",
        Source::Dia => "#1f1f24",
        Source::Ardia => "#7a5cff",
        Source::Helium => "#2f6df6",
        Source::Zen => "#f76f53",
        Source::LibreWolf => "#00acff",
        Source::Waterfox => "#1b6fd1",
        Source::Floorp => "#4b6bfb",
        _ => "#6b7280",
    };
    elaris_ui::color::hex(hex).unwrap_or(Color::BLACK)
}

type Raster = Option<(u32, u32, Vec<u8>)>;

/// Icons rasterised off the UI thread, by browser. Reading an app's icon goes through
/// LaunchServices and takes long enough per app to stall a frame.
static RASTERS: std::sync::Mutex<Option<HashMap<Source, Raster>>> = std::sync::Mutex::new(None);

static LOADED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// Whether every icon has been read, so views showing them can stop polling.
pub(crate) fn loaded() -> bool {
    LOADED.load(std::sync::atomic::Ordering::Acquire)
}

thread_local! {
    static CACHE: std::cell::RefCell<HashMap<Source, Option<Pixels>>> = Default::default();
}

/// Starts reading every installed browser's icon in the background, once. Call it early so the
/// icons are ready by the time they show.
pub(crate) fn preload() {
    static STARTED: std::sync::Once = std::sync::Once::new();
    STARTED.call_once(|| {
        std::thread::Builder::new()
            .name("browser-logos".into())
            .spawn(|| {
                for source in Source::ALL {
                    let raster = raster(source);
                    RASTERS
                        .lock()
                        .expect("browser logo lock poisoned")
                        .get_or_insert_with(HashMap::new)
                        .insert(source, raster);
                }
                LOADED.store(true, std::sync::atomic::Ordering::Release);
            })
            .ok();
    });
}

fn raster(source: Source) -> Raster {
    let app = source
        .app()
        .and_then(|path| elaris_ui::image::app_icon_rgba(&path, RASTER_PX).ok());
    app.or_else(|| svg(source).and_then(|bytes| elaris_ui::image::svg_rgba(bytes, RASTER_PX).ok()))
}

/// The icon once the background read has it; `None` while it's still loading.
fn pixels(source: Source) -> Option<Option<Pixels>> {
    CACHE.with(|cache| {
        if let Some(pixels) = cache.borrow().get(&source) {
            return Some(pixels.clone());
        }
        preload();
        let raster = RASTERS
            .lock()
            .expect("browser logo lock poisoned")
            .as_mut()?
            .remove(&source)?;
        let pixels = raster.map(|(w, h, rgba)| Pixels::from_rgba(w, h, rgba));
        cache.borrow_mut().insert(source, pixels.clone());
        Some(pixels)
    })
}

pub(crate) fn view(source: Source, size: f32) -> El {
    match pixels(source) {
        Some(Some(pixels)) => return el().size(size, size).pixels(&pixels).a11y_hidden(),
        // Still loading: hold the space so nothing jumps when it lands.
        None => return el().size(size, size).a11y_hidden(),
        Some(None) => {}
    }
    let initial = source.label().chars().next().unwrap_or('?').to_string();
    el().size(size, size)
        .radius(size * 0.28)
        .fill(badge(source))
        .center()
        .a11y_hidden()
        .child(
            text(initial)
                .font(elaris_ui::TextStyle::new(size * 0.5, 700.))
                .color(Color::WHITE),
        )
}
