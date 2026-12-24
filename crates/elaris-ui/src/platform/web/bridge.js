import { installFocus, requestWakeLock, syncKeepAwake, exitPointerLock } from './bridge/focus.js';
import { coarse, installEditing, focusInput } from './bridge/editing.js';
import { closeMenu } from './bridge/menu.js';
import { installCanvas } from './bridge/canvas.js';
import { disarmLink, disarmMenu } from './bridge/links.js';
import { cancelA11y } from './bridge/accessibility.js';
import { cancelTouchHoldConfirm } from './bridge/touch.js';
import { installDrop } from './bridge/files.js';

// Browser text services and semantic DOM accessibility mirror.

// What a page's mirror needs: focus rings on its links and buttons, and a selection highlight
// over its transparent text. The page can restyle both.
const PAGE_CSS = `[data-rune-a11y] :focus-visible{outline:2px solid var(--rune-focus,Highlight);outline-offset:2px;border-radius:4px}
[data-rune-a11y] ::selection{background:var(--rune-selection,rgba(80,150,255,.35));color:transparent}
[data-rune-a11y] a,[data-rune-a11y] button{color:transparent;-webkit-tap-highlight-color:transparent}
[data-rune-a11y] [data-rune-scroll-x]::-webkit-scrollbar{display:none}`;

const RESERVED_TEST_ID_ATTRS = new Set([
    'id', 'class', 'style', 'role', 'href', 'src', 'srcset', 'sizes',
    'alt', 'title', 'type', 'name', 'value', 'tabindex', 'inert',
    'hidden', 'disabled', 'readonly', 'required', 'placeholder',
    'autocomplete', 'autocorrect', 'autocapitalize', 'inputmode',
    'spellcheck', 'dir', 'lang', 'start', 'target', 'rel',
    'width', 'height', 'loading', 'decoding', 'wrap', 'novalidate',
    'slot', 'is', 'contenteditable', 'draggable', 'popover',
]);

function safeTestIdAttr(name) {
    if (typeof name !== 'string' || !/^[A-Za-z][A-Za-z0-9_-]*$/.test(name)) return 'data-testid';
    const lower = name.toLowerCase();
    if ((lower.startsWith('on') && !lower.includes('-')) || lower.startsWith('aria-') || lower.startsWith('data-rune-') || RESERVED_TEST_ID_ATTRS.has(lower)) {
        return 'data-testid';
    }
    return lower;
}

function resolveAutomation(opt = false) {
    const v = globalThis.RUNE_AUTOMATION;
    if (v !== undefined) {
        if (typeof v === 'string') {
            const s = v.trim().toLowerCase();
            return s !== '' && s !== '0' && s !== 'false' && s !== 'off';
        }
        return Boolean(v);
    }
    return Boolean(opt);
}

let nextBridgeId = 1;

