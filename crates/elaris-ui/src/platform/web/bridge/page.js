import { syncEmbeddedMirrorBox } from './viewport.js';

// A page's height and whether a Rune control has the keyboard (scroll keys are the page's
// when none has).
export function syncPage(h, height, focused) {
    h.focused = focused;
    h.pageHeight = height;
    h.a11y.style.height = `${height}px`;
    if (h.webImages) h.webImages.style.height = `${height}px`;
    // The clipper is as tall as the page, so the band's overscan past the document's end is
    // clipped instead of making the page scrollable past its foot.
    if (h.band && h.band.style.height !== `${height}px`) h.band.style.height = `${height}px`;
}

function ensureWebImagesLayer(h) {
    if (h.webImages) return h.webImages;
    const layer = document.createElement('div');
    layer.setAttribute('data-rune-web-images', '');
    layer.setAttribute('aria-hidden', 'true');
    if (h.page) {
        layer.style.cssText = `position:absolute;left:0;top:0;width:100%;height:${h.pageHeight || 0}px;overflow:hidden;overflow:clip;pointer-events:none;z-index:1;`;
    } else if (h.embedded && h.canvas.parentElement) {
        layer.style.cssText = 'position:absolute;inset:0;overflow:hidden;pointer-events:none;z-index:1;';
    } else {
        layer.style.cssText = 'position:fixed;inset:0;overflow:hidden;pointer-events:none;z-index:1;';
    }
    if (h.keyboardShiftY > 0) {
        layer.style.transform = `translate3d(0, ${-h.keyboardShiftY}px, 0)`;
    }
    // Place directly before a11y (same z-index, earlier in DOM order) so the images sit above
    // the canvas while the a11y mirror stays above them for selection and focus outlines.
    if (h.a11y.parentElement) h.a11y.parentElement.insertBefore(layer, h.a11y);
    else document.body.append(layer);
    h.webImages = layer;
    syncEmbeddedMirrorBox(h);
    return layer;
}

// Synchronizes display-only cross-origin `<img>` elements (`El::web_image`, `El::web_image_fit`)
// with Rune's per-frame layout and nested clips without setting `crossOrigin` or reading pixels.
export function syncWebImages(h, json) {
    if (h.disposed) return;
    const items = json ? JSON.parse(json) : [];
    if (!items.length) {
        if (h.webImages) {
            for (const entry of h.webImageNodes.values()) (entry.clips[0] ?? entry.img).remove();
            h.webImageNodes.clear();
            h.webImages.remove();
            h.webImages = null;
        }
        return;
    }
    const layer = ensureWebImagesLayer(h);
    const seen = new Set();
    let cursor = layer.firstElementChild;
    for (const item of items) {
        seen.add(item.id);
        let entry = h.webImageNodes.get(item.id);
        if (!entry) {
            const img = document.createElement('img');
            img.alt = '';
            img.decoding = 'async';
            img.draggable = false;
            img.setAttribute('aria-hidden', 'true');
            img.setAttribute('data-rune-web-image', item.id);
            entry = { img, clips: [], url: '' };
            h.webImageNodes.set(item.id, entry);
        }
        const specs = [];
        if (item.c) specs.push([item.c[0], item.c[1], item.c[2], item.c[3], 0, 0, 0, 0]);
        if (item.rc) {
            for (const rc of item.rc) specs.push(rc);
        }
        const dropped = entry.clips.length > specs.length ? entry.clips.splice(specs.length) : [];
        while (entry.clips.length < specs.length) {
            entry.clips.push(document.createElement('div'));
        }
        const rootEl = entry.clips.length > 0 ? entry.clips[0] : entry.img;
        if (cursor === rootEl) {
            cursor = cursor.nextElementSibling;
        } else {
            while (cursor && (cursor === entry.img || dropped.includes(cursor))) {
                cursor = cursor.nextElementSibling;
            }
        }
        for (let k = 0; k < entry.clips.length; k++) {
            const nextChild = k + 1 < entry.clips.length ? entry.clips[k + 1] : entry.img;
            if (nextChild.parentElement !== entry.clips[k]) entry.clips[k].insertBefore(nextChild, null);
        }
        if (rootEl.parentElement !== layer || rootEl.nextElementSibling !== cursor) {
            layer.insertBefore(rootEl, cursor);
        }
        for (const old of dropped) old.remove();

        let ox = 0;
        let oy = 0;
        for (let k = 0; k < specs.length; k++) {
            const [cx, cy, cw, ch, tl, tr, br, bl] = specs[k];
            const el = entry.clips[k];
            let css = `position:absolute;left:${cx - ox}px;top:${cy - oy}px;width:${cw}px;height:${ch}px;overflow:hidden;pointer-events:none;`;
            if (tl || tr || br || bl) css += `border-radius:${tl}px ${tr}px ${br}px ${bl}px;`;
            if (el.style.cssText !== css) el.style.cssText = css;
            ox = cx;
            oy = cy;
        }
        if (entry.url !== item.u) {
            entry.url = item.u;
            entry.img.src = item.u;
        }
        const [x, y, w, hPx] = item.r;
        const fit = item.f ?? 'fill';
        const pos = item.p ?? '50% 50%';
        let css = item.m
            ? `position:absolute;left:0;top:0;width:${w}px;height:${hPx}px;transform-origin:0 0;transform:matrix(${item.m[0]},${item.m[1]},${item.m[2]},${item.m[3]},${item.m[4] - ox},${item.m[5] - oy});`
            : `position:absolute;left:${x - ox}px;top:${y - oy}px;width:${w}px;height:${hPx}px;`;
        css += `display:block;margin:0;padding:0;border:0;max-width:none;max-height:none;object-fit:${fit};object-position:${pos};pointer-events:none;user-select:none;-webkit-user-select:none;-webkit-user-drag:none;`;
        if (item.rad) css += `border-radius:${item.rad[0]}px ${item.rad[1]}px ${item.rad[2]}px ${item.rad[3]}px;`;
        if (item.n) css += 'image-rendering:pixelated;';
        if (item.o !== undefined) css += `opacity:${item.o};`;
        if (entry.img.style.cssText !== css) entry.img.style.cssText = css;
    }
    for (const [id, entry] of h.webImageNodes) {
        if (!seen.has(id)) {
            (entry.clips[0] ?? entry.img).remove();
            h.webImageNodes.delete(id);
        }
    }
}

