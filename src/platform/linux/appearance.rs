// SPDX-License-Identifier: GPL-3.0-only

//! Desktop defaults for the interface. Rune already follows the desktop colour scheme.

use std::ffi::OsStr;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard, OnceLock};

use elaris_core::settings::Settings;
use elaris_ui::{DesktopSetting, DesktopSettingWatch, desktop_setting};

/// Hyprland advertises Wayland blur even when its global blur switch is off.
pub(crate) struct Blur {
    check: Option<(PathBuf, elaris_ui::Latest<Backdrop>)>,
    pub(crate) desktop: Backdrop,
}

/// What the desktop says about blur, beyond the support it advertises.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) enum Backdrop {
    /// Not a desktop we can ask, so its advertised support stands.
    #[default]
    Unasked,
    /// The desktop has not answered, or its last answer made no sense.
    Unknown,
    Off,
    On {
        /// Whether it is known to blend windows in encoded sRGB. Linear blending lets far more of
        /// a bright wallpaper through the same tint.
        srgb: bool,
    },
}

fn hyprland_socket(
    desktop: &str,
    runtime: Option<&OsStr>,
    instance: Option<&OsStr>,
) -> Result<PathBuf, Backdrop> {
    if let (Some(runtime), Some(instance)) = (runtime, instance)
        && Path::new(runtime).is_absolute()
        && Path::new(instance).file_name() == Some(instance)
    {
        return Ok(Path::new(runtime)
            .join("hypr")
            .join(instance)
            .join(".socket.sock"));
    }
    if desktop
        .split(':')
        .any(|name| name.eq_ignore_ascii_case("Hyprland"))
    {
        Err(Backdrop::Unknown)
    } else {
        Err(Backdrop::Unasked)
    }
}

impl Default for Blur {
    fn default() -> Self {
        // The first frame can request a backdrop before the native ready hook runs.
        let socket = if cfg!(test) || elaris_ui::is_headless() {
            Err(Backdrop::Unasked)
        } else {
            hyprland_socket(
                &std::env::var("XDG_CURRENT_DESKTOP").unwrap_or_default(),
                std::env::var_os("XDG_RUNTIME_DIR").as_deref(),
                std::env::var_os("HYPRLAND_INSTANCE_SIGNATURE").as_deref(),
            )
        };
        Self {
            desktop: socket.as_ref().err().copied().unwrap_or(Backdrop::Unknown),
            check: socket.ok().map(|path| (path, elaris_ui::Latest::default())),
        }
    }
}

impl Blur {
    pub(crate) fn start(&mut self, waker: elaris_ui::Waker) {
        if let Some((_, check)) = &mut self.check {
            check.set_waker(waker);
            self.refresh();
        }
    }

    pub(crate) fn refresh(&self) {
        if let Some((socket, check)) = &self.check {
            check.request(socket.clone(), |socket| {
                hyprland_backdrop(|request| hyprland(&socket, request))
            });
        }
    }

    pub(crate) fn poll(&mut self) -> bool {
        let Some(backdrop) = self.check.as_ref().and_then(|(_, check)| check.take()) else {
            return false;
        };
        std::mem::replace(&mut self.desktop, backdrop) != backdrop
    }

    /// Whether the window should stay solid without asking the compositor for blur.
    pub(crate) fn disabled(&self) -> bool {
        matches!(self.desktop, Backdrop::Unknown | Backdrop::Off)
    }

    pub(crate) fn srgb(&self) -> bool {
        self.desktop == Backdrop::On { srgb: true }
    }
}

fn hyprland_backdrop(ask: impl Fn(&str) -> Option<serde_json::Value>) -> Backdrop {
    match ask("j/getoption decoration:blur:enabled").and_then(|option| enabled(&option)) {
        None => Backdrop::Unknown,
        Some(false) => Backdrop::Off,
        Some(true) => Backdrop::On {
            srgb: ask("j/getoption render:fp16_sdr_tf")
                .is_some_and(|option| enabled(&option) == Some(false))
                && ask("j/monitors").is_some_and(|monitors| all_sdr(&monitors)),
        },
    }
}

