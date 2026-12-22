// SPDX-License-Identifier: GPL-3.0-only

//! The browsers Elaris imports from, and where each keeps its bookmarks.

use std::fs;
use std::io::{self, Read};
use std::path::{Path, PathBuf};

use crate::{Error, Import, MAX_FILE_BYTES, arc, ardia, chromium, firefox, safari};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Source {
    Arc,
    Dia,
    Ardia,
    Helium,
    Chrome,
    Safari,
    Firefox,
    Brave,
    Edge,
    Vivaldi,
    Opera,
    Chromium,
    Zen,
    LibreWolf,
    Waterfox,
    Floorp,
}

impl Source {
    pub const ALL: [Self; 16] = [
        Self::Arc,
        Self::Dia,
        Self::Ardia,
        Self::Helium,
        Self::Chrome,
        Self::Safari,
        Self::Firefox,
        Self::Brave,
        Self::Edge,
        Self::Vivaldi,
        Self::Opera,
        Self::Chromium,
        Self::Zen,
        Self::LibreWolf,
        Self::Waterfox,
        Self::Floorp,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::Arc => "Arc",
            Self::Dia => "Dia",
            Self::Ardia => "Ardia",
            Self::Helium => "Helium",
            Self::Chrome => "Chrome",
            Self::Safari => "Safari",
            Self::Firefox => "Firefox",
            Self::Brave => "Brave",
            Self::Edge => "Edge",
            Self::Vivaldi => "Vivaldi",
            Self::Opera => "Opera",
            Self::Chromium => "Chromium",
            Self::Zen => "Zen",
            Self::LibreWolf => "LibreWolf",
            Self::Waterfox => "Waterfox",
            Self::Floorp => "Floorp",
        }
    }

    /// The installed app: its bundle on macOS, its desktop entry on Linux. Its icon comes from
    /// here, and a browser without one isn't offered during setup.
    pub fn app(self) -> Option<PathBuf> {
        let home = PathBuf::from(std::env::var_os("HOME")?);
        if cfg!(target_os = "macos") {
            let names: &[&str] = match self {
                Self::Arc => &["Arc"],
                Self::Dia => &["Dia"],
                Self::Ardia => &["Ardia"],
                Self::Helium => &["Helium"],
                Self::Chrome => &["Google Chrome"],
                Self::Safari => &["Safari"],
                Self::Firefox => &["Firefox"],
                Self::Brave => &["Brave Browser"],
                Self::Edge => &["Microsoft Edge"],
                Self::Vivaldi => &["Vivaldi"],
                Self::Opera => &["Opera"],
                Self::Chromium => &["Chromium"],
                Self::Zen => &["Zen", "Zen Browser"],
                Self::LibreWolf => &["LibreWolf"],
                Self::Waterfox => &["Waterfox"],
                Self::Floorp => &["Floorp"],
            };
            let roots = [PathBuf::from("/Applications"), home.join("Applications")];
            return roots.iter().find_map(|root| {
                names
                    .iter()
                    .map(|name| root.join(format!("{name}.app")))
                    .find(|path| path.is_dir())
            });
        }
        let entries: &[&str] = match self {
            Self::Helium => &["helium"],
            Self::Chrome => &["google-chrome"],
            Self::Firefox => &["firefox", "org.mozilla.firefox"],
            Self::Brave => &["brave-browser", "com.brave.Browser"],
            Self::Edge => &["microsoft-edge", "com.microsoft.Edge"],
            Self::Vivaldi => &["vivaldi-stable", "com.vivaldi.Vivaldi"],
            Self::Opera => &["opera", "com.opera.Opera"],
            Self::Chromium => &["chromium", "chromium-browser", "org.chromium.Chromium"],
            Self::Zen => &["zen", "app.zen_browser.zen"],
            Self::LibreWolf => &["librewolf", "io.gitlab.librewolf-community"],
            Self::Waterfox => &["waterfox", "net.waterfox.waterfox"],
            Self::Floorp => &["floorp", "one.ablaze.floorp"],
            Self::Arc | Self::Dia | Self::Ardia | Self::Safari => &[],
        };
        let data = std::env::var_os("XDG_DATA_HOME")
            .map(PathBuf::from)
            .unwrap_or_else(|| home.join(".local/share"));
        let mut dirs = vec![
            data.join("applications"),
            data.join("flatpak/exports/share/applications"),
        ];
        let system = std::env::var("XDG_DATA_DIRS")
            .unwrap_or_else(|_| "/usr/local/share:/usr/share".to_owned());
        dirs.extend(
            system
                .split(':')
                .map(|dir| Path::new(dir).join("applications")),
        );
        dirs.push(PathBuf::from("/var/lib/flatpak/exports/share/applications"));
        dirs.iter().find_map(|dir| {
            entries
                .iter()
                .map(|entry| dir.join(format!("{entry}.desktop")))
                .find(|path| path.is_file())
        })
    }

    /// Whether this browser has data that can be imported.
    pub fn is_available(self) -> bool {
        if let Some(data) = self.chromium_data() {
            if self == Self::Arc && self.find().is_some()
                || self == Self::Dia && data.parent().is_some_and(|dir| dir.join("StorableProfileContainers.json").is_file())
            {
                return true;
            }
            return CHROMIUM_FILES.iter().any(|file| data.join(file).exists())
                || last_profile(&data, chromium_name, CHROMIUM_FILES).is_some();
        }
        self.find().is_some() || self.tab_file().is_some() || self.has_history()
    }

    /// Reads this browser's bookmarks.
    pub fn load(self) -> Result<Import, Error> {
        let path = self.find().ok_or(Error::NotFound(self.label()))?;
        self.read(&path).map_err(|error| match error {
            // Reading failed on a file macOS may be hiding, not one that's broken.
            Error::Invalid(_) if !readable(&path) => Error::Denied(self.label()),
            other => other,
        })
    }

    fn read(self, path: &Path) -> Result<Import, Error> {
        match self {
            Self::Arc => arc::parse(&read_limited(path)?),
            Self::Safari => safari::parse(&read_limited(path)?),
            Self::Ardia => ardia::parse(&read_limited(path)?),
            Self::Firefox | Self::Zen | Self::LibreWolf | Self::Waterfox | Self::Floorp => {
                firefox::read(path)
            }
            Self::Dia
            | Self::Helium
            | Self::Chrome
            | Self::Brave
            | Self::Edge
            | Self::Vivaldi
            | Self::Opera
            | Self::Chromium => chromium::parse(&String::from_utf8_lossy(&read_limited(path)?)),
        }
    }

    /// The file holding the bookmarks, when it exists.
    pub(crate) fn find(self) -> Option<PathBuf> {
        let home = PathBuf::from(std::env::var_os("HOME")?);
        let support = support_dir(&home);
        match self {
            Self::Arc => existing(support.join("Arc/StorableSidebar.json")),
            Self::Ardia => existing(support.join("com.ardia.browser/bookmarks-cache.json")),
            Self::Safari => {
                // Newer macOS keeps it in Safari's container. Both are hidden from apps without
                // Full Disk Access, so with Safari installed, offer the import and say why it fails.
                let plain = home.join("Library/Safari/Bookmarks.plist");
                let contained = home.join(
                    "Library/Containers/com.apple.Safari/Data/Library/Safari/Bookmarks.plist",
                );
                protected(plain.clone())
                    .or_else(|| protected(contained))
                    .or_else(|| {
                        Path::new("/Applications/Safari.app")
                            .is_dir()
                            .then_some(plain)
                    })
            }
            _ => self
                .places()
                .or_else(|| chromium_file(&self.chromium_data()?, "Bookmarks")),
        }
    }

    /// The user data directory of a Chromium browser, holding its profiles.
    pub(crate) fn chromium_data(self) -> Option<PathBuf> {
        let home = PathBuf::from(std::env::var_os("HOME")?);
        let support = support_dir(&home);
        let mac = cfg!(target_os = "macos");
        let pick = |mac_dir: &str, linux_dir: &str| {
            Some(support.join(if mac { mac_dir } else { linux_dir }))
        };
        match self {
            Self::Arc => pick("Arc/User Data", "arc"),
            Self::Dia => pick("Dia/User Data", "dia"),
            Self::Helium => pick("net.imput.helium", "helium"),
            Self::Chrome => pick("Google/Chrome", "google-chrome"),
            Self::Brave => pick("BraveSoftware/Brave-Browser", "BraveSoftware/Brave-Browser"),
            Self::Edge => pick("Microsoft Edge", "microsoft-edge"),
            Self::Vivaldi => pick("Vivaldi", "vivaldi"),
            Self::Chromium => pick("Chromium", "chromium"),
            Self::Opera => pick("com.operasoftware.Opera", "opera"),
            _ => None,
        }
    }

    pub(crate) fn places(self) -> Option<PathBuf> {
        existing(self.firefox_profile()?.join("places.sqlite"))
    }

    pub(crate) fn firefox_profile(self) -> Option<PathBuf> {
        let home = PathBuf::from(std::env::var_os("HOME")?);
        let support = support_dir(&home);
        // Firefox forks keep profiles under their own name: in Application Support on macOS,
        // in a dot directory in the home folder on Linux.
        let (mac_dir, linux_dir) = match self {
            Self::Firefox => ("Firefox", ".mozilla/firefox"),
            Self::Zen => ("zen", ".zen"),
            Self::LibreWolf => ("librewolf", ".librewolf"),
            Self::Waterfox => ("Waterfox", ".waterfox"),
            Self::Floorp => ("Floorp", ".floorp"),
            _ => return None,
        };
        let profiles = if cfg!(target_os = "macos") {
            support.join(mac_dir).join("Profiles")
        } else {
            home.join(linux_dir)
        };
        last_profile(
            &profiles,
            |_| true,
            &[
                "places.sqlite",
                "sessionstore.jsonlz4",
                "sessionstore-backups/recovery.jsonlz4",
            ],
        )
    }
}

