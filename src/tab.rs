// SPDX-License-Identifier: GPL-3.0-only

//! A tab: its stable identity, what the interface shows about its page, and what the engine was
//! last told about it. The browser owns every tab and is the only one to change them.

use crate::engine::{FindResult, Surface, TabUpdate, Thumbnail};
use elaris_core::internal::InternalRoute;
use elaris_core::permissions::{PermissionKind, PermissionState, PermissionStore};
use elaris_core::settings::SiteForceDark;
use elaris_ui::Pixels;
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Mutex, OnceLock};

/// A tab's position in the sidebar. Tabs remain the same live objects when this changes.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum TabSection {
    Favourite,
    Pinned,
    #[default]
    Regular,
}

impl TabSection {
    pub(crate) const ORDER: [Self; 3] = [Self::Favourite, Self::Pinned, Self::Regular];
}

/// A tab's identity, stable for as long as the tab is open and never reused afterwards, so a
/// stale id can only miss, never reach another tab.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) struct TabId(u64);

static NEXT_TAB_ID: AtomicU64 = AtomicU64::new(1);
static NEXT_FOLDER_ID: AtomicU64 = AtomicU64::new(1);

/// A tab folder's identity, unique across windows and never reused, so a folder put back after
/// a failed move cannot collide with one made since.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) struct FolderId(u64);

impl FolderId {
    pub(crate) fn next() -> Self {
        Self(NEXT_FOLDER_ID.fetch_add(1, Ordering::Relaxed))
    }

    pub(crate) fn raw(self) -> u64 {
        self.0
    }
}
static LIVE_TAB_IDS: OnceLock<Mutex<HashSet<u64>>> = OnceLock::new();
/// Each open popup with the tab that opened it, across every window, as (popup, opener).
static OPENERS: Mutex<Vec<(u64, u64)>> = Mutex::new(Vec::new());

fn openers() -> std::sync::MutexGuard<'static, Vec<(u64, u64)>> {
    OPENERS
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

impl TabId {
    /// No tab's id: ids start at 1. Stands in where a drag of an empty folder needs one.
    pub(crate) const NONE: Self = Self(0);

    /// The number Ladybird tags the tab's view and events with.
    pub(crate) fn raw(self) -> u64 {
        self.0
    }

    #[cfg_attr(not(any(test, feature = "ladybird-bridge")), allow(dead_code))]
    pub(crate) fn from_raw(raw: u64) -> Self {
        Self(raw)
    }

    pub(crate) fn next() -> Self {
        let id = Self(NEXT_TAB_ID.fetch_add(1, Ordering::Relaxed));
        LIVE_TAB_IDS
            .get_or_init(|| Mutex::new(HashSet::new()))
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .insert(id.0);
        id
    }

    pub(crate) fn release(self) {
        openers().retain(|&(popup, opener)| popup != self.0 && opener != self.0);
        if let Some(ids) = LIVE_TAB_IDS.get() {
            ids.lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner)
                .remove(&self.0);
        }
    }

    /// Records that `opener` opened this popup, which may talk back to it through
    /// `window.opener`, as a sign-in window does.
    pub(crate) fn set_opener(self, opener: TabId) {
        openers().push((self.0, opener.0));
    }

    /// Whether a popup this tab opened is still open.
    pub(crate) fn has_open_popup(self) -> bool {
        openers().iter().any(|&(_, opener)| opener == self.0)
    }

    pub(crate) fn is_live(self) -> bool {
        LIVE_TAB_IDS.get().is_some_and(|ids| {
            ids.lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner)
                .contains(&self.0)
        })
    }
}

