import { activeAutoTextbox } from './editing.js';
import { RANGE_ROLES } from './mirror.js';

// An app's focus (`Runtime::web_a11y_focus`), for a reader: the browser's own focus stays on the
// canvas (where keys go) or its text field, so the canvas is an `application` whose active
// descendant is a proxy in its fallback content saying the focused element's role, name and
// states. Two proxies, taking turns, so every move is a change of active descendant a reader
// follows, even between two elements alike. A text field's name goes on the field the browser
// edits.
function textPointAt(root, offset) {
    let rem = Math.max(0, offset | 0);
    let last = null;
    const walk = node => {
        if (node.nodeType === 3) {
            const len = (node.nodeValue ?? '').length;
            last = { node, offset: len };
            if (rem <= len) return { node, offset: rem };
            rem -= len;
            return null;
        }
        const kids = node.childNodes;
        if (kids) {
            for (let i = 0; i < kids.length; i++) {
                const hit = walk(kids[i]);
                if (hit) return hit;
            }
        }
        return null;
    };
    return walk(root) ?? last ?? { node: root, offset: 0 };
}

function syncMirrorSelection(h, sel) {
    if (h.key || typeof getSelection !== 'function') return;
    const anchorEl = h.a11yByPath.get(sel.ap);
    const focusEl = h.a11yByPath.get(sel.fp);
    if (!anchorEl || !focusEl) return;
    const selection = getSelection();
    if (!selection) return;
    const a = textPointAt(anchorEl, sel.a);
    const f = textPointAt(focusEl, sel.f);
    if (typeof selection.setBaseAndExtent === 'function') {
        selection.setBaseAndExtent(a.node, a.offset, f.node, f.offset);
        h.mirrorSel = true;
    } else if (typeof document.createRange === 'function') {
        const range = document.createRange();
        range.setStart(a.node, a.offset);
        range.setEnd(f.node, f.offset);
        selection.removeAllRanges();
        selection.addRange(range);
        h.mirrorSel = true;
    }
}

function clearMirrorSelection(h) {
    if (!h.mirrorSel || h.key || typeof getSelection !== 'function') {
        h.mirrorSel = false;
        return;
    }
    const selection = getSelection();
    if (selection?.anchorNode && h.a11y.contains(selection.anchorNode)) {
        selection.removeAllRanges();
    }
    h.mirrorSel = false;
}

function clearFocusProxy(el) {
    for (const a of [...el.attributes]) {
        if (a.name === 'role' || a.name.startsWith('aria-') || a.name === 'data-rune-selection') {
            el.removeAttribute(a.name);
        }
    }
    el.textContent = '';
}

function syncFieldA11y(field, f, defaultLabel, testIdAttr) {
    field.setAttribute('aria-label', (f && f.t) || defaultLabel);
    const attrs = [
        ['aria-description', f?.d || undefined],
        ['aria-roledescription', f?.rd || undefined],
        ['aria-disabled', f?.dis ? 'true' : undefined],
        ['aria-readonly', f?.ro ? 'true' : undefined],
        ['aria-invalid', f?.inv ? 'true' : undefined],
        ['aria-required', f?.rq ? 'true' : undefined],
        ['aria-placeholder', f?.ph || undefined],
        ['aria-autocomplete', f?.ac || undefined],
        ['aria-current', f?.cu || undefined],
        ['aria-multiline', field.tagName === 'TEXTAREA' && f ? (f.ml ? 'true' : 'false') : undefined],
        [testIdAttr, f?.ti || undefined],
    ];
    for (const [name, value] of attrs) {
        if (value === undefined) field.removeAttribute(name);
        else field.setAttribute(name, value);
    }
}

