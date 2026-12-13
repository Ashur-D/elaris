//! Ladybird integration. The plain event, frame and input types are always available, so input
//! translation can be tested without the engine; the owner-thread FFI wrappers need the
//! `ladybird-bridge` feature.

mod accessibility;
#[cfg(feature = "ladybird-bridge")]
mod bridge;
mod passkey;
pub use accessibility::{AccessibilityEvent, AccessibilityNode};
#[cfg(feature = "ladybird-bridge")]
pub use bridge::{
    Ladybird, Waker, WebView, gpu_frames_supported, request_gpu_frames, set_presentation_device,
};
pub use passkey::{
    ChoiceKind, PasskeyAnswer, PasskeyMessage, PasskeyPrompt, PasskeyStep, PhoneState, PinReason,
    QrCode, SecurityKeyAction,
};

/// Display timing for Ladybird's compositor. An absent ID uses timer-based pacing.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DisplayMetadata {
    pub id: Option<u32>,
    pub refresh_rate: f64,
}

impl From<f64> for DisplayMetadata {
    fn from(refresh_rate: f64) -> Self {
        Self {
            id: None,
            refresh_rate,
        }
    }
}

/// Ladybird's hit-tested target. Opening it uses the retained navigation descriptor.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PageMenu {
    pub request: u64,
    pub url: String,
    pub image: bool,
    /// The engine holds the image the menu was opened on, so Copy Image can copy it.
    pub copyable_image: bool,
    pub editable: bool,
    pub selection: String,
    /// Set when the menu was opened on a video or audio element.
    pub media: Option<MediaMenu>,
}

/// The state of the media a context menu was opened on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MediaMenu {
    pub playing: bool,
    pub muted: bool,
    pub can_enter_picture_in_picture: bool,
    pub in_picture_in_picture: bool,
}

/// What a media context menu asks the engine to do.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(i32)]
pub enum MediaAction {
    TogglePlay = 1,
    ToggleMute = 2,
    TogglePictureInPicture = 3,
}

/// What a paste puts on the page's clipboard. Plain text is always there; HTML and an image are
/// pasted in full unless `plain_text_only` keeps only the text.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct PastedContent {
    pub text: String,
    pub html: Option<String>,
    /// PNG bytes.
    pub png: Option<Vec<u8>>,
    pub plain_text_only: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Edit {
    Copy,
    Cut,
    Paste(PastedContent),
    SelectAll,
    Mark(String),
    Commit(String),
}

/// A website permission question or operating-system denial notice.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PermissionPrompt {
    pub request_id: u64,
    pub origin: String,
    pub requesting_origin: String,
    pub key: String,
    pub os_denied: bool,
}

/// Engine-held browsing data that can be cleared.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct BrowsingData {
    pub cache: bool,
    pub site_data: bool,
    pub download_history: bool,
}

/// A user-added filter list saved in Ladybird's browser profile.
#[derive(Clone, Debug, PartialEq, Eq, serde::Deserialize)]
pub struct CustomContentBlockerList {
    pub identifier: String,
    pub name: String,
    pub url: Option<String>,
}

/// A request to open a link in another application, or a notice that it could not be opened.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExternalUrl {
    pub request_id: u64,
    /// The link, or the error message for a notice.
    pub url: String,
    pub origin: String,
    pub application: String,
    pub unavailable: bool,
}

/// A page-owned dialog awaiting a response from the browser.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PageDialog {
    pub request_id: u64,
    pub kind: PageDialogKind,
    pub message: String,
    pub default_text: String,
}

/// The kind of user response the page expects.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PageDialogKind {
    Alert,
    Confirm,
    Prompt,
    BeforeUnload,
}

/// A browser-hosted form control requested by a page.
#[derive(Debug, Clone, PartialEq, Eq, serde::Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum FormPicker {
    File {
        extensions: Vec<String>,
        multiple: bool,
    },
    Color {
        value: String,
    },
    Date {
        input_type: String,
        value: String,
        minimum: String,
        maximum: String,
    },
    Select {
        x: i32,
        y: i32,
        minimum_width: i32,
        rows: Vec<SelectRow>,
    },
}