/// Where browsers keep their data: Application Support on macOS, the XDG config home on Linux.
pub(crate) fn support_dir(home: &Path) -> PathBuf {
    if cfg!(target_os = "macos") {
        home.join("Library/Application Support")
    } else {
        std::env::var_os("XDG_CONFIG_HOME")
            .map(PathBuf::from)
            .unwrap_or_else(|| home.join(".config"))
    }
}

pub(crate) fn chromium_file(data: &Path, file: &str) -> Option<PathBuf> {
    existing(chromium_profile(data)?.join(file))
}

const CHROMIUM_FILES: &[&str] = &["Bookmarks", "History", "Sessions", "Current Session", "Last Session", "tabs.db"];

fn chromium_name(name: &str) -> bool {
    name == "Default" || name.starts_with("Profile ") && !name.contains(['/', '\\'])
}

pub(crate) fn chromium_profile(data: &Path) -> Option<PathBuf> {
    if let Ok(bytes) = read_limited(&data.join("Local State"))
        && let Ok(state) = serde_json::from_slice::<serde_json::Value>(&bytes)
        && let Some(name) = state.pointer("/profile/last_used").and_then(|v| v.as_str())
        && chromium_name(name)
        && data.join(name).is_dir()
    {
        return Some(data.join(name));
    }
    last_profile(data, chromium_name, CHROMIUM_FILES)
    .or_else(|| data.is_dir().then(|| data.to_owned()))
}