pub(crate) struct Tab {
    id: TabId,
    section: TabSection,
    /// The window folder holding the tab. [`crate::browser::Browser`] keeps each folder's tabs
    /// one unbroken run of pinned or regular tabs.
    folder: Option<FolderId>,
    /// Where a favourite or pinned tab was pinned, which resetting it goes back to. Only
    /// favourites and pinned tabs have one.
    pinned_page: Option<crate::storage::PinnedPage>,
    /// The page's address, once Ladybird has committed it; the address asked for until then.
    pub(crate) url: String,
    /// Last top-level URL Ladybird confirmed as committed.
    pub(crate) committed_url: String,
    pub(crate) title: String,
    pub(crate) loading: bool,
    pub(crate) load_progress: LoadProgress,
    pub(crate) ime_caret: Option<[i32; 4]>,
    pub(crate) hovered_link: String,
    /// Whether the hovered-link bubble has moved to the right to stay clear of the pointer.
    pub(crate) hovered_link_right: bool,
    pub(crate) tooltip: String,
    pub(crate) page_cursor: elaris_ui::Cursor,
    pub(crate) page_dialog: Option<PageDialog>,
    pub(crate) permission_prompt: Option<elaris::ladybird::PermissionPrompt>,
    /// Read-back for the open private Site Control Centre, never written to storage.
    pub(crate) private_site_permissions: Option<[PermissionState; PermissionKind::ALL.len()]>,
    /// Read-back for the private site's temporary force-dark choice.
    pub(crate) private_site_force_dark: SiteForceDark,
    pub(crate) external_url: Option<elaris::ladybird::ExternalUrl>,
    /// The step of a site's passkey ceremony that waits for the user.
    pub(crate) passkey: Option<crate::passkey::PasskeyState>,
    /// Accessibility reports not yet applied; the browser applies them with the page zoom.
    pub(crate) accessibility_events: Vec<elaris::ladybird::AccessibilityEvent>,
    pub(crate) accessibility: crate::page_accessibility::PageAccessibility,
    pub(crate) web_fullscreen: bool,
    pub(crate) playing_audio: bool,
    /// The user muted the tab. The engine forgets it with the view, so each new view gets it again.
    pub(crate) muted: bool,
    /// The page's process crashed or ran out of memory; a reload recovers it.
    pub(crate) crash: Option<elaris::ladybird::Crash>,
    /// When a crash last reloaded this page by itself, so a page that keeps crashing isn't
    /// reloaded in a loop.
    pub(crate) crash_reloaded: Option<std::time::Instant>,
    /// What the page can be translated into.
    pub(crate) translation: elaris::ladybird::Translation,
    /// Memory Saver closed the page's view; it loads again when next shown.
    pub(crate) asleep: bool,
    /// Why Ladybird last kept the tab loaded when asked to put it to sleep, until it is next shown.
    pub(crate) kept_awake: Vec<elaris_memory_saver::AwakeReason>,
    /// When the tab was last shown, from which Memory Saver judges how idle it is.
    pub(crate) last_seen: std::time::Instant,
    pub(crate) permissions_in_use: [bool; PermissionKind::ALL.len()],
    pub(crate) awaiting_close: bool,
    pub(crate) favicon: Option<Pixels>,
    greyscale_favicon: OnceLock<Pixels>,
    pub(crate) favicon_data: Option<std::sync::Arc<crate::storage::SessionFavicon>>,
    pub(crate) error: Option<String>,
    pub(crate) internal: Option<InternalRoute>,
    /// Whether the omnibox is showing on this tab, so it is there again when the tab is. Only a
    /// tab with no address to edit keeps it; a New Tab starts with it showing.
    pub(crate) omnibox_open: bool,
    pub(crate) zoom_override: Option<u16>,
    pub(crate) navigation_items: Vec<elaris::ladybird::NavigationItem>,
    pub(crate) navigation_request: u64,
    pub(crate) can_go_back: bool,
    pub(crate) can_go_forward: bool,
    /// The query and latest acknowledged Ladybird result for this tab.
    pub(crate) find: FindState,
    /// Where the engine shows the page's frames, which the viewport scales to its bounds.
    pub(crate) surface: Surface,
    /// Weak handle to the engine's last cached preview, scoped to this surface.
    pub(crate) thumbnail: Option<Thumbnail>,
    /// Old page updates are ignored until the engine confirms it has closed this view.
    pub(crate) pending_view_reset: Option<u64>,
    pub(crate) engine: Applied,
}

/// What the engine was last told about the tab, so the browser sends only what changed.
#[derive(Default)]
pub(crate) struct Applied {
    /// Whether the engine has a view for this tab.
    pub(crate) opened: bool,
    /// The first page, held until the view can lay it out at its real size.
    pub(crate) pending_load: Option<String>,
    /// Restored background tabs wait until selected before their first layout and load.
    pub(crate) deferred_load: bool,
    /// The device-pixel size and scale the view was last given.
    pub(crate) viewport: Option<(i32, i32, f64)>,
    pub(crate) focused: bool,
    /// Views start visible.
    pub(crate) hidden: bool,
    /// The Compositor shows the view's frames in a layer of its own (`ViewCommand::HostLayer`).
    pub(crate) hosted: bool,
    /// The surface's frame count at the last poll.
    pub(crate) frames: u64,
    /// Asked to sleep, and waiting for Ladybird's answer.
    pub(crate) sleep_requested: bool,
    /// The user asked for this sleep while Memory Saver's request was out, so it sleeps even if
    /// Ladybird keeps it awake.
    pub(crate) force_sleep: bool,
    /// The first page is a sleeping tab's, whose history Ladybird restores.
    pub(crate) restore: bool,
}