export function focusA11y(h, json) {
    if (h.disposed || h.page) return;
    const f = json ? JSON.parse(json) : null;
    if (!h.focusProxies) {
        h.focusProxies = [0, 1].map(n => {
            const el = document.createElement('div');
            el.id = `rune-focus-${h.instanceId}-${n}`;
            el.tabIndex = -1;
            h.canvas.append(el);
            return el;
        });
        h.focusTurn = 0;
        if (!h.canvas.hasAttribute('role')) {
            h.canvas.setAttribute('role', 'application');
            h.addedRole = true;
        }
        if (document.title && !h.canvas.hasAttribute('aria-label')) {
            h.canvas.setAttribute('aria-label', document.title);
            h.addedAriaLabel = true;
        }
    }
    const activeText = h.field === h.input ? h.input : h.textarea;
    if (!f) {
        h.canvas.removeAttribute('aria-activedescendant');
        h.textarea.removeAttribute('aria-activedescendant');
        h.input.removeAttribute('aria-activedescendant');
        for (const p of h.focusProxies) clearFocusProxy(p);
        syncFieldA11y(h.textarea, null, 'Text input', h.testIdAttr);
        syncFieldA11y(h.input, null, 'Text input', h.testIdAttr);
        syncFieldA11y(h.password, null, 'Password input', h.testIdAttr);
        clearMirrorSelection(h);
        return;
    }
    if (f.o === 'textbox' && !f.f) {
        // The bridge's real <textarea>, <input>, or <input type="password"> is the sole active control
        // (or the mirror <input>/<textarea> itself in automation mode): clear the canvas focus proxies
        // so no duplicate textbox node appears in the tree.
        h.canvas.removeAttribute('aria-activedescendant');
        h.textarea.removeAttribute('aria-activedescendant');
        h.input.removeAttribute('aria-activedescendant');
        for (const p of h.focusProxies) clearFocusProxy(p);
        if (h.automation && activeAutoTextbox(h)) {
            syncFieldA11y(h.textarea, null, 'Text input', h.testIdAttr);
            syncFieldA11y(h.input, null, 'Text input', h.testIdAttr);
            syncFieldA11y(h.password, null, 'Password input', h.testIdAttr);
        } else if (f.sec) {
            syncFieldA11y(h.password, f, 'Password input', h.testIdAttr);
            syncFieldA11y(h.textarea, null, 'Text input', h.testIdAttr);
            syncFieldA11y(h.input, null, 'Text input', h.testIdAttr);
        } else {
            syncFieldA11y(activeText, f, 'Text input', h.testIdAttr);
            syncFieldA11y(activeText === h.input ? h.textarea : h.input, null, 'Text input', h.testIdAttr);
            syncFieldA11y(h.password, null, 'Password input', h.testIdAttr);
        }
        clearMirrorSelection(h);
        return;
    }
    syncFieldA11y(h.password, null, 'Password input', h.testIdAttr);
    syncFieldA11y(activeText === h.input ? h.textarea : h.input, null, 'Text input', h.testIdAttr);
    if (f.f) activeText.setAttribute('aria-label', f.f);
    if (f.fti) {
        if (activeText.getAttribute(h.testIdAttr) !== f.fti) activeText.setAttribute(h.testIdAttr, f.fti);
    } else if (activeText.getAttribute(h.testIdAttr) !== null) {
        activeText.removeAttribute(h.testIdAttr);
    }
    clearFocusProxy(h.focusProxies[h.focusTurn]);
    h.focusTurn ^= 1;
    const el = h.focusProxies[h.focusTurn];
    clearFocusProxy(el);
    el.setAttribute('role', f.o);
    el.setAttribute('aria-label', f.t ?? '');
    if (f.d) el.setAttribute('aria-description', f.d);
    if (f.rd) el.setAttribute('aria-roledescription', f.rd);
    if (f.c) el.setAttribute('aria-checked', f.c);
    if (f.pr) el.setAttribute('aria-pressed', f.pr);
    if (f.s !== undefined) el.setAttribute('aria-selected', String(f.s));
    if (f.x !== undefined) el.setAttribute('aria-expanded', String(f.x));
    if (f.n) { el.setAttribute('aria-posinset', String(f.n[0])); el.setAttribute('aria-setsize', String(f.n[1] ?? -1)); }
    if (f.l) el.setAttribute('aria-level', String(f.l));
    if (f.dis) el.setAttribute('aria-disabled', 'true');
    if (f.b) el.setAttribute('aria-busy', 'true');
    if (f.ms) el.setAttribute('aria-multiselectable', 'true');
    if (f.rq) el.setAttribute('aria-required', 'true');
    if (f.ml) el.setAttribute('aria-multiline', 'true');
    if (f.inv) el.setAttribute('aria-invalid', 'true');
    if (f.ph) el.setAttribute('aria-placeholder', f.ph);
    if (f.hp) el.setAttribute('aria-haspopup', f.hp);
    if (f.or) el.setAttribute('aria-orientation', f.or);
    if (f.ac) el.setAttribute('aria-autocomplete', f.ac);
    if (f.cu) el.setAttribute('aria-current', f.cu);
    if (f.ct) el.setAttribute('aria-controls', f.ct);
    if (f.ow) el.setAttribute('aria-owns', f.ow);
    if (f.rc !== undefined) el.setAttribute('aria-rowcount', String(f.rc));
    if (f.cc !== undefined) el.setAttribute('aria-colcount', String(f.cc));
    if (f.ri !== undefined) el.setAttribute('aria-rowindex', String(f.ri));
    if (f.ci !== undefined) el.setAttribute('aria-colindex', String(f.ci));
    if (f.ro) el.setAttribute('aria-readonly', 'true');
    if (f.sel) {
        el.setAttribute('data-rune-selection', JSON.stringify(f.sel));
        syncMirrorSelection(h, f.sel);
    } else {
        clearMirrorSelection(h);
    }
    if (f.rg) {
        el.setAttribute('aria-valuemin', String(f.rg[0]));
        el.setAttribute('aria-valuemax', String(f.rg[1]));
        el.setAttribute('aria-valuenow', String(f.rg[2]));
    }
    if (f.vt) {
        el.setAttribute('aria-valuetext', f.vt);
    } else if (f.v) {
        if (RANGE_ROLES.has(f.o)) el.setAttribute('aria-valuetext', f.v);
        else el.textContent = f.v;
    }
    h.canvas.setAttribute('aria-activedescendant', el.id);
    // Typing in a field whose highlighted row this is (the palette): the field says it too.
    const inactiveText = activeText === h.input ? h.textarea : h.input;
    inactiveText.removeAttribute('aria-activedescendant');
    inactiveText.removeAttribute('aria-autocomplete');
    activeText.setAttribute('aria-activedescendant', el.id);
    const taAc = f.fac ?? (f.o === 'combobox' ? f.ac : undefined);
    if (taAc) activeText.setAttribute('aria-autocomplete', taAc);
    else activeText.removeAttribute('aria-autocomplete');
}