/// One row in a page's select menu.
#[derive(Debug, Clone, PartialEq, Eq, serde::Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum SelectRow {
    Option {
        id: u32,
        label: String,
        disabled: bool,
        selected: bool,
    },
    Group {
        label: String,
    },
    Separator,
}

/// A target in a page's session history.
#[derive(Debug, Clone, PartialEq, Eq, serde::Deserialize)]
pub struct NavigationItem {
    pub step: i32,
    pub url: String,
}

/// What a view raised, delivered with the id it was created with.
#[derive(Debug, Clone, PartialEq)]
pub enum Event {
    Navigation(String),
    /// The active top-level document committed this URL, or a history traversal completed.
    NavigationCommitted(String),
    NewTab {
        url: String,
        request: u64,
        activate: bool,
    },
    /// A Shift-clicked hyperlink whose prepared navigation is still owned by its source view.
    Peek {
        url: String,
        request: u64,
    },
    /// The active document is an engine error page or its renderer crashed.
    LoadError(String),
    /// The absolute destination of the hovered link, or an empty string when it is cleared.
    HoveredLink(String),
    /// The hovered element's tooltip, or an empty string when it is cleared.
    Tooltip(String),
    /// Ladybird's standard cursor name.
    Cursor(String),
    PageDialog(Option<PageDialog>),
    PermissionPrompt(Option<PermissionPrompt>),
    ExternalUrl(Option<ExternalUrl>),
    /// The step of a passkey ceremony the user is asked to take, or `None` once it is gone.
    Passkey(Option<PasskeyPrompt>),
    /// Browser-level completion of [`Ladybird::clear_browsing_data`].
    BrowsingDataCleared {
        request: u64,
        cleared: bool,
    },
    Accessibility(AccessibilityEvent),
    WebFullscreen(bool),
    /// Whether the page is playing audio.
    PlayingAudio(bool),
    /// What the page can be translated into.
    Translation(Translation),
    /// Ladybird kept what the tab holds so its view can close, or kept the tab loaded for the
    /// reasons its `DiscardBlockers` bits give.
    Discarded {
        kept: bool,
        blockers: u32,
    },
    /// Where a screenshot was saved, or why it could not be.
    Screenshot(Result<std::path::PathBuf, String>),
    /// The page's process ended, or `None` once a reload recovered the tab.
    Crashed(Option<Crash>),
    /// A wheel event finished; `cancelled` when the page called preventDefault on it, and
    /// `scrolled_horizontally` when its scrolling moved a scroller along the x axis.
    WheelResult {
        cancelled: bool,
        scrolled_horizontally: bool,
    },
    /// The Compositor shows the view's frames in this CoreAnimation context (0: no longer).
    RemoteLayer {
        context_id: u64,
    },
    /// The frame snapshot [`WebView::request_snapshot`] asked for, as favicon-style RGBA pixels;
    /// `None` when the view had no frame.
    Snapshot {
        revision: u64,
        frame: Option<Favicon>,
        edge_color: Option<[u8; 3]>,
    },
    /// The image a context menu was opened on, which [`WebView::copy_context_image`] asked for.
    ContextImage(Option<Favicon>),
    Popup {
        request: u64,
        activate: bool,
    },
    PopupClosed,
    /// The tab holding the page's source, pending until the host adopts it as a popup.
    SourceTab {
        request: u64,
    },
    PermissionUse {
        key: String,
        visible: bool,
    },
    PermissionSaved {
        origin: String,
        key: String,
        allowed: bool,
    },
    CloseDecision(bool),
    FormPicker(Option<(u64, FormPicker)>),
    ContextMenu(PageMenu),
    Clipboard(String),
    ImeCaret(Option<[i32; 4]>),
    /// The page asked for the pointer, or its lock ended.
    PointerLock(bool),
    Title(String),
    Loading(bool),
    ReadyToPaint,
    /// The requested session history targets, starting with the closest entry.
    NavigationItems {
        request: u64,
        items: Vec<NavigationItem>,
    },
    /// Whether the view can go back or forward through its session history now.
    History {
        back: bool,
        forward: bool,
    },
    /// The page's favicon changed, or was cleared when its active document changed.
    Favicon(Option<Favicon>),
    /// Ladybird completed a find request for a view.
    FindResult {
        request_id: u64,
        current_match_index: u64,
        total_match_count: Option<u64>,
    },
    /// The selected webpage text returned for a find bar opened on that view.
    SelectedText {
        request_id: u64,
        text: String,
    },
    /// A copied download snapshot raised by Ladybird's application-level downloader.
    Download(elaris_core::downloads::Update),
}

