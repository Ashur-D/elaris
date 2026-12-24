import { isMac, browserShortcut, shouldPreventKeydown, SCROLL_KEYS, MEDIA_KEYS } from './keyboard.js';
import { syncEmbeddedMirrorBox, placeCaretFields } from './viewport.js';
import { forwardWheelToCanvas, snapshotPointer, forwardPointerToCanvas, ancestorTag, consumeSuppressedClick, linkAt, armLink, disarmLink, armMenu, disarmMenu } from './links.js';
import { deferStatic } from './page.js';

export function installCanvas(h, listen, ownsTarget, key) {
    const { canvas, a11y, embedded, fitHeight, page, send } = h;
    listen(canvas, 'pointerdown', event => event.preventDefault(), { capture: true });
    // WebKit on iOS 27 still fires a tap's compatibility mousedown to the canvas after a
    // prevented pointerdown; preventing it keeps the canvas's tabindex from taking focus
    // back from the hidden field that activate() just focused on pointerup.
    listen(canvas, 'mousedown', event => event.preventDefault(), { capture: true });
    // winit's web backend ignores pointercancel for mouse/pen and does not listen to
    // lostpointercapture; forward non-touch cancellations so held presses and drags never stick.
    listen(canvas, 'pointercancel', event => {
        if (event.pointerType !== 'touch') send({ kind: 'pointer_cancel', lost_capture: false });
    }, { passive: true });
    listen(canvas, 'lostpointercapture', event => {
        if (event.pointerType !== 'touch') send({ kind: 'pointer_cancel', lost_capture: true });
    }, { passive: true });
    listen(a11y, 'pointerleave', event => {
        if (event.pointerType !== 'touch' && event.relatedTarget !== canvas) {
            h.hoverClientX = NaN;
            h.hoverClientY = NaN;
            disarmLink(h);
            send({ kind: 'leave' });
        }
    }, { passive: true });
    listen(canvas, 'keydown', event => {
        const used = h.keyUsed;
        h.keyUsed = false;
        if (page && !h.focused && SCROLL_KEYS.includes(event.key) && !event.metaKey && !event.ctrlKey) return;
        if (!h.mediaKeys && MEDIA_KEYS.includes(event.key)) return;
        if (shouldPreventKeydown(event, false, used, h.copyText)) event.preventDefault();
    });
    if (embedded && !page) {
        listen(window, 'scroll', () => { if (!h.disposed && h.key && h.caret && !h.fieldArmed) placeCaretFields(h); }, { passive: true });
        listen(window, 'resize', () => { if (!h.disposed) syncEmbeddedMirrorBox(h); }, { passive: true });
        if (typeof globalThis.ResizeObserver === 'function' && canvas.parentElement) {
            h.canvasObserver = new globalThis.ResizeObserver(() => {
                if (!h.disposed) syncEmbeddedMirrorBox(h);
            });
            h.canvasObserver.observe(canvas);
        }
        syncEmbeddedMirrorBox(h);
    }
    if (page) {
        const scrolled = () => {
            h.lastScrollAt = performance.now();
            if (h.key && h.caret && !h.fieldArmed) placeCaretFields(h);
            send({ kind: 'scroll', y: window.scrollY });
        };
        listen(window, 'scroll', scrolled, { passive: true });
        // A finger down or a page still coasting moves the export's layout under the reader; the
        // swap to the live mirror waits for it (see `dropStatic`).
        listen(window, 'touchstart', () => { h.touchDown = true; deferStatic(h); }, { passive: true });
        listen(window, 'touchend', () => { h.touchDown = false; deferStatic(h); }, { passive: true });
        listen(window, 'touchcancel', () => { h.touchDown = false; deferStatic(h); }, { passive: true });
        // Mirrored text and links take the pointer from the canvas; hover still reaches Rune.
        listen(a11y, 'pointermove', event => {
            if (event.pointerType !== 'touch') send({ kind: 'hover', x: event.clientX, y: event.clientY });
        }, { passive: true });
        queueMicrotask(() => { if (!h.disposed) scrolled(); });
    }
    // winit's web backend drops WheelEvent.DOM_DELTA_PAGE (deltaMode === 2); forward page
    // deltas to Rune before checking wheelUsed / preventDefault.
    const forwardPageWheel = event => {
        if (event.deltaMode !== 2) return;
        send({
            kind: 'wheel_page',
            dx: -event.deltaX,
            dy: -event.deltaY,
            shift: event.shiftKey,
            ctrl: event.ctrlKey,
            alt: event.altKey,
            meta: event.metaKey,
        });
    };
    if (!fitHeight) {
        // Ctrl+wheel (a touchpad's pinch) is the browser's zoom unless Rune pinched something with
        // it: Rune hears the wheel first (winit's listener is older) and says so (`syncWheel`).
        listen(canvas, 'wheel', event => {
            forwardPageWheel(event);
            const used = h.wheelUsed;
            h.wheelUsed = false;
            if (event.ctrlKey && !used) return;
            event.preventDefault();
        }, { passive: false });
        // Safari/WebKit trackpad and touchscreen pinch-zoom: leave browser zoom alone in document
        // mode, outside Rune's elements, and whenever no Rune `on_magnify` or `on_rotate` handler
        // lies under the gesture point (`syncGesture`).
        if (!page) {
            listen(document, 'gesturestart', event => {
                if (!ownsTarget(event.target)) return;
                h.gestureUsed = false;
                const payload = { kind: 'gesture_start' };
                if (Number.isFinite(event.clientX) && Number.isFinite(event.clientY)) {
                    const r = canvas.getBoundingClientRect();
                    payload.x = event.clientX - r.left;
                    payload.y = event.clientY - r.top;
                }
                send(payload);
                h.gestureActive = !!h.gestureUsed;
                h.gestureUsed = false;
                if (h.gestureActive) event.preventDefault();
            }, { passive: false });
            listen(document, 'gesturechange', event => {
                if (h.gestureActive && ownsTarget(event.target)) event.preventDefault();
            }, { passive: false });
            listen(document, 'gestureend', () => {
                h.gestureActive = false;
                h.gestureUsed = false;
            }, { passive: true });
        }
    } else {
        listen(canvas, 'wheel', forwardPageWheel, { passive: true });
    }
    if (!page && !embedded) {
        // Printing prints what's on screen (the canvas, and the mirror's text over it, which the
        // PDF keeps selectable), fitted to the paper's width rather than cut off at its edge.
        const style = document.createElement('style');
        style.textContent = '@media print{canvas,[data-rune-web-images],[data-rune-a11y]{transform:scale(var(--rune-print-scale,1));transform-origin:0 0}}';
        document.head.append(style);
        listen(window, 'beforeprint', () => {
            // An A4 or Letter page's printable width at the browser's default margins, in CSS pixels.
            document.documentElement.style.setProperty('--rune-print-scale', String(Math.min(1, 718 / innerWidth)));
        });
        h.listeners.push(() => style.remove());
    }
    const mac = isMac();
    const isSecondaryPress = event => event.button === 2 || (mac && event.button === 0 && event.ctrlKey);
    if (!page) {
        // Flush any deferred scroll or pending idle mirror update immediately when assistive
        // tech or a browser consumer asks: focus inside the mirror, print, or Find-in-page.
        listen(a11y, 'focusin', () => send({ kind: 'a11y_flush' }));
        listen(window, 'beforeprint', () => send({ kind: 'a11y_flush' }));
        listen(window, 'keydown', event => {
            const chord = (event.metaKey || event.ctrlKey) && !event.altKey && !event.getModifierState?.('AltGraph');
            if (chord && event.key?.toLowerCase() === 'f' && (!embedded || ownsTarget(event.target))) {
                send({ kind: 'a11y_flush' });
            }
        }, { capture: true, passive: true });
        // A web link takes the pointer while it's over it, as a page's would: the status bar
        // shows where it goes, and middle-click, Ctrl+click and its own menu open it.
        listen(canvas, 'pointermove', event => {
            if (event.pointerType === 'touch') return;
            h.hoverClientX = event.clientX;
            h.hoverClientY = event.clientY;
            if (event.buttons) return;
            const a = linkAt(h, event.clientX, event.clientY);
            if (a && a !== h.hoverLink) armLink(h, a);
        }, { passive: true });
        // The pointer over a link (or anything else of the mirror's that took it) still hovers Rune,
        // and an active touch forwarded from an armed link continues reaching the canvas.
        listen(a11y, 'pointermove', event => {
            if (event.pointerType !== 'touch') {
                h.hoverClientX = event.clientX;
                h.hoverClientY = event.clientY;
                const r = canvas.getBoundingClientRect();
                send({ kind: 'hover', x: event.clientX - r.left, y: event.clientY - r.top });
            } else if (h.a11yTouchId === event.pointerId) {
                forwardPointerToCanvas(h, 'pointermove', event);
            }
        }, { passive: true });
        // Wheel events (scroll and Ctrl+wheel trackpad pinch) over an armed external link or block
        // El::href forward to the canvas so scrolling never stalls under the pointer.
        listen(a11y, 'wheel', event => {
            if (h.forwarding) return;
            if (Number.isFinite(event.clientX) && Number.isFinite(event.clientY)
                && (event.clientX !== h.hoverClientX || event.clientY !== h.hoverClientY)) {
                h.hoverClientX = event.clientX;
                h.hoverClientY = event.clientY;
                const r = canvas.getBoundingClientRect();
                send({ kind: 'hover', x: event.clientX - r.left, y: event.clientY - r.top });
            }
            forwardWheelToCanvas(h, event);
        }, { passive: false });
        // Block native HTML link-drag ghosts so a primary drag starting on an armed link promotes
        // into a Rune text-selection drag instead of cancelling pointer moves.
        listen(a11y, 'dragstart', event => event.preventDefault());
        listen(a11y, 'click', event => { consumeSuppressedClick(h, event); }, { capture: true });
        if (!fitHeight) {
            listen(a11y, 'touchstart', event => event.preventDefault(), { passive: false });
        }
        if (h.automation) {
            // When a non-textbox mirror control holds DOM focus in automation mode, forward
            // non-activation keys (Escape, Tab, arrows, shortcuts) to Rune while letting Enter/Space
            // keep native button/link click activation.
            listen(a11y, 'keydown', event => {
                if (h.disposed || h.syncing || event.target?._autoTextbox || event.isComposing || event.keyCode === 229) return;
                const tag = event.target?.tagName;
                if ((tag === 'BUTTON' || tag === 'A') && (event.key === 'Enter' || event.key === ' ') && !event.ctrlKey && !event.metaKey && !event.altKey) return;
                const chord = (event.metaKey || event.ctrlKey) && !event.getModifierState?.('AltGraph');
                const nav = ['Escape', 'Tab', 'ArrowLeft', 'ArrowRight', 'ArrowUp', 'ArrowDown', 'Home', 'End', 'PageUp', 'PageDown'];
                if (!chord && !nav.includes(event.key)) return;
                const browser = browserShortcut(event, false);
                if (!browser) event.preventDefault();
                h.keyUsed = false;
                key(event.key, event);
                const used = h.keyUsed;
                h.keyUsed = false;
                if (browser && shouldPreventKeydown(event, false, used, h.copyText)) event.preventDefault();
            });
        }
        const finishLinkDrag = (type, event) => {
            if (h.forwarding) return;
            const pid = event.pointerId ?? 1;
            if (h.automation && h.a11yPointers.has(pid)) {
                const entry = h.a11yPointers.get(pid);
                h.a11yPointers.delete(pid);
                if (type === 'pointerup' && entry.button === 0 && !entry.secondary) {
                    h.forwardedClick = { target: entry.target, at: performance.now(), active: false };
                } else if (type === 'pointercancel') {
                    h.forwardedClick = null;
                }
                if (event.target !== canvas) forwardPointerToCanvas(h, type, event);
                return;
            }
            if (event.pointerType === 'touch' && event.target === canvas && h.a11yTouchId === event.pointerId) {
                h.a11yTouchId = null;
            }
            if (!h.pendingLinkDrag || event.pointerId !== h.pendingLinkDrag.pointerId) return;
            const drag = h.pendingLinkDrag;
            h.pendingLinkDrag = null;
            if (!drag.active) return;
            h.suppressLinkClickUntil = performance.now() + 500;
            if (event.target !== canvas) forwardPointerToCanvas(h, type, event);
        };
        // Touch over an armed link forwards to the canvas (pan, tap, long-press); a plain primary
        // mouse press stays with the anchor for clicks (<= 4 px) and promotes to canvas on drag
        // (> 4 px) so text selection can start on a link without breaking browser link clicks.
        listen(a11y, 'pointerdown', event => {
            if (h.forwarding) return;
            if (event.pointerType === 'touch') {
                disarmLink(h);
                h.a11yTouchId = event.pointerId;
                if (!fitHeight) event.preventDefault();
                forwardPointerToCanvas(h, 'pointerdown', event);
                return;
            }
            const linkEl = h.automation ? ancestorTag(event.target, a11y, 'A') : null;
            const secondary = isSecondaryPress(event);
            if (h.automation && (!linkEl || secondary)) {
                const target = event.target;
                const isTextbox = !!target?._autoTextbox;
                if (!isTextbox && !secondary) event.preventDefault?.();
                const cx = event.clientX ?? 0;
                const cy = event.clientY ?? 0;
                if (cx !== h.hoverClientX || cy !== h.hoverClientY) {
                    h.hoverClientX = cx;
                    h.hoverClientY = cy;
                    forwardPointerToCanvas(h, 'pointermove', { ...snapshotPointer(event), button: -1, buttons: 0 });
                }
                const pid = event.pointerId ?? 1;
                h.a11yPointers.set(pid, { target, button: event.button ?? 0, secondary });
                if ((event.button ?? 0) === 0 && !secondary) {
                    h.forwardedClick = { target, at: performance.now(), active: true };
                } else {
                    h.forwardedClick = null;
                }
                forwardPointerToCanvas(h, 'pointerdown', event);
                return;
            }
            if (event.button === 0 && !event.ctrlKey && !event.metaKey && !event.shiftKey && !event.altKey) {
                h.suppressLinkClickUntil = 0;
                h.pendingLinkDrag = {
                    pointerId: event.pointerId,
                    startX: event.clientX,
                    startY: event.clientY,
                    down: snapshotPointer(event),
                    active: false,
                };
            }
        });
        listen(a11y, 'pointerup', event => {
            if (h.automation && h.a11yPointers.has(event.pointerId ?? 1)) {
                finishLinkDrag('pointerup', event);
                return;
            }
            if (event.pointerType === 'touch' && h.a11yTouchId === event.pointerId) {
                h.a11yTouchId = null;
                forwardPointerToCanvas(h, 'pointerup', event);
            }
        });
        listen(a11y, 'pointercancel', event => {
            if (h.automation && h.a11yPointers.has(event.pointerId ?? 1)) {
                finishLinkDrag('pointercancel', event);
                return;
            }
            if (event.pointerType === 'touch' && h.a11yTouchId === event.pointerId) {
                h.a11yTouchId = null;
                forwardPointerToCanvas(h, 'pointercancel', event);
            }
        });
        listen(window, 'pointermove', event => {
            if (h.forwarding) return;
            const pid = event.pointerId ?? 1;
            if (h.automation && h.a11yPointers.has(pid)) {
                if (event.target !== canvas) {
                    if (Number.isFinite(event.clientX)) h.hoverClientX = event.clientX;
                    if (Number.isFinite(event.clientY)) h.hoverClientY = event.clientY;
                    forwardPointerToCanvas(h, 'pointermove', { ...snapshotPointer(event), button: -1 });
                }
                return;
            }
            if (!h.pendingLinkDrag || event.pointerId !== h.pendingLinkDrag.pointerId) return;
            const drag = h.pendingLinkDrag;
            if (!drag.active) {
                if (Math.hypot(event.clientX - drag.startX, event.clientY - drag.startY) <= 4) return;
                drag.active = true;
                disarmLink(h);
                h.suppressLinkClickUntil = performance.now() + 500;
                forwardPointerToCanvas(h, 'pointerdown', drag.down);
                if (event.target !== canvas) forwardPointerToCanvas(h, 'pointermove', event);
            } else if (event.target !== canvas) {
                forwardPointerToCanvas(h, 'pointermove', event);
            }
        }, { capture: true, passive: true });
        listen(window, 'pointerup', event => finishLinkDrag('pointerup', event), { capture: true, passive: true });
        listen(window, 'pointercancel', event => finishLinkDrag('pointercancel', event), { capture: true, passive: true });
    }
    // Right-click (and Ctrl+click on macOS): Rune draws an element's own menu; anywhere else the
    // browser opens its own over what a page would have there (the selection, a link, text, a text
    // field), never the canvas's image menu; Shift+right-click always opens the browser's. Armed
    // before the menu's event, which on Windows and Linux follows the release; macOS's follows the
    // press, which Rune has just heard (`syncSecondary`).
    const armAt = event => {
        if (!isSecondaryPress(event) || event.pointerType === 'touch' || event.target !== canvas) return;
        if (armMenu(h, event.clientX, event.clientY, event.shiftKey)) send({ kind: 'secondary_browser' });
    };
    if (mac) listen(canvas, 'pointerdown', armAt);
    else listen(window, 'pointerup', armAt, { capture: true });
    listen(document, 'contextmenu', event => {
        const touchOrigin = event.target === canvas
            && h.activeTouchId !== null
            && event.button !== 2
            && (event.pointerType === 'touch' || event.pointerType === undefined || event.pointerType === '');
        if (touchOrigin) {
            event.preventDefault();
            const id = typeof event.pointerId === 'number' && event.pointerId > 0 ? event.pointerId : h.activeTouchId;
            send({ kind: 'touch_hold', id });
            return;
        }
        // When armMenu armed the browser's menu (h.menu === 'browser') and already abandoned Rune's
        // menu via secondary_browser, never suppress contextmenu even if Safari/Firefox on macOS
        // still resolved contextmenu's target to canvas.
        const onMirror = h.automation && !h.page && event.target && a11y.contains(event.target);
        if (h.menu === 'rune' || (h.menu !== 'browser' && (event.target === canvas || onMirror))) event.preventDefault();
        if (h.menu === 'rune') h.menu = '';
    }, { capture: true });
    for (const name of ['pointerdown', 'keydown', 'wheel']) {
        listen(window, name, event => { if (name !== 'pointerdown' || !isSecondaryPress(event)) disarmMenu(h); }, { capture: true, passive: true });
    }
}

// Whether Rune pinched something with the Ctrl+wheel it just heard.
export function syncWheel(h, used) {
    h.wheelUsed = used;
}

// Whether a Rune `on_magnify` or `on_rotate` handler claimed the Safari `gesturestart` it just heard.
export function syncGesture(h, used) {
    h.gestureUsed = !!used;
}
