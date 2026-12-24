import { browserShortcut, shouldPreventKeydown, FUNCTION_KEY, MEDIA_KEYS, BROWSER_NAV_KEYS } from './keyboard.js';
import { applyKeyboardShift } from './viewport.js';
import { findClipboardImageFile, offerFiles, settleFiles } from './files.js';

export const coarse = () => matchMedia('(pointer: coarse)').matches;

const high = n => n >= 0xd800 && n <= 0xdbff;
const low = n => n >= 0xdc00 && n <= 0xdfff;
function boundary(text, at, forward) {
    if (at > 0 && at < text.length && high(text.charCodeAt(at - 1)) && low(text.charCodeAt(at))) at += forward ? 1 : -1;
    return at;
}

function replacement(old, next, composition, caret) {
    let start = 0;
    while (start < old.length && start < next.length && old[start] === next[start]) start++;
    start = boundary(old, start, false);
    let end = old.length, nextEnd = next.length;
    while (end > start && nextEnd > start && old[end - 1] === next[nextEnd - 1]) { end--; nextEnd--; }
    const adjusted = boundary(old, end, true) - end;
    end += adjusted; nextEnd += adjusted;
    if (composition && caret >= composition.length && next.slice(caret - composition.length, caret) === composition) {
        const from = caret - composition.length;
        const to = caret + old.length - next.length;
        if (from <= to && to <= old.length) {
            if (old === next) { start = from; end = to; nextEnd = caret; }
            else { start = Math.min(start, from); end = Math.max(end, to); nextEnd = end + next.length - old.length; }
        }
    }
    return { start, end, text: next.slice(start, nextEnd) };
}

// HTML <textarea> normalizes CRLF and lone CR to LF in its API value. Track the normalized mirror
// and the raw UTF-16 offsets of each CRLF so diffs leave untouched line breaks intact and offsets
// translate cleanly between DOM coordinates and Rune's text.
function normalizeTextarea(raw) {
    if (!raw.includes('\r')) return { dom: raw, crlfs: null };
    const crlfs = [];
    const dom = raw.replace(/\r\n?/g, (match, offset) => {
        if (match.length === 2) crlfs.push(offset);
        return '\n';
    });
    return { dom, crlfs: crlfs.length ? crlfs : null };
}

function rawToDom(offset, crlfs) {
    if (!crlfs) return offset;
    let lo = 0, hi = crlfs.length;
    while (lo < hi) {
        const mid = (lo + hi) >> 1;
        if (crlfs[mid] < offset) lo = mid + 1;
        else hi = mid;
    }
    return offset - lo;
}

function domToRaw(offset, crlfs) {
    if (!crlfs) return offset;
    let lo = 0, hi = crlfs.length;
    while (lo < hi) {
        const mid = (lo + hi) >> 1;
        if (crlfs[mid] - mid < offset) lo = mid + 1;
        else hi = mid;
    }
    return offset + lo;
}

const graphemeSegmenter = typeof Intl?.Segmenter === 'function'
    ? new Intl.Segmenter(undefined, { granularity: 'grapheme' })
    : null;

function isAutofilled(input) {
    if (typeof input?.matches !== 'function') return false;
    for (const selector of [':autofill', ':-webkit-autofill']) {
        try { if (input.matches(selector)) return true; } catch {}
    }
    return false;
}

function moreThanOneGrapheme(text, segmenter) {
    if (!segmenter || !text) return false;
    let count = 0;
    for (const _ of segmenter.segment(text)) {
        if (++count > 1) return true;
    }
    return false;
}

// Classifies a password `input` event as whole-value replacement ('secure_replace') for browser or
// password-manager fills, or incremental typing ('secure') for single-grapheme keystrokes.
export function secureKind(event, input, segmenter = graphemeSegmenter) {
    if (isAutofilled(input)) return 'secure_replace';
    const type = event?.inputType;
    if (!type || type === 'insertReplacementText') return 'secure_replace';
    if (type === 'insertText') {
        const added = event.data ?? input?.value ?? '';
        if (moreThanOneGrapheme(added, segmenter)) return 'secure_replace';
    }
    return 'secure';
}

// Handles one `input` event on the hidden password input: always empties the DOM value, ignores
// events while no Rune field has focus, and sends fills even when empty so a clear reaches Rust.
export function passwordInput(event, input, key, send) {
    const kind = secureKind(event, input);
    const text = input.value;
    input.value = '';
    if (!key) return;
    if (kind === 'secure_replace' || text) send({ kind, key, text });
}