/// A favicon copied from Ladybird as tightly packed, straight-alpha RGBA8 pixels.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Favicon {
    /// The favicon's pixel width.
    pub width: u32,
    /// The favicon's pixel height.
    pub height: u32,
    /// `width * height * 4` RGBA8 bytes, with rows ordered top to bottom.
    pub rgba: Vec<u8>,
}

/// The frame a view displays, in device pixels. [`WebView::copy_frame`] returns its pixels as
/// tightly packed, opaque RGBA8 rows of `stride` bytes.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Frame {
    pub width: u32,
    pub height: u32,
    pub stride: usize,
    pub scale: f64,
    /// `[x, y, width, height]` changed since the last copy; empty when nothing did.
    pub damage: [i32; 4],
    pub serial: u64,
}

/// The frame a view displays, shared with the GPU instead of copied ([`WebView::gpu_frame`]).
#[derive(Debug)]
pub struct GpuFrame {
    /// A borrowed `IOSurfaceRef` of exactly `width` x `height` pixels, the bridge's own copy of the
    /// frame. It stays unchanged until [`WebView::release_frames`] reports a newer frame drawn.
    #[cfg(target_os = "macos")]
    pub io_surface: *mut std::ffi::c_void,
    /// The frame's single-plane dmabuf, a descriptor this frame owns. The same backing store
    /// shows the same buffer every time, named by `bitmap_id`.
    #[cfg(target_os = "linux")]
    pub dmabuf: DmabufPlane,
    /// The backing store the frame is in, which the bridge reuses for later frames.
    #[cfg(target_os = "linux")]
    pub bitmap_id: i32,
    /// The frame's size in device pixels.
    pub width: u32,
    pub height: u32,
    pub scale: f64,
    pub serial: u64,
}

/// Where a dmabuf's one plane lies, as the DRM format and modifier describe it.
#[cfg(target_os = "linux")]
#[derive(Debug)]
pub struct DmabufPlane {
    pub fd: std::os::fd::OwnedFd,
    pub offset: u32,
    pub stride: u32,
    pub format: u32,
    pub modifier: u64,
    /// The dmabuf's own size in pixels, which its layout depends on. The frame is its top-left
    /// corner, and can be smaller.
    pub size: [u32; 2],
}

/// What asking for the frame as a GPU surface found.
#[derive(Debug)]
pub enum GpuPoll {
    /// Ladybird fell back to shared CPU pixels.
    #[cfg(target_os = "linux")]
    Bitmap,
    /// The view has not presented a frame yet.
    NoFrame,
    /// Every surface is still with the host's GPU; ask again after releasing frames.
    Busy,
    Frame(GpuFrame),
}

/// Mouse button bit flags, as the C ABI defines them.
pub mod button {
    pub const PRIMARY: i32 = 1;
    pub const SECONDARY: i32 = 2;
    pub const MIDDLE: i32 = 4;
    /// A mouse's back and forward buttons: Ladybird traverses history on their release unless
    /// the page cancels it.
    pub const BACKWARD: i32 = 8;
    pub const FORWARD: i32 = 16;
}

