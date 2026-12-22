// SPDX-License-Identifier: GPL-3.0-only

mod ardia;
mod chromium;
mod dia;
mod firefox;
mod safari;

pub use dia::read_dia_export;
#[cfg(test)]
mod tests;

use std::path::PathBuf;

use crate::source::{chromium_profile, read_limited, support_dir};
use crate::{Error, Source, arc};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TabKind {
    Regular,
    Pinned,
    Favourite,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OpenTab {
    pub url: String,
    pub title: String,
    pub kind: TabKind,
    pub group: String,
}

impl OpenTab {
    pub fn new(address: &str, title: &str, kind: TabKind, group: &str) -> Option<Self> {
        let url = url::Url::parse(address).ok()?;
        if !matches!(url.scheme(), "http" | "https")
            || !url.username().is_empty()
            || url.password().is_some()
        {
            return None;
        }
        Some(Self {
            url: url.into(),
            title: title.trim().chars().take(1024).collect(),
            kind,
            group: group.trim().chars().take(128).collect(),
        })
    }
}

impl Source {
    pub(crate) fn tab_file(self) -> Option<PathBuf> {
        match self {
            Self::Arc => self.find(),
            Self::Ardia => {
                let home = PathBuf::from(std::env::var_os("HOME")?);
                let path = support_dir(&home).join("com.ardia.browser/session.json");
                path.is_file().then_some(path)
            }
            Self::Safari => {
                let home = PathBuf::from(std::env::var_os("HOME")?);
                [
                    "Library/Safari",
                    "Library/Containers/com.apple.Safari/Data/Library/Safari",
                ]
                .map(|dir| home.join(dir).join("LastSession.plist"))
                .into_iter()
                .find(|path| path.is_file())
            }
            Self::Dia => dia::session(&self.chromium_data()?),
            _ => {
                if let Some(data) = self.chromium_data() {
                    return chromium::session(&chromium_profile(&data)?);
                }
                let profile = self.firefox_profile()?;
                [
                    "sessionstore.jsonlz4",
                    "sessionstore-backups/recovery.jsonlz4",
                    "sessionstore-backups/recovery.baklz4",
                    "sessionstore-backups/previous.jsonlz4",
                ]
                .into_iter()
                .map(|file| profile.join(file))
                .filter(|path| path.is_file())
                .max_by_key(|path| path.metadata().and_then(|m| m.modified()).ok())
            }
        }
    }

    pub fn load_tabs(self) -> Result<Vec<OpenTab>, Error> {
        let path = self.tab_file().ok_or(Error::NotFound(self.label()))?;
        let bytes = read_limited(&path)?;
        match self {
            Self::Arc => arc::tabs(&bytes),
            Self::Ardia => ardia::parse(&bytes),
            Self::Safari => safari::parse(&bytes),
            Self::Dia if path.ends_with("StorableProfileContainers.json") => {
                dia::containers(&bytes)
            }
            _ if self.chromium_data().is_some() => chromium::parse(&bytes),
            _ => firefox::parse(&bytes),
        }
    }
}
