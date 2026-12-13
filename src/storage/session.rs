// SPDX-License-Identifier: GPL-3.0-only

use std::fs::{self, File, OpenOptions};
use std::io::{self, Write};
use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

use elaris_core::internal::InternalPage;
use serde::{Deserialize, Serialize};

const SESSION_VERSION: u8 = 5;
const COLLECTION_FORMAT: u8 = 1;
static NEXT_TEMP_FILE: AtomicU64 = AtomicU64::new(1);

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Session {
    version: u8,
    /// Saves share the list; a later snapshot can reuse each unchanged tab independently.
    pub(crate) tabs: Arc<Vec<Arc<SessionTab>>>,
    pub(crate) active_tab: usize,
    /// Positions in `tabs`, kept in sidebar order. Missing fields in version 1 mean regular tabs.
    #[serde(default)]
    pub(crate) favourites: Vec<usize>,
    /// Positions in `tabs`, kept in sidebar order.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub(crate) pinned: Vec<usize>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) split: Option<SessionSplit>,
    /// Splits put away while another page was on screen.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub(crate) parked_splits: Vec<SessionSplit>,
    /// No tab is active: the window shows its blank page with every tab kept asleep or unseen.
    #[serde(default, skip_serializing_if = "is_showing_a_tab")]
    pub(crate) blank: bool,
    /// Tab folders in sidebar order. Metadata that does not parse is dropped, keeping the tabs.
    #[serde(
        default,
        deserialize_with = "lenient_folders",
        skip_serializing_if = "Vec::is_empty"
    )]
    pub(crate) folders: Vec<SessionFolder>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct SessionFolder {
    pub(crate) name: String,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub(crate) collapsed: bool,
    /// Positions in the session's tabs of the tabs directly inside. Restoring skips ones it
    /// cannot use.
    pub(crate) tabs: Vec<usize>,
    /// The enclosing folder's position in the session's folders, which comes earlier.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) parent: Option<usize>,
    /// The section; sessions from before nested folders leave it out and take it from the tabs.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) pinned: Option<bool>,
    /// Where the folder sits among its parent's entries. Restore uses it when none of the
    /// folder's tabs came back to place it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) slot: Option<usize>,
}

fn lenient_folders<'de, D>(deserializer: D) -> Result<Vec<SessionFolder>, D::Error>
where
    D: serde::Deserializer<'de>,
{
    let value = serde_json::Value::deserialize(deserializer)?;
    Ok(serde_json::from_value(value).unwrap_or_default())
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct SessionSplit {
    pub(crate) left: usize,
    pub(crate) right: usize,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub(crate) additional: Vec<usize>,
    /// Left pane share in ten-thousandths. The active tab may be outside this group.
    pub(crate) ratio: u16,
    /// How many panes each row holds, once arranged by hand; empty for an even grid.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub(crate) rows: Vec<usize>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct SessionTab {
    pub(crate) url: String,
    pub(crate) title: String,
    #[serde(default)]
    pub(crate) favicon: Option<std::sync::Arc<SessionFavicon>>,
    /// Favourites and pinned tabs only. Sessions before version 5 pinned them where they were.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) pinned_page: Option<PinnedPage>,
}

/// The page a favourite or pinned tab was pinned on.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct PinnedPage {
    pub(crate) url: String,
    pub(crate) title: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) favicon: Option<std::sync::Arc<SessionFavicon>>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct SessionFavicon {
    pub(crate) width: u32,
    pub(crate) height: u32,
    #[serde(with = "rgba_hex")]
    rgba: Arc<[u8]>,
}

/// Store favicon pixels as compact hex while continuing to read older numeric JSON arrays.
mod rgba_hex {
    use serde::{Deserialize, Deserializer, Serializer, de::Error};
    use std::sync::Arc;

    pub(super) fn serialize<S: Serializer>(bytes: &[u8], serializer: S) -> Result<S::Ok, S::Error> {
        let mut encoded = String::with_capacity(bytes.len().saturating_mul(2));
        const HEX: &[u8; 16] = b"0123456789abcdef";
        for &byte in bytes {
            encoded.push(HEX[usize::from(byte >> 4)] as char);
            encoded.push(HEX[usize::from(byte & 0x0f)] as char);
        }
        serializer.serialize_str(&encoded)
    }

    pub(super) fn deserialize<'de, D: Deserializer<'de>>(
        deserializer: D,
    ) -> Result<Arc<[u8]>, D::Error> {
        #[derive(Deserialize)]
        #[serde(untagged)]
        enum EncodedRgba {
            Legacy(Vec<u8>),
            Hex(String),
        }

        match EncodedRgba::deserialize(deserializer)? {
            EncodedRgba::Legacy(bytes) => Ok(bytes.into()),
            EncodedRgba::Hex(text) => decode(&text).map(Arc::from).map_err(D::Error::custom),
        }
    }