pub(crate) struct PageDialog {
    pub(crate) request: elaris::ladybird::PageDialog,
    pub(crate) response: elaris_ui::TextEdit,
}

impl Tab {
    pub(crate) fn new(id: TabId, url: String) -> Self {
        Self {
            id,
            section: TabSection::Regular,
            folder: None,
            pinned_page: None,
            url: url.clone(),
            committed_url: "about:blank".to_owned(),
            title: String::new(),
            loading: false,
            load_progress: LoadProgress::default(),
            ime_caret: None,
            hovered_link: String::new(),
            hovered_link_right: false,
            tooltip: String::new(),
            page_cursor: elaris_ui::Cursor::Default,
            page_dialog: None,
            permission_prompt: None,
            private_site_permissions: None,
            private_site_force_dark: SiteForceDark::FollowGlobal,
            external_url: None,
            passkey: None,
            accessibility_events: Vec::new(),
            accessibility: Default::default(),
            web_fullscreen: false,
            playing_audio: false,
            muted: false,
            crash: None,
            crash_reloaded: None,
            translation: Default::default(),
            asleep: false,
            kept_awake: Vec::new(),
            last_seen: std::time::Instant::now(),
            permissions_in_use: [false; PermissionKind::ALL.len()],
            awaiting_close: false,
            favicon: None,
            greyscale_favicon: OnceLock::new(),
            favicon_data: None,
            error: None,
            internal: None,
            omnibox_open: false,
            zoom_override: None,
            navigation_items: Vec::new(),
            navigation_request: 0,
            can_go_back: false,
            can_go_forward: false,
            find: FindState::default(),
            surface: Surface::default(),
            thumbnail: None,
            pending_view_reset: None,
            engine: Applied {
                pending_load: Some(url),
                ..Applied::default()
            },
        }
    }

    pub(crate) fn new_internal(id: TabId, route: InternalRoute) -> Self {
        let address = match &route {
            InternalRoute::Page(page) => page.address().to_owned(),
            InternalRoute::NotFound(address) => address.clone(),
        };
        Self {
            id,
            section: TabSection::Regular,
            folder: None,
            pinned_page: None,
            url: address,
            committed_url: String::new(),
            title: route.title().to_owned(),
            loading: false,
            load_progress: LoadProgress::default(),
            ime_caret: None,
            hovered_link: String::new(),
            hovered_link_right: false,
            tooltip: String::new(),
            page_cursor: elaris_ui::Cursor::Default,
            page_dialog: None,
            permission_prompt: None,
            private_site_permissions: None,
            private_site_force_dark: SiteForceDark::FollowGlobal,
            external_url: None,
            passkey: None,
            accessibility_events: Vec::new(),
            accessibility: Default::default(),
            web_fullscreen: false,
            playing_audio: false,
            muted: false,
            crash: None,
            crash_reloaded: None,
            translation: Default::default(),
            asleep: false,
            kept_awake: Vec::new(),
            last_seen: std::time::Instant::now(),
            permissions_in_use: [false; PermissionKind::ALL.len()],
            awaiting_close: false,
            favicon: None,
            greyscale_favicon: OnceLock::new(),
            favicon_data: None,
            error: None,
            omnibox_open: route.is_new_tab(),
            internal: Some(route),
            zoom_override: None,
            navigation_items: Vec::new(),
            navigation_request: 0,
            can_go_back: false,
            can_go_forward: false,
            find: FindState::default(),
            surface: Surface::default(),
            thumbnail: None,
            pending_view_reset: None,
            engine: Default::default(),
        }
    }

    pub(crate) fn is_internal(&self) -> bool {
        self.internal.is_some()
    }

    pub(crate) fn id(&self) -> TabId {
        self.id
    }

    pub(crate) fn section(&self) -> TabSection {
        self.section
    }

    pub(crate) fn folder(&self) -> Option<FolderId> {
        self.folder
    }

    /// Only [`crate::browser::Browser`]'s placement should call this, so folders stay unbroken.
    pub(crate) fn set_folder(&mut self, folder: Option<FolderId>) {
        self.folder = folder;
    }

    /// Cache a sleeping tab's greyscale favicon without changing its saved favicon.
    pub(crate) fn sleeping_favicon(&self) -> Option<&Pixels> {
        if !self.asleep {
            return None;
        }
        let favicon = self.favicon_data.as_ref()?;
        Some(self.greyscale_favicon.get_or_init(|| {
            let mut rgba = favicon.rgba().to_vec();
            for pixel in rgba.as_chunks_mut::<4>().0 {
                let [r, g, b] = [pixel[0], pixel[1], pixel[2]].map(u16::from);
                // Rec. 709 luma, with integer weights that sum to 256. Leave alpha untouched.
                let grey = ((54 * r + 183 * g + 19 * b + 128) / 256) as u8;
                pixel[..3].fill(grey);
            }
            Pixels::from_rgba(favicon.width, favicon.height, rgba)
        }))
    }