export function mount(canvas, callback, embedded, fitHeight, page, testIdAttr = 'data-testid', automation = false) {
    const instanceId = nextBridgeId++;
    const auto = resolveAutomation(automation);
    const form = document.createElement('form');
    form.setAttribute('novalidate', '');
    form.setAttribute('autocomplete', 'on');
    form.style.cssText = 'position:fixed;left:0;top:0;width:0;height:0;margin:0;padding:0;border:0;overflow:visible;pointer-events:none;';
    const textarea = document.createElement('textarea');
    textarea.setAttribute('aria-label', 'Text input');
    textarea.setAttribute('autocapitalize', 'sentences');
    // It is 1 px wide: wrapped, its every character would be a line to a screen reader reading by
    // line. Unwrapped, a line is what a line break ends.
    textarea.wrap = 'off';
    const input = document.createElement('input');
    input.type = 'text';
    input.setAttribute('aria-label', 'Text input');
    input.setAttribute('autocapitalize', 'sentences');
    const password = document.createElement('input');
    password.type = 'password';
    password.setAttribute('aria-label', 'Password input');
    password.autocomplete = 'current-password';
    password.setAttribute('autocomplete', 'current-password');
    password.setAttribute('autocorrect', 'off');
    password.setAttribute('autocapitalize', 'off');
    password.spellcheck = false;
    for (const field of [textarea, input, password]) {
        field.style.cssText = 'position:fixed;left:0;top:0;width:1px;height:1px;padding:0;border:0;opacity:0;font-size:16px;resize:none;pointer-events:none;';
        field.tabIndex = -1;
        field.inputMode = coarse() ? 'none' : 'text';
        field.inert = true;
    }
    form.append(input, password);
    document.body.append(textarea, form);
    // The mirror's text is transparent over the canvas. `forced-color-adjust:none` keeps it so in
    // Windows' contrast themes, which would otherwise paint it, on backplates, over what Rune drew.
    const a11y = document.createElement('div');
    a11y.setAttribute('data-rune-a11y', '');
    if (canvas.id) a11y.setAttribute('data-rune-canvas-id', canvas.id);
    a11y.setAttribute('role', 'document');
    let band = null;
    if (page) {
        // The canvas is a band of the page, not a window fixed to the screen: clipped to the
        // page's own height, in the document's flow, so the browser's compositor scrolls the
        // pixels Rune drew rather than moving a fixed layer at a frame's delay.
        band = document.createElement('div');
        band.setAttribute('data-rune-band', '');
        band.style.cssText = 'position:absolute;left:0;top:0;width:100%;height:0;overflow:hidden;overflow:clip;pointer-events:none;';
        canvas.replaceWith(band);
        band.append(canvas);
        a11y.style.cssText = 'position:absolute;left:0;top:0;width:100%;height:0;overflow-x:clip;pointer-events:none;z-index:1;color:transparent;forced-color-adjust:none;touch-action:pan-y pinch-zoom;';
        const style = document.createElement('style');
        style.textContent = PAGE_CSS;
        a11y.append(style);
        document.body.append(a11y);
    } else if (embedded && canvas.parentElement) {
        if (getComputedStyle(canvas.parentElement).position === 'static') canvas.parentElement.style.position = 'relative';
        a11y.style.cssText = 'position:absolute;inset:0;overflow:hidden;pointer-events:none;z-index:1;color:transparent;forced-color-adjust:none;';
        canvas.after(a11y);
    } else {
        a11y.style.cssText = 'position:fixed;inset:0;overflow:hidden;pointer-events:none;z-index:1;color:transparent;forced-color-adjust:none;';
        document.body.append(a11y);
    }
    const h = { instanceId, canvas, form, textarea, input, password, a11y, canvasObserver: null, addedRole: false, addedAriaLabel: false, pickStyle: null, automation: auto, testIdAttr: safeTestIdAttr(testIdAttr), a11yNodes: new Map(), a11yByPath: new Map(), a11yPointers: new Map(), forwardedClick: null, webImages: null, webImageNodes: new Map(), pageHeight: 0, mirrorSel: false, field: textarea, key: '', base: 0, value: '', domValue: '', crlfs: null,
        inputMode: 'text', autofill: '', peerKey: '', peerSecure: false,
        selection: null, copyText: '', composing: false, composition: '', shift: false, modBits: 0, listeners: [], syncing: false, disposed: false,
        embedded, fitHeight, page, focused: false, presented: false, swapped: false, touchDown: false,
        keepAwakeWanted: false, wakeLockSentinel: null, wakeLockPending: false, wakeLockGen: 0,
        touchTimestamps: [], touchHoldConfirm: null, activeTouchId: null, a11yTouchId: null,
        hoverLink: null, hoverLinkLeave: null, hoverLinkBefore: null, hoverClientX: NaN, hoverClientY: NaN,
        forwarding: false, pendingLinkDrag: null, suppressLinkClickUntil: 0,
        lastScrollAt: 0, staticTimer: 0, scrollEls: new Map(), band, mediaKeys: false, keyUsed: false,
        visualViewport: null, keyboardShiftY: 0, pendingFieldBlur: false, domFocused: false, focusGen: 0, reconcileRaf: 0, reconcileTimer: 0, reconcileFollowUp: false,
        pressedPointers: new Map(), pointerEndTimers: new Map(), pointerGen: 0, gestureUsed: false, gestureActive: false,
        fileDragActive: false, dropEffect: '', dropClaimed: false,
        pointerLocked: false, pointerLockPending: false, pointerLockSeq: 0, pointerLockHasPromise: false, pointerLockCalling: false, pointerLockSyncError: false, pointerLockUnadjustedFailed: false };
    // `after` runs once the event has reached Rust (or was dropped), even when it is deferred.
    const send = (event, after) => {
        const message = JSON.stringify(event);
        const go = () => { try { if (!h.disposed) callback(message); } finally { after?.(); } };
        if (h.syncing) queueMicrotask(go);
        else go();
    };
    h.send = send;
    const listen = (target, name, handler, options) => {
        target.addEventListener(name, handler, options);
        h.listeners.push(() => target.removeEventListener(name, handler, options));
    };
    listen(form, 'submit', event => event.preventDefault());
    const ownsTarget = target => target === canvas || target === textarea || target === input || target === password || target === form || (target instanceof Node && a11y.contains(target));
    const key = (name, event = {}, after) => send({ kind: 'key', key: name, code: event.code ?? '', shift: !!event.shiftKey,
        ctrl: !!event.ctrlKey, alt: !!event.altKey, meta: !!event.metaKey, repeat: !!event.repeat }, after);
    const checkFieldBlur = installFocus(h, listen, ownsTarget);
    installEditing(h, listen, key, checkFieldBlur);
    installDrop(h, listen);
    installCanvas(h, listen, ownsTarget, key);
    listen(document, 'visibilitychange', () => {
        if (h.disposed) return;
        if (document.visibilityState === 'visible' && h.keepAwakeWanted) {
            requestWakeLock(h);
        }
    });
    queueMicrotask(() => {
        if (!h.disposed && !embedded && !page && document.activeElement === document.body) {
            if (h.key) focusInput(h);
            else canvas.focus({ preventScroll: true });
        }
    });
    return h;
}

