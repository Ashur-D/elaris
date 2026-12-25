import { placeCaretFields, placeField } from './viewport.js';

// What the right-click Rune just heard is on: 'app' (an element's menu, which Rune draws),
// 'field', 'text' or '' (`Runtime::secondary_claim`).
export function syncSecondary(h, claim) {
    h.secondary = claim;
}

export function forwardWheelToCanvas(h, event) {
    const init = {
        deltaX: event.deltaX ?? 0,
        deltaY: event.deltaY ?? 0,
        deltaZ: event.deltaZ ?? 0,
        deltaMode: event.deltaMode ?? 0,
        clientX: event.clientX ?? 0,
        clientY: event.clientY ?? 0,
        screenX: event.screenX ?? 0,
        screenY: event.screenY ?? 0,
        shiftKey: !!event.shiftKey,
        ctrlKey: !!event.ctrlKey,
        altKey: !!event.altKey,
        metaKey: !!event.metaKey,
        bubbles: false,
        cancelable: true,
    };
    const forwarded = typeof WheelEvent === 'function'
        ? new WheelEvent('wheel', init)
        : Object.assign({ type: 'wheel', defaultPrevented: false, preventDefault() { this.defaultPrevented = true; } }, init);
    h.forwarding = true;
    let notCancelled;
    try { notCancelled = h.canvas.dispatchEvent(forwarded); }
    finally { h.forwarding = false; }
    if (notCancelled === false || forwarded.defaultPrevented) event.preventDefault();
}

export function snapshotPointer(event) {
    return {
        pointerId: event.pointerId ?? 1,
        pointerType: event.pointerType ?? 'mouse',
        isPrimary: event.isPrimary ?? true,
        button: event.button ?? 0,
        buttons: event.buttons ?? 0,
        pressure: event.pressure ?? 0,
        clientX: event.clientX ?? 0,
        clientY: event.clientY ?? 0,
        screenX: event.screenX ?? 0,
        screenY: event.screenY ?? 0,
        shiftKey: !!event.shiftKey,
        ctrlKey: !!event.ctrlKey,
        altKey: !!event.altKey,
        metaKey: !!event.metaKey,
        timeStamp: event.timeStamp,
    };
}

export function forwardPointerToCanvas(h, type, src) {
    const r = h.canvas.getBoundingClientRect();
    const init = {
        pointerId: src.pointerId ?? 1,
        pointerType: src.pointerType ?? 'mouse',
        isPrimary: src.isPrimary ?? true,
        button: src.button ?? (type === 'pointermove' ? -1 : 0),
        buttons: src.buttons ?? 0,
        pressure: src.pressure ?? 0,
        clientX: src.clientX ?? 0,
        clientY: src.clientY ?? 0,
        screenX: src.screenX ?? 0,
        screenY: src.screenY ?? 0,
        shiftKey: !!src.shiftKey,
        ctrlKey: !!src.ctrlKey,
        altKey: !!src.altKey,
        metaKey: !!src.metaKey,
        bubbles: false,
        cancelable: true,
    };
    const forwarded = typeof PointerEvent === 'function'
        ? new PointerEvent(type, init)
        : Object.assign({ type, timeStamp: src.timeStamp ?? performance.now(), defaultPrevented: false, preventDefault() { this.defaultPrevented = true; } }, init);
    const ox = init.clientX - r.left;
    const oy = init.clientY - r.top;
    if (forwarded.offsetX !== ox || forwarded.offsetY !== oy) {
        Object.defineProperty(forwarded, 'offsetX', { value: ox });
        Object.defineProperty(forwarded, 'offsetY', { value: oy });
    }
    // Synthetic PointerEvents return [] from getCoalescedEvents() in Chromium, which causes
    // winit's pointer_move_event() to drop forwarded moves unless we expose the event itself.
    if (type === 'pointermove') {
        Object.defineProperty(forwarded, 'getCoalescedEvents', { value: () => [forwarded] });
    }
    h.forwarding = true;
    try { h.canvas.dispatchEvent(forwarded); }
    finally { h.forwarding = false; }
}