const NO_AUTOCORRECT_MODES = new Set(['email', 'url', 'numeric', 'decimal', 'tel', 'none']);
const NO_AUTOCORRECT_AUTOFILL = new Set(['username', 'email', 'one-time-code', 'url', 'tel']);
const WORDS_AUTOCAP_AUTOFILL = new Set(['name', 'given-name', 'family-name', 'organization']);

// Configures HTML input semantics (`type`, `inputMode`, `autocapitalize`, `autocorrect`,
// `spellcheck`, `enterKeyHint`, `autocomplete`, `name`) on the active hidden field.
// Note: active single-line email/numeric inputs stay `type="text"` (with `inputMode="email|numeric|decimal"`
// and `autocomplete`) because WHATWG HTML disallows `selectionStart`/`setSelectionRange` on
// `type="email"` and `type="number"`, while `search`, `url`, `tel`, and `password` support them.
function applyInputSemantics(field, inputMode, autofill, secure) {
    const mode = inputMode || 'text';
    const af = autofill || '';
    field.inputMode = mode;
    if (secure) {
        field.autocomplete = af || 'current-password';
        field.setAttribute('autocomplete', field.autocomplete);
        field.name = af === 'new-password' ? 'new-password' : 'password';
        field.setAttribute('autocorrect', 'off');
        field.setAttribute('autocapitalize', 'off');
        field.spellcheck = false;
        field.removeAttribute('enterkeyhint');
        return;
    }
    if (field.tagName === 'INPUT') {
        const nextType = mode === 'search' ? 'search'
            : (mode === 'url' || af === 'url') ? 'url'
            : (mode === 'tel' || af === 'tel') ? 'tel'
            : 'text';
        if (field.type !== nextType) field.type = nextType;
        const name = af && af !== 'off' ? af : (mode !== 'text' && mode !== 'none' ? mode : '');
        if (name) { field.name = name; field.setAttribute('name', name); }
        else { field.name = ''; field.removeAttribute('name'); }
    }
    const noCorrect = NO_AUTOCORRECT_MODES.has(mode) || NO_AUTOCORRECT_AUTOFILL.has(af);
    const autoCap = noCorrect || mode === 'search'
        ? 'none'
        : WORDS_AUTOCAP_AUTOFILL.has(af)
        ? 'words'
        : 'sentences';
    field.setAttribute('autocapitalize', autoCap);
    field.setAttribute('autocorrect', noCorrect ? 'off' : 'on');
    field.spellcheck = !noCorrect;
    if (mode === 'search') field.setAttribute('enterkeyhint', 'search');
    else field.removeAttribute('enterkeyhint');
    if (af) {
        field.autocomplete = af;
        field.setAttribute('autocomplete', af);
    } else {
        field.autocomplete = '';
        field.removeAttribute('autocomplete');
    }
}