/// Modifier bit flags, as the C ABI defines them. `SUPER` is Command on macOS.
pub mod modifier {
    pub const ALT: i32 = 1;
    pub const CTRL: i32 = 2;
    pub const SHIFT: i32 = 4;
    pub const SUPER: i32 = 8;
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(i32)]
pub enum MouseKind {
    Down = 1,
    Up = 2,
    Move = 3,
    Leave = 4,
    Wheel = 5,
    Cancel = 6,
}

/// A pointer event at a device-pixel position in the view.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct MouseEvent {
    pub kind: MouseKind,
    pub x: i32,
    pub y: i32,
    /// The button that changed, for `Down` and `Up`.
    pub button: i32,
    /// Every button held after the event.
    pub buttons: i32,
    pub modifiers: i32,
    /// `Wheel` only: logical pixels to scroll by, positive toward the page's end.
    pub wheel: (f64, f64),
    /// `Wheel` only: touchpad-like pixel deltas rather than wheel notches.
    pub precise: bool,
    /// `Wheel` only: where a touchpad scroll is in its gesture.
    pub phase: WheelPhase,
    pub clicks: i32,
    /// Set while the pointer is locked: how far it moved since the last event, in device pixels.
    pub locked_movement: Option<(f64, f64)>,
}

/// A trackpad pinch at a device-pixel position in the view, zooming its visual viewport.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PinchEvent {
    pub x: i32,
    pub y: i32,
    pub modifiers: i32,
    /// Scale by `1 + scale_delta`; positive zooms in.
    pub scale_delta: f64,
    /// Every step of a pinch after its first.
    pub continues: bool,
}

/// One stage of a file drag from another app over a page, as the C ABI numbers it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(i32)]
pub enum FileDragStage {
    /// The files entered the page.
    Start = 1,
    /// The drag moved over the page.
    Move = 2,
    /// The drag left the page without a drop.
    End = 3,
    /// The files were dropped on the page.
    Drop = 4,
}

/// Where a touchpad scroll is in its gesture, as the C ABI numbers it. Wheel notches have none.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
#[repr(i32)]
pub enum WheelPhase {
    #[default]
    None = 0,
    /// Fingers on the touchpad.
    Ongoing = 1,
    /// Coasting after the fingers lifted.
    Momentum = 2,
    /// The fingers lifted, or the momentum stopped.
    Ended = 3,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Key {
    Character(char),
    Return,
    Backspace,
    Delete,
    Tab,
    Escape,
    Left,
    Right,
    Up,
    Down,
    Home,
    End,
    PageUp,
    PageDown,
    Function(u8),
    Insert,
    PrintScreen,
    ScrollLock,
    Pause,
    ShiftLeft,
    ShiftRight,
    ControlLeft,
    ControlRight,
    AltLeft,
    AltRight,
    SuperLeft,
    SuperRight,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct KeyEvent {
    pub key: Key,
    pub pressed: bool,
    pub modifiers: i32,
    pub repeat: bool,
}

/// Why a tab's page is gone: its process crashed, or was ended for using too much memory.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Crash {
    /// The page that was showing, which a reload loads again.
    pub url: String,
    pub out_of_memory: bool,
}

/// What a page can be translated into, as Ladybird's translation menu offers it.
#[derive(Clone, Debug, Default, PartialEq, Eq, serde::Deserialize)]
pub struct Translation {
    /// The page is in a language the user doesn't read, and the platform can translate it.
    pub offered: bool,
    pub translated: bool,
    pub items: Vec<TranslationItem>,
}

/// One choice: translate into a language, or download what translating into it needs.
#[derive(Clone, Debug, PartialEq, Eq, serde::Deserialize)]
pub struct TranslationItem {
    pub language: String,
    pub label: String,
    pub checked: bool,
    pub download: bool,
    pub enabled: bool,
}