function linkContains(h, a, x, y) {
    if (!a || !h.a11y.contains(a)) return false;
    let hit = false;
    for (const r of a.getClientRects()) {
        if (x >= r.left && x < r.right && y >= r.top && y < r.bottom) { hit = true; break; }
    }
    if (!hit) return false;
    for (let p = a.parentElement; p && p !== h.a11y; p = p.parentElement) {
        if (p.style?.overflow === 'hidden' && typeof p.getBoundingClientRect === 'function') {
            const c = p.getBoundingClientRect();
            if (x < c.left || x >= c.right || y < c.top || y >= c.bottom) return false;
        }
    }
    return true;
}

export function ancestorTag(el, stop, tag) {
    for (let cur = el; cur && cur !== stop; cur = cur.parentElement) {
        if (cur.tagName === tag) return cur;
    }
    return null;
}

export function consumeForwardedClick(h, el) {
    const fc = h.forwardedClick;
    if (!fc) return false;
    if (!fc.active && performance.now() - fc.at > 500) {
        h.forwardedClick = null;
        return false;
    }
    if (el && fc.target && fc.target !== el && !el.contains?.(fc.target)) return false;
    h.forwardedClick = null;
    return true;
}

export function consumeSuppressedClick(h, ev) {
    if (h.suppressLinkClickUntil > performance.now()) {
        h.suppressLinkClickUntil = 0;
        ev.preventDefault();
        return true;
    }
    return false;
}

// Forces a synchronous style/layout commit so engines that re-hit-test for contextmenu right after
// pointerdown see the updated pointer-events box immediately.
function flushLayout(el) {
    if (typeof el?.getBoundingClientRect === 'function') el.getBoundingClientRect();
    else void el?.offsetWidth;
}

// The mirror's navigable link under (x, y), if any (both external and same-origin links, skipping
// disabled anchors and opaque non-URL action links).
export function linkAt(h, x, y) {
    for (const a of h.a11y.querySelectorAll('a[href]')) {
        if (a._opaqueLink || a.getAttribute('aria-disabled') === 'true') continue;
        if (linkContains(h, a, x, y)) return a;
    }
    return null;
}

export function armLink(h, a) {
    if (!a || h.hoverLink === a || a._blockLink) return;
    disarmLink(h);
    h.hoverLink = a;
    h.hoverLinkBefore = a.style.pointerEvents;
    a.style.pointerEvents = 'auto';
    a.style.cursor = 'pointer';
    const onLeave = () => { if (h.hoverLink === a) disarmLink(h); };
    h.hoverLinkLeave = onLeave;
    a.addEventListener('pointerleave', onLeave, { once: true });
}

export function disarmLink(h) {
    if (!h.hoverLink) return;
    if (h.hoverLinkLeave) {
        h.hoverLink.removeEventListener('pointerleave', h.hoverLinkLeave);
        h.hoverLinkLeave = null;
    }
    h.hoverLink.style.pointerEvents = h.hoverLinkBefore || 'none';
    h.hoverLinkBefore = null;
    h.hoverLink = null;
}

export function syncHoverLink(h) {
    if (h.page || !h.hoverLink) return;
    if (Number.isFinite(h.hoverClientX) && Number.isFinite(h.hoverClientY)) {
        if (!linkContains(h, h.hoverLink, h.hoverClientX, h.hoverClientY)) disarmLink(h);
    } else if (!h.a11y.contains(h.hoverLink)) {
        disarmLink(h);
    }
}