    fn decode(text: &str) -> Result<Vec<u8>, &'static str> {
        if !text.len().is_multiple_of(2) {
            return Err("invalid hex");
        }
        text.as_bytes()
            .as_chunks::<2>()
            .0
            .iter()
            .map(|pair| {
                let high = hex_digit(pair[0]).ok_or("invalid hex")?;
                let low = hex_digit(pair[1]).ok_or("invalid hex")?;
                Ok((high << 4) | low)
            })
            .collect()
    }

    fn hex_digit(byte: u8) -> Option<u8> {
        match byte {
            b'0'..=b'9' => Some(byte - b'0'),
            b'a'..=b'f' => Some(byte - b'a' + 10),
            b'A'..=b'F' => Some(byte - b'A' + 10),
            _ => None,
        }
    }
}

impl Session {
    /// An automatic blank tab alone should not replace the last closed window. Keep persistent
    /// tabs even when their current page is blank, and folders, even empty ones.
    pub(crate) fn has_restorable_tabs(&self) -> bool {
        !self.favourites.is_empty()
            || !self.pinned.is_empty()
            || !self.folders.is_empty()
            || self.tabs.iter().any(|tab| {
                !tab.url.is_empty()
                    && tab.url != "about:blank"
                    && tab.url != InternalPage::NewTab.address()
            })
    }

    /// Holds no tab and no folder, as a window whose last tab moved away.
    pub(crate) fn is_empty(&self) -> bool {
        self.tabs.is_empty() && self.folders.is_empty()
    }

    #[cfg(test)]
    pub(crate) fn new(tabs: Vec<SessionTab>, active_tab: usize) -> Self {
        Self::new_with_sections(
            tabs.into_iter().map(Arc::new).collect(),
            active_tab,
            Vec::new(),
            Vec::new(),
        )
    }

    pub(crate) fn new_with_sections(
        tabs: Vec<Arc<SessionTab>>,
        active_tab: usize,
        favourites: Vec<usize>,
        pinned: Vec<usize>,
    ) -> Self {
        Self {
            version: SESSION_VERSION,
            active_tab: if tabs.is_empty() {
                0
            } else {
                active_tab.min(tabs.len() - 1)
            },
            tabs: Arc::new(tabs),
            favourites,
            pinned,
            split: None,
            parked_splits: Vec::new(),
            blank: false,
            folders: Vec::new(),
        }
    }

    pub(crate) fn section_at(&self, index: usize) -> crate::tab::TabSection {
        if self.favourites.contains(&index) {
            crate::tab::TabSection::Favourite
        } else if self.pinned.contains(&index) {
            crate::tab::TabSection::Pinned
        } else {
            crate::tab::TabSection::Regular
        }
    }

    pub(super) fn is_supported(&self) -> bool {
        matches!(self.version, 1..=SESSION_VERSION)
            && (self.tabs.is_empty() || self.active_tab < self.tabs.len())
            && self
                .split
                .iter()
                .chain(&self.parked_splits)
                .all(|split| split.is_valid(self.tabs.len()))
            && self.favourites.iter().all(|index| *index < self.tabs.len())
            && self.pinned.iter().all(|index| *index < self.tabs.len())
            && !self
                .favourites
                .iter()
                .any(|index| self.pinned.contains(index))
            && self.tabs.iter().all(|tab| {
                tab.favicon.as_deref().is_none_or(SessionFavicon::is_valid)
                    && tab.pinned_page.as_ref().is_none_or(|page| {
                        page.favicon.as_deref().is_none_or(SessionFavicon::is_valid)
                    })
            })
    }
}

impl SessionSplit {
    fn is_valid(&self, tabs: usize) -> bool {
        self.left < tabs
            && self.right < tabs
            && self.left != self.right
            && self.ratio <= 10_000
            && self.additional.iter().all(|index| *index < tabs)
            && !self.additional.contains(&self.left)
            && !self.additional.contains(&self.right)
            && (self.rows.is_empty()
                || (!self.rows.contains(&0)
                    && self
                        .rows
                        .iter()
                        .try_fold(0usize, |sum, row| sum.checked_add(*row))
                        == Some(self.additional.len() + 2)))
    }
}

impl SessionFavicon {
    pub(crate) fn new(width: u32, height: u32, rgba: Vec<u8>) -> Self {
        Self {
            width,
            height,
            rgba: rgba.into(),
        }
    }

    pub(crate) fn rgba(&self) -> &[u8] {
        &self.rgba
    }

    pub(crate) fn shared_rgba(&self) -> Arc<[u8]> {
        self.rgba.clone()
    }

