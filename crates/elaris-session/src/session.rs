// SPDX-License-Identifier: GPL-3.0-only

//! Versioned session snapshots. File permissions and atomic writes belong to the storage worker.
use crate::folder_style::{FolderColor, FolderIcon};
use crate::internal::InternalPage;
use crate::split::{MAX_PANES, Split};
use crate::tabs::{TabId, TabSection};
use serde::{Deserialize, Serialize};
use std::io;
use std::sync::Arc;

const SESSION_VERSION: u8 = 5;
const COLLECTION_FORMAT: u8 = 1;
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Session {
    version: u8,
    /// Saves share the list; a later snapshot can reuse each unchanged tab independently.
    pub tabs: Arc<Vec<Arc<SessionTab>>>,
    pub active_tab: usize,
    /// Positions in `tabs`, kept in sidebar order. Missing fields in version 1 mean regular tabs.
    #[serde(default)]
    pub favourites: Vec<usize>,
    /// Positions in `tabs`, kept in sidebar order.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub pinned: Vec<usize>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub split: Option<SessionSplit>,
    /// Splits put away while another page was on screen.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub parked_splits: Vec<SessionSplit>,
    /// No tab is active: the window shows its blank page with every tab kept asleep or unseen.
    #[serde(default, skip_serializing_if = "is_showing_a_tab")]
    pub blank: bool,
    /// Tab folders in sidebar order. Metadata that does not parse is dropped, keeping the tabs.
    #[serde(
        default,
        deserialize_with = "lenient",
        skip_serializing_if = "Vec::is_empty"
    )]
    pub folders: Vec<SessionFolder>,
    /// The profile and container the window's tabs belong to, as the registry's raw numbers.
    /// Left out for the default profile's default container, so sessions from before profiles
    /// read as that and its files stay readable by older builds. Never a runtime handle.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    identity: Option<SessionIdentity>,
}

/// Raw registry numbers; both nonzero.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SessionIdentity {
    pub profile: u64,
    pub container: u64,
}

impl SessionIdentity {
    /// The profile and container every session before profiles belonged to.
    pub const DEFAULT: Self = Self {
        profile: 1,
        container: 1,
    };
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SessionFolder {
    pub name: String,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub collapsed: bool,
    /// Positions in the session's tabs of the tabs directly inside. Restoring skips ones it
    /// cannot use.
    pub tabs: Vec<usize>,
    /// The enclosing folder's position in the session's folders, which comes earlier.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub parent: Option<usize>,
    /// The section; sessions from before nested folders leave it out and take it from the tabs.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pinned: Option<bool>,
    /// Where the folder sits among its parent's entries. Restore uses it when none of the
    /// folder's tabs came back to place it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub slot: Option<usize>,
    /// Unset draws the plain folder. An icon this build does not know reads as unset.
    #[serde(
        default,
        deserialize_with = "lenient",
        skip_serializing_if = "Option::is_none"
    )]
    pub icon: Option<FolderIcon>,
    /// Unset draws the folder in the interface's own colours. Unknown colours read as unset.
    #[serde(
        default,
        deserialize_with = "lenient",
        skip_serializing_if = "Option::is_none"
    )]
    pub color: Option<FolderColor>,
}