export function destroy(h) {
    syncKeepAwake(h, false);
    h.cancelFilePicker?.();
    exitPointerLock(h);
    closeMenu(h, false);
    h.disposed = true;
    h.image = undefined;
    h.fileDragActive = false;
    h.dropEffect = '';
    h.dropClaimed = false;
    clearTimeout(h.staticTimer);
    h.clearAllPointerEndTimers?.();
    h.pressedPointers?.clear();
    h.cancelReconcile?.();
    cancelTouchHoldConfirm(h);
    disarmLink(h);
    disarmMenu(h);
    h.pendingLinkDrag = null;
    h.a11yTouchId = null;
    h.touchTimestamps.length = 0;
    h.activeTouchId = null;
    cancelA11y(h);
    for (const remove of h.listeners) remove();
    h.password.value = ''; h.input.value = ''; h.textarea.value = ''; h.value = ''; h.domValue = ''; h.crlfs = null; h.copyText = ''; h.selection = null; h.peerKey = ''; h.peerSecure = false;
    h.a11yNodes.clear();
    h.a11yByPath.clear();
    h.mirrorSel = false;
    h.scrollEls.clear();
    if (h.keyboardShiftY) {
        h.keyboardShiftY = 0;
        const sibling = h.canvas.previousElementSibling;
        if (sibling?.hasAttribute?.('data-rune-cpu')) sibling.style.transform = '';
        h.canvas.style.transform = '';
    }
    h.canvasObserver?.disconnect();
    h.canvasObserver = null;
    if (h.live) {
        h.live.polite?.remove();
        h.live.assertive?.remove();
        h.live = null;
    }
    if (h.pick) {
        h.pick.remove();
        h.pick = null;
    }
    if (h.pickStyle) {
        h.pickStyle.remove();
        h.pickStyle = null;
    }
    if (h.focusProxies) {
        for (const p of h.focusProxies) p.remove();
        h.focusProxies = null;
    }
    h.canvas.removeAttribute('aria-activedescendant');
    if (h.addedRole) {
        h.canvas.removeAttribute('role');
        h.addedRole = false;
    }
    if (h.addedAriaLabel) {
        h.canvas.removeAttribute('aria-label');
        h.addedAriaLabel = false;
    }
    h.webImageNodes.clear();
    h.webImages?.remove();
    h.webImages = null;
    h.a11y.remove();
    h.band?.remove();
    h.password.remove(); h.input.remove(); h.form.remove(); h.textarea.remove();
}

export { syncKeepAwake, requestPointerLock, exitPointerLock, syncVisualViewport } from './bridge/focus.js';
export { secureKind, passwordInput, sync, cancelIme, syncCopy, activate } from './bridge/editing.js';
export { isMac, syncMediaKeys, syncKey } from './bridge/keyboard.js';
export { syncCaret } from './bridge/viewport.js';
export { showMenu, hideMenu } from './bridge/menu.js';
export { syncWheel, syncGesture } from './bridge/canvas.js';
export { syncSecondary } from './bridge/links.js';
export { syncFamilies, syncA11y } from './bridge/mirror.js';
export { focusA11y, announceA11y, cancelA11y, scheduleA11yIdle, scheduleA11y } from './bridge/accessibility.js';
export { supportsLiveTouchContextMenu, takeTouchTimestamp, performanceNow, cancelTouchHoldConfirm, scheduleTouchHoldConfirm } from './bridge/touch.js';
export { syncPage, syncWebImages, syncScrollX, presented, cssEscape } from './bridge/page.js';
export { syncDrop, syncDropClaimed, claimWebFile, webFile, releaseWebFile, readWebFile, pastedImage, openFilePicker, claimPickedFile, pickedFile, releasePickedFile, readPickedFile, writePickedFile } from './bridge/files.js';