// Detects how this browser represents `Element.scrollLeft` on a `direction: rtl` container:
// - 'negative': 0 at the right (start) edge, -(scrollWidth - clientWidth) at the left (end) edge
//   (CSSOM View standard: Chromium >= 85, Firefox, Safari >= 15.4).
// - 'reverse':  0 at the right (start) edge, +(scrollWidth - clientWidth) at the left (end) edge
//   (legacy Edge / IE).
// - 'default':  +(scrollWidth - clientWidth) at the right (start) edge, 0 at the left (end) edge
//   (legacy Blink / WebKit).
let rtlScrollType = null;
function detectRtlScrollType() {
    if (rtlScrollType) return rtlScrollType;
    const host = document.body ?? document.documentElement;
    if (!host) return 'negative';
    const outer = document.createElement('div');
    outer.dir = 'rtl';
    outer.style.cssText = 'position:fixed;top:-9999px;left:-9999px;width:40px;height:40px;overflow-x:scroll;overflow-y:hidden;scrollbar-width:none;visibility:hidden;pointer-events:none;';
    const inner = document.createElement('div');
    inner.style.cssText = 'width:80px;height:1px;';
    outer.append(inner);
    host.append(outer);
    let type = 'negative';
    if (outer.scrollWidth > outer.clientWidth) {
        if (outer.scrollLeft > 0) {
            type = 'default';
        } else {
            outer.scrollLeft = 1;
            type = outer.scrollLeft === 0 ? 'negative' : 'reverse';
        }
        rtlScrollType = type;
    }
    outer.remove();
    return type;
}

function isRtl(el) {
    if (el.dir === 'rtl') return true;
    if (el.dir === 'ltr') return false;
    return getComputedStyle(el).direction === 'rtl';
}

// Normalizes `el.scrollLeft` into Rune's logical horizontal scroll offset (0 at the inline-start
// edge, growing toward the inline-end edge up to `scrollWidth - clientWidth`).
export function readScrollX(el) {
    const raw = el.scrollLeft;
    if (!Number.isFinite(raw)) return 0;
    const max = Math.max(0, el.scrollWidth - el.clientWidth);
    if (!isRtl(el)) return Math.min(Math.max(raw, 0), max);
    const type = detectRtlScrollType();
    const logical = type === 'negative' ? -raw : type === 'default' ? max - raw : raw;
    return Math.min(Math.max(logical, 0), max);
}

// Converts Rune's logical horizontal scroll offset (`0..=max`) into the DOM `scrollLeft` value
// expected by `el`'s direction and browser RTL scroll model.
function domScrollLeft(el, x) {
    if (!Number.isFinite(x)) return 0;
    const max = Math.max(0, el.scrollWidth - el.clientWidth);
    const clamped = Math.min(Math.max(x, 0), max);
    if (!isRtl(el)) return clamped;
    const type = detectRtlScrollType();
    if (type === 'negative') return clamped === 0 ? 0 : -clamped;
    if (type === 'default') return max - clamped;
    return clamped;
}