export function installEditing(h, listen, key, checkFieldBlur) {
    const { canvas, textarea, input, password, a11y, embedded, send } = h;
    function changed(field, preedit = false) {
        const val = field.value;
        const rawStart = typeof field.selectionStart === 'number' ? field.selectionStart : val.length;
        const rawEnd = typeof field.selectionEnd === 'number' ? field.selectionEnd : val.length;
        const backward = field.selectionDirection === 'backward';
        const edit = replacement(h.domValue, val, preedit ? h.composition : '', rawEnd);
        const start = domToRaw(edit.start, h.crlfs);
        const end = domToRaw(edit.end, h.crlfs);
        const mapNext = pos => {
            const insertedEnd = edit.start + edit.text.length;
            if (pos <= edit.start) return domToRaw(pos, h.crlfs);
            if (pos <= insertedEnd) return start + (pos - edit.start);
            return start + edit.text.length + (domToRaw(edit.end + (pos - insertedEnd), h.crlfs) - end);
        };
        const selStart = mapNext(rawStart);
        const selEnd = mapNext(rawEnd);
        send({ kind: preedit ? 'preedit' : 'edit', key: h.key, base: h.base, expected: h.value,
            start, end, text: edit.text,
            anchor: backward ? selEnd : selStart,
            focus: backward ? selStart : selEnd });
    }
    const releaseProxyFocus = field => {
        if (h.disposed || h.key || document.activeElement !== field || typeof h.menu?.done === 'function') return;
        if (!h.page) h.canvas.focus({ preventScroll: true });
        if (document.activeElement === field) field.blur?.();
    };
    for (const textField of [textarea, input]) {
        listen(textField, 'input', event => {
            if (textField === input && h.field !== input) {
                const text = input.value;
                input.value = '';
                if (h.peerKey && !h.peerSecure) send({ kind: 'autofill', key: h.peerKey, text, secure: false });
                return;
            }
            // No Rune field has the keyboard: nothing to edit, so the field stays empty.
            if (!h.key || h.field !== textField) { textField.value = ''; return; }
            changed(textField, h.composing || event.isComposing);
        });
        listen(textField, 'compositionstart', () => {
            if (h.key && h.field === textField) { h.composing = true; h.composition = ''; }
        });
        listen(textField, 'compositionupdate', event => {
            if (!h.key || h.field !== textField) return;
            h.composition = event.data ?? '';
            queueMicrotask(() => { if (!h.disposed && h.composing && h.key && h.field === textField) changed(textField, true); });
        });
        listen(textField, 'compositionend', () => {
            if (!h.key || h.field !== textField) {
                if (h.field === textField) { h.composing = false; h.composition = ''; }
                if (!h.key) textField.value = '';
                return;
            }
            changed(textField);
            h.composing = false; h.composition = '';
            send({ kind: 'sync' });
        });
        listen(textField, 'select', () => {
            if (h.syncing || h.composing || !h.key || h.field !== textField || document.activeElement !== textField) return;
            if (typeof textField.selectionStart !== 'number' || typeof textField.selectionEnd !== 'number') return;
            const backward = textField.selectionDirection === 'backward';
            const selStart = domToRaw(textField.selectionStart, h.crlfs);
            const selEnd = domToRaw(textField.selectionEnd, h.crlfs);
            send({ kind: 'selection', key: h.key, base: h.base, expected: h.value,
                anchor: backward ? selEnd : selStart,
                focus: backward ? selStart : selEnd });
        });
    }
    listen(password, 'input', event => {
        if (h.field !== password) {
            const text = password.value;
            password.value = '';
            if (h.peerKey && h.peerSecure) send({ kind: 'autofill', key: h.peerKey, text, secure: true });
            return;
        }
        passwordInput(event, password, h.key, send);
    });
    for (const field of [textarea, input, password]) {
        const isSecure = field === password;
        listen(field, 'paste', event => {
            // Only a paste into a Rune field is Rune's; the browser keeps the rest.
            if (!h.key || field !== h.field) return;
            event.preventDefault();
            const data = event.clipboardData;
            h.image = !isSecure ? findClipboardImageFile(data?.items, data?.files) : undefined;
            // Files go only to non-secure text fields: a password field takes text alone.
            const files = !isSecure ? offerFiles(data?.files) : [];
            try {
                send({ kind: 'paste', text: data?.getData('text/plain') ?? '', html: !isSecure ? data?.getData('text/html') ?? '' : '', image: !!h.image, files }, () => settleFiles(files));
            } finally {
                if (h.syncing) queueMicrotask(() => { h.image = undefined; });
                else h.image = undefined;
            }
        });
        listen(field, 'beforeinput', event => {
            if (h.key && field !== h.field) return;
            const after = !h.key ? () => releaseProxyFocus(field) : undefined;
            if (event.inputType === 'insertLineBreak' || event.inputType === 'insertParagraph') {
                event.preventDefault();
                if (!h.composing && !event.isComposing) key('Enter', { shiftKey: h.shift, code: 'Enter' }, after);
            } else if (isSecure && event.inputType.startsWith('delete')) {
                event.preventDefault();
                const forward = event.inputType.endsWith('Forward');
                key(forward ? 'Delete' : 'Backspace',
                    { altKey: event.inputType.includes('Word'), code: forward ? 'Delete' : 'Backspace' }, after);
            } else if (!h.key && !h.composing && !event.isComposing && event.inputType.startsWith('delete')) {
                event.preventDefault();
                const forward = event.inputType.endsWith('Forward');
                key(forward ? 'Delete' : 'Backspace',
                    { altKey: event.inputType.includes('Word'), code: forward ? 'Delete' : 'Backspace' }, after);
            } else if (!h.key && !h.composing && !event.isComposing && event.inputType === 'insertText' && event.data === ' ') {
                event.preventDefault();
                key(' ', { shiftKey: h.shift, code: 'Space' }, after);
            } else if (!isSecure && !h.composing && !event.isComposing && event.inputType.startsWith('delete')) {
                if (field.selectionStart === 0 && field.selectionEnd === 0 && event.inputType.endsWith('Backward')) {
                    event.preventDefault();
                    key('Backspace', { altKey: event.inputType.includes('Word'), code: 'Backspace' });
                } else if (field.selectionStart === field.value.length && field.selectionEnd === field.value.length
                    && event.inputType.endsWith('Forward')) {
                    event.preventDefault();
                    key('Delete', { altKey: event.inputType.includes('Word'), code: 'Delete' });
                }
            }
        });
        listen(field, 'keydown', event => {
            if (h.key && field !== h.field) return;
            h.shift = event.shiftKey;
            if (event.isComposing || h.composing || event.keyCode === 229) return;
            const inField = !!h.key;
            // On Windows European layouts AltGr sets both ctrlKey and altKey; let those characters type.
            const chord = (event.metaKey || event.ctrlKey) && !event.getModifierState?.('AltGraph');
            const editing = ['Enter', 'Tab', 'Escape', 'ArrowLeft', 'ArrowRight', 'ArrowUp', 'ArrowDown', 'Home', 'End', 'PageUp', 'PageDown'];
            if (!inField) {
                // A hidden proxy can still hold DOM focus for a turn after Rune focus leaves text
                // (including an inactive <input> or password proxy after h.field resets). There
                // Space and editing keys are control keys, not text input for a mirrored field.
                editing.push(' ', 'Backspace', 'Delete', 'Insert', 'ContextMenu', 'PrintScreen', 'CapsLock', 'NumLock', 'ScrollLock', 'ModeChange', 'GroupNext', 'Pause');
            } else if (isSecure) {
                editing.push('Backspace', 'Delete');
            } else {
                // At either boundary with nothing selected, the browser deletes nothing and fires
                // no `input` event, so forward Backspace or Delete as a key as native platforms
                // and password fields do.
                if (field.selectionStart === 0 && field.selectionEnd === 0) editing.push('Backspace');
                if (field.selectionStart === field.value.length && field.selectionEnd === field.value.length) editing.push('Delete');
            }
            // Forward function keys other than what `browserShortcut` leaves to the browser so
            // focused fields receive them as canvas focus does.
            const functionKey = FUNCTION_KEY.test(event.key) && !browserShortcut(event, inField);
            const mediaKey = h.mediaKeys && MEDIA_KEYS.includes(event.key);
            const browserNavKey = BROWSER_NAV_KEYS.includes(event.key);
            // When no Rune text field is active, single printable characters are control/shortcut
            // keys (matching canvas focus) rather than text input for the hidden proxy.
            const printableKey = !inField && !chord && typeof event.key === 'string'
                && Array.from(event.key).length === 1 && !/[\u0000-\u001f\u007f-\u009f]/.test(event.key);
            if (!chord && !functionKey && !mediaKey && !browserNavKey && !printableKey && !editing.includes(event.key)) return;
            if (inField && chord && event.key.toLowerCase() === 'v') return;
            // Browser-reserved chords stay un-prevented unless a Rune handler consumes them
            // synchronously (signaled via `syncKey`), while text-editing chords always preventDefault.
            const browser = browserShortcut(event, inField);
            if (!browser) event.preventDefault();
            h.keyUsed = false;
            key(event.key, event, !inField ? () => releaseProxyFocus(field) : undefined);
            const used = h.keyUsed;
            h.keyUsed = false;
            if (browser && shouldPreventKeydown(event, inField, used, h.copyText)) event.preventDefault();
        });
        listen(field, 'keyup', event => { h.shift = event.shiftKey; });
        listen(field, 'focus', () => {
            if (!h.disposed && h.key && field === h.field) {
                h.focusGen += 1;
                h.domFocused = true;
                h.pendingFieldBlur = false;
                h.cancelReconcile();
            }
        });
        const isTempClipboard = event => !!event?.relatedTarget?.hasAttribute?.('data-rune-clipboard');
        const onFieldLostFocus = event => {
            if (h.disposed || h.syncing || !h.key || field !== h.field || isTempClipboard(event)) return;
            h.pendingFieldBlur = true;
            queueMicrotask(checkFieldBlur);
        };
        listen(field, 'blur', event => { if (isTempClipboard(event)) return; h.shift = false; onFieldLostFocus(event); });
        listen(field, 'focusout', onFieldLostFocus);
    }
    // Synchronous copy support for read-only `El::selectable` selections (`Edit › Copy` / ⌘C).
    listen(document, 'copy', event => {
        if (event.target?.hasAttribute?.('data-rune-clipboard')) return;
        const active = document.activeElement;
        const ownsCopy = active === canvas
            || (active instanceof Node && a11y.contains(active))
            || (!embedded && active === document.body);
        if (!h.key && h.copyText && event.clipboardData && ownsCopy) {
            event.preventDefault();
            event.clipboardData.setData('text/plain', h.copyText);
        }
    });
}