    /// Moves the tab into `section`. A tab entering Favourites or Pinned from the regular list is
    /// pinned on its current page; one going back to the list forgets its pinned page.
    pub(crate) fn set_section(&mut self, section: TabSection) {
        self.section = section;
        if section == TabSection::Regular {
            self.set_pinned_page(None);
        } else if self.pinned_page.is_none() {
            self.pin_current_page();
        }
    }

    /// Makes the page the tab shows now the one it goes back to.
    pub(crate) fn pin_current_page(&mut self) {
        self.set_pinned_page(Some(crate::storage::PinnedPage {
            url: self.url.clone(),
            title: self.title.clone(),
            favicon: self.favicon_data.clone(),
        }));
    }

    pub(crate) fn pinned_page(&self) -> Option<&crate::storage::PinnedPage> {
        self.pinned_page.as_ref()
    }

    pub(crate) fn set_pinned_page(&mut self, page: Option<crate::storage::PinnedPage>) {
        self.pinned_page = page;
    }

    pub(crate) fn clear_navigation_items(&mut self) -> u64 {
        self.navigation_items = Vec::new();
        self.navigation_request = self.navigation_request.wrapping_add(1);
        self.navigation_request
    }

    /// Whether the tab has moved off its pinned page. Fragments don't count, as in Zen.
    pub(crate) fn left_pinned_page(&self) -> bool {
        fn page(url: &str) -> &str {
            url.split_once('#').map_or(url, |(page, _)| page)
        }
        self.pinned_page
            .as_ref()
            .is_some_and(|pinned| page(&pinned.url) != page(&self.url))
    }

    /// Shows `favicon`, which the session keeps with the tab.
    pub(crate) fn set_favicon(
        &mut self,
        favicon: Option<std::sync::Arc<crate::storage::SessionFavicon>>,
    ) {
        self.greyscale_favicon.take();
        self.favicon = favicon.as_deref().map(favicon_pixels);
        self.favicon_data = favicon;
    }

    /// The address the address bar shows for this tab: none for a blank tab or an internal page
    /// that hides its route, such as New Tab.
    pub(crate) fn display_address(&self) -> Option<&str> {
        let hidden = self
            .internal
            .as_ref()
            .is_some_and(|route| !route.shows_address());
        (!hidden && !self.url.is_empty() && self.url != "about:blank").then_some(self.url.as_str())
    }

    /// What the sidebar calls the tab: its title, or its site until it has one.
    pub(crate) fn label(&self) -> &str {
        match (self.title.trim(), self.url.as_str()) {
            ("", "" | "about:blank") => "New Tab",
            ("", url) => elaris_core::address::compact_address(url),
            (title, _) => title,
        }
    }

    /// Moves the hovered-link bubble to the side away from a pointer in the page's bottom strip,
    /// and reports whether it moved.
    pub(crate) fn dodge_hovered_link(&mut self, [x, y]: [f32; 2], [w, h]: [f32; 2]) -> bool {
        let right = y > h - crate::ui::theme::HOVERED_LINK_DODGE_HEIGHT && x < w / 2.0;
        std::mem::replace(&mut self.hovered_link_right, right) != right
    }

    pub(crate) fn clear_page_hover(&mut self) {
        self.hovered_link_right = false;
        self.hovered_link.clear();
        self.tooltip.clear();
        self.page_cursor = elaris_ui::Cursor::Default;
    }

    pub(crate) fn favicon_matches(&self, favicon: Option<&elaris::ladybird::Favicon>) -> bool {
        match (self.favicon_data.as_deref(), favicon) {
            (None, None) => true,
            (Some(current), Some(next)) => {
                current.width == next.width
                    && current.height == next.height
                    && current.rgba() == next.rgba
            }
            _ => false,
        }
    }

