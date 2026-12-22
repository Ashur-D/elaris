// SPDX-License-Identifier: GPL-3.0-only

use std::path::{Path, PathBuf};

use super::Source;

impl Source {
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
}