// Reapplies the synced non-secure selection after focus moves to the hidden text field (browsers
// collapse an unfocused field's selection to 0), without disturbing an active composition.
function reselect(h) {
    if (!h.selection || h.field === h.password || h.composing) return;
    const field = h.field;
    const [start, end, direction] = h.selection;
    if (field.selectionStart !== start || field.selectionEnd !== end || field.selectionDirection !== direction) {
        const syncing = h.syncing;
        h.syncing = true;
        try { field.setSelectionRange(start, end, direction); }
        catch {}
        finally { h.syncing = syncing; }
    }
}

// Prepares and focuses the active hidden input (`h.textarea`, `h.input`, or `h.password`) when
// `h.key` is set. Sets `inert = false` and the field's `inputMode` BEFORE calling `focus()` so
// iOS Safari evaluates `shouldShowAutomaticKeyboardUI` with the semantic keyboard mode at the
// moment of focus (while keeping `opacity: 0` so WebKit suppresses native selection UI and
// zoom-to-focus per r238146). When `force` is true (called from `activate()` inside a user
// gesture), `focus()` runs even when `field` is already `document.activeElement` so WebKit's
// `Element::focus` invokes `elementDidRefocus` (r188405/r290646) to re-present the keyboard if
// dismissed while staying a zero-flicker no-op when the keyboard is already showing (r242833).
export function activeAutoTextbox(h, key = h.key) {
    if (!h.automation || !key) return null;
    const el = h.a11yByPath.get(key);
    return el && el._autoTextbox ? el : null;
}