    /// Takes in an engine update and reports whether the window should rebuild.
    pub(crate) fn update(&mut self, update: TabUpdate) -> bool {
        match update {
            TabUpdate::FindResult { request_id, result } => {
                self.find.apply_result(request_id, result);
            }
            TabUpdate::ImeCaret(rect) => {
                return std::mem::replace(&mut self.ime_caret, rect) != rect;
            }
            TabUpdate::WebFullscreen(active) => self.web_fullscreen = active,
            TabUpdate::PlayingAudio(playing) => self.playing_audio = playing,
            TabUpdate::Translation(translation) => self.translation = translation,
            // The browser takes these before they reach a tab.
            TabUpdate::Slept { .. } => return false,
            TabUpdate::Crashed(crash) => {
                self.thumbnail = None;
                self.loading = false;
                self.playing_audio = false;
                self.crash = crash;
            }
            // The browser's swipe tracking takes these before they reach a tab.
            TabUpdate::WheelResult { .. } => {}
            TabUpdate::RemoteLayer(context_id) => {
                #[cfg(target_os = "macos")]
                if let Some(gpu) = &self.surface.gpu {
                    gpu.show_remote_layer(context_id);
                }
                #[cfg(not(target_os = "macos"))]
                let _ = context_id;
            }
            TabUpdate::PermissionPrompt(prompt) => self.permission_prompt = prompt,
            TabUpdate::PrivateSitePermissions(origin, permissions) => {
                if PermissionStore::origin(&self.committed_url).as_deref() != Some(origin.as_str())
                {
                    return false;
                }
                self.private_site_permissions = Some(permissions);
            }
            TabUpdate::PrivateSiteForceDark(origin, choice) => {
                if PermissionStore::origin(&self.committed_url).as_deref() != Some(origin.as_str())
                {
                    return false;
                }
                self.private_site_force_dark = choice;
            }
            TabUpdate::ExternalUrl(request) => self.external_url = request,
            TabUpdate::Passkey(prompt) => {
                crate::passkey::PasskeyState::apply(&mut self.passkey, prompt)
            }
            TabUpdate::Accessibility(event) => {
                if self.asleep {
                    return false;
                }
                self.accessibility_events.push(event);
            }
            TabUpdate::PermissionUse(kind, visible) => {
                self.permissions_in_use[kind.index()] = visible
            }
            TabUpdate::PageDialog(dialog) => {
                self.page_dialog = dialog.map(|request| {
                    let mut response = elaris_ui::TextEdit::default();
                    response.replace_text(request.default_text.clone());
                    PageDialog { request, response }
                });
            }
            TabUpdate::HoveredLink(url) => {
                if self.hovered_link == url {
                    return false;
                }
                self.hovered_link = url;
            }
            TabUpdate::Tooltip(text) => {
                self.tooltip = text
                    .chars()
                    .map(|ch| if ch.is_control() { ' ' } else { ch })
                    .collect();
            }
            TabUpdate::Cursor(name) => {
                use elaris_ui::Cursor;
                let cursor = match name.as_str() {
                    "Hidden" => Cursor::Hidden,
                    "Crosshair" | "Eyedropper" => Cursor::Crosshair,
                    "IBeam" => Cursor::Text,
                    "ResizeHorizontal" | "ResizeColumn" => Cursor::ResizeColumn,
                    "ResizeVertical" | "ResizeRow" => Cursor::ResizeRow,
                    "Hand" => Cursor::Pointer,
                    "OpenHand" => Cursor::Grab,
                    "Drag" | "DragCopy" => Cursor::Grabbing,
                    "Move" => Cursor::Move,
                    "Disallowed" => Cursor::NotAllowed,
                    "Zoom" => Cursor::ZoomIn,
                    _ => Cursor::Default,
                };
                return std::mem::replace(&mut self.page_cursor, cursor) != cursor;
            }
            TabUpdate::Navigation(url) => {
                self.thumbnail = None;
                self.clear_page_hover();
                self.url = url;
                self.error = None;
            }
            TabUpdate::NavigationCommitted(url) => {
                self.thumbnail = None;
                self.clear_page_hover();
                self.url.clone_from(&url);
                self.committed_url = url;
                self.load_progress.reach(LoadProgress::COMMITTED);
                self.private_site_permissions = None;
                self.private_site_force_dark = SiteForceDark::FollowGlobal;
                self.error = None;
            }
            TabUpdate::Title(title) => {
                let progress = self.load_progress;
                self.load_progress.reach(LoadProgress::TITLED);
                if self.title == title {
                    return self.load_progress != progress;
                }
                self.title = title;
            }
            TabUpdate::Loading(loading) => {
                if loading && !self.loading {
                    self.load_progress.start();
                } else if !loading {
                    self.load_progress.finish();
                }
                self.loading = loading;
            }
            TabUpdate::Favicon(favicon) => {
                let progress = self.load_progress;
                self.load_progress.reach(LoadProgress::DECORATED);
                if self.favicon_matches(favicon.as_ref()) {
                    return self.load_progress != progress;
                }
                self.set_favicon(favicon.map(|favicon| {
                    std::sync::Arc::new(crate::storage::SessionFavicon::new(
                        favicon.width,
                        favicon.height,
                        favicon.rgba,
                    ))
                }));
            }
            TabUpdate::NavigationItems { request, items } => {
                if request != self.navigation_request {
                    return false;
                }
                self.navigation_items = items;
            }
            TabUpdate::History { back, forward } => {
                self.can_go_back = back;
                self.can_go_forward = forward;
            }
            TabUpdate::LoadError(_) => {}
            TabUpdate::Error(error) => self.error = Some(error),
        }
        true
    }
}

