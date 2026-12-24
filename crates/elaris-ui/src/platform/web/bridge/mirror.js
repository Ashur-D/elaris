import { secureKind, activeAutoTextbox, parkHiddenFields } from './editing.js';
import { browserShortcut, shouldPreventKeydown } from './keyboard.js';
import { consumeForwardedClick, consumeSuppressedClick, syncHoverLink, webLink, safeHref } from './links.js';
import { readScrollX } from './page.js';

// The sans and mono slots' families (CSS lists): the mirror's text sets in them (`family`).
export function syncFamilies(h, sans, mono) {
    const css = (list, generic) => list.split(',').map(n => n.trim()).filter(Boolean).map(n => `"${n.replace(/["\\]/g, '')}"`).concat(generic).join(',');
    h.a11y.style.setProperty('--rune-sans', css(sans, 'sans-serif'));
    h.a11y.style.setProperty('--rune-mono', css(mono, 'monospace'));
}

const TAGS = { heading: null, button: 'button', link: 'a', image: 'div', progressbar: 'div', text: 'p', scroll_x: 'div', textbox: 'div' };
export const RANGE_ROLES = new Set(['slider', 'spinbutton', 'progressbar', 'meter', 'scrollbar']);

function family(name) {
    if (name === 'sans') return 'var(--rune-sans,sans-serif)';
    if (name === 'mono') return 'var(--rune-mono,monospace)';
    const clean = String(name).replace(/[\u0000-\u001f\u007f-\u009f"'\\;{}<>]/g, '').trim();
    return clean ? `"${clean}",var(--rune-sans,sans-serif)` : 'var(--rune-sans,sans-serif)';
}

// The mirror's first item element, after its stylesheet.
function firstItem(el) {
    let c = el.firstElementChild;
    while (c && c.tagName === 'STYLE') c = c.nextElementSibling;
    return c;
}

function runs(h, el, item) {
    for (const run of item.u) {
        const href = run.h ? safeHref(run.h) : null;
        const pos = Array.isArray(run.r) && run.r.length === 4 ? run.r : null;
        const posCss = pos
            ? `position:absolute;left:${round1(pos[0])}px;top:${round1(pos[1])}px;width:${round1(pos[2])}px;height:${round1(pos[3])}px;font-size:${Math.max(1, round1(pos[3] * 0.85))}px;line-height:${round1(pos[3])}px;white-space:pre;overflow:visible;`
            : '';
        const appendPlain = () => {
            if (pos) {
                const span = document.createElement('span');
                span.textContent = run.t;
                span.style.cssText = `${posCss}color:transparent;`;
                el.append(span);
            } else {
                el.append(document.createTextNode(run.t));
            }
        };
        if (run.h && !href) { appendPlain(); continue; }
        const hasAction = run.p !== undefined && run.i !== undefined;
        if (!href && !hasAction) { appendPlain(); continue; }
        const a = document.createElement('a');
        a.textContent = run.t;
        if (run.d) a.setAttribute('aria-description', run.d);
        a.style.cssText = `${posCss}color:transparent;text-decoration:none;pointer-events:${(h.page || h.automation) && !item.dis ? 'auto' : 'none'};`;
        if (item.dis) {
            a.setAttribute('role', 'link');
            a.setAttribute('aria-disabled', 'true');
        } else if (href && webLink(href)) {
            a.href = href;
            a.target = '_blank';
            a.rel = 'noopener noreferrer';
        } else if (href && href !== '#') {
            a.href = href;
            a.addEventListener('click', ev => {
                if (consumeSuppressedClick(h, ev)) return;
                if (ev.defaultPrevented || (ev.button ?? 0) !== 0 || ev.metaKey || ev.ctrlKey || ev.shiftKey || ev.altKey) return;
                ev.preventDefault();
                h.send({ kind: 'a11y_link', path: run.p, link: run.i });
            });
        } else {
            a.href = '#';
            a._opaqueLink = true;
            a.addEventListener('click', ev => {
                if (consumeSuppressedClick(h, ev)) return;
                ev.preventDefault();
                h.send({ kind: 'a11y_link', path: run.p, link: run.i });
            });
        }
        el.append(a);
    }
}

function round1(v) {
    const r = Math.round(v * 10) / 10;
    return r === 0 ? 0 : r;
}

function itemTag(item) {
    return (item.k === 'group' || item.k === 'textbox') ? (item.g || 'div') : item.k === 'heading' ? `h${item.l || 2}` : TAGS[item.k] ?? 'p';
}

function itemDomTag(h, item) {
    if (item.k === 'textbox' && h.automation) return item.g || (item.ml ? 'textarea' : 'input');
    return itemTag(item);
}

function itemStyle(h, item, origin) {
    const [x, y, w, bh] = item.r;
    const left = round1(x - origin[0]);
    const top = round1(y - origin[1]);
    const auto = h.automation;
    let css = `position:absolute;left:${left}px;top:${top}px;width:${w}px;height:${bh}px;margin:0;padding:0;border:0;background:transparent;color:transparent;`;
    if (item.k === 'group') {
        const overflow = item.sc ? 'overflow:hidden;' : 'overflow:visible;';
        const list = item.g === 'ol' || item.g === 'li' ? '' : 'list-style:none;';
        const pe = auto && (item.ti || item.o || item.g === 'li') ? 'pointer-events:auto;' : 'pointer-events:none;';
        return css + overflow + list + pe;
    }
    // A page's horizontal scroller: the browser scrolls it natively, so a flick inside a code
    // block scrolls the block at the compositor's rate while a vertical drag still scrolls the
    // page.
    if (item.k === 'scroll_x') return css + 'overflow-x:auto;overflow-y:hidden;pointer-events:auto;touch-action:pan-x pan-y pinch-zoom;scrollbar-width:none;';
    if (item.k === 'link') return css + (item.dis
        ? `display:block;overflow:hidden;text-decoration:none;pointer-events:${auto ? 'auto' : 'none'};font:14px/1.25 sans-serif;`
        : 'display:block;overflow:hidden;text-decoration:none;cursor:pointer;pointer-events:auto;font:14px/1.25 sans-serif;');
    if (item.k === 'textbox') {
        return css + (auto
            ? 'overflow:hidden;pointer-events:auto;box-sizing:border-box;outline:none;caret-color:transparent;resize:none;appearance:none;-webkit-appearance:none;font:14px/1.25 sans-serif;'
            : 'overflow:hidden;pointer-events:none;font:14px/1.25 sans-serif;');
    }
    if (item.k === 'button') {
        const pe = auto && !item.ca ? 'pointer-events:auto;' : 'pointer-events:none;';
        return css + `overflow:hidden;${pe}font:14px/1.25 sans-serif;`;
    }
    if (item.k === 'image' || item.k === 'progressbar') {
        const pe = auto ? 'pointer-events:auto;' : 'pointer-events:none;';
        return css + `overflow:hidden;${pe}font:14px/1.25 sans-serif;`;
    }
    const fs = item.s || 14;
    if (!item.f) return css + `font:${fs}px/1.25 sans-serif;overflow:hidden;white-space:pre-wrap;pointer-events:${auto ? 'auto' : 'none'};`;
    const [fam, weight, lh, tracking, italic, align, textTransform] = item.f;
    const tt = (textTransform === 'uppercase' || textTransform === 'lowercase') ? `text-transform:${textTransform};` : '';
    css += `font:${italic ? 'italic ' : ''}${weight} ${fs}px/${lh}px ${family(fam)};letter-spacing:${tracking}px;text-align:${align};${tt}white-space:pre-wrap;overflow-wrap:break-word;overflow:visible;`;
    if (item.e) return css + 'pointer-events:auto;user-select:text;-webkit-user-select:text;cursor:text;';
    return css + (auto ? 'pointer-events:auto;user-select:none;-webkit-user-select:none;' : 'pointer-events:none;user-select:none;-webkit-user-select:none;');
}

// Wraps an app-mode scroll container's children in a translated content layer so scroll settle
// updates one transform instead of rewriting `style.cssText` on every staying child.
function syncScrollContent(el, sc) {
    if (sc) {
        let wrap = el._scrollContent;
        if (!wrap) {
            wrap = document.createElement('div');
            wrap.setAttribute('role', 'none');
            wrap.setAttribute('data-rune-scroll-content', '');
            wrap.style.cssText = 'position:absolute;left:0;top:0;width:0;height:0;overflow:visible;pointer-events:none;';
            while (el.firstElementChild) wrap.insertBefore(el.firstElementChild, null);
            el.insertBefore(wrap, null);
            el._scrollContent = wrap;
        }
        const sx = sc[0] ? -sc[0] : 0;
        const sy = sc[1] ? -sc[1] : 0;
        const tr = `translate3d(${sx}px,${sy}px,0)`;
        if (wrap._tr !== tr) {
            wrap._tr = tr;
            wrap.style.transform = tr;
        }
    } else if (el._scrollContent) {
        const wrap = el._scrollContent;
        el._scrollContent = null;
        while (wrap.firstElementChild) el.insertBefore(wrap.firstElementChild, wrap);
        wrap.remove();
    }
}

function contentParent(el) {
    return el._scrollContent ?? el;
}

function a11yItemKey(tag, item) {
    return item.ca ? `${tag}:${item.p}\x1f${item.ca}` : `${tag}:${item.p}`;
}

function ensureA11yNode(h, item, tag, key) {
    let el = h.a11yNodes.get(key);
    if (el && el.tagName !== tag.toUpperCase()) {
        el.remove();
        h.a11yNodes.delete(key);
        el = null;
    }
    if (!el) {
        el = document.createElement(tag);
        if (tag === 'button') {
            el.type = 'button';
            el.tabIndex = (h.page && !item.ca) ? 0 : -1;
            el.addEventListener('click', ev => {
                ev.preventDefault();
                if (consumeForwardedClick(h, el)) return;
                if (el.getAttribute('aria-disabled') === 'true') return;
                if (el._a11yAction) h.send({ kind: 'a11y_custom', path: el._a11yPath, id: el._a11yAction });
                else h.send({ kind: 'a11y_press', path: el._a11yPath });
            });
        } else if (tag === 'a') {
            el._blockLink = true;
            el.addEventListener('click', ev => {
                if (consumeSuppressedClick(h, ev)) return;
                if (el.getAttribute('aria-disabled') === 'true') { ev.preventDefault(); return; }
                if (ev.defaultPrevented || (ev.button ?? 0) !== 0 || ev.metaKey || ev.ctrlKey || ev.shiftKey || ev.altKey) return;
                if (el.target === '_blank' || !el._sameTabLink) return;
                ev.preventDefault();
                h.send({ kind: 'a11y_press', path: el._a11yPath });
            });
        }
        h.a11yNodes.set(key, el);
    }
    if (item.k === 'textbox' && !el._textboxBound) {
        el._textboxBound = true;
        if (h.automation && (tag === 'input' || tag === 'textarea')) {
            el._autoTextbox = true;
            el._secure = false;
            el._mirrorValue = '';
            el.tabIndex = 0;
            if (tag === 'textarea') el.wrap = 'off';
            el.addEventListener('focus', () => {
                if (el.getAttribute('aria-disabled') === 'true' || h.disposed || h.syncing) return;
                if (h.key === el._a11yPath) return;
                if (h.forwardedClick && h.forwardedClick.active && h.forwardedClick.target === el) return;
                h.send({ kind: 'a11y_press', path: el._a11yPath });
            });
            el.addEventListener('blur', ev => {
                if (h.disposed || h.syncing || h.key !== el._a11yPath) return;
                if (ev?.relatedTarget?.hasAttribute?.('data-rune-clipboard')) return;
                if (ev?.relatedTarget?._autoTextbox || ev?.relatedTarget === h.canvas) return;
                h.send({ kind: 'field_blur', key: el._a11yPath });
            });
            el.addEventListener('click', ev => {
                if (consumeForwardedClick(h, el)) return;
                if (el.getAttribute('aria-disabled') === 'true' || h.disposed || h.syncing) { ev.preventDefault(); return; }
                if (h.key !== el._a11yPath) h.send({ kind: 'a11y_press', path: el._a11yPath });
            });
            el.addEventListener('input', ev => {
                if (h.disposed || h.syncing) return;
                if (el.getAttribute('aria-disabled') === 'true' || el.readOnly) {
                    const prev = h.syncing;
                    h.syncing = true;
                    try { el.value = el._secure ? '' : (el._mirrorValue ?? ''); }
                    finally { h.syncing = prev; }
                    return;
                }
                if (el._secure) {
                    const kind = secureKind(ev, el);
                    const text = el.value;
                    el.value = '';
                    if (kind === 'secure_replace') {
                        h.send({ kind: 'a11y_value', path: el._a11yPath, text });
                    } else if (text) {
                        if (h.key !== el._a11yPath) h.send({ kind: 'a11y_press', path: el._a11yPath });
                        h.send({ kind: 'secure', key: el._a11yPath, text });
                    }
                    return;
                }
                const text = el.value;
                el._mirrorValue = text;
                h.send({ kind: 'a11y_value', path: el._a11yPath, text });
            });
            el.addEventListener('keydown', ev => {
                if (h.disposed || h.syncing || ev.isComposing || ev.keyCode === 229) return;
                if (el.getAttribute('aria-disabled') === 'true') return;
                h.shift = ev.shiftKey;
                const chord = (ev.metaKey || ev.ctrlKey) && !ev.getModifierState?.('AltGraph');
                const nav = ['Enter', 'Tab', 'Escape', 'ArrowLeft', 'ArrowRight', 'ArrowUp', 'ArrowDown', 'Home', 'End', 'PageUp', 'PageDown'];
                const sendBackDel = el._secure && (ev.key === 'Backspace' || ev.key === 'Delete');
                const atBoundaryDel = !el._secure && (
                    (ev.key === 'Backspace' && el.selectionStart === 0 && el.selectionEnd === 0) ||
                    (ev.key === 'Delete' && el.selectionStart === el.value.length && el.selectionEnd === el.value.length)
                );
                if (!chord && !sendBackDel && !atBoundaryDel && !nav.includes(ev.key)) return;
                if (chord && ['a', 'c', 'x', 'v', 'z', 'y'].includes(ev.key.toLowerCase()) && !el._secure) return;
                if (h.key !== el._a11yPath) h.send({ kind: 'a11y_press', path: el._a11yPath });
                const browser = browserShortcut(ev, true);
                if (!browser) ev.preventDefault();
                h.keyUsed = false;
                h.send({ kind: 'key', key: ev.key, code: ev.code ?? '', shift: !!ev.shiftKey,
                    ctrl: !!ev.ctrlKey, alt: !!ev.altKey, meta: !!ev.metaKey, repeat: !!ev.repeat });
                const used = h.keyUsed;
                h.keyUsed = false;
                if (browser && shouldPreventKeydown(ev, true, used, h.copyText)) ev.preventDefault();
            });
        } else {
            el.tabIndex = h.page ? 0 : -1;
            const focusField = () => {
                if (el.getAttribute('aria-disabled') === 'true' || h.disposed || h.syncing) return;
                h.send({ kind: 'a11y_press', path: el._a11yPath });
            };
            el.addEventListener('click', ev => {
                ev.preventDefault();
                focusField();
            });
            el.addEventListener('focus', () => {
                focusField();
            });
        }
    }
    el._a11yPath = item.p;
    el._a11yAction = item.ca || '';
    if (!item.ca) h.a11yByPath.set(item.p, el);
    return el;
}

function applyA11yItem(h, el, item, tag, origin) {
    // Writing `cssText` invalidates the node's style and its layout: only do it when the
    // mirror's item actually moved or changed.
    const css = itemStyle(h, item, origin);
    if (el._css !== css) { el._css = css; el.style.cssText = css; }
    if (item.i) el.id = item.i; else el.removeAttribute('id');
    if (item.ti) {
        if (el.getAttribute(h.testIdAttr) !== item.ti) el.setAttribute(h.testIdAttr, item.ti);
    } else if (el.getAttribute(h.testIdAttr) !== null) {
        el.removeAttribute(h.testIdAttr);
    }
    if (tag === 'ol' && item.st !== undefined) {
        const v = String(item.st);
        if (el.getAttribute('start') !== v) el.setAttribute('start', v);
    } else if (el.getAttribute('start') !== null) {
        el.removeAttribute('start');
    }
    // `El::description` and `El::described_by`'s words: what a reader says after the name.
    if (item.d) el.setAttribute('aria-description', item.d); else el.removeAttribute('aria-description');
    // Role-carrying containers, live text (`status`, `alert`, `log`), images and progressbars.
    if (item.k === 'image') {
        if (el.getAttribute('role') !== 'img') el.setAttribute('role', 'img');
    } else if (tag !== 'button') {
        const role = item.o ?? (item.k === 'progressbar' ? 'progressbar' : null);
        if (role === null) {
            if (el.getAttribute('role') !== null) el.removeAttribute('role');
        } else if (el.getAttribute('role') !== role) {
            el.setAttribute('role', role);
        }
    }
    if (item.lv === undefined) {
        if (el.getAttribute('aria-live') !== null) el.removeAttribute('aria-live');
    } else if (el.getAttribute('aria-live') !== item.lv) {
        el.setAttribute('aria-live', item.lv);
    }
    const rangeAttrs = [
        ['aria-valuemin', item.rg ? String(item.rg[0]) : undefined],
        ['aria-valuemax', item.rg ? String(item.rg[1]) : undefined],
        ['aria-valuenow', item.rg ? String(item.rg[2]) : undefined],
        ['aria-valuetext', item.vt],
        ['aria-multiselectable', item.ms ? 'true' : undefined],
        ['aria-required', item.rq ? 'true' : undefined],
        ['aria-multiline', item.ml ? 'true' : undefined],
        ['aria-readonly', item.ro ? 'true' : undefined],
        ['aria-invalid', item.inv ? 'true' : undefined],
        ['aria-roledescription', item.rd],
        ['aria-placeholder', item.ph],
        ['aria-haspopup', item.hp],
        ['aria-orientation', item.or],
        ['aria-autocomplete', item.ac],
        ['aria-current', item.cu],
        ['aria-controls', item.ct],
        ['aria-owns', item.ow],
        ['aria-rowcount', item.rc !== undefined ? String(item.rc) : undefined],
        ['aria-colcount', item.cc !== undefined ? String(item.cc) : undefined],
        ['aria-rowindex', item.ri !== undefined ? String(item.ri) : undefined],
        ['aria-colindex', item.ci !== undefined ? String(item.ci) : undefined],
        ['aria-posinset', item.n ? String(item.n[0]) : undefined],
        ['aria-setsize', item.n ? String(item.n[1] ?? -1) : undefined],
    ];
    for (const [name, value] of rangeAttrs) {
        if (value === undefined) {
            if (el.getAttribute(name) !== null) el.removeAttribute(name);
        } else if (el.getAttribute(name) !== value) {
            el.setAttribute(name, value);
        }
    }
    if (item.dis) {
        if (el.getAttribute('aria-disabled') !== 'true') el.setAttribute('aria-disabled', 'true');
    } else if (el.getAttribute('aria-disabled') !== null) {
        el.removeAttribute('aria-disabled');
    }
    if (item.b) {
        if (el.getAttribute('aria-busy') !== 'true') el.setAttribute('aria-busy', 'true');
    } else if (el.getAttribute('aria-busy') !== null) {
        el.removeAttribute('aria-busy');
    }
    if (item.dir) {
        if (el.getAttribute('dir') !== item.dir) el.setAttribute('dir', item.dir);
    } else if (item.k !== 'scroll_x' && el.getAttribute('dir') !== null) {
        el.removeAttribute('dir');
    }
    if (item.x === true || item.x === false) {
        const v = String(item.x);
        if (el.getAttribute('aria-expanded') !== v) el.setAttribute('aria-expanded', v);
    } else if (el.getAttribute('aria-expanded') !== null) {
        el.removeAttribute('aria-expanded');
    }
    if (item.k !== 'heading') {
        if (item.l) {
            const v = String(item.l);
            if (el.getAttribute('aria-level') !== v) el.setAttribute('aria-level', v);
        } else if (el.getAttribute('aria-level') !== null) {
            el.removeAttribute('aria-level');
        }
    }
    if (tag === 'button') {
        if (item.ca) {
            el.tabIndex = -1;
            if (el.getAttribute('data-rune-a11y-action') !== item.ca) el.setAttribute('data-rune-a11y-action', item.ca);
        } else if (el.getAttribute('data-rune-a11y-action') !== null) {
            el.removeAttribute('data-rune-a11y-action');
        }
        // A control's role and states (a palette's option, a tab, a switch, a toggle button, a range control).
        const states = [['role', item.o], ['aria-selected', item.se === undefined ? undefined : String(item.se)],
            ['aria-checked', item.c], ['aria-pressed', item.pr]];
        for (const [name, value] of states) {
            if (value === undefined) el.removeAttribute(name);
            else if (el.getAttribute(name) !== value) el.setAttribute(name, value);
        }
    }
    const combobox = item.k === 'button' && item.o === 'combobox';
    const textbox = item.k === 'textbox';
    const rangeControl = item.k === 'button' && (item.o === 'slider' || item.o === 'spinbutton' || item.o === 'scrollbar');
    if (item.k === 'group' || item.k === 'image' || item.k === 'progressbar' || combobox || textbox || rangeControl) {
        if (item.t) {
            if (el.getAttribute('aria-label') !== item.t) el.setAttribute('aria-label', item.t);
        } else if (el.getAttribute('aria-label') !== null) {
            el.removeAttribute('aria-label');
        }
    } else if (item.k === 'button') {
        if (el.getAttribute('aria-label') !== null) el.removeAttribute('aria-label');
    } else if (item.k === 'link') {
        const href = item.dis ? null : safeHref(item.h);
        if (href) {
            el.href = href;
            el._sameTabLink = !webLink(href) && (!h.page || !href.startsWith('#'));
            if (el.getAttribute('role') === 'link') el.removeAttribute('role');
            if (!h.page && webLink(href)) { el.target = '_blank'; el.rel = 'noopener noreferrer'; }
            else { el.removeAttribute('target'); el.removeAttribute('rel'); }
        } else {
            el._sameTabLink = false;
            el.removeAttribute('href');
            el.removeAttribute('target');
            el.removeAttribute('rel');
            if (item.dis && el.getAttribute('role') !== 'link') el.setAttribute('role', 'link');
        }
    }
    if (item.k === 'scroll_x') {
        if (el.getAttribute('data-rune-scroll-x') === null) el.setAttribute('data-rune-scroll-x', '');
        if (!el._scrollXBound) {
            el._scrollXBound = true;
            // The browser scrolls this container itself; Rune draws the content where the
            // container says it is.
            el.addEventListener('scroll', () => {
                const path = el._path;
                if (path && !h.disposed) h.send({ kind: 'scroll_x', path, x: readScrollX(el) });
            }, { passive: true });
        }
        if (el._path !== item.p) { el._path = item.p; h.scrollEls.set(item.p, el); }
    } else {
        if (el.getAttribute('data-rune-scroll-x') !== null) el.removeAttribute('data-rune-scroll-x');
        if (el._path && h.scrollEls.get(el._path) === el) { h.scrollEls.delete(el._path); el._path = undefined; }
    }
    syncScrollContent(el, item.k === 'group' ? item.sc : null);
    if (el._autoTextbox) {
        el._secure = !!item.sec;
        if (el.tagName === 'INPUT') {
            const wantType = item.sec ? 'password' : item.o === 'searchbox' ? 'search' : 'text';
            if (el.type !== wantType) el.type = wantType;
        }
        el.readOnly = !!item.ro;
        if (item.ph) {
            if (el.getAttribute('placeholder') !== item.ph) el.setAttribute('placeholder', item.ph);
        } else if (el.getAttribute('placeholder') !== null) {
            el.removeAttribute('placeholder');
        }
        const nextVal = item.sec ? '' : (item.v ?? '');
        el._mirrorValue = nextVal;
        if (el.value !== nextVal) {
            const prevSync = h.syncing;
            h.syncing = true;
            try { el.value = nextVal; }
            finally { h.syncing = prevSync; }
        }
    }
    const container = item.k === 'group' || item.k === 'scroll_x';
    const noContent = container || item.k === 'image' || item.k === 'progressbar' || !!el._autoTextbox;
    const content = (combobox || textbox) ? (item.v ?? '') : rangeControl ? '' : (item.t ?? '');
    const sig = noContent ? '' : item.u?.length ? `${item.dis ? '1' : '0'}:${JSON.stringify(item.u)}` : content;
    if (!noContent && el._sig !== sig) {
        el._sig = sig;
        if (item.u?.length) {
            el.replaceChildren();
            runs(h, el, item);
        } else {
            if (el.firstElementChild) el.replaceChildren();
            el.textContent = content;
        }
    }
    return container;
}

function syncA11yPatch(h, patch) {
    if (patch.dir !== undefined) {
        if (patch.dir) {
            if (h.a11y.getAttribute('dir') !== patch.dir) h.a11y.setAttribute('dir', patch.dir);
        } else if (h.a11y.getAttribute('dir') !== null) {
            h.a11y.removeAttribute('dir');
        }
    }
    if (patch.lang !== undefined) {
        if (patch.lang) {
            if (h.a11y.getAttribute('lang') !== patch.lang) h.a11y.setAttribute('lang', patch.lang);
        } else if (h.a11y.getAttribute('lang') !== null) {
            h.a11y.removeAttribute('lang');
        }
    }
    if (patch.d) {
        for (const key of patch.d) {
            const el = h.a11yNodes.get(key);
            if (!el) continue;
            if (el._path && h.scrollEls.get(el._path) === el) h.scrollEls.delete(el._path);
            if (el._a11yPath && h.a11yByPath.get(el._a11yPath) === el) h.a11yByPath.delete(el._a11yPath);
            el.remove();
            h.a11yNodes.delete(key);
        }
    }
    if (patch.u) {
        for (const item of patch.u) {
            const keyTag = itemTag(item);
            const domTag = itemDomTag(h, item);
            const key = a11yItemKey(keyTag, item);
            const el = ensureA11yNode(h, item, domTag, key);
            applyA11yItem(h, el, item, domTag, [0, 0]);
        }
    }
    if (patch.o) {
        for (const [parentKey, childKeys] of Object.entries(patch.o)) {
            const host = parentKey === '' ? h.a11y : h.a11yNodes.get(parentKey);
            if (!host) continue;
            const container = parentKey === '' ? h.a11y : contentParent(host);
            let cursor = parentKey === '' ? firstItem(container) : container.firstElementChild;
            for (const childKey of childKeys) {
                const childEl = h.a11yNodes.get(childKey);
                if (!childEl) continue;
                if (cursor !== childEl) container.insertBefore(childEl, cursor);
                else cursor = cursor.nextElementSibling;
            }
        }
    }
    syncHoverLink(h);
    syncAutoTextboxHandoff(h);
}

function syncAutoTextboxHandoff(h) {
    const mirrorField = activeAutoTextbox(h);
    if (!mirrorField) return;
    const active = document.activeElement;
    const onHidden = active === h.textarea || active === h.input || active === h.password;
    parkHiddenFields(h);
    if (onHidden) {
        const prev = h.syncing;
        h.syncing = true;
        try { mirrorField.focus({ preventScroll: true }); }
        finally { h.syncing = prev; }
    }
}

export function syncA11y(h, json) {
    if (h.disposed) return;
    const payload = JSON.parse(json);
    if (payload && !Array.isArray(payload) && payload.p === 1) {
        syncA11yPatch(h, payload);
        return;
    }
    const items = payload;
    const seen = new Set();
    const els = [];
    const cursors = new Map([[h.a11y, firstItem(h.a11y)]]);
    for (const item of items) {
        const keyTag = itemTag(item);
        const domTag = itemDomTag(h, item);
        const key = a11yItemKey(keyTag, item);
        seen.add(key);
        const el = ensureA11yNode(h, item, domTag, key);
        const parent = item.a === undefined ? null : items[item.a];
        const parentHost = item.a === undefined ? h.a11y : els[item.a];
        const parentEl = item.a === undefined ? h.a11y : contentParent(parentHost);
        const container = applyA11yItem(h, el, item, domTag, parent ? parent.r : [0, 0]);
        els.push(el);
        if (container) {
            const target = contentParent(el);
            if (!cursors.has(target)) cursors.set(target, target.firstElementChild);
        }
        const cursor = cursors.get(parentEl) ?? null;
        if (cursor !== el) parentEl.insertBefore(el, cursor);
        else cursors.set(parentEl, cursor.nextElementSibling);
    }
    for (const [key, el] of h.a11yNodes) {
        if (!seen.has(key)) {
            if (el._path && h.scrollEls.get(el._path) === el) h.scrollEls.delete(el._path);
            if (el._a11yPath && h.a11yByPath.get(el._a11yPath) === el) h.a11yByPath.delete(el._a11yPath);
            el.remove();
            h.a11yNodes.delete(key);
        }
    }
    syncHoverLink(h);
    syncAutoTextboxHandoff(h);
}
