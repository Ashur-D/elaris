export function isMac() { return /Mac|iP/.test(globalThis.navigator?.platform ?? ''); }

function isPlainCopyChord(event) {
    const chord = (event.metaKey || event.ctrlKey) && !event.getModifierState?.('AltGraph');
    return chord && !event.shiftKey && !event.altKey && event.key.toLowerCase() === 'c';
}

export function browserShortcut(event, inField = false) {
    const chord = (event.metaKey || event.ctrlKey) && !event.getModifierState?.('AltGraph');
    if (event.key === 'F5' || event.key === 'F12' || BROWSER_NAV_KEYS.includes(event.key)) return true;
    if (!chord) return false;
    const k = event.key.toLowerCase();
    // With Alt only the developer tools' chords are the browser's: Ctrl+Alt+W and the like are
    // the app's (its Close tab, where the browser keeps Ctrl+W). On macOS Option+I/J/U/C can
    // produce Dead or accented glyphs in `event.key`, so fall back to `event.code`.
    if (event.altKey) {
        if (['i', 'j', 'u'].includes(k)) return true;
        if (isMac()) {
            if (k === 'c') return true;
            if (!/^[a-z]$/i.test(event.key) && ['KeyI', 'KeyJ', 'KeyU', 'KeyC'].includes(event.code)) return true;
        }
        return false;
    }
    // DevTools chords with Shift: Ctrl+Shift+I/J/C off macOS, Cmd+Shift+C on macOS.
    if (event.shiftKey && (k === 'c' || (!isMac() && ['i', 'j'].includes(k)))) return true;
    // An installed app's window gives the page every key first (Chromium: "In Apps mode, no keys
    // are reserved"), and closes itself on a Ctrl+W the page lets through: there the tab, window
    // and new-session keys are the app's, as in its desktop build.
    if (['t', 'w', 'n'].includes(k) && appWindow()) return false;
    // Outside focused text fields, leave copy ('c') un-prevented so the browser fires its
    // synchronous `copy` event for read-only `El::selectable` selections. Inside a focused text
    // field, plain Cmd/Ctrl+C is a text-editing command handled by Rune.
    if (k === 'c') return !inField;
    return ['r', 'l', 't', 'w', 'n', 'f', 'g', '=', '+', '-', '0'].includes(k);
}

export function shouldPreventKeydown(event, inField, used, copyText) {
    if (!browserShortcut(event, inField)) return true;
    if (!inField && copyText && isPlainCopyChord(event)) return false;
    return Boolean(used);
}

function appWindow() {
    return navigator.standalone === true
        || matchMedia('(display-mode: standalone), (display-mode: window-controls-overlay), (display-mode: minimal-ui)').matches;
}

// Keys that scroll a page when nothing in Rune has focus.
export const SCROLL_KEYS = [' ', 'PageUp', 'PageDown', 'Home', 'End', 'ArrowUp', 'ArrowDown'];
// Function keys Rune parses (`named_key_from_str`: F1–F24).
export const FUNCTION_KEY = /^F([1-9]|1\d|2[0-4])$/;
// Hardware media transport keys Rune parses when opted in via `App::media_keys`.
export const MEDIA_KEYS = ['MediaPlayPause', 'MediaPlay', 'MediaPause', 'MediaTrackNext', 'MediaTrackPrevious', 'MediaStop', 'MediaFastForward', 'MediaRewind'];
// Dedicated browser/history navigation keys; left un-prevented unless a Rune handler consumes them.
export const BROWSER_NAV_KEYS = ['BrowserBack', 'BrowserForward'];

// Whether the app opted into hardware media transport keys (`App::media_keys`).
export function syncMediaKeys(h, enabled) {
    h.mediaKeys = !!enabled;
}

// Whether a Rune handler consumed the keydown it just heard.
export function syncKey(h, used) {
    h.keyUsed = !!used;
}