fn enabled(option: &serde_json::Value) -> Option<bool> {
    option["bool"]
        .as_bool()
        .or_else(|| option["int"].as_i64().map(|value| value != 0))
}

/// Hyprland always blends in linear light on HDR monitors, and on others only when
/// `render:fp16_sdr_tf` asks for it.
fn all_sdr(monitors: &serde_json::Value) -> bool {
    const SDR: [&str; 6] = ["srgb", "wide", "edid", "dcip3", "dp3", "adobe"];
    monitors.as_array().is_some_and(|monitors| {
        !monitors.is_empty()
            && monitors.iter().all(|monitor| {
                monitor["colorManagementPreset"]
                    .as_str()
                    .is_some_and(|preset| SDR.contains(&preset))
            })
    })
}

fn hyprland(socket: &std::path::Path, request: &str) -> Option<serde_json::Value> {
    use std::io::{Read, Write};
    use std::os::unix::net::UnixStream;
    let timeout = Some(std::time::Duration::from_millis(250));
    let mut stream = UnixStream::connect(socket).ok()?;
    stream.set_read_timeout(timeout).ok()?;
    stream.set_write_timeout(timeout).ok()?;
    stream.write_all(request.as_bytes()).ok()?;
    let mut bytes = Vec::new();
    stream.take(1 << 20).read_to_end(&mut bytes).ok()?;
    serde_json::from_slice(&bytes).ok()
}

struct Appearance {
    font: Option<String>,
    accent: Option<[u8; 3]>,
}

fn desktop() -> MutexGuard<'static, Appearance> {
    static DESKTOP: Mutex<Appearance> = Mutex::new(Appearance {
        font: None,
        accent: None,
    });
    DESKTOP
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

pub(crate) fn start() {
    static WATCHES: OnceLock<[DesktopSettingWatch; 2]> = OnceLock::new();
    WATCHES.get_or_init(|| {
        let kde = std::env::var("XDG_CURRENT_DESKTOP")
            .is_ok_and(|s| s.split(':').any(|name| name.eq_ignore_ascii_case("KDE")));
        let (namespace, key) = if kde {
            ("org.kde.kdeglobals.General", "font")
        } else {
            ("org.gnome.desktop.interface", "font-name")
        };
        [
            desktop_setting(namespace, key, move |value| {
                if let Some(font) = value.as_str().and_then(|s| font_family(s, kde)) {
                    desktop().font = Some(font);
                    crate::engine::wake_all_windows();
                }
            }),
            desktop_setting("org.freedesktop.appearance", "accent-color", |value| {
                desktop().accent = accent(value);
                crate::engine::wake_all_windows();
            }),
        ]
    });
}

pub(crate) fn sync(settings: &mut Settings) -> bool {
    if !settings.follow_desktop_accent && !settings.follow_desktop_font {
        return false;
    }
    desktop().apply(settings)
}

impl Appearance {
    fn apply(&self, settings: &mut Settings) -> bool {
        let mut changed = false;
        if settings.follow_desktop_font
            && let Some(font) = &self.font
            && settings.font != *font
        {
            settings.font.clone_from(font);
            changed = true;
        }
        if settings.follow_desktop_accent && settings.desktop_accent != self.accent {
            settings.desktop_accent = self.accent;
            changed = true;
        }
        changed
    }
}

fn accent(value: DesktopSetting) -> Option<[u8; 3]> {
    let DesktopSetting::DoubleTriple(rgb) = value else {
        return None;
    };
    if !rgb.iter().all(|v| (0.0..=1.0).contains(v)) {
        return None;
    }
    let [r, g, b] = rgb.map(|v| (v * 255.0).round() as u8);
    Some([r, g, b])
}