fn last_profile(dir: &Path, keep: impl Fn(&str) -> bool, files: &[&str]) -> Option<PathBuf> {
    fs::read_dir(dir)
        .ok()?
        .flatten()
        .filter(|entry| keep(&entry.file_name().to_string_lossy()))
        .filter_map(|entry| {
            let path = entry.path();
            let modified = files
                .iter()
                .filter_map(|file| path.join(file).metadata().ok()?.modified().ok())
                .max()?;
            Some((modified, path))
        })
        .max()
        .map(|(_, path)| path)
}

fn existing(path: PathBuf) -> Option<PathBuf> {
    path.is_file().then_some(path)
}

/// Like [`existing`], but a file macOS hides from apps without Full Disk Access still counts, so
/// importing can say what is wrong instead of claiming the browser is missing.
fn protected(path: PathBuf) -> Option<PathBuf> {
    match fs::metadata(&path) {
        Ok(meta) => meta.is_file().then_some(path),
        Err(error) => (error.kind() == io::ErrorKind::PermissionDenied).then_some(path),
    }
}

fn readable(path: &Path) -> bool {
    fs::File::open(path).is_ok()
}

/// A file's bytes, refusing one larger than any real bookmark export.
pub(crate) fn read_limited(path: &Path) -> Result<Vec<u8>, Error> {
    let denied = |error: io::Error| match error.kind() {
        io::ErrorKind::PermissionDenied => Error::Invalid("it can't be read".to_owned()),
        _ => Error::invalid(error),
    };
    let mut bytes = Vec::new();
    fs::File::open(path)
        .map_err(denied)?
        .take(MAX_FILE_BYTES + 1)
        .read_to_end(&mut bytes)
        .map_err(denied)?;
    if bytes.len() as u64 > MAX_FILE_BYTES {
        return Err(Error::invalid("it is too large"));
    }
    Ok(bytes)
}