fn favicon_pixels(favicon: &crate::storage::SessionFavicon) -> Pixels {
    Pixels::from_shared(favicon.width, favicon.height, favicon.shared_rgba())
}

/// Per-tab find state. Request IDs make late engine results harmless after edits or navigation.
#[derive(Debug, Default)]
pub(crate) struct FindState {
    pub(crate) query: String,
    pub(crate) result: Option<FindResult>,
    request_id: u64,
    pending: bool,
}

impl FindState {
    /// Starts a query only when it differs from the current or in-flight query.
    pub(crate) fn begin_query(&mut self, query: &str) -> Option<u64> {
        if self.query == query && (self.pending || self.result.is_some()) {
            return None;
        }
        self.query.clear();
        self.query.push_str(query);
        self.begin_request()
    }

    /// Starts a navigation request for the current non-empty query.
    pub(crate) fn begin_navigation(&mut self) -> Option<u64> {
        if self.query.is_empty() {
            None
        } else {
            self.begin_request()
        }
    }

    /// Invalidates counts and any outstanding result without forgetting the query.
    pub(crate) fn invalidate(&mut self) {
        self.request_id = self.request_id.wrapping_add(1);
        self.pending = false;
        self.result = None;
    }

    /// Clears query and result state while leaving request IDs monotonic.
    pub(crate) fn clear_query(&mut self) {
        self.invalidate();
        self.query.clear();
    }

    pub(crate) fn apply_result(&mut self, request_id: u64, result: FindResult) -> bool {
        if request_id != self.request_id {
            return false;
        }
        self.result = Some(result);
        self.pending = false;
        true
    }

    fn begin_request(&mut self) -> Option<u64> {
        self.request_id = self.request_id.wrapping_add(1);
        self.pending = true;
        self.result = None;
        Some(self.request_id)
    }

    pub(crate) fn pending(&self) -> bool {
        self.pending
    }

    pub(crate) fn request_id(&self) -> u64 {
        self.request_id
    }
}

/// How far the current page load has got. Ladybird reports no byte counts, so each milestone it
/// does report moves the estimate forward.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct LoadProgress {
    pub(crate) value: f32,
    /// A load just started: the bar drops back to empty for one frame so it can grow from zero.
    pub(crate) resetting: bool,
}

impl LoadProgress {
    const STARTED: f32 = 0.1;
    const COMMITTED: f32 = 0.35;
    const TITLED: f32 = 0.6;
    const DECORATED: f32 = 0.8;
    /// The furthest the bar creeps before Ladybird says the load is done.
    const CREEP_LIMIT: f32 = 0.92;
    /// How much of the gap to the next milestone the bar creeps across.
    const CREEP_SHARE: f32 = 0.85;

    fn start(&mut self) {
        self.value = Self::STARTED;
        self.resetting = true;
    }

    /// Lets a just-started bar head for its progress, once it has been drawn empty.
    pub(crate) fn release(&mut self) -> bool {
        std::mem::take(&mut self.resetting)
    }

    /// Moves forward to `milestone` during a load; never backwards, and never once it is done.
    fn reach(&mut self, milestone: f32) {
        if self.value > 0.0 && self.value < 1.0 {
            self.value = self.value.max(milestone);
        }
    }

    fn finish(&mut self) {
        if self.value > 0.0 {
            self.value = 1.0;
        }
    }

    /// Where the bar heads while waiting for the next milestone: it creeps toward that milestone
    /// but never reaches it, so the bar always moves and each milestone still reads as a step.
    pub(crate) fn target(self) -> f32 {
        if self.done() {
            return 1.0;
        }
        let next = [
            Self::COMMITTED,
            Self::TITLED,
            Self::DECORATED,
            Self::CREEP_LIMIT,
        ]
        .into_iter()
        .find(|milestone| *milestone > self.value)
        .unwrap_or(Self::CREEP_LIMIT);
        self.value + (next - self.value) * Self::CREEP_SHARE
    }