fn font_family(description: &str, kde: bool) -> Option<String> {
    if description.len() > 1024 || description.chars().any(char::is_control) {
        return None;
    }
    if kde {
        let (family, _) = description.split_once(',')?;
        let family = family.trim();
        return (!family.is_empty()).then(|| family.to_owned());
    }
    let mut words: Vec<_> = description.split_whitespace().collect();
    while words.last()?.starts_with(['@', '#']) {
        words.pop();
    }
    let size = words.pop()?.parse::<f64>().ok()?;
    if !size.is_finite() || size <= 0.0 {
        return None;
    }
    while words.len() > 1 && pango_style(words.last()?) {
        words.pop();
    }
    let families = words
        .join(" ")
        .split(',')
        .map(str::trim)
        .filter(|family| !family.is_empty())
        .collect::<Vec<_>>()
        .join(", ");
    (!families.is_empty()).then_some(families)
}

fn pango_style(word: &str) -> bool {
    matches!(
        word.replace('-', "").to_ascii_lowercase().as_str(),
        "thin"
            | "ultralight"
            | "extralight"
            | "light"
            | "semilight"
            | "demilight"
            | "book"
            | "regular"
            | "normal"
            | "medium"
            | "semibold"
            | "demibold"
            | "bold"
            | "ultrabold"
            | "extrabold"
            | "heavy"
            | "black"
            | "ultraheavy"
            | "ultrablack"
            | "extrablack"
            | "ultracondensed"
            | "extracondensed"
            | "condensed"
            | "semicondensed"
            | "semiexpanded"
            | "expanded"
            | "extraexpanded"
            | "ultraexpanded"
            | "italic"
            | "oblique"
            | "roman"
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use elaris_core::appearance::Accent;
    use elaris_core::appearance::AccentColor;
    use elaris_core::config;

    #[test]
    fn hyprland_needs_a_valid_socket_even_when_wayland_advertises_blur() {
        let runtime = Some(OsStr::new("/run/user/1000"));
        let instance = Some(OsStr::new("instance"));
        for (dir, name) in [
            (None, instance),
            (Some(OsStr::new("")), instance),
            (Some(OsStr::new("relative")), instance),
            (runtime, None),
            (runtime, Some(OsStr::new(""))),
            (runtime, Some(OsStr::new(".."))),
            (runtime, Some(OsStr::new("other/instance"))),
        ] {
            assert_eq!(
                hyprland_socket("wlroots:hYpRlAnD:other", dir, name),
                Err(Backdrop::Unknown)
            );
            assert_eq!(hyprland_socket("KDE", dir, name), Err(Backdrop::Unasked));
        }
        assert_eq!(
            hyprland_socket("", runtime, instance).unwrap(),
            Path::new("/run/user/1000/hypr/instance/.socket.sock")
        );
    }

    #[test]
    fn hyprland_blur_is_trusted_only_as_far_as_it_answers() {
        use serde_json::{Value, json};
        let monitors = |presets: &[&str]| -> Value {
            presets
                .iter()
                .map(|preset| json!({ "colorManagementPreset": preset }))
                .collect()
        };
        let on = |transfer: Value, monitors: Value| {
            hyprland_backdrop(|request| match request {
                "j/getoption decoration:blur:enabled" => Some(json!({ "bool": true })),
                "j/getoption render:fp16_sdr_tf" => Some(transfer.clone()),
                _ => Some(monitors.clone()),
            })
        };
        let encoded = json!({ "int": 0 });
        assert_eq!(
            on(encoded.clone(), monitors(&["srgb", "wide"])),
            Backdrop::On { srgb: true }
        );
        for (transfer, monitors) in [
            (encoded.clone(), monitors(&["srgb", "hdr"])),
            (encoded.clone(), monitors(&["hdredid"])),
            (encoded.clone(), monitors(&["future"])),
            (encoded.clone(), json!([])),
            (encoded, json!([{}])),
            (json!({ "int": 1 }), monitors(&["srgb"])),
            (json!({}), monitors(&["srgb"])),
        ] {
            assert_eq!(on(transfer, monitors), Backdrop::On { srgb: false });
        }

        let asked = std::cell::Cell::new(0);
        let off = hyprland_backdrop(|_| {
            asked.set(asked.get() + 1);
            Some(json!({ "int": 0 }))
        });
        assert_eq!((off, asked.get()), (Backdrop::Off, 1));
        assert_eq!(hyprland_backdrop(|_| None), Backdrop::Unknown);
    }

    #[test]
    fn a_failed_check_turns_off_blur_that_was_on() {
        let directory = tempfile::tempdir().unwrap();
        let waker = std::sync::Arc::new(|| {});
        let mut blur = Blur {
            check: Some((directory.path().join("gone"), elaris_ui::Latest::new(waker))),
            desktop: Backdrop::On { srgb: true },
        };
        blur.refresh();
        let started = std::time::Instant::now();
        while !blur.poll() {
            assert!(started.elapsed().as_secs() < 10, "no answer");
            std::thread::yield_now();
        }
        assert_eq!(blur.desktop, Backdrop::Unknown);
        assert!(blur.disabled() && !blur.srgb());
    }

    #[test]
    fn reads_family_lists_without_pango_styles_or_qfont_metadata() {
        for (description, family) in [
            ("Adwaita Sans 11", "Adwaita Sans"),
            (
                "Noto Sans, Cantarell Semi-Bold Italic 10.5 @wght=650 #kern",
                "Noto Sans, Cantarell",
            ),
            ("Arial Black, 12", "Arial Black"),
        ] {
            assert_eq!(font_family(description, false).as_deref(), Some(family));
        }
        assert_eq!(
            font_family("Noto Sans,10,-1,5,50,0,0,0,0,0", true).as_deref(),
            Some("Noto Sans")
        );
        for invalid in ["", "12", "Sans", "Sans 0", "Sans NaN", "Sans\nSerif 11"] {
            assert_eq!(font_family(invalid, false), None);
        }
    }

    #[test]
    fn an_unset_or_invalid_accent_is_not_clamped_to_a_colour() {
        assert_eq!(
            accent(DesktopSetting::DoubleTriple([0., 0.5, 1.])),
            Some([0, 128, 255])
        );
        for invalid in [-1., 1.1, f64::NAN] {
            assert_eq!(
                accent(DesktopSetting::DoubleTriple([1., invalid, 0.])),
                None
            );
        }
    }

    #[test]
    fn desktop_defaults_follow_changes_but_never_replace_explicit_choices() {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("config.toml");
        let mut settings = config::load_or_create(&path).unwrap().settings;
        let rgb = [20, 120, 200];
        let mut desktop = Appearance {
            font: Some("Cantarell".into()),
            accent: Some(rgb),
        };
        assert!(desktop.apply(&mut settings));
        assert!(!desktop.apply(&mut settings));
        assert_eq!(settings.font, "Cantarell");
        assert_eq!(settings.accent(), Accent::Desktop(rgb));

        assert!(settings.set_font("Cantarell"));
        desktop.font = Some("Adwaita Sans".into());
        desktop.accent = None;
        assert!(desktop.apply(&mut settings));
        assert_eq!(settings.font, "Cantarell");
        assert_eq!(settings.accent(), Accent::Named(AccentColor::Blue));
        assert!(settings.set_accent_color(AccentColor::Blue));
        desktop.accent = Some(rgb);
        assert!(!desktop.apply(&mut settings));

        let mut explicit = config::parse("[appearance]\nfont = 'Inter'\naccent = 'blue'")
            .unwrap()
            .settings;
        assert!(!desktop.apply(&mut explicit));
        assert_eq!(explicit.font, "Inter");
        assert_eq!(explicit.accent(), Accent::Named(AccentColor::Blue));
    }
}