// A horizontal viewport Rune scrolled itself (a wheel, a key): move the mirror's container to
// match, so the two stay the same text. The container's own scroll event echoes back the same
// offset, which Rune ignores.
export function syncScrollX(h, path, x, rtl) {
    const el = h.scrollEls.get(path);
    if (!el) return;
    if (rtl !== undefined) {
        const dir = rtl ? 'rtl' : 'ltr';
        if (el.dir !== dir) el.dir = dir;
    }
    const target = domScrollLeft(el, x);
    if (Math.abs(el.scrollLeft - target) > 0.5) el.scrollLeft = target;
}

// Rune's first frame is on screen: the canvas announces `runepresent`, and a page swaps its
// static export (`[data-rune-static]`) for the live mirror, keeping the section that was at
// the top of the window where it was. The export is hidden, not removed: removing the
// element a browser counted as the largest contentful paint takes the metric away. It goes
// two frames later (the canvas covers it by then), as a phone may not have painted the page
// before Rune's first frame, and content never painted can't count at all.
export function presented(h) {
    if (h.disposed || h.presented) return;
    h.presented = true;
    h.canvas.dispatchEvent(new CustomEvent('runepresent', { bubbles: true }));
    if (h.page) requestAnimationFrame(() => requestAnimationFrame(() => { if (!h.disposed) dropStatic(h); }));
}

// CSSOM `CSS.escape` for `#id` selectors (leading digits, `-<digit>`, lone `-`, etc.).
export function cssEscape(value) {
    const s = String(value);
    if (typeof globalThis.CSS?.escape === 'function') return globalThis.CSS.escape(s);
    let out = '';
    for (let i = 0; i < s.length; i++) {
        const code = s.charCodeAt(i);
        if (code === 0) { out += '\uFFFD'; continue; }
        if (
            (code >= 0x0001 && code <= 0x001f)
            || code === 0x007f
            || (i === 0 && code >= 0x0030 && code <= 0x0039)
            || (i === 1 && code >= 0x0030 && code <= 0x0039 && s.charCodeAt(0) === 0x002d)
        ) {
            out += `\\${code.toString(16)} `;
            continue;
        }
        if (i === 0 && s.length === 1 && code === 0x002d) { out += '\\-'; continue; }
        if (
            code >= 0x0080
            || code === 0x002d || code === 0x005f
            || (code >= 0x0030 && code <= 0x0039)
            || (code >= 0x0041 && code <= 0x005a)
            || (code >= 0x0061 && code <= 0x007a)
        ) {
            out += s.charAt(i);
        } else {
            out += `\\${s.charAt(i)}`;
        }
    }
    return out;
}

function dropStatic(h) {
    if (h.disposed || h.swapped) return;
    const parts = [...document.querySelectorAll('[data-rune-static]')];
    const exported = parts.find((el) => el.tagName !== 'STYLE');
    if (!exported) { h.swapped = true; return; }
    // A finger is down, or the page is still coasting: hiding the export would take it out of the
    // page's flow under a scroll that is under way, and iOS stops momentum dead when the scroll
    // position moves underneath it. The touchend or the next scroll arms the retry.
    if (h.touchDown) return;
    if (performance.now() - h.lastScrollAt < 120) { deferStatic(h); return; }
    h.swapped = true;
    let anchor = null, offset = 0;
    if (window.scrollY > 0) {
        for (const el of exported.querySelectorAll('[id]')) {
            const r = el.getBoundingClientRect();
            if (r.bottom > 0) { anchor = el.id; offset = r.top; break; }
        }
    }
    for (const el of parts) {
        if (el.tagName === 'STYLE') { el.remove(); continue; }
        // Out of the page's flow, find, focus and accessibility tree, its ids the mirror's.
        el.style.cssText = 'position:absolute;top:0;left:0;width:0;height:0;overflow:hidden;visibility:hidden;';
        el.inert = true;
        el.setAttribute('aria-hidden', 'true');
        el.removeAttribute('id');
        for (const named of el.querySelectorAll('[id]')) named.removeAttribute('id');
        el.removeAttribute('data-rune-static');
        el.setAttribute('data-rune-static-hidden', '');
    }
    const live = anchor && h.a11y.querySelector(`#${cssEscape(anchor)}`);
    if (live) {
        const delta = live.getBoundingClientRect().top - offset;
        // The export's CSS and the live layout differ by a pixel or two here and there; taking the
        // page's scroll for that would stop a flick for nothing.
        if (Math.abs(delta) > 2) window.scrollTo({ top: window.scrollY + delta, behavior: 'instant' });
    }
}

// Swaps once the page has settled. Only a scroll or a touch arms it, so a still page doesn't poll.
export function deferStatic(h) {
    if (h.staticTimer || h.swapped || !h.presented || h.disposed) return;
    h.staticTimer = setTimeout(() => { h.staticTimer = 0; if (!h.disposed) dropStatic(h); }, 150);
}