export function isFieldFocused(h) {
    return document.activeElement === (activeAutoTextbox(h) ?? h.field);
}

export function parkHiddenFields(h) {
    for (const f of [h.textarea, h.input, h.password]) {
        f.inert = true;
        f.removeAttribute('aria-hidden');
        f.removeAttribute(h.testIdAttr);
        f.value = '';
    }
}

export function focusInput(h, force = false) {
    const mirrorField = activeAutoTextbox(h);
    if (mirrorField) {
        h.focusGen += 1;
        h.pendingFieldBlur = false;
        h.cancelReconcile?.();
        parkHiddenFields(h);
        if (force || document.activeElement !== mirrorField) mirrorField.focus({ preventScroll: true });
        if (document.activeElement === mirrorField) h.domFocused = true;
        return;
    }
    const field = h.field;
    h.focusGen += 1;
    h.pendingFieldBlur = false;
    h.cancelReconcile?.();
    field.inert = false;
    field.removeAttribute('aria-hidden');
    field.inputMode = h.inputMode || 'text';
    if (force || document.activeElement !== field) field.focus({ preventScroll: true });
    if (document.activeElement === field) h.domFocused = true;
    reselect(h);
}

export function sync(
    h, key, text, base, anchor, focus, secure,
    singleLine = false, inputMode = 'text', autofill = '',
    peerKey = '', peerSecure = false, peerAutofill = '', peerType = '', testId = '',
) {
    if (h.composing && key && key === h.key) return;
    h.composing = false;
    h.composition = '';
    h.syncing = true;
    const active = document.activeElement;
    const editing = active === h.textarea || active === h.input || active === h.password || !!(active?._autoTextbox && h.a11y.contains(active));
    const { dom, crlfs } = key && !secure ? normalizeTextarea(text) : { dom: '', crlfs: null };
    const mode = inputMode || 'text';
    const af = autofill || '';
    const useInput = !secure && !!singleLine && (mode !== 'text' || af !== '');
    h.key = key; h.base = base; h.value = text; h.domValue = dom; h.crlfs = crlfs;
    h.inputMode = mode; h.autofill = af;
    h.peerKey = key ? (peerKey || '') : '';
    h.peerSecure = key ? !!peerSecure : false;
    h.password.value = '';
    h.field = secure ? h.password : (useInput ? h.input : h.textarea);
    if (!key) {
        h.focusGen += 1;
        h.pendingFieldBlur = false;
        h.domFocused = false;
        h.cancelReconcile?.();
        h.selection = null;
        h.textarea.value = '';
        h.input.value = '';
        if (editing) {
            h.canvas.focus({ preventScroll: true });
            if (document.activeElement === active) active.blur?.();
        }
        for (const f of [h.textarea, h.input, h.password]) {
            f.inert = true;
            f.removeAttribute('aria-hidden');
            f.removeAttribute(h.testIdAttr);
            f.inputMode = coarse() ? 'none' : 'text';
        }
    } else if (activeAutoTextbox(h, key)) {
        const mirrorField = activeAutoTextbox(h, key);
        parkHiddenFields(h);
        h.selection = null;
        if ((editing && active !== mirrorField) || (active === h.canvas && !h.pendingFieldBlur)) {
            mirrorField.focus({ preventScroll: true });
        }
        if (document.activeElement === mirrorField) h.domFocused = true;
    } else {
        h.field.inert = false;
        h.field.removeAttribute('aria-hidden');
        if (testId) {
            if (h.field.getAttribute(h.testIdAttr) !== testId) h.field.setAttribute(h.testIdAttr, testId);
        } else if (h.field.getAttribute(h.testIdAttr) !== null) {
            h.field.removeAttribute(h.testIdAttr);
        }
        applyInputSemantics(h.field, mode, af, secure);
        if (h.field === h.textarea) {
            if (h.textarea.value !== dom) h.textarea.value = dom;
            h.input.value = '';
        } else if (h.field === h.input) {
            if (h.input.value !== dom) h.input.value = dom;
            h.textarea.value = '';
        } else {
            h.textarea.value = '';
            h.input.value = '';
        }
        if (secure) {
            h.selection = null;
        } else {
            const domAnchor = rawToDom(anchor, crlfs), domFocus = rawToDom(focus, crlfs);
            const start = Math.min(domAnchor, domFocus), end = Math.max(domAnchor, domFocus);
            const direction = domAnchor > domFocus ? 'backward' : 'forward';
            h.selection = [start, end, direction];
        }
        if (editing && active !== h.field) activate(h);
        else if (active === h.canvas && !h.pendingFieldBlur) focusInput(h);
        else {
            h.field.inputMode = mode;
            if (active === h.field) h.domFocused = true;
            reselect(h);
        }
        // Pair the sibling credential input inside `h.form` when present so password managers
        // detect the login form and can fill both fields simultaneously; mark all other inactive
        // fields inert so they stay out of focus and assistive trees.
        const peerField = h.peerKey ? (h.peerSecure ? h.password : h.input) : null;
        for (const f of [h.textarea, h.input, h.password]) {
            if (f === h.field) continue;
            if (f.getAttribute(h.testIdAttr) !== null) f.removeAttribute(h.testIdAttr);
            if (f === peerField) {
                f.inert = false;
                f.setAttribute('aria-hidden', 'true');
                if (h.peerSecure) {
                    const pAf = peerAutofill || 'current-password';
                    f.autocomplete = pAf;
                    f.setAttribute('autocomplete', pAf);
                    f.name = pAf === 'new-password' ? 'new-password' : 'password';
                    f.setAttribute('name', f.name);
                } else {
                    const pType = peerType === 'email' ? 'email' : 'text';
                    if (f.type !== pType) f.type = pType;
                    const pAf = peerAutofill || 'username';
                    f.autocomplete = pAf;
                    f.setAttribute('autocomplete', pAf);
                    f.name = pAf === 'email' ? 'email' : 'username';
                    f.setAttribute('name', f.name);
                }
                f.value = '';
            } else {
                f.inert = true;
                f.removeAttribute('aria-hidden');
            }
        }
    }
    h.syncing = false;
    applyKeyboardShift(h);
}

// Drops browser composition tracking after Rune finished/cancelled composition (e.g. on blur or hide).
export function cancelIme(h) {
    h.composing = false;
    h.composition = '';
}

export function syncCopy(h, text) {
    h.copyText = text;
}

export function activate(h) {
    // Keep DOM focus inside an open Rune popup menu until it closes.
    if (typeof h.menu?.done === 'function') return;
    // A page's canvas is `tabindex="-1"`: focusing it on a tap would only drop the reader's text
    // selection or a link's focus. An input that took the keyboard still gets it.
    if (h.page && !h.key) return;
    if (h.key) focusInput(h, true);
    else if (document.activeElement !== h.canvas) h.canvas.focus({ preventScroll: true });
}