/// Reads a value that does not parse as its default, so a session from another build keeps its
/// tabs and only loses the folder metadata it cannot read.
fn lenient<'de, D, T>(deserializer: D) -> Result<T, D::Error>
where
    D: serde::Deserializer<'de>,
    T: serde::de::DeserializeOwned + Default,
{
    let value = serde_json::Value::deserialize(deserializer)?;
    Ok(serde_json::from_value(value).unwrap_or_default())
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SessionSplit {
    pub left: usize,
    pub right: usize,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub additional: Vec<usize>,
    /// Left pane share in ten-thousandths. The active tab may be outside this group.
    pub ratio: u16,
    /// How many panes each row holds, once arranged by hand; empty for an even grid.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub rows: Vec<usize>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SessionTab {
    pub url: String,
    pub title: String,
    #[serde(default)]
    pub favicon: Option<std::sync::Arc<SessionFavicon>>,
    /// Favourites and pinned tabs only. Sessions before version 5 pinned them where they were.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pinned_page: Option<PinnedPage>,
    /// The name the user gave the tab, shown in place of `title`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub custom_title: Option<String>,
}

/// The page a favourite or pinned tab was pinned on.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PinnedPage {
    pub url: String,
    pub title: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub favicon: Option<std::sync::Arc<SessionFavicon>>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SessionFavicon {
    pub width: u32,
    pub height: u32,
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

/// Which saved pages the startup settings allow this window to reopen.
#[derive(Clone, Copy)]
pub enum Restore {
    All { skip_blank: bool },
    Persistent,
}

impl Session {
    /// Preserve holes for omitted pages. Folder and split references use original indices.
    pub fn restore_tabs(
        &self,
        mode: Restore,
        mut open: impl FnMut(&SessionTab, bool, TabSection) -> Option<TabId>,
    ) -> Vec<Option<TabId>> {
        let mut sections = vec![TabSection::Regular; self.tabs.len()];
        for (indices, section) in [
            (&self.pinned, TabSection::Pinned),
            (&self.favourites, TabSection::Favourite),
        ] {
            for &index in indices {
                if let Some(slot) = sections.get_mut(index) {
                    *slot = section;
                }
            }
        }
        self.tabs
            .iter()
            .zip(sections)
            .enumerate()
            .map(|(index, (tab, section))| {
                let deferred = match mode {
                    Restore::Persistent if section == TabSection::Regular => return None,
                    Restore::Persistent => true,
                    Restore::All { skip_blank: true }
                        if section == TabSection::Regular && tab.url == "about:blank" =>
                    {
                        return None;
                    }
                    Restore::All { .. } => self.blank || index != self.active_tab,
                };
                open(tab, deferred, section)
            })
            .collect()
    }

    /// An automatic blank tab alone should not replace the last closed window. Keep persistent
    /// tabs even when their current page is blank, and folders, even empty ones.
    pub fn has_restorable_tabs(&self) -> bool {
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
    pub fn is_empty(&self) -> bool {
        self.tabs.is_empty() && self.folders.is_empty()
    }

    pub fn new(tabs: Vec<SessionTab>, active_tab: usize) -> Self {
        Self::new_with_sections(
            tabs.into_iter().map(Arc::new).collect(),
            active_tab,
            Vec::new(),
            Vec::new(),
        )
    }

    pub fn new_with_sections(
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
            identity: None,
        }
    }

    /// Records who owns the tabs. The default identity is left implicit.
    pub fn set_identity(&mut self, identity: SessionIdentity) {
        self.identity = (identity != SessionIdentity::DEFAULT).then_some(identity);
    }

    /// Who owns the tabs; a session that never recorded one belongs to the default.
    pub fn identity(&self) -> SessionIdentity {
        self.identity.unwrap_or(SessionIdentity::DEFAULT)
    }

    pub fn section_at(&self, index: usize) -> TabSection {
        if self.favourites.contains(&index) {
            TabSection::Favourite
        } else if self.pinned.contains(&index) {
            TabSection::Pinned
        } else {
            TabSection::Regular
        }
    }

    pub fn is_supported(&self) -> bool {
        matches!(self.version, 1..=SESSION_VERSION)
            && self
                .identity
                .is_none_or(|owner| owner.profile != 0 && owner.container != 0)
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
    /// Rebuilds a saved split from the tabs `restored` by session index, dropping missing ones.
    pub fn restore(&self, restored: &[Option<TabId>]) -> Option<Split> {
        let mut panes = [None; MAX_PANES];
        let indices = [self.left, self.right]
            .into_iter()
            .chain(self.additional.iter().copied());
        for (pane, index) in panes.iter_mut().zip(indices) {
            *pane = restored.get(index).copied().flatten();
        }
        let rows = (!self.rows.is_empty()).then(|| {
            let mut rows = [0; MAX_PANES];
            let lengths = self.rows.iter().enumerate();
            let numbers = lengths.flat_map(|(row, length)| std::iter::repeat_n(row, *length));
            for (pane, row) in rows.iter_mut().zip(numbers) {
                *pane = u8::try_from(row).unwrap_or(u8::MAX);
            }
            rows
        });
        Split {
            panes,
            pane_count: (self.additional.len() + 2).min(MAX_PANES),
            ratio: f32::from(self.ratio) / 10_000.0,
            rows,
        }
        .compacted(None)
    }

    pub fn capture(split: &Split, index: impl Fn(TabId) -> Option<usize>) -> Option<Self> {
        let mut indices = split.tabs().filter_map(index);
        let left = indices.next()?;
        let right = indices.next()?;
        let additional: Vec<_> = indices.collect();
        // Saved splits hold no empty panes, so their rows only count the tabs.
        let rows = split
            .compacted(None)
            .filter(|split| split.rows.is_some() && split.pane_count == additional.len() + 2)
            .map(|split| split.row_ranges().iter().map(|range| range.len()).collect())
            .unwrap_or_default();
        Some(Self {
            left,
            right,
            additional,
            ratio: (split.ratio * 10_000.0).round() as u16,
            rows,
        })
    }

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
    pub fn new(width: u32, height: u32, rgba: Vec<u8>) -> Self {
        Self {
            width,
            height,
            rgba: rgba.into(),
        }
    }

    pub fn rgba(&self) -> &[u8] {
        &self.rgba
    }

    pub fn shared_rgba(&self) -> Arc<[u8]> {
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
struct SessionCollection<T> {
    format: u8,
    #[serde(default = "restore_sessions_by_default")]
    restore_on_launch: bool,
    windows: T,
}

fn is_showing_a_tab(blank: &bool) -> bool {
    !blank
}

fn restore_sessions_by_default() -> bool {
    true
}

pub fn decode(bytes: &[u8]) -> io::Result<Option<Vec<Session>>> {
    let value: serde_json::Value = serde_json::from_slice(bytes)
        .map_err(|error| io::Error::new(io::ErrorKind::InvalidData, error))?;
    let (sessions, restore_on_launch) = if value.get("windows").is_some() {
        let collection: SessionCollection<Vec<Session>> = serde_json::from_value(value)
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

pub fn encode(sessions: &[Session], restore_on_launch: bool) -> io::Result<Vec<u8>> {
    let collection = SessionCollection {
        format: COLLECTION_FORMAT,
        restore_on_launch,
        windows: sessions,
    };
    serde_json::to_vec(&collection)
        .map_err(|error| io::Error::new(io::ErrorKind::InvalidData, error))
}
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn folder_style_reads_unknown_or_missing_values_as_unset_and_keeps_the_folders() {
        let folders = |styles: &str| {
            let text = format!(r#"{{"version":5,"tabs":[],"active_tab":0,"folders":[{styles}]}}"#);
            let windows = decode(text.as_bytes()).unwrap().unwrap();
            windows[0]
                .folders
                .iter()
                .map(|folder| (folder.icon, folder.color))
                .collect::<Vec<_>>()
        };
        assert_eq!(
            folders(
                r##"{"name":"A","tabs":[],"icon":"code","color":"teal"},
                {"name":"B","tabs":[]},
                {"name":"C","tabs":[],"icon":"rocket","color":"#ff0000"},
                {"name":"D","tabs":[],"icon":7,"color":null}"##
            ),
            [
                (Some(FolderIcon::Code), Some(FolderColor::Teal)),
                (None, None),
                (None, None),
                (None, None),
            ]
        );
    }

    #[test]
    fn the_default_identity_is_implicit_and_others_round_trip() {
        let mut session = Session::new(Vec::new(), 0);
        session.set_identity(SessionIdentity::DEFAULT);
        let json = serde_json::to_string(&session).unwrap();
        assert!(
            !json.contains("identity"),
            "default files stay unchanged: {json}"
        );
        assert_eq!(session.identity(), SessionIdentity::DEFAULT);

        let other = SessionIdentity {
            profile: 3,
            container: 2,
        };
        session.set_identity(other);
        let bytes = encode(&[session], true).unwrap();
        let loaded = decode(&bytes).unwrap().unwrap();
        assert_eq!(loaded[0].identity(), other);
        assert!(
            !String::from_utf8(bytes).unwrap().contains("native"),
            "runtime handles are never saved"
        );
    }

    #[test]
    fn folder_style_round_trips_and_unset_style_is_not_written() {
        let mut session = Session::new(Vec::new(), 0);
        let folder = |icon, color| SessionFolder {
            name: "F".into(),
            collapsed: false,
            tabs: Vec::new(),
            parent: None,
            pinned: Some(true),
            slot: None,
            icon,
            color,
        };
        session.folders = vec![
            folder(Some(FolderIcon::Home), Some(FolderColor::Pink)),
            folder(Some(FolderIcon::Game), None),
            folder(None, None),
        ];
        let bytes = encode(std::slice::from_ref(&session), true).unwrap();
        let text = String::from_utf8(bytes.clone()).unwrap();
        assert_eq!(text.matches("\"icon\"").count(), 2);
        assert_eq!(text.matches("\"color\"").count(), 1);
        assert_eq!(decode(&bytes).unwrap().unwrap(), [session]);
    }

    #[test]
    fn zero_identities_are_rejected() {
        for owner in [
            r#"{"profile":0,"container":1}"#,
            r#"{"profile":1,"container":0}"#,
        ] {
            let json = format!(r#"{{"version":5,"tabs":[],"active_tab":0,"identity":{owner}}}"#);
            assert!(decode(json.as_bytes()).is_err(), "{owner}");
        }
    }

    #[test]
    fn legacy_session_preserves_indices_and_defers_persistent_tabs() {
        let legacy = br#"{"version":1,"tabs":[{"url":"about:blank","title":""},{"url":"https://example.org","title":"Example"}],"active_tab":1,"favourites":[1]}"#;
        let windows = decode(legacy).unwrap().unwrap();
        let session = &windows[0];
        for (mode, expected) in [
            (Restore::Persistent, true),
            (Restore::All { skip_blank: true }, false),
        ] {
            let id = TabId::from_raw(7);
            let restored = session.restore_tabs(mode, |_, deferred, section| {
                assert_eq!(section, TabSection::Favourite);
                assert_eq!(deferred, expected);
                Some(id)
            });
            assert_eq!(restored, [None, Some(id)]);
        }
        assert!(decode(&encode(&windows, false).unwrap()).unwrap().is_none());
        assert_eq!(
            decode(&encode(&windows, true).unwrap()).unwrap().unwrap(),
            windows
        );
    }

    #[test]
    fn split_restore_drops_missing_pages_without_shifting_other_indices() {
        let ids = [1, 2, 3].map(TabId::from_raw);
        let split = Split::of(&ids, 0.625).unwrap();
        let saved =
            SessionSplit::capture(&split, |id| ids.iter().position(|&tab| tab == id)).unwrap();
        let restored = saved.restore(&[Some(ids[0]), None, Some(ids[2])]).unwrap();
        assert_eq!(restored.tabs().collect::<Vec<_>>(), [ids[0], ids[2]]);
        assert_eq!(restored.ratio, split.ratio);
    }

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