    fn is_valid(&self) -> bool {
        self.width > 0
            && self.height > 0
            && usize::try_from(self.width)
                .ok()
                .and_then(|width| {
                    usize::try_from(self.height)
                        .ok()
                        .and_then(|height| width.checked_mul(height))
                })
                .and_then(|pixels| pixels.checked_mul(4))
                == Some(self.rgba.len())
    }
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct SessionCollection {
    format: u8,
    #[serde(default = "restore_sessions_by_default")]
    restore_on_launch: bool,
    windows: Vec<Session>,
}

fn is_showing_a_tab(blank: &bool) -> bool {
    !blank
}

fn restore_sessions_by_default() -> bool {
    true
}

pub(super) fn load_sessions(path: &Path) -> io::Result<Option<Vec<Session>>> {
    let bytes = match fs::read(path) {
        Ok(bytes) => bytes,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(error) => return Err(error),
    };
    let value: serde_json::Value = serde_json::from_slice(&bytes)
        .map_err(|error| io::Error::new(io::ErrorKind::InvalidData, error))?;
    let (sessions, restore_on_launch) = if value.get("windows").is_some() {
        let collection: SessionCollection = serde_json::from_value(value)
            .map_err(|error| io::Error::new(io::ErrorKind::InvalidData, error))?;
        if collection.format != COLLECTION_FORMAT {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                format!(
                    "unsupported session collection format {}",
                    collection.format
                ),
            ));
        }
        (collection.windows, collection.restore_on_launch)
    } else {
        // Version 1 through 5 single-window files remain valid and migrate on their next save.
        (
            vec![
                serde_json::from_value(value)
                    .map_err(|error| io::Error::new(io::ErrorKind::InvalidData, error))?,
            ],
            true,
        )
    };
    if let Some(unsupported) = sessions.iter().find(|session| !session.is_supported()) {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            format!("unsupported session version {}", unsupported.version),
        ));
    }
    Ok((restore_on_launch && !sessions.is_empty()).then_some(sessions))
}

pub(super) fn write_sessions_atomic(
    path: &Path,
    sessions: &[Session],
    restore_on_launch: bool,
) -> io::Result<()> {
    let collection = SessionCollection {
        format: COLLECTION_FORMAT,
        restore_on_launch,
        windows: sessions.to_vec(),
    };
    let bytes = serde_json::to_vec(&collection)
        .map_err(|error| io::Error::new(io::ErrorKind::InvalidData, error))?;
    write_private_atomic(path, &bytes, "session")
}

/// Replaces `path` with `bytes` in one rename, readable only by the user, syncing it to disk.
pub(super) fn write_private_atomic(path: &Path, bytes: &[u8], prefix: &str) -> io::Result<()> {
    write_private_file(path, bytes, prefix, true)
}

/// Writes a complete private file without replacing an existing destination.
pub(super) fn create_private_atomic(path: &Path, bytes: &[u8], prefix: &str) -> io::Result<()> {
    write_private_file(path, bytes, prefix, false)
}

fn write_private_file(path: &Path, bytes: &[u8], prefix: &str, replace: bool) -> io::Result<()> {
    let id = NEXT_TEMP_FILE.fetch_add(1, Ordering::Relaxed);
    let timestamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos();
    let temp = path.with_file_name(format!(
        ".{prefix}-{}-{timestamp}-{id}.tmp",
        std::process::id()
    ));
    let result = (|| {
        let mut options = OpenOptions::new();
        options.write(true).create_new(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            options.mode(0o600);
        }
        let mut file = options.open(&temp)?;
        file.write_all(bytes)?;
        file.sync_all()?;
        if replace {
            fs::rename(&temp, path)?;
        } else {
            fs::hard_link(&temp, path)?;
            let _ = fs::remove_file(&temp);
        }
        if let Some(parent) = path.parent()
            && let Ok(directory) = File::open(parent)
        {
            let _ = directory.sync_all();
        }
        Ok(())
    })();
    if result.is_err() {
        let _ = fs::remove_file(&temp);
    }
    result
}

#[cfg(test)]
pub(super) fn load_session(path: &Path) -> io::Result<Option<Session>> {
    Ok(load_sessions(path)?.and_then(|sessions| sessions.into_iter().next()))
}

#[cfg(test)]
pub(super) fn write_session_atomic(path: &Path, session: &Session) -> io::Result<()> {
    write_sessions_atomic(path, std::slice::from_ref(session), true)
}

#[cfg(test)]
mod tests {
    use super::SessionSplit;

    #[test]
    fn row_counts_that_overflow_are_invalid() {
        // Wrapped, these rows would sum to the two panes the split holds.
        let split = SessionSplit {
            left: 0,
            right: 1,
            additional: Vec::new(),
            ratio: 5_000,
            rows: vec![usize::MAX, 3],
        };
        assert!(!split.is_valid(2));
    }
}