    pub(crate) fn done(self) -> bool {
        self.value >= 1.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engine::FindResult;

    fn tab(url: &str) -> Tab {
        Tab::new(TabId::from_raw(1), url.to_owned())
    }

    #[test]
    fn a_tab_is_called_by_its_title_or_site() {
        let mut tab = tab("about:blank");
        assert_eq!(tab.label(), "New Tab");
        tab.update(TabUpdate::Navigation("https://example.com/".into()));
        assert_eq!(tab.label(), "example.com");
        tab.update(TabUpdate::Title("Example".into()));
        assert_eq!(tab.label(), "Example");
    }

    #[test]
    fn displayed_favicon_shares_the_session_pixels() {
        let mut tab = tab("https://example.com/");
        let favicon = std::sync::Arc::new(crate::storage::SessionFavicon::new(
            1,
            1,
            vec![255, 0, 0, 255],
        ));
        tab.set_favicon(Some(favicon.clone()));
        tab.favicon
            .as_ref()
            .unwrap()
            .with_rgba(|_, _, rgba| {
                assert_eq!(rgba.as_ptr(), favicon.rgba().as_ptr());
            })
            .unwrap();
    }

    #[test]
    fn any_sleeping_tab_keeps_its_favicon_in_greyscale() {
        let mut tab = tab("https://example.com/");
        tab.asleep = true;
        assert!(tab.sleeping_favicon().is_none());

        let favicon = |rgba| {
            TabUpdate::Favicon(Some(elaris::ladybird::Favicon {
                width: 1,
                height: 1,
                rgba,
            }))
        };
        tab.update(favicon(vec![255, 0, 0, 90]));
        let grey = tab.sleeping_favicon().unwrap();
        assert_eq!(grey.rgba(), [54, 54, 54, 90]);
        assert!(std::ptr::eq(grey, tab.sleeping_favicon().unwrap()));

        tab.asleep = false;
        assert!(tab.sleeping_favicon().is_none());
        assert_eq!(tab.favicon.as_ref().unwrap().rgba(), [255, 0, 0, 90]);

        tab.asleep = true;
        tab.section = TabSection::Pinned;
        tab.update(favicon(vec![0, 255, 0, 128]));
        assert_eq!(tab.sleeping_favicon().unwrap().rgba(), [182, 182, 182, 128],);
        tab.section = TabSection::Regular;
        assert_eq!(tab.sleeping_favicon().unwrap().rgba(), [182, 182, 182, 128]);
        tab.update(TabUpdate::Favicon(None));
        assert!(tab.sleeping_favicon().is_none());
    }

    #[test]
    fn takes_in_what_the_engine_reports() {
        let mut tab = tab("https://example.com/");
        tab.error = Some("old".into());
        tab.update(TabUpdate::Loading(true));
        tab.update(TabUpdate::Navigation("https://example.com/a".into()));
        tab.update(TabUpdate::History {
            back: true,
            forward: false,
        });
        assert!(tab.loading);
        assert_eq!(tab.url, "https://example.com/a");
        assert_eq!(tab.error, None);
        assert!(tab.can_go_back && !tab.can_go_forward);
    }

    #[test]
    fn repeated_page_details_keep_pixels_but_still_advance_load_progress() {
        let mut tab = tab("https://example.com/");
        let icon = || {
            TabUpdate::Favicon(Some(elaris::ladybird::Favicon {
                width: 1,
                height: 1,
                rgba: vec![9; 4],
            }))
        };
        assert!(tab.update(TabUpdate::Title("Example".into())));
        assert!(!tab.update(TabUpdate::Title("Example".into())));
        assert!(tab.update(icon()));
        let data = tab.favicon_data.clone().unwrap();
        assert!(!tab.update(icon()));
        assert!(std::sync::Arc::ptr_eq(
            &data,
            tab.favicon_data.as_ref().unwrap()
        ));
        tab.update(TabUpdate::Loading(true));
        assert!(tab.update(TabUpdate::Title("Example".into())));
        assert!(tab.update(icon()));
        assert!(!tab.update(icon()));
        assert!(std::sync::Arc::ptr_eq(
            &data,
            tab.favicon_data.as_ref().unwrap()
        ));
    }

    #[test]
    fn load_progress_moves_forward_through_milestones_and_restarts_per_load() {
        let mut tab = tab("https://example.com/");
        tab.update(TabUpdate::Title("Early".into()));
        assert_eq!(tab.load_progress.value, 0.0);
        tab.update(TabUpdate::Loading(true));
        let first = tab.load_progress;
        tab.update(TabUpdate::Title("Example".into()));
        assert!(tab.load_progress.value > first.value && !tab.load_progress.done());
        assert!(tab.load_progress.target() > tab.load_progress.value);
        assert!(tab.load_progress.target() < LoadProgress::DECORATED);
        tab.update(TabUpdate::Loading(false));
        assert!(tab.load_progress.done());
        tab.update(TabUpdate::Title("Later".into()));
        assert!(tab.load_progress.done());
        tab.update(TabUpdate::Loading(true));
        assert_eq!(tab.load_progress.value, first.value);
        assert!(tab.load_progress.resetting && tab.load_progress.release());
        assert!(!tab.load_progress.resetting);
    }

    #[test]
    fn a_crash_is_kept_until_a_reload_recovers_the_tab() {
        let mut tab = tab("https://example.com/");
        tab.loading = true;
        let crash = elaris::ladybird::Crash {
            url: "https://example.com/".into(),
            out_of_memory: true,
        };
        tab.update(TabUpdate::Crashed(Some(crash.clone())));
        assert_eq!(tab.crash, Some(crash));
        assert!(!tab.loading && tab.busy());
        tab.update(TabUpdate::Crashed(None));
        assert_eq!(tab.crash, None);
    }

    #[test]
    fn hovered_link_moves_right_for_a_pointer_in_the_bottom_left() {
        let mut tab = tab("https://example.com/");
        let page = [800.0, 600.0];
        assert!(tab.dodge_hovered_link([100.0, 590.0], page));
        assert!(tab.hovered_link_right);
        assert!(!tab.dodge_hovered_link([120.0, 595.0], page));
        assert!(tab.dodge_hovered_link([700.0, 590.0], page));
        assert!(!tab.hovered_link_right);
        assert!(!tab.dodge_hovered_link([100.0, 300.0], page));
    }

    #[test]
    fn takes_in_what_the_page_can_be_translated_into() {
        let json = r#"{"offered":true,"translated":false,"items":[
            {"language":"en","label":"Translate to English","checked":false,"download":false,"enabled":true},
            {"language":"de","label":"Download German to Translate…","checked":false,"download":true,"enabled":true}]}"#;
        let translation: elaris::ladybird::Translation = serde_json::from_str(json).unwrap();
        let mut tab = tab("https://example.fr/");
        tab.update(TabUpdate::Translation(translation));
        assert!(tab.translation.offered && !tab.translation.translated);
        assert_eq!(tab.translation.items[0].label, "Translate to English");
        assert!(tab.translation.items[1].download);
    }

    #[test]
    fn repeated_pointer_and_caret_updates_do_not_rebuild_the_window() {
        let mut tab = tab("https://example.com/");
        let updates: [fn() -> TabUpdate; 3] = [
            || TabUpdate::Cursor("Hand".into()),
            || TabUpdate::HoveredLink("https://example.com/link".into()),
            || TabUpdate::ImeCaret(Some([10, 20, 1, 16])),
        ];
        for update in updates {
            assert!(tab.update(update()));
            assert!(!tab.update(update()));
        }
        assert!(tab.update(TabUpdate::Cursor("IBeam".into())));
        assert!(tab.update(TabUpdate::HoveredLink(String::new())));
        assert!(tab.update(TabUpdate::ImeCaret(None)));
    }

    #[test]
    fn find_state_skips_identical_queries_and_ignores_old_results() {
        let mut find = FindState::default();
        let first = find.begin_query("match").expect("first query starts");
        assert!(find.pending());
        assert_eq!(find.begin_query("match"), None);

        let second = find.begin_query("changed").expect("changed query starts");
        assert!(second > first);
        assert!(!find.apply_result(
            first,
            FindResult {
                current_match_index: 0,
                total_match_count: Some(4),
            }
        ));
        assert!(find.pending());
        assert!(find.apply_result(
            second,
            FindResult {
                current_match_index: 0,
                total_match_count: Some(1),
            }
        ));
        assert_eq!(find.result.unwrap().total_match_count, Some(1));
    }

    #[test]
    fn empty_query_and_navigation_invalidate_count_state_without_losing_tab_identity() {
        let mut find = FindState::default();
        assert_eq!(find.begin_navigation(), None);
        let request = find.begin_query("same").expect("query starts");
        find.apply_result(
            request,
            FindResult {
                current_match_index: 1,
                total_match_count: Some(2),
            },
        );
        assert_eq!(find.query, "same");
        assert!(find.begin_navigation().is_some());
        find.invalidate();
        assert_eq!(find.query, "same");
        assert_eq!(find.result, None);
        assert!(!find.pending());

        find.clear_query();
        assert!(find.query.is_empty());
        assert_eq!(find.begin_navigation(), None);
    }
}