// Readies the browser's own menu for a right-click at (x, y), unless Rune's takes it. True when
// the browser's will open.
export function armMenu(h, x, y, browser) {
    disarmMenu(h);
    const claim = h.secondary === 'app' && browser ? 'text' : h.secondary;
    h.secondary = '';
    if (claim === 'app') { h.menu = 'rune'; return false; }
    h.menu = 'browser';
    if (claim === 'field' && h.key) {
        // The page's field holds the Rune field's text and selection: its menu's Cut, Copy, Paste
        // and Select all edit them, as a page's text field's would.
        h.fieldArmed = true;
        placeField(h.field, [x - 2, y - 2, 4, 4]);
        h.field.style.pointerEvents = 'auto';
        flushLayout(h.field);
        return true;
    }
    if (h.copyText) {
        // The selection, as a page's: in a node under the pointer, selected, so the menu offers
        // Copy and a search for it.
        if (!h.pick) {
            h.pick = document.createElement('div');
            h.pick.setAttribute('data-rune-selection', '');
            const style = document.createElement('style');
            style.textContent = '[data-rune-selection]::selection{background:transparent;color:transparent}';
            document.head.append(style);
            h.pickStyle = style;
            document.body.append(h.pick);
        }
        h.pick.textContent = h.copyText;
        h.pick.style.cssText = `position:fixed;left:${x - 4}px;top:${y - 4}px;width:8px;height:8px;overflow:hidden;white-space:pre;color:transparent;forced-color-adjust:none;z-index:2;user-select:text;-webkit-user-select:text;`;
        const range = document.createRange();
        range.selectNodeContents(h.pick);
        const selection = getSelection();
        selection.removeAllRanges();
        selection.addRange(range);
        flushLayout(h.pick);
        return true;
    }
    // Flush any deferred mirror update synchronously before hit-testing links/text for the menu.
    if (!h.page) h.send({ kind: 'a11y_flush' });
    // A link, the text under the pointer, or the page itself (Back, Reload, Print, Inspect).
    const el = linkAt(h, x, y) ?? textAt(h, x, y) ?? h.a11y;
    h.armed = [el, el.style.pointerEvents];
    el.style.pointerEvents = 'auto';
    flushLayout(el);
    return true;
}

function textAt(h, x, y) {
    let hit = null;
    for (const el of h.a11y.querySelectorAll('p, li, h1, h2, h3, h4, h5, h6')) {
        const r = el.getBoundingClientRect();
        if (x >= r.left && x < r.right && y >= r.top && y < r.bottom) hit = el;
    }
    return hit;
}

export function disarmMenu(h) {
    if (h.armed) {
        const [el, before] = h.armed;
        el.style.pointerEvents = before;
        h.armed = null;
    }
    if (h.pick?.textContent) {
        const selection = getSelection();
        if (selection.anchorNode && h.pick.contains(selection.anchorNode)) selection.removeAllRanges();
        h.pick.textContent = '';
        h.pick.style.left = '-10000px';
    }
    if (h.fieldArmed) {
        h.fieldArmed = false;
        if (h.caret) placeCaretFields(h);
        else Object.assign(h.field.style, { left: '0px', top: '0px', width: '1px', height: '1px', pointerEvents: 'none' });
    }
    if (h.menu === 'browser') h.menu = '';
}

export function webLink(url) {
    return url.startsWith('https://') || url.startsWith('http://') || url.startsWith('mailto:');
}

// Matches Rust's `open_url::check_href`: allows http:, https:, mailto:, or a relative
// path/query/fragment that isn't scheme-relative (`//`).
export function safeHref(url) {
    if (typeof url !== 'string') return null;
    const s = url.trim();
    if (!s || s.length > 8192 || /[\s\u0000-\u001f\u007f-\u009f\\"<>^`{|}]/.test(s)) return null;
    if (/%(?![0-9a-fA-F]{2})|%00/.test(s)) return null;
    const delim = s.search(/[:/?#]/);
    if (!s.startsWith('//') && (delim === -1 || s[delim] !== ':')) return s;
    const colon = s.indexOf(':');
    if (colon <= 0) return null;
    const scheme = s.slice(0, colon).toLowerCase();
    const rest = s.slice(colon + 1);
    if (scheme === 'http' || scheme === 'https') {
        if (!rest.startsWith('//')) return null;
        const after = rest.slice(2);
        const end = after.search(/[/?#]/);
        const auth = end === -1 ? after : after.slice(0, end);
        const tail = end === -1 ? '' : after.slice(end);
        if (!auth || /[\[\]]/.test(tail)) return null;
        const at = auth.lastIndexOf('@');
        const hp = at === -1 ? auth : auth.slice(at + 1);
        if (at !== -1 && (!auth.slice(0, at) || /[\[\]@]/.test(auth.slice(0, at)))) return null;
        if (!hp || hp.startsWith('.') || hp.includes('..')) return null;
        return `${scheme}:${rest}`;
    }
    if (scheme === 'mailto') {
        if (!rest || rest.startsWith('//') || /[\[\]]/.test(rest)) return null;
        return `${scheme}:${rest}`;
    }
    return null;
}