// `Tx::announce`: two live regions in the mirror, polite and assertive, made the first time
// something is said (a region must be in the page before its text changes for a reader to say
// it). The words go in on the next frame, after the region is emptied, so the same words said
// twice are said twice.
export function announceA11y(h, text, assertive) {
    if (h.disposed) return;
    h.live ??= {};
    const kind = assertive ? 'assertive' : 'polite';
    let el = h.live[kind];
    if (!el) {
        el = document.createElement('div');
        el.setAttribute('aria-live', kind);
        el.setAttribute('aria-atomic', 'true');
        if (!assertive) el.setAttribute('role', 'status');
        el.style.cssText = 'position:absolute;width:1px;height:1px;margin:-1px;overflow:hidden;clip-path:inset(50%);white-space:nowrap;';
        (h.a11y.parentNode ?? h.a11y.parentElement)?.insertBefore(el, h.a11y);
        h.live[kind] = el;
    }
    el.textContent = '';
    requestAnimationFrame(() => { if (!h.disposed) el.textContent = text; });
}

// Cancels any pending post-scroll settle timer or post-frame idle mirror flush.
export function cancelA11y(h) {
    if (h.a11yTimer) {
        clearTimeout(h.a11yTimer);
        h.a11yTimer = 0;
    }
    if (h.a11yIdle) {
        if (h.a11yIdle.idleId && globalThis.cancelIdleCallback) cancelIdleCallback(h.a11yIdle.idleId);
        if (h.a11yIdle.timerId) clearTimeout(h.a11yIdle.timerId);
        h.a11yIdle = null;
    }
}

// Schedules a post-frame idle mirror flush off `rAF` (`requestIdleCallback` with bounded timeout,
// paired with a one-frame `setTimeout` backstop because Blink can stall `requestIdleCallback`
// past `{ timeout }` after an idle WebGL2 frame with no next `rAF`; falls back to
// `setTimeout(..., 0)` where `requestIdleCallback` is absent).
export function scheduleA11yIdle(h, attempt = 0, timeoutMs = 100) {
    cancelA11y(h);
    const due = () => {
        const cur = h.a11yIdle;
        if (!cur) return;
        h.a11yIdle = null;
        if (cur.idleId && globalThis.cancelIdleCallback) cancelIdleCallback(cur.idleId);
        if (cur.timerId) clearTimeout(cur.timerId);
        if (!h.disposed) h.send({ kind: 'a11y_idle', attempt });
    };
    if (globalThis.requestIdleCallback) {
        const timerId = setTimeout(due, Math.max(0, Math.min(timeoutMs, 16)));
        const idleId = requestIdleCallback(due, { timeout: timeoutMs });
        h.a11yIdle = { idleId, timerId };
    } else {
        h.a11yIdle = { idleId: 0, timerId: setTimeout(due, 0) };
    }
}

// Arms or resets the post-scroll settle timer so mirror updates wait until scrolling rests.
export function scheduleA11y(h, attempt = 0, delayMs = 150) {
    cancelA11y(h);
    h.a11yTimer = setTimeout(() => {
        h.a11yTimer = 0;
        if (!h.disposed) h.send({ kind: 'a11y_settle', attempt });
    }, delayMs);
}
